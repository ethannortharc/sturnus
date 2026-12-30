//! What the second independent review of the usage plugin found, each held by a test that failed before it was mended:
//! a `do` an action never reads is no name (1); a batch's seconds are bounded in all (2); switching off does not wait
//! on a busy record (3); a pass under way as the plugin is switched off cannot undo the switch-off (4), a clearing or
//! the switch-off's fold cannot cross a pass (6); the tabs of a sign-in share eight batches a minute, and the page puts
//! back what was refused (5); time inside a frame of the view is seen (7); `amail` takes away a stale marker (8).
//!
//! Where a test needs a pass held up past its looks at whether the plugin is off, it runs the pass on a clone of the
//! part whose memory of held counts is its own (`held`), and holds that: the pass waits there, at its first write,
//! with everything else of the part (`off`, its lock, the record, the mail home) shared with the part switched off.

mod w;

use std::io::Write;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Value, json};
use sturnus_deck::builtins;
use sturnus_deck::web::Reply;
use sturnus_usage::{self as usage, LINES, Usage, cli, store};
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

fn secs_of(w: &W, name: &str) -> f64 {
    rows_of(w, "view")
        .iter()
        .filter(|r| r.name == name)
        .map(|r| r.secs)
        .sum()
}

/// The part switched off, and its writes (on a thread of their own) waited for.
fn rested(u: &Usage) {
    if let Some(h) = u.rest() {
        h.join().unwrap();
    }
}

/// The matters' record of what was said to the bot, as far as the plugin reads it.
fn asks_table(w: &W) {
    w.book
        .tx(|c| {
            c.execute_batch(
                "CREATE TABLE IF NOT EXISTS asks (id TEXT PRIMARY KEY, text TEXT NOT NULL, at REAL NOT NULL,
                 kind TEXT NOT NULL, matter TEXT NOT NULL DEFAULT '', why TEXT NOT NULL DEFAULT '', state TEXT NOT NULL,
                 next TEXT);",
            )?;
            Ok(())
        })
        .unwrap();
}

fn said(w: &W, id: &str, at: f64) {
    w.book
        .tx(|c| {
            c.execute(
                "INSERT INTO asks (id, text, at, kind, state) VALUES (?, 'zq words', ?, 'show', 'shown')",
                rusqlite::params![id, at],
            )?;
            Ok(())
        })
        .unwrap();
}

fn bot_total(u: &Usage) -> i64 {
    u.report(0).unwrap()["totals"]["bot"].as_i64().unwrap()
}

/// A clone of U whose pass will wait at its first write while the returned memory is held (see the module's comment).
fn held_up(u: &Usage) -> (Usage, Arc<std::sync::Mutex<usage::Held>>) {
    let mut p = u.clone();
    p.held = Arc::default();
    let gate = p.held.clone();
    (p, gate)
}

/// What a script of the test's own printed (`node`), with the page's folder and the plugin's script as its input; None
/// where there is no node.
fn node(script: &str) -> Option<Value> {
    if std::process::Command::new("node")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("no node here: the page is not run");
        return None;
    }
    let mut p = std::process::Command::new("node")
        .arg(format!("{}/tests/{script}", env!("CARGO_MANIFEST_DIR")))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("node");
    let input = json!({
        "web": format!("{}/../../web", env!("CARGO_MANIFEST_DIR")),
        "usage_js": format!("{}/web/usage.js", env!("CARGO_MANIFEST_DIR")),
    });
    p.stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let out = p.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    Some(serde_json::from_slice(&out.stdout).unwrap())
}

/// Finding 1: an action that never reads `do` answers whatever it says, so a word of the caller's was kept as a name,
/// and 620 of them used up the day's names. Now a pair is kept only from the table of what the page sends: the word is
/// `dirs/other`, the record never holds it, and a real name used after them is itself.
#[test]
fn a_do_an_action_never_reads_is_other_and_the_day_keeps_its_real_names() {
    let w = W::new();
    let u = Arc::new(w.usage(&[]));
    let c = u.clone();
    w.web.counter(Arc::new(move |k, n| c.count(k, n)));
    // (as the deck's `dirs`: it reads `path` alone, and answers)
    w.web.action(
        "dirs",
        Arc::new(|a| {
            let _path = a.body.get("path");
            Ok((true, Reply::Data(Default::default())))
        }),
    );
    w.web.action(
        "matter",
        Arc::new(|a| {
            let known = a.body.get("do") == Some(&json!("tell"));
            Ok((known, Reply::Msg("…".into())))
        }),
    );
    let (_, j) = w.post(
        "/api/dirs",
        json!({"path": "/", "do": "acme_merger_with_bigco_q3"}),
    );
    assert_eq!(j["ok"], json!(true));
    for i in 0..620 {
        w.post(
            "/api/dirs",
            json!({"path": "/", "do": format!("zq_word_{i}")}),
        );
    }
    u.flush().unwrap();
    w.post("/api/matter", json!({"do": "tell"}));
    // (a word of the table that the action refused is still the person's action: counted as itself)
    w.post("/api/matter", json!({"do": "say"}));
    u.flush().unwrap();
    let bytes = w.record_bytes();
    assert!(!holds(&bytes, "acme_merger") && !holds(&bytes, "zq_word"));
    let text = usage::routes::text_of(&u.report(7).unwrap());
    assert!(
        !text.contains("acme") && !text.contains("zq_word"),
        "{text}"
    );
    assert_eq!(times_of(&w, "action", "dirs/other"), 621);
    assert_eq!(times_of(&w, "action", "matter/tell"), 1);
    assert_eq!(times_of(&w, "action", "matter/say"), 1);
    assert_eq!(times_of(&w, "action", "other"), 0);
}

/// Finding 1, a built-in plugin's action: `<action>/<do>` for the words it declares (`Builtin::dos`, told to the usage
/// plugin by the deck's part for built-in plugins), `<action>/other` for any other.
#[test]
fn a_built_in_plugin_s_action_is_counted_by_the_words_it_declares() {
    let w = W::new();
    let w = &w;
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&w.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        let toy = builtins::Builtin {
            id: "toy",
            name: ("玩具", "Toy"),
            about: ("测试用的", "The test's"),
            routes: &[],
            actions: &["toy"],
            views: &[],
            dos: &["play"],
            files: &[],
            blurb: "",
            help: "",
            usual_on: true,
            plugin: Box::new(|| {
                sturnus_kernel::plugin_fn("toy", sturnus_kernel::Inject::default(), |ctx, _| {
                    let web = ctx.get::<sturnus_deck::web::Web>(sturnus_deck::api::WEB)?;
                    sturnus_deck::part::action(
                        ctx,
                        &web,
                        "toy",
                        Arc::new(|_| Ok((true, Reply::Msg("played".into())))),
                    )?;
                    Ok(())
                })
            }),
            off: None,
        };
        let fiber = root
            .plugin(&builtins::plugin(vec![usage::builtin(), toy]), Value::Null)
            .unwrap();
        fiber.settled().await.unwrap();
        until("usage loaded", || w.get("/api/usage").0 == 200).await;
        for body in [
            json!({"do": "play"}),
            json!({"do": "zq_secret_word"}),
            json!({}),
        ] {
            assert_eq!(w.post("/api/toy", body).1["ok"], json!(true));
        }
        // (what was held is written as the deck ends)
        fiber.dispose().await;
        let mut got: Vec<(String, i64)> = rows_of(w, "action")
            .into_iter()
            .map(|r| (r.name, r.times))
            .collect();
        got.sort();
        assert_eq!(
            got,
            [("toy", 1), ("toy/other", 1), ("toy/play", 1)].map(|(n, t)| (n.to_string(), t))
        );
        assert!(!holds(&w.record_bytes(), "zq_secret"));
        below.dispose().await;
    }));
}

/// Found by the whole check on a busy machine (2026-12-23), where the test above read an empty record: a pass takes what
/// is held, then writes it; a deck that ended in between, while its first pass was at it, found nothing held and was
/// over before it was written. Now the end waits for the pass that is under way.
#[test]
fn a_deck_that_ends_waits_for_the_pass_that_is_writing() {
    let w = W::new();
    let w = &w;
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&w.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        // (the work over this mail home in hand, on a thread of its own: the loop's first pass waits for it)
        let before = w.usage(&[]);
        let (has, had) = std::sync::mpsc::channel();
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let hand = std::thread::spawn(move || {
            let _work = before.working();
            has.send(()).unwrap();
            let _ = wait.recv();
        });
        had.recv().unwrap();
        let made: std::rc::Rc<std::cell::RefCell<Option<Usage>>> = Default::default();
        let into = made.clone();
        let fiber = root
            .plugin(
                &usage::routes::plugin_made(w.parts(), move |u: &Usage| {
                    *into.borrow_mut() = Some(u.clone())
                }),
                Value::Null,
            )
            .unwrap();
        fiber.settled().await.unwrap();
        let u = made.borrow().clone().unwrap();
        u.count("action", "say");
        // the record taken for writing by another process: the pass takes what is held and waits to write it
        let other = rusqlite::Connection::open(w.dir.join("state/sessions.db")).unwrap();
        other.execute_batch("BEGIN IMMEDIATE").unwrap();
        go.send(()).unwrap();
        hand.join().unwrap();
        until("the pass has taken what was held", || {
            u.held.lock().unwrap().actions.is_empty()
        })
        .await;
        let free = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            other.execute_batch("COMMIT").unwrap();
        });
        fiber.dispose().await;
        assert_eq!(times_of(w, "action", "say"), 1);
        free.join().unwrap();
        below.dispose().await;
    }));
}

/// The end waits so long and no longer: with a pass that does not come to its end, what is held is written all the same.
#[test]
fn a_deck_that_ends_does_not_wait_for_ever() {
    let w = W::new();
    let u = w.usage(&[]);
    let work = u.working();
    let t = Instant::now();
    assert!(u.working_within(Duration::from_millis(200)).is_none());
    let took = t.elapsed();
    assert!(
        took >= Duration::from_millis(200) && took < Duration::from_secs(5),
        "{took:?}"
    );
    drop(work);
    assert!(u.working_within(Duration::ZERO).is_some());
}

/// Finding 2: the seconds of a batch were bounded by entry (1,800 s each), so four batches of a hundred said 200 hours
/// in a minute. Now a batch's seconds together are at most the time since that browser's batch before it (since the
/// part began, for its first) and 60 s more, never over 1,800 s; what is over is taken from the longest entries first.
#[test]
fn a_batch_s_seconds_are_bounded_in_all() {
    let w = W::new();
    let u = w.usage(&[]);
    // (the part began an hour ago)
    w.later(3600.0);
    let views: Vec<Value> = (0..100)
        .map(|_| json!({"n": "desk", "d": "wide", "o": 0, "s": 1800}))
        .collect();
    for _ in 0..4 {
        let j = w.act(&u, json!({"do": "views", "views": views}), "one-browser");
        assert_eq!(j["taken"], json!(100));
    }
    assert_eq!(secs_of(&w, "desk"), 1800.0 + 3.0 * 60.0);
    // (ninety seconds on: 150 s at most; 170 s sent, the longest entry gives up the 20 s that are over)
    w.later(90.0);
    let j = w.act(
        &u,
        json!({"do": "views", "views": [
            {"n": "over", "d": "wide", "o": 1, "s": 100},
            {"n": "brief", "d": "wide", "o": 1, "s": 40},
            {"n": "intel/said", "d": "wide", "o": 0, "s": 30},
        ]}),
        "one-browser",
    );
    assert_eq!(j["taken"], json!(3));
    assert_eq!(
        (
            secs_of(&w, "over"),
            secs_of(&w, "brief"),
            secs_of(&w, "intel/said")
        ),
        (80.0, 40.0, 30.0)
    );
    // (another browser's first batch: since the part began, at most 1,800 s)
    w.act(
        &u,
        json!({"do": "views", "views": [{"n": "reports", "d": "wide", "o": 1, "s": 1800}, {"n": "plans", "d": "wide", "o": 1, "s": 1800}]}),
        "another",
    );
    assert_eq!(secs_of(&w, "reports") + secs_of(&w, "plans"), 1800.0);
}

/// Finding 3: switched off while another process held the record, `rest` waited on each of its writes on the kernel's
/// thread (ten seconds and more), and what it held was lost. Now it takes the marker away and what is held at once, and
/// writes on a thread of its own once the record is free.
#[test]
fn switching_off_does_not_wait_on_a_busy_record() {
    let w = W::new();
    let u = w.usage(&[]);
    u.pass_once().unwrap();
    assert!(cli::counting(&w.mail));
    for _ in 0..3 {
        u.count("action", "say");
    }
    let other = rusqlite::Connection::open(w.dir.join("state/sessions.db")).unwrap();
    other.execute_batch("BEGIN EXCLUSIVE").unwrap();
    let t = Instant::now();
    let h = u.rest();
    let took = t.elapsed();
    assert!(took < Duration::from_secs(1), "rest() took {took:?}");
    assert!(!cli::counting(&w.mail), "the marker is taken away at once");
    // (the record busy two seconds more: written once it is free)
    std::thread::sleep(Duration::from_secs(2));
    other.execute_batch("COMMIT").unwrap();
    drop(other);
    if let Some(h) = h {
        h.join().unwrap();
    }
    assert_eq!(times_of(&w, "action", "say"), 3);
    assert!(
        store::meta(&w.book, "bot_closed")
            .unwrap()
            .is_some_and(|v| !v.is_empty())
    );
    // (and a part made after it passes as usual)
    let u2 = w.usage(&[]);
    u2.pass_once().unwrap();
    assert!(cli::counting(&w.mail));
}

/// Finding 3, the bound: a record busy for longer than `rest_for` (here a moment) makes the switch-off's thread give
/// up with a warning, and the passes of a part made after it are not held up by it any more.
#[test]
fn a_switch_off_s_writes_are_given_up_after_a_while() {
    let w = W::new();
    let mut u = w.usage(&[]);
    u.rest_for = Duration::from_millis(100);
    u.pass_once().unwrap();
    u.count("action", "say");
    let other = rusqlite::Connection::open(w.dir.join("state/sessions.db")).unwrap();
    other.execute_batch("BEGIN EXCLUSIVE").unwrap();
    let t = Instant::now();
    rested(&u);
    // (one try, waiting on the record as a pass does, and no more)
    assert!(t.elapsed() < Duration::from_secs(12), "{:?}", t.elapsed());
    other.execute_batch("COMMIT").unwrap();
    drop(other);
    assert_eq!(times_of(&w, "action", "say"), 0, "given up");
    assert_eq!(u.work.resting.load(std::sync::atomic::Ordering::SeqCst), 0);
    let u2 = w.usage(&[]);
    u2.pass_once().unwrap();
    assert!(cli::counting(&w.mail));
}

/// Finding 4: a pass past its looks at `off` as the plugin was switched off ran its first count of the bot's sentences
/// after the switch-off wrote that it was off, and took that away: a part made soon after went on counting, and what
/// was said while off was counted. Now the switch-off's writes wait for the pass under way (the plugin's lock), and
/// the next part begins a span of its own.
#[test]
fn a_pass_under_way_as_it_is_switched_off_cannot_undo_the_switch_off() {
    let w = W::new();
    asks_table(&w);
    // (a deck running with usage on)
    let old = w.usage(&[]);
    old.pass_once().unwrap();
    w.later(30.0);
    old.pass_once().unwrap();
    // (switched on again a moment ago: a part whose first pass is under way as the person switches it off)
    w.later(30.0);
    let u = w.usage(&[]);
    let (p, gate) = held_up(&u);
    let held = gate.lock().unwrap();
    let pass = std::thread::spawn(move || p.pass_once());
    std::thread::sleep(Duration::from_millis(300));
    let h = u.rest();
    drop(held);
    pass.join().unwrap().unwrap();
    if let Some(h) = h {
        h.join().unwrap();
    }
    // (said while off; a part made a minute later)
    said(&w, "while-off", w.now() + 20.0);
    w.later(60.0);
    let again = w.usage(&[]);
    again.pass_once().unwrap();
    assert_eq!(bot_total(&again), 0, "what was said while off is counted");
}

/// Finding 6: clearing while a pass was under way emptied the record before the pass wrote what it held, and the
/// counts were there again after the clearing. Now the clearing waits for the pass.
#[test]
fn clearing_waits_for_a_pass_under_way() {
    let w = W::new();
    let u = w.usage(&[]);
    u.pass_once().unwrap();
    let (p, gate) = held_up(&u);
    p.count("action", "say");
    p.count("action", "say");
    let held = gate.lock().unwrap();
    let pass = std::thread::spawn(move || p.pass_once());
    std::thread::sleep(Duration::from_millis(300));
    let c = u.clone();
    let clear = std::thread::spawn(move || c.clear());
    std::thread::sleep(Duration::from_millis(300));
    drop(held);
    pass.join().unwrap().unwrap();
    clear.join().unwrap().unwrap();
    assert!(
        store::since(&w.book, "").unwrap().is_empty(),
        "{:?}",
        store::since(&w.book, "").unwrap()
    );
}

/// Finding 6: the switch-off's fold read the lines `amail` left while a pass's fold, which had read them too, waited
/// to write them: both wrote them. Now the switch-off's writes wait for the pass, and the lines are counted once.
#[test]
fn the_lines_amail_left_are_folded_in_once_when_switched_off_during_a_pass() {
    let w = W::new();
    let u = w.usage(&[]);
    u.pass_once().unwrap();
    cli::note_at(&w.mail, &s(&["send", "x"]), w.now());
    cli::note_at(&w.mail, &s(&["send", "y"]), w.now());
    // (the record taken for writing by another process: the pass reads the lines, then waits to write them)
    let other = rusqlite::Connection::open(w.dir.join("state/sessions.db")).unwrap();
    other.execute_batch("BEGIN IMMEDIATE").unwrap();
    let p = u.clone();
    let pass = std::thread::spawn(move || p.pass_once());
    std::thread::sleep(Duration::from_millis(500));
    let free = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(1));
        other.execute_batch("COMMIT").unwrap();
    });
    let h = u.rest();
    free.join().unwrap();
    pass.join().unwrap().unwrap();
    if let Some(h) = h {
        h.join().unwrap();
    }
    assert_eq!(times_of(&w, "amail", "send"), 2);
}

/// Finding 5: the tabs of one browser share its sign-in, and so the allowance: now eight batches a minute.
#[test]
fn the_tabs_of_a_sign_in_share_eight_batches_a_minute() {
    let w = W::new();
    let u = w.usage(&[]);
    let one = json!({"do": "views", "views": [{"n": "desk", "d": "wide", "o": 1, "s": 1}]});
    let taken: Vec<Value> = (0..10)
        .map(|_| w.act(&u, one.clone(), "the-same-sid")["taken"].clone())
        .collect();
    assert_eq!(taken, [vec![json!(1); 8], vec![json!(0); 2]].concat());
    assert_eq!(times_of(&w, "view", "desk"), 8);
}

/// Finding 5, the page: it read no answer, and threw away a batch the deck refused. Now it puts back what was not
/// taken (once: refused again, it is dropped) and sends nothing for 30 s after a refusal, also as the tab is hidden.
#[test]
fn the_page_puts_back_what_was_refused_once_and_pauses() {
    let Some(out) = node("usage_send.js") else {
        return;
    };
    let r = &out["refused"];
    let sent = r["sent"].as_array().unwrap();
    let view = |i: usize, n: &str| -> Option<Value> {
        sent[i]["views"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["n"] == n)
            .cloned()
    };
    let after = |i: usize| sent[i]["at"].as_f64().unwrap();
    assert_eq!(r["first"], json!(1));
    // (the next, thirty seconds after the refusal, holds the opening put back)
    assert!(after(1) >= after(0) + 30.0, "{r}");
    assert_eq!(view(1, "desk").unwrap()["o"], json!(1), "{r}");
    // (refused again: dropped; the next holds the desk's new seconds only)
    assert!(after(2) >= after(1) + 30.0, "{r}");
    assert_eq!(view(2, "desk").unwrap()["o"], json!(0), "{r}");
    // (of two entries one taken: the other comes again in the next)
    assert_eq!(view(3, "over").unwrap()["o"], json!(1), "{r}");
    assert!(view(3, "desk").is_none(), "{r}");
    let opened: i64 = sent
        .iter()
        .flat_map(|b| b["views"].as_array().unwrap().iter())
        .filter(|v| v["n"] == "over")
        .map(|v| v["o"].as_i64().unwrap())
        .sum();
    assert_eq!(opened, 2, "sent twice, taken once: {r}");
    // (the tab hidden five seconds after a refusal sends nothing, and tries again a minute later; seen again or closed, it
    // tries at once)
    for (key, at) in [("left", 70), ("back", 10), ("closed", 10)] {
        assert_eq!(
            out[format!("refused_{key}")],
            json!({"hidden": 1, "then": [[at, [[0, 10]]]]}),
            "{key}"
        );
    }
}

/// When a page was before the person is told again until the deck has taken it, each stretch where it was: not moved to
/// when it is told at last. The page tells by the deck's clock, which the first answer says.
#[test]
fn the_page_tells_when_it_was_looked_at_until_the_deck_has_it() {
    let Some(out) = node("usage_send.js") else {
        return;
    };
    // (of the first batch no answer; the second's, a minute later with nobody there, says the time, by which all of it is
    // placed)
    assert_eq!(
        out["lost"],
        json!([
            [5, []],
            [66, []],
            [66, [[0, 6]]],
            [3611, [[3606, 3611]]],
            [3641, [[3611, 3641]]],
            [3646, [[3641, 3646]]]
        ])
    );
    // (refused, it comes again with what was since)
    let refused = out["refused"]["sent"].as_array().unwrap();
    let there: Vec<&Value> = refused.iter().map(|s| &s["there"]).collect();
    assert_eq!(
        there[..4],
        [
            &json!([]),
            &json!([[0, 35]]),
            &json!([[0, 65]]),
            &json!([[65, 95]])
        ]
    );
    // (told of late, forty minutes in two views are more than one stretch: the deck takes none longer than a stay)
    assert_eq!(out["long"], json!([[0, 1800], [1800, 2435]]));
}

/// The deck out of reach for a time: what came before it and in it is told as soon as it is back, also when the person
/// does nothing more there; of very much the oldest first, a batch at a time.
#[test]
fn what_could_not_be_told_is_told_once_the_deck_is_back() {
    let Some(out) = node("usage_send.js") else {
        return;
    };
    let after = &out["after"];
    assert_eq!(
        after["told"].as_array().unwrap().last(),
        Some(&json!([0, 1200])),
        "{after}"
    );
    let later: Vec<f64> = after["later"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_f64)
        .collect();
    // (within half a minute; and then there is nothing more to say)
    assert!(later.len() == 1 && later[0] <= 1235.0, "{after}");
    assert_eq!(after["left"], json!(0));
    // (241 looks of a quarter minute, the first of five seconds)
    let many = &out["many"];
    assert_eq!(
        many,
        &json!({"sizes": [100, 100, 41], "first": [0, 5], "last": [7190, 7205], "secs": 3605, "in_order": true, "left": 0})
    );
    // (the browser says that the network is there again: at once)
    assert_eq!(out["online"], json!([2, 3, 0]));
}

/// A tab closed soon after the deck is there again, hidden or after a look of two seconds, has told all there was: also
/// after a sleep, when it has to hear the deck's time first; after a try that failed as the machine fell asleep; and of
/// more stretches than one batch holds.
#[test]
fn a_tab_closed_once_the_deck_is_back_has_told_it_all() {
    let Some(out) = node("usage_send.js") else {
        return;
    };
    for (key, told) in [
        ("wifi", json!([[0, 10], [1810, 3010], [3310, 3312]])),
        ("wakes", json!([[0, 1210], [4810, 4812]])),
        ("hidden", json!([[0, 1210]])),
    ] {
        let of = &out[format!("closed_{key}")];
        assert_eq!(of, &json!({"told": told, "left": 0}), "{key}");
    }
    assert_eq!(
        out["many_closed"],
        json!({"sizes": [0, 100, 21], "left": 0})
    );
}

/// The minute after the last thing the person did goes by the clock on the wall: the machine asleep for an hour in it,
/// nothing counts once it wakes with nobody there, nor with the focus left in a frame; after half a minute's sleep, what
/// is left of it. A look of three seconds after a sleep counts, and then nothing is asked of the deck for nothing.
#[test]
fn a_minute_goes_by_while_the_machine_sleeps() {
    let Some(out) = node("usage_send.js") else {
        return;
    };
    assert_eq!(out["asleep_left"], json!([[0, 10]]));
    assert_eq!(out["asleep_frame"], json!([[0, 10]]));
    assert_eq!(out["asleep_short"], json!([[0, 10], [40, 70]]));
    assert_eq!(
        out["short_look"],
        json!({"told": [[0, 10], [3610, 3613]], "asked": 0})
    );
}

/// How long a batch was on its way does not move what it tells of: the page takes the deck's clock from the quickest
/// answer, to half of the time that took, and from none that took over five seconds.
#[test]
fn a_batch_long_on_its_way_moves_nothing() {
    let Some(out) = node("usage_send.js") else {
        return;
    };
    // (each batch tells up to the moment it was sent; so how far off that is)
    let off = |key: &str| -> Vec<Option<f64>> {
        let sent = out[key].as_array().unwrap();
        let of = |v: &Value| v.as_f64();
        sent.iter()
            .map(|s| Some(((of(&s[1])? - of(&s[0])?) * 10.0).round() / 10.0))
            .collect()
    };
    let (none, right) = (None, Some(0.0));
    assert_eq!(off("quick_slow"), [none, right, right, right, right]);
    assert_eq!(off("slow_quick"), [none, Some(2.4), right, right, right]);
    assert_eq!(off("too_slow"), [none, none, none, right, right]);
}

/// The clock of the person's machine set anew neither stops the page's telling nor moves what it tells of. (Only what
/// was before the page's first answer cannot be placed then: after a sleep it looks the same. Set ahead, the clock is
/// that of a machine that slept: nothing counts until the person does something again.)
#[test]
fn a_clock_set_anew_moves_nothing() {
    let Some(out) = node("usage_send.js") else {
        return;
    };
    assert_eq!(
        (&out["set_back"], &out["set_forward"]),
        (
            &json!({"at": [5, 35, 65], "told": [[20, 65]]}),
            &json!({"at": [5, 25, 55, 85], "told": [[25, 85]]})
        )
    );
    assert_eq!(out["set_later"], json!([[0, 90]]));
    assert_eq!(out["asleep"], json!([[3605, 3645]]));
}

/// A page that scrolls by itself, as an agent's words come in, under a pointer that stands still (of which some browsers
/// tell then) is nobody's doing: one minute counts after the last thing done, then again once the pointer is moved.
#[test]
fn a_page_that_scrolls_by_itself_is_not_the_person() {
    let Some(out) = node("usage_send.js") else {
        return;
    };
    assert_eq!(out["itself"], json!([[0, 60], [300, 310]]));
}

/// The counts cleared from a page, the views it had still to tell go with them, unless they were not cleared after all.
/// When it was before the person it tells whatever came of that: the deck knows from when on it keeps them.
#[test]
fn a_page_that_clears_the_counts_tells_only_what_is_left_to_tell() {
    let Some(out) = node("usage_send.js") else {
        return;
    };
    let secs = |key: &str| out[format!("cleared_{key}")]["secs"].as_i64().unwrap();
    for (key, asked) in [
        ("soon", 1),
        ("late", 1),
        ("refused", 1),
        ("unknown", 1),
        ("never", 0),
    ] {
        let of = &out[format!("cleared_{key}")];
        assert_eq!(
            (&of["asked"], &of["there"]),
            (&json!(asked), &json!([[0, 180]])),
            "{key}"
        );
    }
    // (cleared after a minute, there are two more until the end; a batch refused twice is dropped, here as ever)
    assert!(secs("soon") <= 120 && secs("late") <= 120, "{out}");
    assert_eq!(secs("refused"), secs("never"));
    assert!((secs("never")..=175).contains(&secs("unknown")), "{out}");
}

/// Finding 7: working inside a page shown in a frame of the view, the person did nothing the page could hear, and the
/// time stopped after a minute. Now, while the focus is in such a frame, up to ten minutes count without an event.
#[test]
fn time_inside_a_frame_of_the_view_is_seen() {
    let Some(out) = node("usage_send.js") else {
        return;
    };
    let frame = out["frame"]["secs"].as_f64().unwrap();
    let none = out["no_frame"]["secs"].as_f64().unwrap();
    assert!((frame - 600.0).abs() <= 5.0, "{}", out["frame"]);
    assert!((none - 60.0).abs() <= 5.0, "{}", out["no_frame"]);
    assert_eq!(out["frame"]["there"], json!([[0, 600]]));
    assert_eq!(out["no_frame"]["there"], json!([[0, 60]]));
}

/// Finding 8: a deck that begins with usage off never touches the marker, so an earlier run's stayed there for ever.
/// Now `amail` takes away a marker stale by more than a day past the heartbeat's two minutes; one less stale stays.
#[test]
fn amail_takes_away_a_marker_stale_by_more_than_a_day() {
    let w = W::new();
    let marker = w.mail.join("usage").join(usage::MARKER);
    let aged = |secs: u64| {
        cli::mark(&w.mail, true).unwrap();
        std::fs::OpenOptions::new()
            .write(true)
            .open(&marker)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(secs))
            .unwrap();
    };
    // (ten minutes old: it counts nothing, and stays)
    aged(600);
    cli::note_at(&w.mail, &s(&["send", "x"]), w.now());
    assert!(marker.exists());
    // (two days old: taken away)
    aged(2 * 86400);
    cli::note_at(&w.mail, &s(&["send", "x"]), w.now());
    assert!(!marker.exists());
    assert!(!w.mail.join("usage").join(LINES).exists(), "nothing noted");
    // (what is not counted at all, as the hooks, does not look)
    aged(2 * 86400);
    cli::note_at(&w.mail, &s(&["hook", "claude"]), w.now());
    assert!(marker.exists());
}
