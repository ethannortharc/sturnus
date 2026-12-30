//! The usage plugin (`docs/design/briefs/48-usage.md`), over a record, a mail home and web tables of the test's own:
//! what the page sends taken by name and bounded, what the person does counted through the web's general counter
//! with nothing of what was sent, `amail` counting itself only while the marker is there, days and the 400-day drop,
//! the bot's sentences from the record, off and clear, `amail usage` as plain text, and the settings' list.

mod w;

use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use sturnus_deck::{api, builtins};
use sturnus_usage::{self as usage, LINES, LINES_MOST, cli, day_of, days_before, names, store};
use w::{W, holds, noon, rt, until};

const MARKUP: &str = "<img src=x onerror=alert(1)>";

fn rows_of(w: &W, kind: &str) -> Vec<store::Count> {
    store::since(&w.book, "")
        .unwrap()
        .into_iter()
        .filter(|r| r.kind == kind)
        .collect()
}

fn s(words: &[&str]) -> Vec<String> {
    words.iter().map(|x| x.to_string()).collect()
}

/// What `amail` left in the mail home, folded in and taken away.
fn fold(home: &std::path::Path, now: f64) -> Vec<store::Count> {
    let mut got = vec![];
    cli::fold(home, now, |rows| {
        got = rows.to_vec();
        Ok(())
    })
    .unwrap();
    got
}

#[test]
fn the_page_s_batches_are_names_and_numbers_bounded_and_rated() {
    let w = W::new();
    let u = w.usage(&[]);
    // (the part began half an hour ago: a browser's first batch may hold that much)
    w.later(usage::STAY_MOST);
    let day = day_of(w.now());
    // (names as names have them, the rest `other`; a device is wide or a phone; times and seconds bounded, each and in
    // all; every entry looked at is taken, also one that is no entry)
    let j = w.act(
        &u,
        json!({"do": "views", "views": [
            {"n": "desk", "d": "wide", "o": 2, "s": 30.5},
            {"n": "intel/said", "d": "phone", "o": 1, "s": 99999},
            {"n": format!("m/{MARKUP}"), "d": MARKUP, "o": 1e12, "s": -5},
            {"n": "matter/zq-secret-id-1", "d": "wide", "o": 1, "s": "long"},
            {"n": "intel/said/zq-1", "d": "wide", "o": "a lot", "s": 2},
            {"n": {"x": 1}, "o": 1},
            {"n": "desk", "d": "wide", "o": 0, "s": 0},
            "not an entry", 7, null,
        ]}),
        "browser-1",
    );
    let took = |n: i64| json!({"ok": true, "taken": n, "there": 0, "now": w.now()});
    assert_eq!(j, took(10));
    let mut got: Vec<(String, String, i64, f64)> = rows_of(&w, "view")
        .into_iter()
        .map(|r| {
            assert_eq!(r.day, day);
            (r.name, r.device, r.times, r.secs)
        })
        .collect();
    got.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        got,
        vec![
            ("desk".into(), "wide".into(), 2, 30.5),
            // (1,832.5 s in all: the longest entry gives up the 32.5 s over 1,800)
            (
                "intel/said".into(),
                "phone".into(),
                1,
                usage::STAY_MOST - 32.5
            ),
            ("other".into(), "wide".into(), usage::OPENED_MOST + 2, 2.0),
        ]
    );
    // (the same day is added to)
    w.act(
        &u,
        json!({"do": "views", "views": [{"n": "desk", "d": "wide", "o": 1, "s": 10}]}),
        "browser-1",
    );
    let desk = rows_of(&w, "view")
        .into_iter()
        .find(|r| r.name == "desk")
        .unwrap();
    assert_eq!((desk.times, desk.secs), (3, 40.5));
    // (a batch holds at most BATCH_MOST entries)
    let many: Vec<Value> = (0..250)
        .map(|i| json!({"n": format!("v{i}"), "d": "wide", "o": 1, "s": 1}))
        .collect();
    assert_eq!(
        w.act(&u, json!({"do": "views", "views": many}), "browser-2")["taken"],
        json!(usage::BATCH_MOST)
    );
    // (eight batches a minute from one browser; the ninth is dropped without a word; another browser is another)
    for i in 0..usage::BATCHES_A_MINUTE - 1 {
        assert_eq!(
            w.act(
                &u,
                json!({"do": "views", "views": [{"n": "desk", "o": 1}]}),
                "browser-2"
            )["taken"],
            json!(1),
            "{i}"
        );
    }
    assert_eq!(
        w.act(
            &u,
            json!({"do": "views", "views": [{"n": "desk", "o": 1}]}),
            "browser-2"
        ),
        took(0)
    );
    assert_eq!(
        w.act(
            &u,
            json!({"do": "views", "views": [{"n": "desk", "o": 1}]}),
            "browser-3"
        )["taken"],
        json!(1)
    );
    w.later(61.0);
    assert_eq!(
        w.act(
            &u,
            json!({"do": "views", "views": [{"n": "desk", "o": 1}]}),
            "browser-2"
        )["taken"],
        json!(1)
    );
    // (no more browsers remembered than BROWSERS_MOST: one past them is not taken this minute)
    for i in 0..usage::BROWSERS_MOST {
        w.act(&u, json!({"do": "views", "views": []}), &format!("b-{i}"));
    }
    assert_eq!(
        w.act(
            &u,
            json!({"do": "views", "views": [{"n": "desk", "o": 1}]}),
            "one-too-many"
        )["taken"],
        json!(0)
    );
    // (nothing of the markup, the ids or what was not a name is in the record)
    let bytes = w.record_bytes();
    for bad in [MARKUP, "zq-secret", "onerror", "a lot"] {
        assert!(!holds(&bytes, bad), "{bad} is in the record");
    }
    // (an action that is none, and clearing asked once only)
    assert_eq!(w.act(&u, json!({"do": "else"}), "b")["ok"], json!(false));
    assert_eq!(w.act(&u, json!({"do": "clear"}), "b")["ok"], json!(false));
    assert!(!rows_of(&w, "view").is_empty());
}

#[test]
fn the_plugin_counts_the_person_s_actions_by_name_through_the_web_and_answers_its_lists() {
    let w = W::new();
    let w = &w;
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&w.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        // (an action of the deck's, as a part puts it on the tables)
        w.web.action(
            "say",
            Arc::new(|_| Ok((true, sturnus_deck::web::Reply::Msg("said".into())))),
        );
        w.web.action(
            "queue",
            Arc::new(|_| Ok((true, sturnus_deck::web::Reply::Msg("queued".into())))),
        );
        let fiber = root
            .plugin(&usage::routes::plugin(w.parts()), Value::Null)
            .unwrap();
        fiber.settled().await.unwrap();
        // (its first pass sets the marker in the mail home)
        until("the marker", || cli::counting(&w.mail)).await;
        for body in [
            json!({"do": "add", "text": format!("my words {MARKUP}"), "id": "zq-id-1"}),
            json!({"do": "add", "text": "again"}),
            json!({"text": "zq-no-do"}),
            json!({"do": format!("{MARKUP}"), "title": "zq-title"}),
        ] {
            assert_eq!(w.post("/api/queue", body).0, 200);
        }
        // (the page's own batches are no action of the person's)
        let (st, j) = w.post(
            "/api/usage",
            json!({"do": "views", "views": [{"n": "desk", "d": "wide", "o": 1, "s": 12}]}),
        );
        assert_eq!(
            (st, j),
            (
                200,
                json!({"ok": true, "taken": 1, "there": 0, "now": w.now()})
            )
        );
        // (what it answers: the lists, read after what was held is kept)
        let (st, r) = w.get("/api/usage?days=7");
        assert_eq!(st, 200);
        assert_eq!(r["days"], json!(7));
        let most: Vec<(String, String, i64)> = r["most"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| {
                (
                    x["kind"].as_str().unwrap().into(),
                    x["name"].as_str().unwrap().into(),
                    x["times"].as_i64().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            most,
            vec![
                ("action".into(), "queue/add".into(), 2),
                ("view".into(), "desk".into(), 1),
                ("action".into(), "queue".into(), 1),
                ("action".into(), "queue/other".into(), 1),
            ]
        );
        assert_eq!(r["most"][0]["label"], json!(["排上一件事", "Queued"]));
        assert_eq!(
            r["most"][3]["label"],
            json!(["排队 · other", "Queue · other"])
        );
        assert_eq!(
            r["longest"],
            json!([{"name": "desk", "label": ["桌面", "Desk"], "secs": 12.0}])
        );
        // (rarely used: the views of the page and the actions the deck answers now, the plugin's own aside)
        let rare: Vec<String> = r["rare"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| {
                format!(
                    "{} {}",
                    x["kind"].as_str().unwrap(),
                    x["name"].as_str().unwrap()
                )
            })
            .collect();
        assert!(rare.contains(&"action say".to_string()), "{rare:?}");
        assert!(!rare.iter().any(|x| x.contains("usage")), "{rare:?}");
        assert_eq!(
            rare.iter().filter(|x| x.starts_with("view ")).count(),
            names::VIEWS.len()
        );
        assert_eq!(r["daily"].as_array().unwrap().len(), 7);
        assert_eq!(r["daily"][6], json!({"day": day_of(w.now()), "secs": 12.0}));
        // (what is not a number of days is the usual 30)
        assert_eq!(w.get("/api/usage?days=<b>").1["days"], json!(30));
        assert_eq!(w.get("/api/usage?days=0").1["days"], json!(0));
        // (nothing of what was sent with an action is anywhere in the record)
        let bytes = w.record_bytes();
        for bad in [MARKUP, "zq-", "my words", "again"] {
            assert!(!holds(&bytes, bad), "{bad} is in the record");
        }
        // (switched off as a plugin unloads: the counter is off the tables, and nothing more is counted)
        fiber.dispose().await;
        let before = rows_of(w, "action");
        assert_eq!(w.post("/api/say", json!({"do": "add"})).0, 200);
        assert_eq!(w.get("/api/usage").0, 404);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(rows_of(w, "action"), before);
        below.dispose().await;
    }));
}

#[test]
fn amail_counts_itself_only_while_the_marker_is_there_and_never_an_argument() {
    let w = W::new();
    let now = w.now();
    let lines = w.mail.join("usage").join(LINES);
    // (no marker: nothing written, nothing made)
    cli::note_at(&w.mail, &s(&["send", "proj", "secret words"]), now);
    assert!(!w.mail.join("usage").exists());
    cli::mark(&w.mail, true).unwrap();
    assert!(cli::counting(&w.mail));
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&w.mail.join("usage")), 0o700);
    for args in [
        s(&["send", "proj-zq", "secret words zq"]),
        s(&["--as", "zq-session", "app", "deploy", "zq-app"]),
        s(&["task", "add", "a title zq"]),
        s(&["task", "17"]),
        s(&[]),
        s(&["hook", "claude"]),
        s(&["statusline", "zq-cmd"]),
        s(&["/zq/path/file"]),
    ] {
        cli::note_at(&w.mail, &args, now);
    }
    assert_eq!(mode(&lines), 0o600);
    let text = std::fs::read_to_string(&lines).unwrap();
    assert!(!text.contains("zq") && !text.contains("secret"), "{text}");
    let t = now.floor() as i64;
    assert_eq!(
        text,
        format!("{t} send\n{t} app/deploy\n{t} task/add\n{t} task\n{t} help\n{t} other\n")
    );
    // (what another program put there that is no line of amail's is passed over as it is folded in)
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(&lines)
        .unwrap();
    use std::io::Write;
    writeln!(
        f,
        "{t} {MARKUP}\n{t} send/extra\nnot a line\n{} send\n{t}",
        t - 500 * 86400
    )
    .unwrap();
    drop(f);
    let folded = fold(&w.mail, now);
    let mut got: Vec<(String, i64)> = folded.iter().map(|r| (r.name.clone(), r.times)).collect();
    got.sort();
    assert_eq!(
        got,
        vec![
            ("app/deploy".into(), 1),
            ("help".into(), 1),
            ("other".into(), 1),
            ("send".into(), 1),
            ("task".into(), 1),
            ("task/add".into(), 1),
        ]
    );
    assert!(
        folded
            .iter()
            .all(|r| r.kind == "amail" && r.day == day_of(now))
    );
    // (folded in is taken away: the next fold has nothing)
    assert!(!lines.exists());
    assert!(fold(&w.mail, now).is_empty());
    // (never over LINES_MOST: past them nothing is appended)
    std::fs::write(&lines, vec![b'#'; LINES_MOST as usize]).unwrap();
    cli::note_at(&w.mail, &s(&["send", "x"]), now);
    assert_eq!(std::fs::metadata(&lines).unwrap().len(), LINES_MOST);
    std::fs::remove_file(&lines).unwrap();
    // (never through a link: one in the file's place is left as it is, and what it leads to is untouched)
    let elsewhere = w.dir.join("home/elsewhere.txt");
    std::fs::write(&elsewhere, "untouched").unwrap();
    std::os::unix::fs::symlink(&elsewhere, &lines).unwrap();
    cli::note_at(&w.mail, &s(&["send", "x"]), now);
    assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), "untouched");
    // (folding takes the link away, never what it leads to)
    assert!(fold(&w.mail, now).is_empty());
    assert!(std::fs::symlink_metadata(&lines).is_err());
    assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), "untouched");
    // (a folder that cannot be written: amail goes on as if nothing were)
    std::fs::set_permissions(w.mail.join("usage"), std::fs::Permissions::from_mode(0o500)).unwrap();
    cli::note_at(&w.mail, &s(&["send", "x"]), now);
    std::fs::set_permissions(w.mail.join("usage"), std::fs::Permissions::from_mode(0o700)).unwrap();
    // (the marker taken away: nothing more)
    cli::mark(&w.mail, false).unwrap();
    assert!(!cli::counting(&w.mail));
    cli::note_at(&w.mail, &s(&["send", "x"]), now);
    assert!(!lines.exists());
    // (the plugin's pass folds what is there into its table and keeps the marker)
    let u = w.usage(&[]);
    cli::mark(&w.mail, true).unwrap();
    cli::note_at(&w.mail, &s(&["find", "zq words"]), now);
    cli::note_at(&w.mail, &s(&["find", "zq more words"]), now);
    u.pass_once().unwrap();
    let rows = rows_of(&w, "amail");
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].name.as_str(), rows[0].times), ("find", 2));
    assert!(!holds(&w.record_bytes(), "zq"));
}

#[test]
fn days_are_the_person_s_and_the_400th_goes() {
    let w = W::new();
    let u = w.usage(&[]);
    let today = day_of(w.now());
    let row = |day: &str, name: &str, times: i64, secs: f64| store::Count {
        day: day.into(),
        kind: "view".into(),
        name: name.into(),
        device: "wide".into(),
        times,
        secs,
    };
    store::add(
        &w.book,
        &[
            row(&today, "desk", 1, 60.0),
            row(&days_before(&today, 6), "brief", 2, 120.0),
            row(&days_before(&today, 7), "over", 3, 30.0),
            row(&days_before(&today, 29), "intel/said", 1, 10.0),
            row(&days_before(&today, KEEP), "matter", 1, 10.0),
            row(&days_before(&today, KEEP + 1), "search", 1, 10.0),
        ],
    )
    .unwrap();
    let names_in = |r: &Value| -> Vec<String> {
        let mut v: Vec<String> = r["longest"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["name"].as_str().unwrap().to_string())
            .collect();
        v.sort();
        v
    };
    let r7 = u.report(7).unwrap();
    assert_eq!(names_in(&r7), ["brief", "desk"]);
    assert_eq!(r7["from"], json!(days_before(&today, 6)));
    assert_eq!(r7["totals"]["secs"], json!(180.0));
    let r30 = u.report(30).unwrap();
    assert_eq!(names_in(&r30), ["brief", "desk", "intel/said", "over"]);
    assert_eq!(r30["daily"].as_array().unwrap().len(), 30);
    // (all: from the first day kept; the pass drops what is older than KEEP days)
    u.pass_once().unwrap();
    let all = u.report(0).unwrap();
    assert_eq!(all["from"], json!(days_before(&today, KEEP)));
    assert_eq!(
        names_in(&all),
        ["brief", "desk", "intel/said", "matter", "over"]
    );
    assert_eq!(all["daily"].as_array().unwrap().len(), KEEP as usize + 1);
    assert!(rows_of(&w, "view").iter().all(|r| r.name != "search"));
    // (a moment before four in the morning is the day before's)
    let night = sturnus_base::py::mktime(2026, 3, 11, 2, 0, 0).unwrap();
    assert_eq!(day_of(night), day_of(noon(2026, 3, 10)));
}

const KEEP: i64 = usage::KEEP_DAYS;

#[test]
fn the_bot_s_sentences_are_counted_from_the_record_by_how_each_ended() {
    let w = W::new();
    let u = w.usage(&[]);
    let now = w.now();
    // (the matters' record of what was said to the bot, as far as the plugin reads it)
    w.book
        .tx(|c| {
            c.execute_batch(
                "CREATE TABLE asks (id TEXT PRIMARY KEY, text TEXT NOT NULL, at REAL NOT NULL, kind TEXT NOT NULL,
                 matter TEXT NOT NULL DEFAULT '', why TEXT NOT NULL DEFAULT '', state TEXT NOT NULL, next TEXT)",
            )?;
            let put = |id: &str, at: f64, kind: &str, state: &str, next: Option<&str>| {
                c.execute(
                    "INSERT INTO asks (id, text, at, kind, state, next) VALUES (?, ?, ?, ?, ?, ?)",
                    rusqlite::params![id, format!("zq words of {id} {MARKUP}"), at, kind, state, next],
                )
            };
            put("a1", now - 60.0, "show", "shown", None)?;
            put("a2", now - 50.0, "say", "judged", None)?;
            put("a3", now - 40.0, "ask", "answering", None)?;
            put("a4", now - 30.0, "ask", "failed", None)?;
            put("a5", now - 20.0, "work", "answered", Some(r#"{"do": "keep", "state": "kept", "idea": "i-1"}"#))?;
            put("a6", now - 10.0, "work", "answered", Some(r#"{"do": "say", "state": "open"}"#))?;
            put("a7", now - 86400.0 * 2.0, "say", "sent", None)?;
            put("a8", now - 5.0, "nonsense", "x", None)?;
            put("a9", now - 4.0, "say", "dropped", Some("not json"))?;
            Ok(())
        })
        .unwrap();
    u.pass_once().unwrap();
    let r = u.report(7).unwrap();
    assert_eq!(
        r["bot"],
        json!([
            {"name": "done", "label": ["落实了", "Carried out"], "times": 1},
            {"name": "go", "label": ["在办", "Under way"], "times": 1},
            {"name": "you", "label": ["等你定", "Yours to settle"], "times": 2},
            {"name": "kept", "label": ["只记着", "Only kept"], "times": 1},
            {"name": "failed", "label": ["没成", "Failed"], "times": 1},
            {"name": "off", "label": ["放下了", "Dropped"], "times": 1},
            {"name": "other", "label": ["交给了会话", "Handed to a session"], "times": 1},
        ])
    );
    assert_eq!(r["totals"]["bot"], json!(8));
    // (counted anew, not added to: a second pass gives the same; a sentence that ended since is where it ended)
    u.pass_once().unwrap();
    w.book
        .tx(|c| Ok(c.execute("UPDATE asks SET state = 'answered' WHERE id = 'a3'", [])?))
        .unwrap();
    u.pass_once().unwrap();
    let r = u.report(7).unwrap();
    assert_eq!(r["totals"]["bot"], json!(8));
    assert_eq!(
        r["bot"][0],
        json!({"name": "done", "label": ["落实了", "Carried out"], "times": 2})
    );
    // (what was said is in the record's own table, not in the plugin's)
    let ours: Vec<String> = rows_of(&w, "bot").iter().map(|r| r.name.clone()).collect();
    assert!(
        ours.iter().all(|n| names::FATES.iter().any(|f| f.0 == n)),
        "{ours:?}"
    );
    // (no table of the bot's: nothing, and no failure)
    let other = W::new;
    drop(w);
    let w2 = other();
    assert!(
        w2.usage(&[])
            .bot_rows(0.0, &[(0.0, f64::MAX)])
            .unwrap()
            .is_empty()
    );
}

#[test]
fn off_counts_nothing_and_keeps_what_was_counted_and_clear_empties_it() {
    let w = W::new();
    w.deck_runs();
    let w = &w;
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&w.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        w.web.action(
            "queue",
            Arc::new(|_| Ok((true, sturnus_deck::web::Reply::Msg("queued".into())))),
        );
        // (the real built-in, loaded by the deck's part for built-in plugins: on unless the settings say otherwise)
        let fiber = root
            .plugin(&builtins::plugin(vec![usage::builtin()]), Value::Null)
            .unwrap();
        fiber.settled().await.unwrap();
        until("the marker", || cli::counting(&w.mail)).await;
        let (_, j) = w.get("/api/plugins");
        assert_eq!(j["plugins"][0]["id"], json!("usage"));
        assert_eq!(
            j["plugins"][0]["scripts"],
            json!(["/plug/usage/usage.js", "/plug/usage/active.js"])
        );
        assert_eq!(w.post("/api/queue", json!({"do": "add"})).0, 200);
        w.post(
            "/api/usage",
            json!({"do": "views", "views": [{"n": "brief", "d": "wide", "o": 1, "s": 5}]}),
        );
        cli::note_at(&w.mail, &s(&["send", "x"]), sturnus_base::now());
        assert_eq!(w.get("/api/usage?days=7").0, 200);
        // ---------- off ----------
        assert_eq!(
            w.post("/api/plugin", json!({"id": "usage", "on": false})).1["ok"],
            json!(true)
        );
        until("usage unloaded", || w.get("/api/usage").0 == 404).await;
        assert!(!cli::counting(&w.mail), "the marker is taken away");
        assert_eq!(
            w.post(
                "/api/usage",
                json!({"do": "views", "views": [{"n": "desk", "o": 1}]})
            )
            .1,
            json!({"ok": false, "msg": "不认识的操作 usage"})
        );
        assert_eq!(w.get("/plug/usage/usage.js").0, 404);
        let (_, j) = w.get("/api/plugins");
        assert_eq!(j["plugins"][0]["scripts"], json!([]));
        // (what was counted stays: what was held is written as it is switched off, on a thread of its own; then nothing
        // is counted: an action, amail)
        until("what was held, written", || {
            store::since(&w.book, "")
                .unwrap()
                .iter()
                .any(|r| r.kind == "action" && r.name == "queue/add")
        })
        .await;
        let kept = store::since(&w.book, "").unwrap();
        assert!(kept.iter().any(|r| r.kind == "view" && r.name == "brief"));
        assert_eq!(w.post("/api/queue", json!({"do": "add"})).0, 200);
        cli::note_at(&w.mail, &s(&["send", "x"]), sturnus_base::now());
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert_eq!(store::since(&w.book, "").unwrap(), kept);
        let (out, code) = cli::run(&[]);
        assert_eq!(code, 3, "{out}");
        assert!(out.contains("switched off"), "{out}");
        // ---------- on again, then cleared ----------
        w.post("/api/plugin", json!({"id": "usage", "on": true}));
        until("usage loaded again", || w.get("/api/usage").0 == 200).await;
        until("the marker again", || cli::counting(&w.mail)).await;
        cli::note_at(&w.mail, &s(&["find", "x"]), sturnus_base::now());
        assert_eq!(
            w.post("/api/usage", json!({"do": "clear"})).1["ok"],
            json!(false),
            "asked once more first"
        );
        assert_eq!(
            w.post("/api/usage", json!({"do": "clear", "sure": true})).1["ok"],
            json!(true)
        );
        assert!(store::since(&w.book, "").unwrap().is_empty());
        assert!(!w.mail.join("usage").join(LINES).exists());
        let r = w.get("/api/usage?days=0").1;
        assert_eq!(r["totals"]["opened"], json!(0));
        assert_eq!(r["most"], json!([]));
        fiber.dispose().await;
        below.dispose().await;
    }));
}

#[test]
fn amail_usage_prints_the_lists_plainly_through_the_mail_home() {
    let w = W::new();
    w.deck_runs();
    let u = w.usage(&["say", "queue"]);
    store::add(
        &w.book,
        &[
            store::Count {
                day: day_of(w.now()),
                kind: "view".into(),
                name: "desk".into(),
                device: "wide".into(),
                times: 4,
                secs: 3725.0,
            },
            store::Count {
                day: day_of(w.now()),
                kind: "amail".into(),
                name: "app/deploy".into(),
                device: String::new(),
                times: 3,
                secs: 0.0,
            },
        ],
    )
    .unwrap();
    // (asked as a session asks: the command waits while the plugin's loop answers)
    let asker = std::thread::spawn(|| cli::run(&s(&["--days", "7"])));
    let end = std::time::Instant::now() + Duration::from_secs(15);
    while !asker.is_finished() && std::time::Instant::now() < end {
        u.asked_pass();
        std::thread::sleep(Duration::from_millis(30));
    }
    let (out, code) = asker.join().unwrap();
    assert_eq!(code, 0, "{out}");
    assert!(out.starts_with("Sturnus usage, the last 7 days"), "{out}");
    assert!(out.contains("1 h 02 min before the person"), "{out}");
    assert!(out.contains("view    desk"), "{out}");
    assert!(out.contains("amail app deploy"), "{out}");
    assert!(out.contains("amail words never used: send"), "{out}");
    assert!(out.contains("action  queue"), "{out}");
    assert!(!out.chars().any(|c| c.is_control() && c != '\n'), "{out:?}");
    // (what cannot be asked so is said at once)
    assert_eq!(cli::run(&s(&["--days", "<x>"])).1, 2);
    assert_eq!(cli::run(&s(&["--days", "401"])).1, 2);
    assert_eq!(cli::run(&s(&["now"])).1, 2);
    assert_eq!(cli::run(&s(&["--help"])).1, 0);
    // (an answer as another program could leave it is printed plain)
    let (said, _) = cli::said_of(&json!({"code": 0, "text": "a\u{1b}[31mred\u{202e}x\nnext"}));
    assert_eq!(said, "a[31mredx\nnext");
}

#[test]
fn the_settings_list_every_part_of_the_program_and_every_built_in_registered() {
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
            actions: &[],
            views: &[],
            dos: &[],
            files: &[],
            blurb: "",
            help: "",
            usual_on: true,
            plugin: Box::new(|| {
                sturnus_kernel::plugin_fn("toy", sturnus_kernel::Inject::default(), |_, _| Ok(()))
            }),
            off: None,
        };
        let fiber = root
            .plugin(&builtins::plugin(vec![usage::builtin(), toy]), Value::Null)
            .unwrap();
        fiber.settled().await.unwrap();
        let (st, j) = w.get("/api/plugins");
        assert_eq!(st, 200);
        let ids: Vec<&str> = j["plugins"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["usage", "toy"]);
        let parts: Vec<&str> = j["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["id"].as_str().unwrap())
            .collect();
        assert_eq!(
            parts,
            api::PARTS,
            "every plugin of the kernel the deck is made of"
        );
        assert_eq!(j["version"], json!(sturnus_deck::VERSION));
        let package = j["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == "package")
            .unwrap();
        assert_eq!(package["switch"], json!("#/over"));
        fiber.dispose().await;
        below.dispose().await;
    }));
}
