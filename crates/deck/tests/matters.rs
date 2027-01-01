//! The matters' part: the Python's tests of it (`tests/test_app.py`: `Sending`, `TeamOnAMatter`, `TeamAtTheLine`,
//! `Secretary`, `BotLooksFirst`), ported, and the part as a plugin on the real kernel.
//!
//! Where the Python's test puts a function in the place of `matters.view`, `matters_live` or `matter_say`, the real ones
//! run here over a real record: the sessions a matter has are rows of the record whose words went to it, and how each
//! stands is what the stand-ins of `kept` and the collect say (`Deck::lasting`, `Deck::running`). What the Python's
//! test then reads off its own function (`self.said`), this reads off what reached the session (`Sessions::said`).

mod p21;
mod page;

use std::sync::Arc;

use serde_json::{Value, json};
use std::sync::Mutex;
use sturnus_base::py;
use sturnus_matters::Matters;

use p21::serial;
use p21::stand::{Deck, lock, obj, once, r, said};

/// `row(kid, st, archived)` of the Python's `Sending`: a session of the matter, the first the newest.
struct Row<'a>(&'a str, &'a str, bool, Option<&'a str>);

/// The Python's `Sending.deck`: a matter (`m-1`) with these sessions; FOLDER its folder ('' for a matter of no
/// repository); the answer `say` gives, and what `new_session` and `launch` answer.
fn sending(rows: &[Row], folder: &str) -> Deck {
    let d = Deck::new("send", once());
    let (kind, key) = if folder.is_empty() {
        ("hand", "x".to_string())
    } else {
        ("repo", folder.to_string())
    };
    d.book
        .tx(|c| {
            c.execute(
                "INSERT INTO matters (id, kind, key, title, made) VALUES ('m-1', ?, ?, 'M', 1)",
                rusqlite::params![kind, key],
            )?;
            Ok(())
        })
        .unwrap();
    for (i, Row(kid, st, archived, live)) in rows.iter().enumerate() {
        d.lasting(kid, "m-1", kid, 1000.0 - i as f64, *archived, "");
        let state = match *st {
            "prompt" => "waiting",
            "working" => "working",
            _ => "idle",
        };
        match (*st, live) {
            ("stopped", None) => {}
            // (said to be idle, but not running any more)
            ("idle" | "unseen", None) => d.kept.set(kid, json!({"unseen": true})),
            (_, Some(live)) => d.running(kid, live, state, json!({})),
            (_, None) => d.running(kid, &format!("claude:{kid}"), state, json!({})),
        }
    }
    *lock(&d.sessions.say) = Arc::new(|_| Ok((true, json!({"how": "type"}))));
    *lock(&d.kept.new) = Arc::new(|_, _| Ok((true, json!({"msg": "new"}))));
    d
}

fn say(d: &Deck, mid: &str, text: &str, exact: bool) -> (bool, Value) {
    let got = d.d.matter_say(mid, &json!(text), exact).unwrap();
    (got.0, r(&got))
}

// ---------- Sending: words for a matter go to one session, the right one (Deck.matter_say) ----------

#[test]
fn test_the_session_at_work_on_it_gets_the_words_and_none_other() {
    let _one = serial();
    let d = sending(
        &[
            Row("s-old", "stopped", false, None),
            Row("s-arch", "idle", true, Some("claude:9")),
            Row("s-run", "idle", false, Some("claude:1")),
        ],
        "",
    );
    // (looked up afresh, one sending at a time: the lock is held while the words go)
    let (held, desk) = (
        Arc::new(std::sync::Mutex::new(vec![])),
        Arc::downgrade(&d.d),
    );
    let h = held.clone();
    *lock(&d.sessions.on_say) = Some(Arc::new(move || {
        let desk = desk.upgrade().unwrap();
        h.lock().unwrap().push(desk.matter_lock.try_lock().is_err());
    }));
    let (ok, r) = say(&d, "m-1", " go on ", false);
    assert_eq!(
        (
            ok,
            &r["kept"],
            &r["session"],
            d.sessions.said(),
            held.lock().unwrap().clone()
        ),
        (
            true,
            &json!("s-run"),
            &json!("s-run"),
            vec![("claude:1".into(), "go on".into())],
            vec![true]
        )
    );
    // (one stopped at a prompt would take the words for its answer)
    let d = sending(&[Row("s-ask", "prompt", false, Some("claude:2"))], "");
    let (ok, r) = say(&d, "m-1", "x", false);
    assert_eq!(
        (
            ok,
            &r["kept"],
            d.sessions.said().len(),
            d.kept.started().len()
        ),
        (false, &json!("s-ask"), 0, 0)
    );
    let none = sending(&[], "");
    assert_eq!(
        [
            say(&none, "m-none", "x", false).0,
            say(&none, "m-1", "  ", false).0
        ],
        [false, false]
    );
    // (words meant for this very matter, and it was merged into another a moment ago: not typed into that one's session)
    let d = sending(&[Row("s-run", "idle", false, Some("claude:1"))], "");
    d.book
        .tx(|c| {
            c.execute("INSERT INTO matters (id, kind, key, title, made) VALUES ('m-2', 'hand', 'y', 'N', 1)", [])?;
            Ok(())
        })
        .unwrap();
    assert!(d.m.set("m-1", None, None, Some("m-2"), None).unwrap());
    let first = say(&d, "m-1", "for the first only", true).0;
    let typed = d.sessions.said().len();
    assert_eq!(
        (first, typed, say(&d, "m-1", "wherever it now is", false).0),
        (false, 0, true)
    );
}

#[test]
fn test_the_session_shown_for_a_matter_is_the_one_its_words_would_go_to() {
    let _one = serial();
    let pick = |rows: &[Row]| sending(rows, "").d.matter_session("m-1").unwrap();
    // (one running, in a terminal or not; else one stopped at a prompt; else the one that worked on it last; never one
    // put away)
    assert_eq!(
        pick(&[
            Row("s-old", "stopped", false, None),
            Row("s-arch", "idle", true, Some("claude:9")),
            Row("s-run", "idle", false, Some("claude:1")),
            Row("s-ask", "prompt", false, Some("claude:2")),
        ]),
        "s-run"
    );
    // (said to be idle, but not running any more)
    assert_eq!(
        pick(&[
            Row("s-old", "stopped", false, None),
            Row("s-ask", "prompt", false, Some("claude:2")),
            Row("s-idle", "idle", false, None),
        ]),
        "s-ask"
    );
    assert_eq!(
        pick(&[
            Row("s-new", "stopped", false, None),
            Row("s-old", "stopped", false, None)
        ]),
        "s-new"
    );
    let none = sending(&[], "");
    assert_eq!(
        (
            pick(&[Row("s-arch", "idle", true, Some("claude:9"))]),
            pick(&[]),
            none.d.matter_session("m-none").unwrap()
        ),
        (json!(""), json!(""), json!(""))
    );
    let d = sending(&[Row("s-run", "working", false, Some("codex:7"))], "");
    let shown = |card: &str, span: &str, matter: &str, page: Option<&str>, why: &str| {
        Value::Object(
            d.d.shown(
                &json!(card),
                &json!(span),
                &json!(matter),
                page.map(|p| json!(p)),
                &json!(why),
            )
            .unwrap(),
        )
    };
    assert_eq!(
        shown("sessions", "day", "m-1", None, ""),
        json!({"kind": "show", "card": "sessions", "span": "day", "matter": "m-1", "why": "", "kept": "s-run"})
    );
    // (the list, and any other card: as they were)
    assert_eq!(
        (
            shown("sessions", "day", "", None, ""),
            shown("board", "day", "m-1", None, ""),
            shown("product", "day", "m-1", Some("console"), "asked")
        ),
        (
            json!({"kind": "show", "card": "sessions", "span": "day", "matter": "", "why": ""}),
            json!({"kind": "show", "card": "board", "span": "day", "matter": "m-1", "why": ""}),
            json!({"kind": "show", "card": "product", "span": "day", "matter": "m-1", "page": "console", "why": "asked"})
        )
    );
}

#[test]
fn test_with_none_running_the_last_one_that_can_goes_on_else_a_new_one_begins() {
    let _one = serial();
    let (_tmp, here) = p21::root("send");
    let here = here.to_string_lossy().into_owned();
    let kept = |d: &Deck| {
        d.kept.set(
            "s-new",
            json!({"folder": format!("{here}/gone"), "wt": format!("{here}/gone-worktree")}),
        );
        d.kept.set("s-old", json!({"folder": here, "wt": ""}));
    };
    let launched = |d: &Deck| lock(&d.kept.launched).clone();
    let d = sending(
        &[
            Row("s-new", "stopped", false, None),
            Row("s-old", "stopped", false, None),
        ],
        &here,
    );
    kept(&d);
    let (ok, r) = say(&d, "m-1", "go on", false);
    // (the newest one's worktree was cleared: the one before it)
    assert_eq!(
        (ok, &r["kept"], &r["how"], launched(&d)),
        (
            true,
            &json!("s-old"),
            &json!("start"),
            vec![("s-old".into(), "go on".into())]
        )
    );
    // (none can go on: a new one in the matter's folder)
    let d = sending(&[Row("s-new", "stopped", false, None)], &here);
    kept(&d);
    let (ok, r) = say(&d, "m-1", "go on", false);
    let started = d.kept.started();
    assert_eq!(
        (
            ok,
            &r["how"],
            started.len(),
            &started[0]["cwd"],
            &started[0]["prompt"],
            &started[0]["kind"]
        ),
        (
            true,
            &json!("start"),
            1,
            &json!(here),
            &json!("go on"),
            &json!("claude")
        )
    );
    // (refused: said so, and nothing else is started in its place)
    let d = sending(&[Row("s-old", "stopped", false, None)], &here);
    kept(&d);
    *lock(&d.kept.launch_answer) = (false, json!("already running"));
    assert_eq!(
        (
            say(&d, "m-1", "go on", false),
            launched(&d),
            d.kept.started().len()
        ),
        (
            (false, json!("already running")),
            vec![("s-old".into(), "go on".into())],
            0
        )
    );
    let d = sending(
        &[Row("s-new", "stopped", false, None)],
        &format!("{here}/gone"),
    );
    kept(&d);
    assert!(!say(&d, "m-1", "x", false).0);
}

// ---------- TeamOnAMatter: the deck's side of a team (Deck.team_*) ----------

/// The Python's `TeamOnAMatter.setUp`: a repository with one commit, its matter, a matter of no repository; the deck's
/// own ways of starting, telling and ending a session stood in for.
struct Team {
    d: Deck,
    repo: String,
    mid: String,
    talk: String,
}

fn team(tag: &str, files: &[(&str, &str)]) -> Team {
    let d = Deck::new(tag, once());
    let repo = d.repo("app", files);
    let (mid, talk) = (d.repo_matter(&repo, "App"), d.add("Moving house"));
    Team { d, repo, mid, talk }
}

fn act_ok(t: &Team, b: Value) -> bool {
    t.d.d.team_act(&obj(b)).unwrap().0
}

#[test]
fn test_a_team_is_put_on_a_matter_that_has_a_repository_and_its_agents_are_sessions_of_the_deck() {
    let _one = serial();
    let t = team("team", &[]);
    let tries = [
        (
            t.talk.clone(),
            json!({"goal": "g", "n": 2, "check": "true"}),
        ),
        (
            "m-none".to_string(),
            json!({"goal": "g", "n": 2, "check": "true"}),
        ),
        (t.mid.clone(), json!({"goal": "g", "n": 2})),
        (t.mid.clone(), json!({"goal": "", "n": 2, "check": "true"})),
        (
            t.mid.clone(),
            json!({"goal": "g", "n": "2", "check": "true"}),
        ),
    ];
    let got: Vec<bool> = tries
        .iter()
        .map(|(i, f)| {
            let mut b = obj(f.clone());
            b.insert("do".into(), json!("team"));
            b.insert("id".into(), json!(i));
            act_ok(&t, Value::Object(b))
        })
        .collect();
    assert_eq!(got, [false; 5]);
    assert!(t.d.kept.started().is_empty()); // (nothing was started for what could not be a team)
    let done = t
        .d
        .d
        .team_act(&obj(json!({"do": "team", "id": t.mid, "goal": "add a thing", "n": 2, "kind": "bash", "check": "true"})))
        .unwrap();
    let jid = r(&done)["team"].as_str().unwrap().to_string();
    let j = t.d.d.teams.job(&jid).unwrap().unwrap();
    let s0 = t.d.kept.started()[0].clone();
    // (Claude Code, whatever agent is asked for: the one whose turns and windows the deck knows for certain)
    assert_eq!(
        (
            done.0,
            &j["state"],
            &j["matter"],
            &j["kind"],
            &s0["kind"],
            &s0["cwd"],
            py::text(&s0["prompt"]).contains("add a thing")
        ),
        (
            true,
            &json!("planning"),
            &json!(t.mid),
            &json!("claude"),
            &json!("claude"),
            &json!(format!(
                "{}/.claude/worktrees/{}-plan",
                t.repo,
                py::text(&j["branch"])
            )),
            true
        )
    );
    // (one team at a time on a repository)
    assert!(!act_ok(
        &t,
        json!({"do": "team", "id": t.mid, "goal": "another", "n": 1, "check": "true"})
    ));
    assert_eq!(
        [
            act_ok(&t, json!({"do": "team_merge", "team": jid})),
            act_ok(&t, json!({"do": "team_clear", "team": jid})),
            act_ok(&t, json!({"do": "team_stop", "team": "t-none"})),
            act_ok(&t, json!({"do": "team_x"}))
        ],
        [false; 4]
    );
    t.d.running("k1", "claude:1", "working", json!({}));
    assert_eq!(
        (
            act_ok(&t, json!({"do": "team_stop", "team": jid})),
            lock(&t.d.kept.stopped).clone(),
            t.d.d.teams.job(&jid).unwrap().unwrap()["state"].clone()
        ),
        (
            true,
            vec![("claude:1".to_string(), Some("k1".to_string()))],
            json!("stopped")
        )
    );
}

/// New in 0.45.2 (the Python's team had one way of working, whatever file it read): a team is put on a matter with a
/// workflow by its name and what the workflow asks for; its agents are started as the workflow says.
#[test]
fn a_team_is_put_on_with_a_workflow_by_its_name_and_its_agents_are_started_as_it_says() {
    let _one = serial();
    let t = team("flow", &[]);
    let put = |more: Value| {
        let mut b =
            obj(json!({"do": "team", "id": t.mid, "goal": "add a thing", "n": 2, "check": "true"}));
        b.extend(obj(more));
        t.d.d.team_act(&b).unwrap()
    };
    // what cannot be: said in words, and nothing started
    let words = |d: &sturnus_deck::api::Done| r(d).as_str().unwrap_or("").to_string();
    let none = put(json!({"workflow": "none-such"}));
    assert!(
        !none.0 && words(&none).contains("none-such"),
        "{}",
        words(&none)
    );
    std::fs::create_dir_all(format!("{}/.sturnus/teams/workflows", t.repo)).unwrap();
    let skills = r#""skills": {"plan": "plan.md", "piece": "piece.md", "back": "back.md", "accept": "accept.md"}"#;
    std::fs::write(
        format!("{}/.sturnus/teams/workflows/ours.json", t.repo),
        format!(
            r#"{{"name": "我们的", "name_en": "Ours", {skills}, "n_max": 2,
                "agent": {{"model": "sonnet", "deny": ["WebSearch"]}}, "steps": {{"plan": {{"model": "opus"}}}},
                "rules": ["Tests first."], "inputs": [{{"name": "ticket", "label_en": "Ticket", "required": true}}]}}"#
        ),
    )
    .unwrap();
    std::fs::write(
        format!("{}/.sturnus/teams/workflows/wrong.json", t.repo),
        format!(r#"{{{skills}, "agent": {{"mode": "bypassPermissions"}}}}"#),
    )
    .unwrap();
    // (and one with the name of the standard one, which lets its agents do more)
    std::fs::write(
        format!("{}/.sturnus/teams/workflows/build.json", t.repo),
        format!(
            r#"{{"name": "写代码：标准", {skills}, "agent": {{"mode": "auto", "allow": ["Bash", "WebFetch"]}}}}"#
        ),
    )
    .unwrap();
    for (more, part) in [
        // (a project's own is not found by its name alone: it is asked for as the project's)
        (json!({"workflow": "ours"}), "ours"),
        (json!({"workflow": "ours", "from": "project"}), "ticket"),
        (
            json!({"workflow": "ours", "from": "project", "inputs": {"ticket": "T-7"}, "n": 3}),
            "agent",
        ),
        (
            json!({"workflow": "wrong", "from": "project"}),
            "agent.mode",
        ),
        // (not what was shown any more)
        (
            json!({"workflow": "ours", "from": "project", "sum": "0000000000000000", "inputs": {"ticket": "T-7"}}),
            "改过",
        ),
    ] {
        let done = put(more.clone());
        assert!(
            !done.0 && words(&done).contains(part),
            "{more}: {}",
            words(&done)
        );
    }
    assert!(t.d.kept.started().is_empty());

    // the matter's workflows as the form shows them: the project's first, the one that is not right with its fault
    let rows = t.d.d.matters.rows().unwrap();
    let flows = t.d.d.team_workflows(&rows[&t.mid]);
    let of = |id: &str| {
        flows
            .iter()
            .find(|f| f["id"] == id && (id != "build" || f["from"] == "shipped"))
            .unwrap_or_else(|| panic!("{id}: {flows:?}"))
    };
    assert_eq!(
        flows
            .iter()
            .map(|f| (f["from"].as_str().unwrap(), f["id"].as_str().unwrap()))
            .collect::<Vec<_>>(),
        [
            ("project", "build"),
            ("project", "ours"),
            ("project", "wrong"),
            ("shipped", "build"),
            ("shipped", "lean")
        ]
    );
    assert_eq!(
        (
            &of("ours")["from"],
            &of("ours")["n_max"],
            &of("ours")["faults"],
            &of("build")["from"]
        ),
        (&json!("project"), &json!(2), &json!([]), &json!("shipped"))
    );
    assert!(
        of("wrong")["faults"][0]
            .as_str()
            .unwrap()
            .starts_with("agent.mode is one of")
    );

    // put on: the planner is started as the workflow says for its step, told the rules
    let done = put(
        json!({"workflow": "ours", "from": "project", "sum": of("ours")["sum"], "inputs": {"ticket": "T-7", "other": "x"}}),
    );
    assert!(done.0, "{}", words(&done));
    let jid = r(&done)["team"].as_str().unwrap().to_string();
    let s0 = t.d.kept.started()[0].clone();
    // (what it may not use, and the team's own folder as one it may write its result in)
    let more: Vec<&str> = s0["_more"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w.as_str().unwrap())
        .collect();
    assert_eq!(more[..3], ["--model", "opus", "--settings"], "{more:?}");
    assert_eq!(more.len(), 4, "{more:?}");
    assert_eq!(
        serde_json::from_str::<Value>(more[3]).unwrap(),
        json!({"permissions": {"deny": ["WebSearch"], "additionalDirectories": [t.d.d.teams.dir(&jid)]}})
    );
    assert!(
        s0["prompt"].as_str().unwrap().contains("- Tests first."),
        "{}",
        s0["prompt"]
    );
    let v = t.d.d.team_view(&jid).unwrap().unwrap();
    assert_eq!(
        (
            &v["workflow"],
            &v["inputs"],
            &v["flow"]["id"],
            &v["flow"]["from"],
            &v["flow"]["steps"]["piece"]["model"]
        ),
        (
            &json!("ours"),
            &json!({"ticket": "T-7"}),
            &json!("ours"),
            &json!("project"),
            &json!("sonnet")
        )
    );
    assert!(act_ok(&t, json!({"do": "team_stop", "team": jid})));

    // with none named it is the standard one, started as any session is: the file of that name in the repository,
    // which would let its agents do more, takes nothing over
    let done = put(json!({}));
    assert!(done.0, "{}", words(&done));
    let last = t.d.kept.started().last().unwrap().clone();
    assert!(last.get("_more").is_none(), "{last:?}");
    let jid = r(&done)["team"].as_str().unwrap().to_string();
    assert_eq!(t.d.d.teams.job(&jid).unwrap().unwrap()["workflow"], "build");
    assert_eq!(
        t.d.d.team_view(&jid).unwrap().unwrap()["flow"]["from"],
        "shipped"
    );
    assert!(act_ok(&t, json!({"do": "team_stop", "team": jid})));
}

#[test]
fn test_remarks_on_a_product_become_one_message_to_its_session_or_tasks_of_its_repository() {
    let _one = serial();
    let t = team("notes", &[]);
    let (d, m) = (&t.d, &t.d.m);
    d.cfg(json!({"host": "127.0.0.1", "port": 7788}));
    // (the matter's session, running: what its words are typed into)
    d.lasting("k1", &t.mid, "s", 10.0, false, "");
    d.running("k1", "claude:1", "idle", json!({}));
    let sends = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let s = sends.clone();
    *lock(&d.sessions.say) = Arc::new(move |_| {
        Ok(if s.load(std::sync::atomic::Ordering::SeqCst) {
            (true, json!({"how": "type"}))
        } else {
            (false, json!("nobody there"))
        })
    });
    *lock(&d.tasks.scope) = Some(("p-app".into(), "app".into()));
    let act = |b: Value| {
        let mut o = obj(b);
        o.insert("id".into(), json!(t.mid));
        d.d.matter_act(&o).unwrap()
    };
    let states = |mid: &str| -> Vec<Value> {
        m.product(mid).unwrap().unwrap()["notes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["state"].clone())
            .collect()
    };
    // (never this deck's own address)
    let urls = [
        "http://127.0.0.1:7788/",
        "http://localhost:7788/#/desk",
        "javascript:x",
        "http://localhost:3000/",
    ];
    assert_eq!(
        urls.map(|u| act(json!({"do": "product", "url": u})).0),
        [false, false, false, true]
    );
    let note = |text: &str| -> String {
        r(&act(json!({"do": "note", "text": text, "url": "http://localhost:3000/", "x": 0.5, "y": 0.5, "w": 900, "h": 600})))["note"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let (a, b) = (note("first remark"), note("second remark"));
    // (how they go is said outright)
    assert_eq!(
        [
            act(json!({"do": "note", "text": " "})).0,
            act(json!({"do": "note", "text": "x".repeat(2001)})).0,
            act(json!({"do": "note_send", "notes": [], "how": "say"})).0,
            act(json!({"do": "note_send", "notes": [a]})).0,
            act(json!({"do": "note_send", "notes": [a], "how": "sya"})).0
        ],
        [false; 5]
    );
    assert!(d.sessions.said().is_empty());
    // (nobody there to tell: they did not go, and are open again)
    sends.store(false, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(
        (
            act(json!({"do": "note_send", "notes": [a, b], "how": "say"})).0,
            states(&t.mid)
        ),
        (false, vec![json!("open"), json!("open")])
    );
    sends.store(true, std::sync::atomic::Ordering::SeqCst);
    let got = act(json!({"do": "note_send", "notes": [a, b], "how": "say"}));
    let said_ = d.sessions.said();
    let last = said_.last().unwrap();
    // (for this very matter: its session; both remarks in one message)
    assert_eq!(
        (
            got.0,
            &r(&got)["n"],
            last.0.as_str(),
            last.1.matches("remark").count(),
            states(&t.mid)
        ),
        (
            true,
            &json!(2),
            "claude:1",
            2,
            vec![json!("sent"), json!("sent")]
        )
    );
    // (told once: not told again)
    assert_eq!(
        (
            act(json!({"do": "note_send", "notes": [a], "how": "say"})).0,
            d.sessions.said().len()
        ),
        (false, 2)
    );
    let c1 = note("a third");
    let long = "the same beginning ".repeat(8);
    let (c2, c3) = (
        note(&format!("{long}and one end")),
        note(&format!("{long}and another end")),
    );
    d.d.matters_tasks();
    let read = *lock(&d.wide.queried);
    let got = act(json!({"do": "note_send", "notes": [c1, c2, c3], "how": "task"}));
    let ops = lock(&d.wide.ops).clone();
    let titles: std::collections::HashSet<String> =
        ops.iter().map(|o| py::text(&o["title"])).collect();
    let three: std::collections::HashSet<Value> = states(&t.mid)[..3].iter().cloned().collect();
    d.d.matters_tasks();
    // (two that only begin alike are two tasks, each with all of its words; and the tasks are read anew at once)
    assert_eq!(
        (
            got.0,
            &r(&got)["n"],
            titles.len(),
            &ops[0]["title"],
            py::text(&ops[1]["now"]).ends_with("and one end"),
            *lock(&d.wide.queried) - read,
            three
        ),
        (
            true,
            &json!(3),
            3,
            &json!("a third"),
            true,
            1,
            [json!("task")].into()
        )
    );
    let talk = |b: Value| {
        let mut o = obj(b);
        o.insert("id".into(), json!(t.talk));
        d.d.matter_act(&o).unwrap()
    };
    let e = r(&talk(
        json!({"do": "note", "text": "on a matter with no repository"}),
    ))["note"]
        .as_str()
        .unwrap()
        .to_string();
    // (no repository to keep tasks for: it stays open)
    assert_eq!(
        (
            talk(json!({"do": "note_send", "notes": [e], "how": "task"})).0,
            states(&t.talk)
        ),
        (false, vec![json!("open")])
    );
    assert_eq!(
        (
            act(json!({"do": "note_set", "note": a, "state": "dropped"})).0,
            act(json!({"do": "note_set", "note": a, "state": "open"})).0,
            act(json!({"do": "note_set", "note": e, "state": "dropped"})).0,
            talk(json!({"do": "note_set", "note": e, "state": "dropped"})).0,
            states(&t.talk)
        ),
        (false, false, false, true, vec![])
    );
}

#[test]
fn test_a_team_s_session_is_paused_no_longer_than_its_wait_for_a_usage_limit() {
    // (the stop as the deck shows it, `go_on::judge` and `go_on::shown` at the test's clock, a moment before its
    // wait ends and a moment after: paused, then at rest, which the team's engine judges as any stopped turn)
    use sturnus_deck::sessions::go_on::{self, Seen, judge, shown};
    let _one = serial();
    let t = team("waits-end", &[]);
    let d = &t.d;
    let now = sturnus_base::now();
    let kid =
        d.d.team_start("claude", &t.repo, "do it", "a step")
            .unwrap()
            .unwrap();
    d.running(
        &kid,
        "claude:1",
        "idle",
        json!({"unseen": true, "replied": now}),
    );
    let at = now - 60.0;
    let row = obj(json!({"id": "claude:1", "kind": "claude", "state": "idle"}));
    for (case, stop, version, known, end) in [
        (
            "it goes on by itself",
            json!({"kind": "limit", "at": at}),
            "2.1.300",
            Some(now + 600.0),
            now + 600.0 + go_on::AGENT_AFTER,
        ),
        (
            "no time to start anew known",
            json!({"kind": "limit", "at": at}),
            "2.1.100",
            None,
            at + go_on::NO_RESET,
        ),
        (
            "a time that cannot be one",
            json!({"kind": "limit", "at": at, "text": "usage limit reached|9999999999"}),
            "2.1.100",
            None,
            at + go_on::NO_RESET,
        ),
    ] {
        let stop = obj(stop);
        for (when, standing) in [(end - 60.0, "paused"), (end + 60.0, "idle")] {
            let plan = judge(
                &row,
                &stop,
                &Seen {
                    now: when,
                    on: true,
                    limits: &[],
                    known,
                    version: Some(version),
                    person_at: 0.0,
                    done: None,
                    count: 0,
                    pane_count: 0,
                    all_count: 0,
                },
            );
            let mut all: Vec<sturnus_deck::api::Obj> =
                lock(&d.sessions.everyone).iter().cloned().collect();
            for s in all.iter_mut().filter(|s| s["id"] == "claude:1") {
                s.insert("stop".into(), Value::Object(shown(&stop, &plan, "", when)));
            }
            *lock(&d.sessions.everyone) = Arc::new(all);
            assert_eq!(
                d.d.team_standing(&kid).unwrap().0,
                standing,
                "{case}, {}",
                when - end
            );
        }
    }
}

#[test]
fn test_how_a_team_s_session_stands_is_what_the_agent_itself_said() {
    let _one = serial();
    let t = team("stands", &[]);
    let d = &t.d;
    let now = sturnus_base::now();
    let st = |kid: &str| d.d.team_standing(kid).unwrap();
    assert_eq!(st("k-none"), ("gone".into(), 0.0));
    let kid =
        d.d.team_start("claude", &t.repo, "do it", "a step")
            .unwrap()
            .unwrap();
    // (started a moment ago, not yet seen in its terminal: at work, not stopped)
    assert_eq!(st(&kid), ("working".into(), 0.0));
    d.running(&kid, "claude:1", "idle", json!({"replied": null}));
    // (seen at rest before it has said anything: no turn of its has ended)
    assert_eq!(st(&kid), ("idle".into(), 0.0));
    d.running(
        &kid,
        "claude:1",
        "idle",
        json!({"unseen": true, "replied": now}),
    );
    // (its turn ended when it said so)
    assert_eq!(st(&kid), ("idle".into(), now));
    // (whether that was read or not, and whatever it left running: the page says it is at work, its step is over)
    for unseen in [true, false] {
        d.running(
            &kid,
            "claude:1",
            "idle",
            json!({"unseen": unseen, "replied": now}),
        );
        let mut all: Vec<sturnus_deck::api::Obj> =
            lock(&d.sessions.everyone).iter().cloned().collect();
        for s in all.iter_mut().filter(|s| s["id"] == "claude:1") {
            s.insert("busy_back".into(), true.into());
        }
        *lock(&d.sessions.everyone) = Arc::new(all);
        assert_eq!(st(&kid), ("idle".into(), now), "unseen: {unseen}");
        let said = d.d.matters_live()[&kid].clone();
        let shown = if unseen { "unseen" } else { "working" };
        assert_eq!(
            (&said["st"], said.get("back").is_some()),
            (&json!(shown), !unseen)
        );
    }
    // (its turn ended on a usage limit, and it goes on once that resets: paused, not over; once it will not, at rest)
    for (waits, standing) in [(true, "paused"), (false, "idle")] {
        let mut all: Vec<sturnus_deck::api::Obj> =
            lock(&d.sessions.everyone).iter().cloned().collect();
        for s in all.iter_mut().filter(|s| s["id"] == "claude:1") {
            s.insert("stop".into(), json!({"kind": "limit", "waits": waits}));
        }
        *lock(&d.sessions.everyone) = Arc::new(all);
        assert_eq!(st(&kid), (standing.into(), now), "{waits}");
    }
    d.running(
        &kid,
        "claude:1",
        "idle",
        json!({"unseen": true, "replied": now}),
    );
    assert_eq!(
        (d.d.team_say(&kid, "again").unwrap(), d.sessions.said()),
        (true, vec![("claude:1".into(), "again".into())])
    );
    // (its window is gone, and its last reply was never read: stopped, not at rest)
    d.kept.set(&kid, json!({"unseen": true, "replied": now}));
    // (seen once and gone since: stopped, and nothing can be said to it)
    assert_eq!(
        (
            st(&kid),
            d.d.team_say(&kid, "more").unwrap(),
            d.sessions.said().len()
        ),
        (("stopped".into(), now), false, 1)
    );
    *lock(&d.wide.clock) = Some(now - 300.0);
    let late =
        d.d.team_start("claude", &t.repo, "do it", "another")
            .unwrap()
            .unwrap();
    *lock(&d.wide.clock) = None;
    // (never came up in two minutes)
    assert_eq!(st(&late).0, "stopped");
}

// ---------- TeamAtTheLine: 「派一队…」 said at the line, drafted as a team for the person to send ----------

/// The Python's `TeamAtTheLine.setUp`: a repository with a check of its own, its matter, one of no repository, a model
/// that is a function of the test's.
fn at_the_line(tag: &str) -> Team {
    team(tag, &[("scripts/check.sh", "true\n")])
}

fn drafted(t: &Team, nx: Value) {
    let reply = json!({"answer": "it bears on the app [S1]", "used": [], "blocks": [], "next": nx})
        .to_string();
    t.d.model.set(move |_, _| Ok(reply.clone()));
}

#[test]
fn test_a_team_asked_for_at_the_line_is_drafted_with_the_repository_s_check_and_the_head_count_said()
 {
    let _one = serial();
    let t = at_the_line("tline");
    let d = &t.d;
    drafted(
        &t,
        json!({"do": "team", "matter": t.mid, "prompt": "The goal, written out", "n": 6, "check": ""}),
    );
    let got = d.act(json!({"do": "tell", "text": "派 4 个 agent 把 App 的测试补齐"}));
    let aid = r(&got)["ask"].as_str().unwrap().to_string();
    let v = d.wait(&aid);
    // (not judged, nothing typed, nobody started)
    assert_eq!(
        (
            got.0,
            &r(&got)["kind"],
            d.model.roles(),
            d.sessions.said().len(),
            d.kept.started().len()
        ),
        (true, &json!("work"), vec!["assist".to_string()], 0, 0)
    );
    assert!(
        d.model.asked()[0]
            .1
            .contains(py::strip(sturnus_matters::TEAM_HINT))
    );
    let nx = &v["next"];
    // (the number said wins; the repository's own check)
    assert_eq!(
        json!({"do": nx["do"], "matter": nx["matter"], "prompt": nx["prompt"], "n": nx["n"], "check": nx["check"], "state": nx["state"]}),
        json!({"do": "team", "matter": t.mid, "prompt": "The goal, written out", "n": 4, "check": "sh scripts/check.sh", "state": "open"})
    );
    // (sent as the person left it: a team on the repository, its planner told the goal; once, and only once)
    let go = json!({"do": "next", "ask": aid, "how": "go", "matter": t.mid, "text": "Add the tests", "n": 2, "check": "true"});
    let r2 = d.act(go.clone());
    let jid = r(&r2)["team"].as_str().unwrap().to_string();
    let j = d.d.teams.job(&jid).unwrap().unwrap();
    assert_eq!(
        (
            r2.0,
            &j["state"],
            &j["n"],
            &j["check"],
            &j["goal"],
            py::text(&d.kept.started()[0]["prompt"]).contains("Add the tests")
        ),
        (
            true,
            &json!("planning"),
            &json!(2),
            &json!("true"),
            &json!("Add the tests"),
            true
        )
    );
    let nx = d.m.ask(&aid).unwrap().unwrap()["next"].clone();
    assert_eq!(
        (
            &nx["state"],
            &nx["do"],
            &nx["team"],
            &nx["matter"],
            &nx["n"]
        ),
        (
            &json!("done"),
            &json!("team"),
            &json!(jid),
            &json!(t.mid),
            &json!(2)
        )
    );
    let mut again = obj(go);
    again.insert("text".into(), json!("again"));
    assert!(!d.act(Value::Object(again)).0);
}

#[test]
fn test_a_team_is_a_team_whatever_the_model_names_and_one_with_no_repository_is_not_sent() {
    let _one = serial();
    let t = at_the_line("tline2");
    let d = &t.d;
    drafted(
        &t,
        json!({"do": "start", "matter": t.talk, "prompt": "Do it alone"}),
    );
    let got = d.act(json!({"do": "tell", "text": "组一个团队重做首页"}));
    let aid = r(&got)["ask"].as_str().unwrap().to_string();
    let nx = d.wait(&aid)["next"].clone();
    // (a matter with no repository is not offered: the person picks one)
    assert_eq!(
        (
            &nx["do"],
            &nx["matter"],
            &nx["prompt"],
            &nx["n"],
            &nx["check"]
        ),
        (
            &json!("team"),
            &json!(""),
            &json!("Do it alone"),
            &json!(3),
            &json!("")
        )
    );
    let got = d.act(json!({"do": "next", "ask": aid, "how": "go", "matter": t.talk, "text": "g", "n": 2, "check": "true"}));
    // (not sent; the step is theirs again)
    assert_eq!(
        (
            got.0,
            d.kept.started().len(),
            d.m.ask(&aid).unwrap().unwrap()["next"]["state"].clone()
        ),
        (false, 0, json!("open"))
    );
    assert!(py::text(&r(&got)).contains("仓库"));
    // (a reading that failed: the step is still a team, as said)
    d.model
        .set(|_, _| Err(py::raise("ZeroDivisionError", "division by zero")));
    let got = d.act(json!({"do": "tell", "text": "派一队，8个agent，把 App 做成安全终端"}));
    let v = d.wait(r(&got)["ask"].as_str().unwrap());
    assert_eq!(
        (
            &v["state"],
            &v["next"]["do"],
            &v["next"]["n"],
            &v["next"]["prompt"]
        ),
        (
            &json!("failed"),
            &json!("team"),
            &json!(8),
            &json!("派一队，8个agent，把 App 做成安全终端")
        )
    );
}

#[test]
fn test_words_sent_to_a_matter_by_its_name_that_ask_for_a_team_are_drafted_for_it_and_its_own_line_types_them()
 {
    let _one = serial();
    let t = at_the_line("tline3");
    let d = &t.d;
    drafted(
        &t,
        json!({"do": "team", "matter": "", "prompt": "Make it a security terminal", "n": 3}),
    );
    let got = d
        .act(json!({"do": "say", "id": t.mid, "named": true, "text": "继续派一队agent去优化 App"}));
    let nx = d.wait(r(&got)["ask"].as_str().unwrap())["next"].clone();
    assert_eq!(
        (
            &r(&got)["kind"],
            &r(&got)["matter"],
            &nx["do"],
            &nx["matter"],
            &nx["check"],
            d.kept.started().len()
        ),
        (
            &json!("work"),
            &json!(t.mid),
            &json!("team"),
            &json!(t.mid),
            &json!("sh scripts/check.sh"),
            0
        )
    );
    // (on the matter's own line: words for its session, whatever they are. It has none yet: one begins in its folder)
    let got = d.act(json!({"do": "say", "id": t.mid, "text": "派一队吧"}));
    let started = d.kept.started();
    assert_eq!(
        (
            got.0,
            started.len(),
            &started[0]["cwd"],
            &started[0]["prompt"]
        ),
        (true, 1, &json!(t.repo), &json!("派一队吧"))
    );
}

#[test]
fn test_which_words_ask_for_a_team_and_how_many() {
    let _one = serial();
    let t = at_the_line("tline4");
    let words = [
        "继续派一队agent去优化flexyproxy",
        "派 5 个 agent 去重做首页",
        "让三个agent一起把测试补齐",
        "组一个团队做 iOS 版",
        "send a team of 4 agents to port it",
        "用两个agent并行重构",
        "派十二个 agent 做",
        "现在有几个 agent 在跑？",
        "开一个 agent 去查一下",
        "派个人去看看",
        "这个 team 的配置在哪",
    ];
    let got: Vec<(bool, Option<i64>)> = words
        .iter()
        .map(|w| sturnus_matters::team_asked(w))
        .collect();
    assert_eq!(
        got,
        [
            (true, None),
            (true, Some(5)),
            (true, Some(3)),
            (true, None),
            (true, Some(4)),
            (true, Some(2)),
            (true, Some(12)),
            (false, None),
            (false, None),
            (false, None),
            (false, None)
        ]
    );
    let nx = t.d.m.next_of(
        &json!({"do": "team", "matter": "", "prompt": "g", "n": 12, "check": "a\nb"}),
        "t",
        "",
        None,
    );
    // (at most eight; a check is one line)
    assert_eq!((&nx["n"], &nx["check"]), (&json!(8), &json!("")));
    assert_eq!(
        t.d.m
            .next_of(&json!({"do": "team", "n": true}), "t", "", None)["n"],
        json!(3)
    );
}

#[test]
fn test_a_repository_s_own_check_is_found_from_its_files() {
    let _one = serial();
    let (_tmp, dir) = p21::root("checks");
    let repo = |i: usize, files: &[(&str, &str)]| {
        let d = dir.join(format!("r{i}"));
        for (name, text) in files {
            let f = d.join(name);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, text).unwrap();
        }
        sturnus_teams::guess_check(&d.to_string_lossy())
    };
    let got = [
        repo(0, &[("scripts/check.js", "")]),
        repo(1, &[("Makefile", "build:\n\tx\ntest:\n\ty\n")]),
        repo(
            2,
            &[(
                "package.json",
                r#"{"scripts": {"test": "echo \"Error: no test specified\" && exit 1"}}"#,
            )],
        ),
        repo(3, &[("package.json", r#"{"scripts": {"test": "vitest"}}"#)]),
        repo(4, &[("Cargo.toml", "")]),
        repo(5, &[("tests/test_a.py", "")]),
        repo(6, &[("README.md", "")]),
    ];
    assert_eq!(
        got,
        [
            "node scripts/check.js",
            "make test",
            "",
            "npm test",
            "cargo test",
            "python3 -m unittest discover -s tests",
            ""
        ]
    );
}

// ---------- Secretary: what is said at the line and names no matter (Deck.secretary_tell and what the page sends) ----------

/// The Python's `Secretary.setUp`: two matters made by hand, each with its session running (what `matter_say` types
/// into: the Python's test puts a function in its place, here the words reach the session), a workspace of three
/// folders (one there, one gone, one whose name ends in a space), a model that is a function of the test's.
struct Sec {
    d: Deck,
    mid: String,
    other: String,
    space: String,
    begun: Arc<Mutex<Vec<(String, String)>>>,
}

/// What `matter_say` answers once the words are typed into the matter's session: `{how, session, kept}`.
fn went(kept: &str) -> Value {
    json!({"how": "type", "session": "s", "kept": kept})
}

fn secretary(tag: &str) -> Sec {
    let d = Deck::new(tag, once());
    let (mid, other) = (d.add("The App"), d.add("The Library"));
    d.lasting("k-live", &mid, "s", 10.0, false, "");
    d.running("k-live", "claude:app", "idle", json!({}));
    d.lasting("k-lib", &other, "s", 10.0, false, "");
    d.running("k-lib", "claude:lib", "idle", json!({}));
    *lock(&d.sessions.say) = Arc::new(|_| Ok((true, json!({"how": "type"}))));
    let dir = d.at("");
    let space = d
        .book
        .space_add(
            "Work",
            &[dir.clone(), format!("{dir}/gone"), format!("{dir}/spaced ")],
            None,
            "",
            None,
        )
        .unwrap();
    std::fs::create_dir_all(format!("{dir}/spaced ")).unwrap();
    std::fs::create_dir_all(format!("{dir}/spaced")).unwrap();
    let begun = Arc::new(Mutex::new(vec![]));
    let b = begun.clone();
    *lock(&d.kept.new) = Arc::new(move |_, body| {
        b.lock()
            .unwrap()
            .push((py::text(&body["cwd"]), py::text(&body["prompt"])));
        Ok((
            true,
            json!({"msg": "opened", "kept": "k-new", "marker": "m"}),
        ))
    });
    Sec {
        d,
        mid,
        other,
        space,
        begun,
    }
}

impl Sec {
    fn tell(&self, text: &str) -> sturnus_deck::api::Done {
        self.d.act(json!({"do": "tell", "text": text}))
    }
    /// What reached the matters' sessions: (the matter, the words).
    fn said(&self) -> Vec<(String, String)> {
        self.d
            .sessions
            .said()
            .into_iter()
            .map(|(sid, text)| {
                let m = match sid.as_str() {
                    "claude:app" => self.mid.clone(),
                    "claude:lib" => self.other.clone(),
                    other => other.to_string(),
                };
                (m, text)
            })
            .collect()
    }
    fn begun(&self) -> Vec<(String, String)> {
        self.begun.lock().unwrap().clone()
    }
    fn model(&self, f: impl Fn(&str, &str) -> anyhow::Result<String> + Send + Sync + 'static) {
        self.d.model.set(f);
    }
    fn reply(&self, v: Value) {
        let text = v.to_string();
        self.d.model.set(move |_, _| Ok(text.clone()));
    }
    fn ask(&self, aid: &str) -> Value {
        self.d.m.ask(aid).unwrap().unwrap()
    }
    /// `self.d.matters_tasks = lambda: [...]`: the tasks are these, from now on.
    fn tasks(&self, ts: Value) {
        *lock(&self.d.wide.tasks) = py::items(&ts);
        self.d.d.tasks_anew();
    }
    fn today(&self) -> Vec<Value> {
        self.d.m.desk(&json!({}), &[], None).unwrap()["today"]
            .as_array()
            .unwrap()
            .clone()
    }
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

#[test]
fn test_asked_for_the_session_of_a_matter_the_bot_names_that_session_not_the_list() {
    let _one = serial();
    let t = secretary("sec1");
    let mid = t.mid.clone();
    t.reply(json!({"kind": "show", "card": "sessions", "matter": mid, "why": "its session"}));
    let got = t.tell("the proxy 的会话还在吗？在的话打开，我想在那里接着做");
    let v = r(&got);
    assert_eq!(
        (
            got.0,
            &v["kind"],
            &v["card"],
            &v["matter"],
            &v["kept"],
            t.said().len()
        ),
        (
            true,
            &json!("show"),
            &json!("sessions"),
            &json!(t.mid),
            &json!("k-live"),
            0
        )
    );
    assert!(
        t.d.model.asked()[0]
            .1
            .contains("When they ask for the session of ONE matter")
    );
    t.reply(json!({"kind": "show", "card": "sessions", "matter": ""}));
    let v = r(&t.tell("看看有哪些会话在跑，都列出来给我"));
    // (no matter meant: the sessions, as before)
    assert_eq!(
        (&v["card"], &v["matter"], v.get("kept").is_some()),
        (&json!("sessions"), &json!(""), false)
    );
    let n = t.d.model.asked().len();
    // (by the matter's name outright: with no model asked)
    let v = r(&t.tell("打开 The App 的会话"));
    assert_eq!(
        (
            &v["kind"],
            &v["card"],
            &v["matter"],
            &v["kept"],
            t.d.model.asked().len()
        ),
        (
            &json!("show"),
            &json!("sessions"),
            &json!(t.mid),
            &json!("k-live"),
            n
        )
    );
}

#[test]
fn test_words_judged_to_be_for_a_matter_are_shown_first_and_go_only_when_the_page_sends_them() {
    let _one = serial();
    let t = secretary("sec2");
    t.reply(json!({"kind": "say", "matter": t.mid, "why": "a go-ahead for it"}));
    let got = t.tell(" ship it ");
    let v = r(&got);
    // (read by the small model; nothing sent)
    assert_eq!(
        (
            got.0,
            &v["kind"],
            &v["matter"],
            &v["why"],
            t.said().len(),
            t.d.model.roles()[0].as_str()
        ),
        (
            true,
            &json!("say"),
            &json!(t.mid),
            &json!("a go-ahead for it"),
            0,
            "summary"
        )
    );
    assert!(
        t.d.model.asked()[0]
            .1
            .contains(&format!("{} | The App | idle", t.mid))
    );
    let jid = s(&v["judged"]);
    assert!(
        t.d.act(json!({"do": "say", "id": t.mid, "text": "ship it", "judged": jid}))
            .0
    );
    assert_eq!(
        (t.said(), &t.ask(&jid)["state"], &t.ask(&jid)["final"]),
        (
            vec![(t.mid.clone(), "ship it".into())],
            &json!("sent"),
            &json!(t.mid)
        )
    );
    let jid = s(&r(&t.tell("the helper is wrong"))["judged"]);
    // (the person sent it elsewhere)
    t.d.act(json!({"do": "say", "id": t.other, "text": "the helper is wrong", "judged": jid}));
    assert_eq!(
        (&t.ask(&jid)["state"], &t.ask(&jid)["final"]),
        (&json!("changed"), &json!(t.other))
    );
    let jid = s(&r(&t.tell("maybe a dark mode"))["judged"]);
    // (… or had it kept instead)
    let got =
        t.d.act(json!({"do": "idea", "text": "maybe a dark mode", "judged": jid}));
    let ideas: Vec<Value> =
        t.d.m
            .ideas(Some("open"), 200)
            .unwrap()
            .iter()
            .map(|i| i["text"].clone())
            .collect();
    assert_eq!(
        (got.0, &t.ask(&jid)["state"], ideas),
        (true, &json!("kept"), vec![json!("maybe a dark mode")])
    );
    let jid = s(&r(&t.tell("not this one"))["judged"]);
    // (… or stopped it: it went nowhere)
    assert_eq!(
        (
            t.d.act(json!({"do": "unsay", "judged": jid})).0,
            &t.ask(&jid)["state"],
            t.said().len()
        ),
        (true, &json!("dropped"), 2)
    );
    // (the next reading is told)
    let last = t.d.model.asked().last().unwrap().1.clone();
    assert!(last.contains(&format!(
        "<<<the helper is wrong>>> -> matter {} (The Library) (the person changed it to this)",
        t.other
    )));
}

#[test]
fn test_judged_words_are_acted_on_once_and_only_as_they_were_read() {
    let _one = serial();
    let t = secretary("sec3");
    t.reply(json!({"kind": "say", "matter": t.mid, "why": "x"}));
    let tell = |text: &str| s(&r(&t.tell(text))["judged"]);
    let say = |jid: &str, text: &str, mid: Option<&str>| {
        t.d.act(json!({"do": "say", "id": mid.unwrap_or(&t.mid), "text": text, "judged": jid}))
            .0
    };
    let a = tell("ship it");
    // (the same sending again: refused, nothing typed twice)
    assert_eq!(
        (say(&a, "ship it", None), say(&a, "ship it", None), t.said()),
        (true, false, vec![(t.mid.clone(), "ship it".into())])
    );
    let b = tell("stop that");
    // (cancelled, and a sending that came late)
    assert_eq!(
        (
            t.d.act(json!({"do": "unsay", "judged": b})).0,
            say(&b, "stop that", None),
            t.d.act(json!({"do": "unsay", "judged": b})).0,
            t.said().len()
        ),
        (true, false, false, 1)
    );
    let c = tell("the words that were read");
    // (other words under its name, or no such judging: not sent)
    assert_eq!(
        (
            say(&c, "other words", None),
            say("a-none", "the words that were read", None),
            t.said().len(),
            &t.ask(&c)["state"]
        ),
        (false, false, 1, &json!("judged"))
    );
    let keep = |jid: &str, text: &str| {
        t.d.act(json!({"do": "idea", "text": text, "judged": jid}))
            .0
    };
    let ideas = || -> Vec<Value> {
        t.d.m
            .ideas(Some("open"), 200)
            .unwrap()
            .iter()
            .map(|i| i["text"].clone())
            .collect()
    };
    // (kept once)
    assert_eq!(
        (
            keep(&c, "the words that were read"),
            keep(&c, "the words that were read"),
            ideas()
        ),
        (true, false, vec![json!("the words that were read")])
    );
    let e = tell("it will not go");
    *lock(&t.d.sessions.say) = Arc::new(|_| Ok((false, json!("its terminal is gone"))));
    // (it did not go: judged words again, to be sent or kept)
    assert_eq!(
        (say(&e, "it will not go", None), &t.ask(&e)["state"]),
        (false, &json!("judged"))
    );
    *lock(&t.d.sessions.say) = Arc::new(|_| Ok((true, json!({}))));
    assert_eq!(
        (say(&e, "it will not go", None), &t.ask(&e)["state"]),
        (true, &json!("sent"))
    );
    let q =
        t.d.m
            .ask_add(
                "a question being answered",
                "ask",
                "",
                "",
                "answering",
                None,
                None,
            )
            .unwrap();
    // (a question's id stops and sends nothing)
    assert_eq!(
        (
            t.d.act(json!({"do": "unsay", "judged": q})).0,
            say(&q, "a question being answered", None),
            &t.ask(&q)["state"]
        ),
        (false, false, &json!("answering"))
    );
}

#[test]
fn test_a_task_changed_is_read_anew_by_the_matters_at_once() {
    let _one = serial();
    let t = secretary("sec4");
    t.tasks(json!(["as it was"]));
    // (read a moment ago: not read again so soon)
    assert_eq!(*t.d.d.matters_tasks(), vec![json!("as it was")]);
    *lock(&t.d.wide.tasks) = vec![json!("as it is now")];
    assert_eq!(*t.d.d.matters_tasks(), vec![json!("as it was")]);
    // (the action `task` tells the matters, which read them anew: a page that marks a part done sees it done on its
    // next reading)
    let part: &dyn sturnus_deck::api::Matters = &*t.d.d;
    part.matters_tasks_anew();
    assert_eq!(*t.d.d.matters_tasks(), vec![json!("as it is now")]);
}

#[test]
fn test_a_page_s_own_name_brings_it_up_with_no_model_asked() {
    let _one = serial();
    let t = secretary("sec5");
    t.d.model.never();
    let cases = [
        ("看板", ("board", "", "day")),
        (
            "show me the board of The App",
            ("board", t.mid.as_str(), "day"),
        ),
        ("The App 的简报", ("brief", t.mid.as_str(), "day")),
        ("周报", ("review", "", "week")),
        ("给我看看记住的", ("mem", "", "day")),
        ("对齐 The Library", ("sync", t.other.as_str(), "day")),
        ("Bot", ("desk", "", "day")),
    ];
    for (text, want) in cases {
        let got = t.tell(text);
        let v = r(&got);
        assert_eq!(
            (
                got.0,
                s(&v["kind"]),
                (s(&v["card"]), s(&v["matter"]), s(&v["span"]))
            ),
            (
                true,
                "show".to_string(),
                (want.0.to_string(), want.1.to_string(), want.2.to_string())
            ),
            "{text}"
        );
    }
    // (words the page sends to a matter only because they name it, and that are a page's name and no more: that page)
    let v =
        r(&t.d.act(json!({"do": "say", "id": t.mid, "text": "The App 的看板", "named": true})));
    assert_eq!(
        (
            &v["kind"],
            &v["card"],
            &v["matter"],
            t.said().len(),
            t.d.model.asked().len()
        ),
        (&json!("show"), &json!("board"), &json!(t.mid), 0, 0)
    );
    let shown = t.d.m.asks(0.0, Some("show"), 100).unwrap();
    assert_eq!((shown.len(), &shown[0]["why"]), (8, &json!("board")));
    // (on a matter's own page, or sent to the one picked, words are for its session whatever they are: 「同步」 answers
    // an agent's question too)
    let tries = [
        ("看板", json!({})),
        ("同步", json!({})),
        ("同步", json!({"named": "yes"})),
        ("the board looks wrong, fix it", json!({"named": true})),
        ("The Library 的看板", json!({"named": true})),
        ("Go sync The App", json!({"named": true})),
    ];
    let got: Vec<Value> = tries
        .iter()
        .map(|(text, f)| {
            let mut b = obj(f.clone());
            b.insert("do".into(), json!("say"));
            b.insert("id".into(), json!(t.mid));
            b.insert("text".into(), json!(text));
            said(&t.d.act(Value::Object(b)))
        })
        .collect();
    assert_eq!(got, vec![json!([true, went("k-live")]); 6]);
    let texts: Vec<String> = t.said().into_iter().map(|(_, x)| x).collect();
    assert_eq!(
        texts,
        [
            "看板",
            "同步",
            "同步",
            "the board looks wrong, fix it",
            "The Library 的看板",
            "Go sync The App"
        ]
    );
}

#[test]
fn test_a_page_of_a_matter_is_called_up_by_the_name_it_was_given() {
    let _one = serial();
    let t = secretary("sec6");
    t.d.model.never();
    let act = |b: Value| t.d.act(b);
    // (the pages of a matter: given by name, renamed by the name they had, never the deck itself, never a name that is
    // none)
    t.d.cfg(json!({"port": 7788}));
    let mid = t.mid.clone();
    let tries = [
        (json!("http://127.0.0.1:8790/"), json!({"name": "console"})),
        (
            json!("http://127.0.0.1:22090/"),
            json!({"name": "flexproxy"}),
        ),
        (
            json!("http://127.0.0.1:22091/"),
            json!({"name": "proxy", "was": "flexproxy"}),
        ),
        (json!("http://127.0.0.1:7788/"), json!({"name": "deck"})),
        (json!("http://localhost:7788/#/desk"), json!({})),
        (json!("http://127.0.0.9:7788/"), json!({})),
        (json!("http://x.example/"), json!({"name": "n".repeat(41)})),
        (json!("http://x.example/"), json!({"name": 7})),
        (json!(false), json!({"name": "console"})),
        (Value::Null, json!({"name": "console"})),
        (json!(""), json!({"name": "console", "was": 7})),
        (
            json!("http://127.0.0.1:8790/"),
            json!({"name": "proxy", "was": "console"}),
        ),
        (
            json!("http://x.example/"),
            json!({"name": "x", "was": "gone"}),
        ),
    ];
    let got: Vec<bool> = tries
        .iter()
        .map(|(u, k)| {
            let mut b = obj(k.clone());
            b.insert("do".into(), json!("product"));
            b.insert("id".into(), json!(mid));
            b.insert("url".into(), u.clone());
            act(Value::Object(b)).0
        })
        .collect();
    // (never the deck itself; only text is a name, an address, or "none"; not into another page's name; not a page that
    // is gone)
    let mut want = vec![true, true, true];
    want.extend([false; 10]);
    assert_eq!(got, want);
    let pages = |mid: &str| -> Vec<(Value, Value)> {
        t.d.m.product(mid).unwrap().unwrap()["pages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| (p["name"].clone(), p["url"].clone()))
            .collect()
    };
    assert_eq!(
        pages(&mid),
        vec![
            (json!("console"), json!("http://127.0.0.1:8790/")),
            (json!("proxy"), json!("http://127.0.0.1:22091/"))
        ]
    );
    assert!(
        py::text(&r(&act(
            json!({"do": "product", "id": mid, "url": "http://x.example/", "name": "n".repeat(41)})
        )))
        .contains("40")
    );
    // (a page a session put there, out on the web: opened on any page only after the person's word, which is kept here)
    t.d.m
        .product_set(
            &mid,
            &json!("https://docs.example/"),
            &json!("docs"),
            None,
            "agent-1",
            None,
            true,
        )
        .unwrap();
    let asks = || -> Vec<Value> {
        t.d.m.product(&mid).unwrap().unwrap()["pages"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["name"] == "docs")
            .map(|p| p["ask"].clone())
            .collect()
    };
    let before = asks();
    let refused = [
        act(json!({"do": "product_ok", "id": mid, "name": 7})).0,
        act(json!({"do": "product_ok", "id": mid, "name": "nope"})).0,
        act(json!({"do": "product_ok", "id": "m-none", "name": "docs"})).0,
    ];
    let still = asks();
    let ok = act(json!({"do": "product_ok", "id": mid, "name": "docs"})).0;
    assert_eq!(
        (before, refused, still, ok, asks()),
        (
            vec![json!(true)],
            [false; 3],
            vec![json!(true)],
            true,
            vec![json!(false)]
        )
    );
    assert!(act(json!({"do": "product", "id": mid, "url": "", "name": "docs", "was": "docs"})).0);
    // (words that are nothing but a page's name, at the bot's line: that page of that matter, with no model asked and
    // nothing typed)
    let tries = [
        ("打开 proxy", json!({"do": "tell"})),
        (
            "the app proxy",
            json!({"do": "say", "id": mid, "named": true}),
        ),
        (
            "打开 The App 的 console",
            json!({"do": "say", "id": mid, "named": true}),
        ),
        ("把 console 调出来，需要在这里打开", json!({"do": "tell"})),
    ];
    for (text, b) in tries {
        let mut b = obj(b);
        b.insert("text".into(), json!(text));
        let got = act(Value::Object(b));
        let v = r(&got);
        let page = if text.contains("console") {
            "console"
        } else {
            "proxy"
        };
        assert_eq!(
            (
                got.0,
                s(&v["kind"]),
                s(&v["card"]),
                s(&v["matter"]),
                s(&v["page"]),
                t.said().len()
            ),
            (
                true,
                "show".into(),
                "product".into(),
                mid.clone(),
                page.to_string(),
                0
            ),
            "{text}"
        );
    }
    // (the thing that was built by another of its names, with a matter named: its product, the page last given or shown)
    let v = r(&act(
        json!({"do": "say", "id": mid, "text": "打开 The App 的控制台", "named": true}),
    ));
    assert_eq!(
        (
            &v["kind"],
            &v["card"],
            &v["matter"],
            v.get("page"),
            t.said().len()
        ),
        (&json!("show"), &json!("product"), &json!(mid), None, 0)
    );
    // (said to the matter itself, on its page or picked: with a verb, its page; the bare name is for its agent. A page
    // of another matter is not what words said to this one name)
    let a = r(&act(json!({"do": "say", "id": mid, "text": "打开 proxy"})))["page"].clone();
    let b = r(&act(json!({"do": "say", "id": mid, "text": "proxy"})));
    let c = r(&act(
        json!({"do": "say", "id": t.other, "text": "打开 proxy"}),
    ));
    let texts: Vec<String> = t.said().into_iter().map(|(_, x)| x).collect();
    assert_eq!(
        (a, b, c, texts),
        (
            json!("proxy"),
            went("k-live"),
            went("k-lib"),
            vec!["proxy".to_string(), "打开 proxy".to_string()]
        )
    );
    // (each is in the record of what was said, as shown)
    let whys: Vec<Value> =
        t.d.m
            .asks(0.0, Some("show"), 100)
            .unwrap()
            .iter()
            .map(|a| a["why"].clone())
            .collect();
    assert_eq!(whys, vec![json!("product"); 6]);
    // (a model that reads the words is told the pages, and may name one of them)
    let seen = Arc::new(Mutex::new(vec![]));
    let (sn, m2) = (seen.clone(), mid.clone());
    t.model(move |_, prompt| {
        sn.lock().unwrap().push(prompt.to_string());
        Ok(json!({"kind": "show", "card": "product", "matter": m2, "page": "Proxy", "why": "the proxy they built"}).to_string())
    });
    let v = r(&act(
        json!({"do": "tell", "text": "那个代理做得怎么样了，打开我看一眼"}),
    ));
    let first = seen.lock().unwrap()[0].clone();
    assert_eq!(
        (
            &v["kind"],
            &v["matter"],
            &v["page"],
            first.contains(&format!("{mid} | The App | idle |  | console, proxy"))
        ),
        (&json!("show"), &json!(mid), &json!("proxy"), true)
    );
}

#[test]
fn test_a_page_a_session_shows_is_kept_with_its_matter_and_told_to_the_desk() {
    let _one = serial();
    let t = secretary("sec7");
    let (d, m) = (&t.d, &t.d.m);
    d.cfg(json!({"port": 7788}));
    d.kept.set("k-1", json!({"live": "claude:agent-1"}));
    let ss = Mutex::new(obj(
        json!({"agent-1": {"id": "claude:agent-1", "name": "agent-1", "title": "Building the app", "cwd": "/nowhere"}}),
    ));
    let show = |now: f64, frm: &str, r: Value| -> Option<Value> {
        let mut b = obj(r);
        b.insert("from".into(), json!(frm));
        let ss = ss.lock().unwrap().clone();
        d.d.show_page(&b, Some(&ss), Some(now))
            .unwrap()
            .map(Value::Object)
    };
    let pages = |mid: &str| -> Vec<(Value, Value, Value)> {
        m.product(mid).unwrap().unwrap()["pages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| (p["name"].clone(), p["url"].clone(), p["by"].clone()))
            .collect()
    };
    // (the matter named: kept as its page, by the session that showed it, and noted for the desk)
    let ev = show(
        100.0,
        "agent-1",
        json!({"url": " http://127.0.0.1:8790/ ", "name": " the  console ", "for": "the app"}),
    )
    .unwrap();
    assert_eq!(
        (
            &ev["matter"],
            &ev["name"],
            &ev["url"],
            &ev["from"],
            &ev["title"],
            &ev["near"],
            &ev["at"],
            pages(&t.mid)
        ),
        (
            &json!(t.mid),
            &json!("the console"),
            &json!("http://127.0.0.1:8790/"),
            &json!("agent-1"),
            &json!("Building the app"),
            &json!(true),
            &json!(100.0),
            vec![(
                json!("the console"),
                json!("http://127.0.0.1:8790/"),
                json!("agent-1")
            )]
        )
    );
    // (shown again with no name and no matter: the page it is, by the name it has; another page at the same host and
    // port: the same matter's)
    let a = show(101.0, "agent-1", json!({"url": "http://127.0.0.1:8790/"})).unwrap();
    let b = show(
        102.0,
        "agent-1",
        json!({"url": "http://127.0.0.1:8790/admin", "name": "admin"}),
    )
    .unwrap();
    assert_eq!(
        [(&a["matter"], &a["name"]), (&b["matter"], &b["name"])],
        [
            (&json!(t.mid), &json!("the console")),
            (&json!(t.mid), &json!("admin"))
        ]
    );
    // (the repository of the folder the session stood in comes before an address seen before: a port is used by one
    // thing, then by another. The test's folder is no temporary one: nothing of the module's is set aside)
    let repo = d.at("lib");
    std::fs::create_dir_all(format!("{repo}/src")).unwrap();
    assert!(
        std::process::Command::new("git")
            .args(["init", "-q", "-b", "main", &repo])
            .status()
            .unwrap()
            .success()
    );
    let root = m.roots.of(&repo).unwrap();
    let lib = Matters::mid("repo", &root);
    d.book
        .tx(|c| {
            c.execute(
                "INSERT INTO matters (id, kind, key, title, pos, made) VALUES (?, 'repo', ?, 'lib', (SELECT COALESCE(MAX(pos), 0) + 1 FROM matters), 1)",
                rusqlite::params![lib, root],
            )?;
            Ok(())
        })
        .unwrap();
    assert_eq!(m.roots.of(&format!("{repo}/src")), m.roots.of(&repo));
    let a = show(
        103.0,
        "agent-1",
        json!({"url": "http://127.0.0.1:8790/", "name": "lib docs", "cwd": format!("{repo}/src")}),
    )
    .unwrap();
    let b = show(
        104.0,
        "agent-1",
        json!({"url": "http://localhost:5173/", "cwd": repo}),
    )
    .unwrap();
    assert_eq!(
        [(&a["matter"], &a["name"]), (&b["matter"], &b["name"])],
        [(&json!(lib), &json!("lib docs")), (&json!(lib), &json!(""))]
    );
    // (… then where the session's last words went; and with nothing to say whose it is, it is shown all the same, kept
    // nowhere)
    d.book
        .tx(|c| {
            c.execute("INSERT INTO went (kept, seg, n, matter, how, at) VALUES ('k-1', 1, 1, ?, 'steps', 5)", [&t.other])?;
            Ok(())
        })
        .unwrap();
    let count = || {
        [t.mid.as_str(), t.other.as_str(), lib.as_str()]
            .iter()
            .map(|x| pages(x).len())
            .sum::<usize>()
    };
    let before = count();
    let ev = show(
        105.0,
        "agent-1",
        json!({"url": "http://10.0.0.7:9000/x", "name": "staging"}),
    )
    .unwrap();
    let far = show(
        106.0,
        "agent-1",
        json!({"url": "https://docs.example/guide", "name": "guide"}),
    )
    .unwrap();
    let lone = show(
        107.0,
        "agent-9",
        json!({"url": "https://elsewhere.example/x"}),
    )
    .unwrap();
    assert_eq!(
        (
            (&ev["matter"], &ev["near"]),
            (&far["matter"], &far["near"]),
            (&lone["matter"], &lone["near"], &lone["title"]),
            count() - before
        ),
        (
            (&json!(t.other), &json!(true)),
            (&json!(t.other), &json!(false)),
            (&json!(""), &json!(false), &json!("")),
            2
        )
    );
    // (out on the web: kept as a page that waits for the person's word; near: not)
    let asks: Vec<(Value, Value)> = m.product(&t.other).unwrap().unwrap()["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["name"].clone(), p["ask"].clone()))
        .collect();
    assert_eq!(
        asks,
        vec![
            (json!("staging"), json!(false)),
            (json!("guide"), json!(true))
        ]
    );
    // (what the person gave a matter, a session does not change: their page keeps its address and its name, and a page
    // shown under their name lies beside it)
    let mine = d.add("Mine");
    m.product_set(
        &mine,
        &json!("http://127.0.0.1:6001/"),
        &json!("home"),
        None,
        "",
        Some(1.0),
        false,
    )
    .unwrap();
    m.product_set(
        &mine,
        &json!("http://127.0.0.1:6002/"),
        &json!(""),
        None,
        "",
        Some(2.0),
        false,
    )
    .unwrap();
    let evs: Vec<(Value, Value)> = [
        ("http://127.0.0.1:6009/", "home"),
        ("http://127.0.0.1:6001/", "renamed"),
        ("http://127.0.0.1:6002/", "second"),
    ]
    .iter()
    .enumerate()
    .map(|(i, (u, n))| {
        let e = show(
            110.0 + i as f64,
            "agent-1",
            json!({"url": u, "name": n, "for": "mine"}),
        )
        .unwrap();
        (e["matter"].clone(), e["name"].clone())
    })
    .collect();
    assert_eq!(
        (evs, pages(&mine)),
        (
            vec![
                (json!(mine), json!("home 2")),
                (json!(mine), json!("home")),
                (json!(mine), json!("second"))
            ],
            vec![
                (json!("home"), json!("http://127.0.0.1:6001/"), json!("")),
                (json!("second"), json!("http://127.0.0.1:6002/"), json!("")),
                (
                    json!("home 2"),
                    json!("http://127.0.0.1:6009/"),
                    json!("agent-1")
                )
            ]
        )
    );
    // (a matter the person put away is nobody's to show a page in: not by its name, not by an address it has)
    m.set(&mine, None, Some(true), None, None).unwrap();
    let away = [
        show(120.0, "agent-9", json!({"url": "http://127.0.0.1:6001/x"})).unwrap()["matter"]
            .clone(),
        show(
            121.0,
            "agent-9",
            json!({"url": "http://127.0.0.1:6050/", "for": "mine"}),
        )
        .unwrap()["matter"]
            .clone(),
    ];
    assert_eq!(away, [json!(""), json!("")]);
    assert_eq!(pages(&mine).len(), 3);
    m.set(&mine, None, Some(false), None, None).unwrap();
    // (two at one moment: each at a moment of its own, by which the page tells the seen from the new)
    let a = show(130.0, "agent-1", json!({"url": "http://127.0.0.1:6100/"})).unwrap();
    let b = show(130.0, "agent-1", json!({"url": "http://127.0.0.1:6101/"})).unwrap();
    let (at_a, at_b) = (a["at"].as_f64().unwrap(), b["at"].as_f64().unwrap());
    assert_eq!((at_a, at_b > at_a, at_b - at_a < 1.0), (130.0, true, true));
    // (what cannot be written is left out of what is noted: the desk is told of it in text that can always be sent)
    ss.lock().unwrap().insert(
        "bad\x00".into(),
        json!({"id": "x", "title": "ti\u{7}tle", "cwd": 7}),
    );
    let ev = d
        .d
        .show_page(&obj(json!({"from": "bad\x00\u{1}", "url": "http://127.0.0.1:6200/", "name": "ok", "for": 9, "cwd": ["x"]})), Some(&ss.lock().unwrap().clone()), Some(140.0))
        .unwrap()
        .unwrap();
    assert_eq!(
        (&ev["from"], &ev["title"], &ev["matter"]),
        (&json!("bad"), &json!(""), &json!(""))
    );
    ss.lock().unwrap().insert(
        "bad".into(),
        json!({"id": "x", "title": "ti\u{7}tle", "cwd": 7}),
    );
    let ev =
        d.d.show_page(
            &obj(json!({"from": "bad", "url": "http://127.0.0.1:6201/"})),
            Some(&ss.lock().unwrap().clone()),
            Some(141.0),
        )
        .unwrap()
        .unwrap();
    assert_eq!(ev["title"], json!("title"));
    // (the desk is told afresh: what the part keeps is cleared by showing pages half a day later)
    let urls = [
        "http://127.0.0.1:8790/admin",
        "http://127.0.0.1:8790/",
        "http://localhost:5173/",
        "http://10.0.0.7:9000/x",
        "https://docs.example/guide",
        "https://elsewhere.example/x",
    ];
    let base = 100000.0;
    for (i, u) in urls.iter().enumerate() {
        show(
            base + i as f64,
            if u.contains("elsewhere") {
                "agent-9"
            } else {
                "agent-1"
            },
            json!({"url": u}),
        );
    }
    // (what is no address to show: not of the web, with a name and password in it, this deck itself by any name of it,
    // a name that is none, what is not text)
    let none = [
        (json!("javascript:alert(1)"), json!({})),
        (json!("file:///etc/passwd"), json!({})),
        (json!("http://u:p@x.example/"), json!({})),
        (json!("http://127.0.0.1:7788/#/desk"), json!({})),
        (json!("http://localhost:7788"), json!({})),
        (json!("http://localhost.:7788/"), json!({})),
        (json!("http://127.0.0.2:7788/"), json!({})),
        (json!("http://[::1]:7788/"), json!({})),
        (json!("http://x.example:99999/"), json!({})),
        (json!("HTTP://x.example/"), json!({})),
        (json!(7), json!({})),
        (Value::Null, json!({})),
        (json!("http://x.example/"), json!({"name": "n".repeat(41)})),
        (json!("http://x.example/"), json!({"name": 7})),
        (json!(""), json!({})),
        (
            json!(format!("http://x.example/{}", "a".repeat(2000))),
            json!({}),
        ),
    ];
    for (u, k) in none {
        let mut b = obj(k);
        b.insert("url".into(), u.clone());
        assert_eq!(show(base + 10.0, "agent-1", Value::Object(b)), None, "{u}");
    }
    // (what the desk is told: each address once, the latest last, no more than a dozen)
    let shows = d.d.shows_now();
    assert_eq!(
        (
            shows.iter().map(|e| s(&e["url"])).collect::<Vec<_>>(),
            shows
                .iter()
                .map(|e| e["at"].as_f64().unwrap())
                .collect::<Vec<_>>()
        ),
        (
            urls.map(String::from).to_vec(),
            (0..6).map(|i| base + i as f64).collect::<Vec<_>>()
        )
    );
    for i in 0..20 {
        show(
            base + 100.0 + i as f64,
            "agent-1",
            json!({"url": format!("http://127.0.0.1:{}/", 4000 + i)}),
        );
    }
    let shows = d.d.shows_now();
    let ids: std::collections::HashSet<String> = shows.iter().map(|e| s(&e["id"])).collect();
    assert_eq!(
        (shows.len(), s(&shows.last().unwrap()["url"]), ids.len()),
        (12, "http://127.0.0.1:4019/".to_string(), 12)
    );
    // (those of half a day ago are let go)
    show(
        base + 50000.0,
        "agent-1",
        json!({"url": "http://127.0.0.1:4019/"}),
    );
    assert_eq!(d.d.shows_now().len(), 1);
    // (which addresses are near: this machine and the network it stands in. Not what is out on the web, in whatever
    // way it is written, nor a name that only looks near)
    use sturnus_deck::api::Pages as _;
    let near = [
        "http://localhost:3000",
        "http://app.localhost/",
        "http://127.0.0.1:1",
        "http://[::1]:8080/",
        "http://192.168.1.4/",
        "http://100.64.3.2:8790/",
        "http://169.254.1.1/",
        "http://[::ffff:127.0.0.1]/",
        "http://[fd00::1]/",
        "https://example.com/",
        "http://8.8.8.8/",
        "http://[::ffff:8.8.8.8]/",
        "http://[2001:4860:4860::8888]/",
        "http://192.0.2.1/",
        "http://localhost.example.com/",
        "http://2130706433/",
        "http://[::1",
        "nonsense",
    ]
    .map(|u| d.pages.is_near(u));
    let mut want = [true; 18];
    want[9..].fill(false);
    assert_eq!(near, want);
}

#[test]
fn test_what_was_built_is_put_in_front_of_the_person_when_they_ask_to_see_it() {
    let _one = serial();
    let t = secretary("sec8");
    t.d.model.never();
    let say = |text: &str, f: Value| {
        let mut b = obj(f);
        b.insert("do".into(), json!("say"));
        b.insert("id".into(), json!(t.mid));
        b.insert("text".into(), json!(text));
        t.d.act(Value::Object(b))
    };
    // (asked for as people ask: at the bot's line, with the matter named)
    for text in [
        "那就打开The App界面吧",
        "打开the app页面，需要在这里打开",
        "打开 The App 界面",
    ] {
        let got = say(text, json!({"named": true}));
        let v = r(&got);
        assert_eq!(
            (
                got.0,
                s(&v["kind"]),
                s(&v["card"]),
                s(&v["matter"]),
                t.said().len()
            ),
            (true, "show".into(), "product".into(), t.mid.clone(), 0),
            "{text}"
        );
    }
    // (… and said to the matter itself, on its page or picked: with a verb, its own page; a bare word is still for its
    // agent)
    let v = r(&say("把界面打开", json!({})));
    assert_eq!(
        (&v["kind"], &v["card"], &v["matter"], t.said().len()),
        (&json!("show"), &json!("product"), &json!(t.mid), 0)
    );
    let (a, b) = (
        r(&say("界面", json!({}))),
        r(&say("打开界面看看报错", json!({}))),
    );
    let texts: Vec<String> = t.said().into_iter().map(|(_, x)| x).collect();
    assert_eq!(
        (a, b, texts),
        (
            went("k-live"),
            went("k-live"),
            vec!["界面".to_string(), "打开界面看看报错".to_string()]
        )
    );
    let typed = t.said().len();
    // (asked to open something that is no page's name by the rule: read by the bot before it is typed into a session.
    // It may be the product by another word; it may be words for the agent after all, shown first; and when the
    // reading fails or says neither, they go on to the matter named, as they always did, and nothing is left lying)
    let reply = Arc::new(Mutex::new(String::new()));
    let rp = reply.clone();
    t.model(move |_, _| Ok(rp.lock().unwrap().clone()));
    *reply.lock().unwrap() = json!({"kind": "show", "card": "product", "matter": t.mid, "why": "its admin side is what was built"}).to_string();
    let v = r(&say("打开 The App 的管理端", json!({"named": true})));
    assert_eq!(
        (
            &v["kind"],
            &v["card"],
            &v["matter"],
            &v["page"],
            t.said().len() - typed,
            t.d.model.roles()
        ),
        (
            &json!("show"),
            &json!("product"),
            &json!(t.mid),
            &json!(""),
            0,
            vec!["summary".to_string()]
        )
    );
    *reply.lock().unwrap() = json!({"kind": "say", "matter": t.mid, "why": "an order"}).to_string();
    let v = r(&say("打开 The App 的调试开关", json!({"named": true})));
    assert_eq!(
        (
            &v["kind"],
            &v["matter"],
            py::truthy(&v["judged"]),
            t.said().len() - typed
        ),
        (&json!("say"), &json!(t.mid), true, 0)
    );
    let sent = r(&say(
        "打开 The App 的调试开关",
        json!({"judged": v["judged"]}),
    ));
    assert_eq!(
        (sent, t.said().last().cloned()),
        (
            went("k-live"),
            Some((t.mid.clone(), "打开 The App 的调试开关".to_string()))
        )
    );
    let typed = t.said().len();
    let (ideas, work) = (
        t.d.m.ideas(None, 200).unwrap().len(),
        t.d.m.asks(0.0, Some("work"), 100).unwrap().len(),
    );
    *reply.lock().unwrap() = json!({"kind": "idea", "matter": "", "why": "unclear"}).to_string();
    assert_eq!(
        (
            r(&say("打开 The App 的那个东西", json!({"named": true}))),
            t.said().last().cloned(),
            t.said().len() - typed
        ),
        (
            went("k-live"),
            Some((t.mid.clone(), "打开 The App 的那个东西".to_string())),
            1
        )
    );
    *reply.lock().unwrap() = "not json at all".into();
    assert_eq!(
        (
            r(&say("open The App thing", json!({"named": true}))),
            t.said().len() - typed
        ),
        (went("k-live"), 2)
    );
    t.model(|_, _| Err(py::raise("RuntimeError", "exit 1")));
    assert_eq!(
        (
            r(&say("显示 The App 的状态", json!({"named": true}))),
            t.said().len() - typed,
            t.d.m.ideas(None, 200).unwrap().len() - ideas,
            t.d.m.asks(0.0, Some("work"), 100).unwrap().len() - work
        ),
        (went("k-live"), 3, 0, 0)
    );
    // (words that do not begin by asking to see anything are never read first: as fast as before)
    t.d.model.never();
    assert_eq!(
        (
            r(&say("The App 的测试挂了，看看", json!({"named": true}))),
            r(&say(
                &format!("{} 打开 The App", "x".repeat(90)),
                json!({"named": true})
            ))
        ),
        (went("k-live"), went("k-live"))
    );
}

#[test]
fn test_a_card_called_up_costs_one_reading_and_sends_nothing() {
    let _one = serial();
    let t = secretary("sec9");
    t.reply(json!({"kind": "show", "card": "board", "matter": t.mid, "why": "wants to look"}));
    let got = t.tell("how do the parts of the app stand, as a picture");
    let v = r(&got);
    assert_eq!(
        (
            got.0,
            &v["kind"],
            &v["card"],
            &v["matter"],
            t.d.model.asked().len(),
            t.said().len()
        ),
        (true, &json!("show"), &json!("board"), &json!(t.mid), 1, 0)
    );
    // (the reading is told which cards there are)
    assert!(
        t.d.model.asked()[0]
            .1
            .contains("\"board\" (the parts by stage")
    );
    let shown: Vec<(Value, Value, Value)> =
        t.d.m
            .asks(0.0, Some("show"), 100)
            .unwrap()
            .iter()
            .map(|a| (a["kind"].clone(), a["state"].clone(), a["why"].clone()))
            .collect();
    assert_eq!(shown, vec![(json!("show"), json!("shown"), json!("board"))]);
    t.reply(json!({"kind": "show", "card": "review", "span": "week"}));
    let v = r(&t.tell("what did last week come to"));
    assert_eq!(
        (
            &v["kind"],
            &v["card"],
            &v["span"],
            &t.d.m.asks(0.0, Some("show"), 100).unwrap()[0]["why"]
        ),
        (
            &json!("show"),
            &json!("review"),
            &json!("week"),
            &json!("review:week")
        )
    );
    t.model(|role, _| {
        Ok(if role == "summary" {
            json!({"kind": "show", "card": "brief"})
        } else {
            json!({"answer": "x", "used": []})
        }
        .to_string())
    });
    // (which matter's? none named: answered from the record instead)
    let v = r(&t.tell("how does it stand"));
    assert_eq!(v["kind"], json!("ask"));
    t.d.wait(&s(&v["ask"]));
}

#[test]
fn test_what_a_model_is_not_given_to_read() {
    let _one = serial();
    let t = secretary("sec10");
    t.reply(json!({"kind": "say", "matter": t.mid, "why": "x"}));
    let long = format!("{}No: only keep it as a note.", "do this. ".repeat(500));
    let got = t.tell(&long);
    // (too long to be judged by its beginning: kept whole, no model asked)
    assert_eq!(
        (
            got.0,
            &r(&got)["kind"],
            t.d.model.asked().len(),
            &t.d.m.ideas(Some("open"), 200).unwrap()[0]["text"]
        ),
        (true, &json!("idea"), 0, &json!(long))
    );
    assert!(!t.d.act(json!({"do": "ask", "text": "x".repeat(4001)})).0);
    t.d.cfg(json!({"models": {"summary": {"source": "pi"}, "assist": {"source": "codex"}, "bot": {"source": "none"}}}));
    let got = t.tell("ship it");
    // (a model that comes with a shell is not given the person's words)
    assert_eq!(
        (
            got.0,
            &r(&got)["kind"],
            py::text(&r(&got)["msg"]).contains("Pi"),
            t.d.model.asked().len()
        ),
        (true, &json!("idea"), true, 0)
    );
    let got = t.d.act(json!({"do": "ask", "text": "what happened"}));
    let v = t.d.wait(&s(&r(&got)["ask"]));
    // (… nor the record)
    assert_eq!(
        (
            &v["state"],
            py::text(&v["answer"]).contains("Pi"),
            t.d.model.asked().len()
        ),
        (&json!("failed"), true, 0)
    );
}

#[test]
fn test_a_question_is_answered_in_the_background_and_anything_else_or_a_failed_reading_is_kept() {
    let _one = serial();
    let t = secretary("sec11");
    t.model(|role, _| {
        Ok(if role == "summary" {
            json!({"kind": "ask", "matter": "", "why": "about the record", "terms": ["nothing in here"], "days": 3})
        } else {
            json!({"answer": "It is done [S1].", "used": ["S1"]})
        }
        .to_string())
    });
    let got = t.tell("what was done yesterday");
    assert_eq!((got.0, &r(&got)["kind"]), (true, &json!("ask")));
    let aid = s(&r(&got)["ask"]);
    let v = t.d.wait(&aid);
    // (nothing in the record bears on it: said so, and no second call made)
    let answer = py::text(&v["answer"]);
    assert_eq!(
        (
            &v["state"],
            answer.contains("记录") || answer.contains("record"),
            &v["sources"],
            t.d.model.asked().len()
        ),
        (&json!("answered"), true, &json!([]), 1)
    );
    assert_eq!(
        (
            &v["next"]["do"],
            &v["next"]["state"],
            &v["next"]["prompt"],
            t.said().len()
        ),
        (
            &json!("start"),
            &json!("open"),
            &json!("what was done yesterday"),
            0
        )
    );
    // (… and it is listed as waiting on the person, not as answered; and that is not where it ends: a session can be
    // put to finding out, by the person's word)
    let today: Vec<(Value, Value)> = t
        .today()
        .iter()
        .map(|w| (w["ask"].clone(), w["st"].clone()))
        .collect();
    assert_eq!(today, vec![(json!(aid), json!("next"))]);
    assert_eq!(
        (
            t.d.act(json!({"do": "next", "ask": aid, "how": "go", "place": t.d.at("")}))
                .0,
            t.begun()
        ),
        (
            true,
            vec![(t.d.at(""), "what was done yesterday".to_string())]
        )
    );
    t.tasks(json!([{"id": "t-1", "scope": "p-x", "title": "Reports", "status": "done", "now": "merged yesterday", "at": sturnus_base::now(), "decisions": [], "sessions": []}]));
    let got =
        t.d.act(json!({"do": "ask", "text": "what was done yesterday"}));
    let v = t.d.wait(&s(&r(&got)["ask"]));
    let kinds: Vec<Value> = v["sources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["kind"].clone())
        .collect();
    let last = t.d.model.asked().last().unwrap().clone();
    assert_eq!(
        (&v["state"], &v["answer"], kinds, last.0.as_str()),
        (
            &json!("answered"),
            &json!("It is done [S1]."),
            vec![json!("task")],
            "assist"
        )
    );
    assert!(last.1.contains("merged yesterday"));
    t.model(|_, _| Err(py::raise("RuntimeError", "exit 1")));
    let got = t.tell("said while the model was down");
    // (never lost)
    assert_eq!(
        (
            got.0,
            &r(&got)["kind"],
            py::text(&r(&got)["msg"]).contains("exit 1"),
            &t.d.m.ideas(Some("open"), 200).unwrap()[0]["text"]
        ),
        (
            true,
            &json!("idea"),
            true,
            &json!("said while the model was down")
        )
    );
    let got = t.d.act(json!({"do": "ask", "text": "and now"}));
    assert_eq!(t.d.wait(&s(&r(&got)["ask"]))["state"], json!("failed"));
    assert_eq!([t.tell("").0, t.tell(&"x".repeat(20001)).0], [false, false]);
}

#[test]
fn test_words_that_fit_no_matter_are_worked_out_and_end_in_a_step_the_person_takes() {
    let _one = serial();
    let t = secretary("sec12");
    t.tasks(json!([{"id": "t-1", "scope": "p-x", "title": "Reports", "status": "doing", "now": "a page of what was said", "at": sturnus_base::now(), "decisions": [], "sessions": []}]));
    let nx = json!({"do": "start", "matter": t.mid, "prompt": "Add a first page of everything said, as the reports do.", "why": "new work"});
    let n2 = nx.clone();
    t.model(move |role, _| {
        Ok(if role == "summary" {
            json!({"kind": "idea", "matter": "", "why": "fits none", "terms": ["Reports"]})
        } else {
            json!({"answer": "It bears on the reports [S1].", "used": ["S1"], "next": n2})
        }
        .to_string())
    });
    let got = t.tell("a first page of everything said");
    // (not put away as a thought and left)
    assert_eq!(
        (
            got.0,
            &r(&got)["kind"],
            t.d.m.ideas(Some("open"), 200).unwrap().len()
        ),
        (true, &json!("work"), 0)
    );
    let aid = s(&r(&got)["ask"]);
    let v = t.d.wait(&aid);
    let kinds: Vec<Value> = v["sources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["kind"].clone())
        .collect();
    let mut want = obj(nx.clone());
    want.insert("state".into(), json!("open"));
    want.insert("idea".into(), json!(""));
    assert_eq!(
        (&v["state"], &v["answer"], kinds, &v["next"]),
        (
            &json!("answered"),
            &json!("It bears on the reports [S1]."),
            vec![json!("task")],
            &Value::Object(want)
        )
    );
    // (worked out from the record and the matters; nothing begun by a model's word)
    let last = t.d.model.asked().last().unwrap().clone();
    assert_eq!(
        (
            last.0.as_str(),
            last.1.contains("a page of what was said"),
            last.1.contains(&format!("{} | The App", t.mid)),
            t.said().len(),
            t.begun().len()
        ),
        ("assist", true, true, 0, 0)
    );
    let today = || -> Vec<(Value, Value)> {
        t.today()
            .iter()
            .map(|w| (py::or(&w["work"], w["idea"].clone()), w["st"].clone()))
            .collect()
    };
    assert_eq!(today(), vec![(json!(aid), json!("next"))]);
    // (the step taken: the words, made whole, go to the matter's session; once)
    let took: Vec<sturnus_deck::api::Done> = (0..2)
        .map(|_| t.d.act(json!({"do": "next", "ask": aid, "how": "go"})))
        .collect();
    assert_eq!(
        ([took[0].0, took[1].0], t.said(), &r(&took[0])["kept"]),
        (
            [true, false],
            vec![(t.mid.clone(), s(&nx["prompt"]))],
            &json!("k-live")
        )
    );
    let got = t.ask(&aid)["next"].clone();
    assert_eq!(
        (
            &got["state"],
            &got["do"],
            &got["kept"],
            &got["session"],
            &got["how"],
            today()
        ),
        (
            &json!("done"),
            &json!("say"),
            &json!("k-live"),
            &json!("s"),
            &json!("type"),
            vec![(json!(aid), json!("handed"))]
        )
    );
    // (handed on: not kept or dropped after that, nor sent again)
    let again: Vec<bool> = ["keep", "drop", "go", "what"]
        .iter()
        .map(|h| t.d.act(json!({"do": "next", "ask": aid, "how": h})).0)
        .collect();
    assert_eq!(again, [false; 4]);
}

#[test]
fn test_what_was_found_is_seen_while_it_is_read_and_a_page_is_named_only_from_the_record() {
    let _one = serial();
    let t = secretary("sec13");
    let now = sturnus_base::now();
    t.tasks(json!([
        {"id": "t-1", "scope": "p-x", "title": "Proxy", "status": "doing", "now": "the demo runs at http://127.0.0.1:22090/ once started", "at": now, "decisions": [], "sessions": []},
        {"id": "t-2", "scope": "p-x", "title": "Proxy docs", "status": "done", "now": "written", "at": now, "decisions": [], "sessions": []}
    ]));
    let (seen, m, mid) = (Arc::new(Mutex::new(vec![])), t.d.m.clone(), t.mid.clone());
    let sn = seen.clone();
    t.model(move |role, _| {
        if role == "summary" {
            return Ok(json!({"kind": "idea", "matter": "", "why": "", "terms": ["Proxy"]}).to_string());
        }
        // (as the page would read it while the model is still reading)
        let aid = m.asks(0.0, Some("work"), 100).unwrap()[0]["id"].as_str().unwrap().to_string();
        sn.lock().unwrap().push(m.ask(&aid).unwrap().unwrap());
        Ok(json!({"answer": "It runs there [S1].", "used": ["S1"], "next": {"do": "start", "matter": mid, "prompt": "Start it."},
                  "blocks": [{"kind": "page", "title": "its interface", "url": "http://127.0.0.1:22090/"}, {"kind": "page", "url": "http://127.0.0.1:1/"},
                             {"kind": "page", "url": "https://made.up.example/"}]})
        .to_string())
    });
    let got = t.tell("start the proxy and show me its interface");
    let aid = s(&r(&got)["ask"]);
    let v = t.d.wait(&aid);
    let ids = |x: &Value| -> Vec<Value> {
        x.as_array()
            .unwrap()
            .iter()
            .map(|y| y["id"].clone())
            .collect()
    };
    let first = seen.lock().unwrap()[0].clone();
    assert_eq!(
        (ids(&first["found"]), &first["state"], &first["sources"]),
        (
            vec![json!("S1"), json!("S2")],
            &json!("answering"),
            &json!([])
        )
    );
    // (what was read stays beside what was used; an address the record does not hold is not a page to open)
    assert_eq!(
        (ids(&v["found"]), ids(&v["sources"]), &v["blocks"]),
        (
            vec![json!("S1"), json!("S2")],
            vec![json!("S1")],
            &json!([{"kind": "page", "title": "its interface", "url": "http://127.0.0.1:22090/"}])
        )
    );
    // (once answered, what was found is what it was)
    assert!(!t.d.m.ask_found(&aid, &[json!({"id": "S9"})]).unwrap());
    let read = |bs: Value, text: Option<&str>| -> Vec<Value> {
        Matters::blocks_read(&bs, &Default::default(), text)
            .iter()
            .map(|b| b["url"].clone())
            .collect()
    };
    let bad: Vec<Value> = [
        json!("javascript:alert(1)"),
        json!("http://a.example/x y"),
        json!("ftp://a.example/"),
        json!(7),
        json!(format!("http://{}", "a".repeat(2100))),
        json!("http://a.example/x"),
    ]
    .into_iter()
    .map(|u| json!({"kind": "page", "url": u}))
    .collect();
    assert_eq!(
        (
            read(json!(bad), None),
            read(
                json!([{"kind": "page", "url": "http://a.example/x"}]),
                Some("see http://b.example/")
            )
        ),
        (vec![json!("http://a.example/x")], vec![])
    );
    let text = "It runs at http://127.0.0.1:1234/app. See (http://b.example/docs), or https://c.example/go?to=http://d.example/x，还有 http://e.example/页。";
    let got: Vec<Vec<Value>> = [
        "http://127.0.0.1:1234/app",
        "http://127.0.0.1:1234/",
        "http://127.0.0.1:1234/app.",
        "http://b.example/docs",
        "http://b.example/docs)",
        "http://d.example/x",
        "https://c.example/go?to=http://d.example/x",
        "http://e.example/页",
    ]
    .iter()
    .map(|u| read(json!([{"kind": "page", "url": u}]), Some(text)))
    .collect();
    // (not a part of a longer one, not one named inside another, not with the sentence's full stop)
    assert_eq!(
        got,
        vec![
            vec![json!("http://127.0.0.1:1234/app")],
            vec![],
            vec![],
            vec![json!("http://b.example/docs")],
            vec![],
            vec![],
            vec![json!("https://c.example/go?to=http://d.example/x")],
            vec![json!("http://e.example/页")]
        ]
    );
}

#[test]
fn test_the_step_can_be_kept_dropped_changed_or_begun_in_a_folder() {
    let _one = serial();
    let t = secretary("sec14");
    let nx = Arc::new(Mutex::new(json!({})));
    let n2 = nx.clone();
    t.model(move |role, _| {
        Ok(if role == "summary" {
            json!({"kind": "idea", "matter": "", "why": ""})
        } else {
            json!({"answer": "Nothing in the record bears on it.", "next": n2.lock().unwrap().clone()})
        }
        .to_string())
    });
    let tell = |text: &str| t.d.wait(&s(&r(&t.tell(text))["ask"]));
    let today = || -> Vec<(Value, Value)> {
        let mut v: Vec<(Value, Value)> = t
            .today()
            .iter()
            .map(|w| (py::or(&w["work"], w["idea"].clone()), w["st"].clone()))
            .collect();
        v.sort_by_key(|(a, b)| (a.to_string(), b.to_string()));
        v
    };
    let next = |a: &Value| t.ask(&s(&a["id"]))["next"].clone();
    let go = |a: &Value, more: Value| {
        let mut b = obj(more);
        b.insert("do".into(), json!("next"));
        b.insert("ask".into(), a["id"].clone());
        b.insert("how".into(), json!("go"));
        t.d.act(Value::Object(b))
    };
    // (a thought, by the model's reading: among the ideas at once, with the matter it bears on, and one line for it,
    // not two)
    *nx.lock().unwrap() = json!({"do": "keep", "matter": t.other, "why": "a preference"});
    let a = tell("I like the quiet look better");
    let ideas: Vec<(bool, Value, Value)> =
        t.d.m
            .ideas(Some("open"), 200)
            .unwrap()
            .iter()
            .map(|i| {
                (
                    i["id"] == a["next"]["idea"],
                    i["matter"].clone(),
                    i["text"].clone(),
                )
            })
            .collect();
    assert_eq!(
        (&a["next"]["state"], &a["next"]["prompt"], ideas, today()),
        (
            &json!("kept"),
            &json!(""),
            vec![(true, json!(t.other), json!("I like the quiet look better"))],
            vec![(a["id"].clone(), json!("idea"))]
        )
    );
    // (… and still theirs to have done after all: in a folder of a workspace, with their own words when none were
    // written for it. A folder that is not there, or none of a workspace's: not)
    assert!(!go(&a, json!({"place": t.d.at("gone")})).0);
    assert_eq!(
        (
            go(&a, json!({"place": "/etc"})).0,
            &next(&a)["state"],
            t.begun().len()
        ),
        (false, &json!("kept"), 0)
    );
    let got = go(&a, json!({"place": t.d.at("")}));
    let n = next(&a);
    assert_eq!(
        (
            got.0,
            t.begun(),
            &n["state"],
            &n["do"],
            &n["kept"],
            &n["how"],
            &t.d.m.ideas(None, 200).unwrap()[0]["state"]
        ),
        (
            true,
            vec![(t.d.at(""), "I like the quiet look better".to_string())],
            &json!("done"),
            &json!("start"),
            &json!("k-new"),
            &json!("start"),
            &json!("used")
        )
    );
    // (a step to begin, with no matter named: not gone until a place is; then to another matter, in other words, by the
    // person's say)
    *nx.lock().unwrap() =
        json!({"do": "start", "matter": "m-nowhere", "prompt": "Look into the cache."});
    let b = tell("the cache again");
    assert_eq!(
        (
            &b["next"]["matter"],
            go(&b, json!({})).0,
            &next(&b)["state"],
            t.said().len()
        ),
        (&json!(""), false, &json!("open"), 0)
    );
    let got = go(
        &b,
        json!({"matter": t.other, "text": "Look into the cache of the library."}),
    );
    assert_eq!(
        (got.0, t.said(), &next(&b)["matter"]),
        (
            true,
            vec![(
                t.other.clone(),
                "Look into the cache of the library.".to_string()
            )],
            &json!(t.other)
        )
    );
    // (kept by the person: a thought from then on; dropped: gone from what is open)
    *nx.lock().unwrap() = json!({"do": "start", "matter": "", "prompt": "x"});
    let (c, e) = (tell("maybe a dark look"), tell("never mind this"));
    let kept =
        t.d.act(json!({"do": "next", "ask": c["id"], "how": "keep"}))
            .0;
    let dropped =
        t.d.act(json!({"do": "next", "ask": e["id"], "how": "drop"}))
            .0;
    assert_eq!((kept, dropped), (true, true));
    let st = |id: &Value| today().into_iter().find(|(x, _)| x == id).map(|(_, s)| s);
    let open: Vec<Value> =
        t.d.m
            .ideas(Some("open"), 200)
            .unwrap()
            .iter()
            .map(|i| i["text"].clone())
            .collect();
    assert_eq!(
        (
            &next(&c)["state"],
            &next(&e)["state"],
            open,
            st(&c["id"]),
            st(&e["id"])
        ),
        (
            &json!("kept"),
            &json!("dropped"),
            vec![json!("maybe a dark look")],
            Some(json!("idea")),
            Some(json!("dropped"))
        )
    );
    // (sending that fails leaves the step open, to be taken again)
    *lock(&t.d.sessions.say) = Arc::new(|_| {
        Ok((
            false,
            json!({"msg": "stopped at a prompt", "kept": "k-live"}),
        ))
    });
    let f = tell("and this one");
    assert_eq!(
        (go(&f, json!({"matter": t.mid})).0, &next(&f)["state"]),
        (false, &json!("open"))
    );
}

#[test]
fn test_words_go_once_whatever_fails_after_and_only_into_a_folder_that_is_a_workspace_s() {
    let _one = serial();
    let t = secretary("sec15");
    let mid = t.mid.clone();
    t.model(move |role, _| {
        Ok(if role == "summary" {
            json!({"kind": "idea", "matter": "", "why": ""})
        } else {
            json!({"answer": "x", "next": {"do": "start", "matter": mid, "prompt": "Do it."}})
        }
        .to_string())
    });
    let tell = |text: &str| t.d.wait(&s(&r(&t.tell(text))["ask"]));
    let nx = |a: &Value| t.ask(&s(&a["id"]))["next"].clone();
    let go = |a: &Value, more: Value| {
        let mut b = obj(more);
        b.insert("do".into(), json!("next"));
        b.insert("ask".into(), a["id"].clone());
        b.insert("how".into(), json!("go"));
        t.d.d.matter_act(&b)
    };
    let dir = t.d.at("");
    // (begun in a folder: the words have gone, and the step says so. The Python's test also makes the session's title
    // unreadable after it began; a session begun so has no title to read here, as there)
    let a = tell("one");
    let first = go(&a, json!({"place": dir})).unwrap().0;
    assert_eq!(
        (
            first,
            &nx(&a)["state"],
            &nx(&a)["kept"],
            t.begun(),
            go(&a, json!({})).unwrap().0
        ),
        (
            true,
            &json!("done"),
            &json!("k-new"),
            vec![(dir.clone(), "Do it.".to_string())],
            false
        )
    );
    // (the sending itself failed in the middle: whether they went is not known. The step is theirs again and says so)
    let b = tell("two");
    *lock(&t.d.sessions.say) = Arc::new(|_| Err(py::raise("OSError", "the terminal went away")));
    let Err(e) = go(&b, json!({})) else {
        panic!("it went")
    };
    assert_eq!(sturnus_store::py::name_of(&e), "OSError");
    assert_eq!(
        (
            &nx(&b)["state"],
            nx(&b)["maybe"].as_f64().unwrap() > 0.0,
            t.said().len()
        ),
        (&json!("open"), true, 1)
    );
    // (what became of a step could not be written: it is not in hand for ever, and when taken again it says the words
    // may have gone)
    *lock(&t.d.sessions.say) = Arc::new(|_| Ok((true, json!({"how": "type"}))));
    let c = tell("three");
    let cid = s(&c["id"]);
    assert_eq!(
        (
            &t.d.m.next_take(&cid, Some(1000.0)).unwrap().unwrap()["state"],
            t.d.m.next_take(&cid, Some(1500.0)).unwrap(),
            &nx(&c)["state"]
        ),
        (&json!("open"), None, &json!("going"))
    );
    let again = t.d.m.next_take(&cid, Some(1700.0)).unwrap().unwrap();
    assert_eq!(
        (
            &again["state"],
            &again["maybe"],
            t.d.m
                .next_set(
                    &cid,
                    &again,
                    &json!({"state": "open", "maybe": again["maybe"]})
                )
                .unwrap()
        ),
        (&json!("open"), &json!(1000.0), true)
    );
    // (words the person emptied are not replaced by the ones they took out; words of their own are the ones that go)
    let e = tell("four");
    let blank = go(&e, json!({"text": "   "})).unwrap().0;
    let empty = go(&e, json!({"text": ""})).unwrap().0;
    let st = nx(&e)["state"].clone();
    let own = go(&e, json!({"text": " My own words. "})).unwrap().0;
    assert_eq!(
        (blank, empty, st, own, t.said().last().cloned()),
        (
            false,
            false,
            json!("open"),
            true,
            Some((t.mid.clone(), "My own words.".to_string()))
        )
    );
    // (a folder: one of a workspace's as the record has it now, named exactly, and there)
    let (f, begun) = (tell("five"), t.begun().len());
    let base = std::path::Path::new(&dir)
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    for place in [
        json!("/etc"),
        json!(format!("{dir}/")),
        json!(format!("{dir}/../{base}")),
        json!(format!("{dir}/gone")),
        json!(format!("{dir}/spaced ")),
        json!(format!("{dir}/spaced")),
        json!(format!(" {dir}")),
        json!(["x"]),
        json!(7),
    ] {
        // ('/etc' is in what the page was last told, and in no workspace)
        assert_eq!(
            (
                go(&f, json!({"place": place})).unwrap().0,
                &nx(&f)["state"],
                t.begun().len()
            ),
            (false, &json!("open"), begun),
            "{place}"
        );
    }
    // (a workspace put away a moment ago: its folders are not offered any more, whatever the page still shows)
    t.d.book
        .space_set(&t.space, None, None, Some(true))
        .unwrap();
    assert_eq!(
        (go(&f, json!({"place": dir})).unwrap().0, t.begun().len()),
        (false, begun)
    );
    t.d.book
        .space_set(&t.space, None, None, Some(false))
        .unwrap();
    assert_eq!(
        (
            go(&f, json!({"place": dir})).unwrap().0,
            t.begun().last().cloned()
        ),
        (true, Some((dir.clone(), "Do it.".to_string())))
    );
    // (the thought a step is kept as is one thought: dropped, then kept again, it is open again; used elsewhere, the
    // sentence stands as used)
    let mid = t.mid.clone();
    t.model(move |role, _| {
        Ok(if role == "summary" {
            json!({"kind": "idea", "matter": "", "why": ""})
        } else {
            json!({"answer": "x", "next": {"do": "keep", "matter": mid}})
        }
        .to_string())
    });
    let g = tell("a thought");
    let iid = s(&nx(&g)["idea"]);
    let state = || {
        t.d.m
            .ideas(None, 200)
            .unwrap()
            .into_iter()
            .find(|i| i["id"] == iid.as_str())
            .unwrap()["state"]
            .clone()
    };
    let st = || {
        t.today()
            .into_iter()
            .find(|w| w["work"] == g["id"])
            .unwrap()["st"]
            .clone()
    };
    t.d.act(json!({"do": "next", "ask": g["id"], "how": "drop"}));
    let dropped = (state(), st());
    t.d.act(json!({"do": "next", "ask": g["id"], "how": "keep"}));
    assert_eq!(
        (
            dropped,
            state(),
            st(),
            nx(&g)["idea"] == iid.as_str(),
            t.d.m.ideas(None, 200).unwrap().len()
        ),
        (
            (json!("dropped"), json!("dropped")),
            json!("open"),
            json!("idea"),
            true,
            1
        )
    );
    t.d.m
        .idea_set(&iid, Some("used"), None, Some("became a part"))
        .unwrap();
    assert_eq!(st(), json!("used"));
}

#[test]
fn test_what_is_not_worked_out_still_has_its_step_and_sent_words_say_where_they_went() {
    let _one = serial();
    let t = secretary("sec16");
    let mid = t.mid.clone();
    t.model(move |role, _| {
        if role == "summary" {
            return Ok(json!({"kind": "idea", "matter": mid, "why": ""}).to_string());
        }
        Err(py::raise("RuntimeError", "exit 1"))
    });
    let got = t.tell("tidy the settings page");
    let aid = s(&r(&got)["ask"]);
    let v = t.d.wait(&aid);
    assert_eq!(
        (
            &v["state"],
            py::text(&v["answer"]).contains("exit 1"),
            &v["next"]
        ),
        (
            &json!("failed"),
            true,
            &json!({"do": "start", "matter": t.mid, "prompt": "tidy the settings page", "why": "", "state": "open", "idea": ""})
        )
    );
    assert_eq!(
        (
            t.d.act(json!({"do": "next", "ask": aid, "how": "go"})).0,
            t.said()
        ),
        (
            true,
            vec![(t.mid.clone(), "tidy the settings page".to_string())]
        )
    );
    // (the deck stopped while words were being worked out, or with a step in hand: neither is where they end)
    let m = &t.d.m;
    let a = m
        .ask_add(
            "worked on when it stopped",
            "work",
            &t.mid,
            "",
            "answering",
            Some(10.0),
            None,
        )
        .unwrap();
    let b = m
        .ask_add(
            "in hand when it stopped",
            "work",
            "",
            "",
            "answering",
            Some(11.0),
            None,
        )
        .unwrap();
    let step = m.next_of(&json!({"do": "start", "prompt": "p"}), "t", "", None);
    m.ask_set(
        &b,
        "answered",
        None,
        Some("x"),
        Some(&json!([])),
        &["answering"],
        None,
        None,
        Some(&step),
    )
    .unwrap();
    assert_eq!(
        m.next_take(&b, None).unwrap().unwrap()["state"],
        json!("open")
    );
    m.settle().unwrap();
    let (av, bv) = (t.ask(&a), t.ask(&b));
    assert_eq!(
        (
            &av["state"],
            &av["next"]["do"],
            &av["next"]["matter"],
            &av["next"]["prompt"],
            &bv["next"]["state"]
        ),
        (
            &json!("failed"),
            &json!("start"),
            &json!(t.mid),
            &json!("worked on when it stopped"),
            &json!("open")
        )
    );
    // (… and whether the words in hand went before it stopped is not known: the step says so, and they do not go again
    // unknown to the person)
    assert_eq!(
        (
            bv["next"]["maybe"].as_f64().unwrap() > 0.0,
            av["next"].get("maybe").is_some()
        ),
        (true, false)
    );
    // (words read as being for a matter, once sent: the session they went to is kept with them)
    t.reply(json!({"kind": "say", "matter": t.mid, "why": "x"}));
    *lock(&t.d.sessions.say) = Arc::new(|_| Ok((true, json!({"how": "start"}))));
    let jid = s(&r(&t.tell("go on with it"))["judged"]);
    assert_eq!(t.ask(&jid)["went"], json!({}));
    t.d.act(json!({"do": "say", "id": t.mid, "text": "go on with it", "judged": jid}));
    let w = t.ask(&jid)["went"].clone();
    assert_eq!(
        (
            &w["kept"],
            &w["session"],
            &w["how"],
            w["at"].as_f64().unwrap() > 0.0,
            &m.asks(0.0, Some("say"), 100).unwrap()[0]["went"]["kept"]
        ),
        (
            &json!("k-live"),
            &json!("s"),
            &json!("start"),
            true,
            &json!("k-live")
        )
    );
}

// ---------- BotLooksFirst: what was said at the line, read by the bot after it looked things up ----------
//
// (the bot's own look-ups, its jobs and the pages it serves are its part's, brief 22: here it is a stand-in of
// `api::Bot` that plays its part by a script, and what is tested is what the matters' part does with what it says)

/// The Python's `BotLooksFirst.setUp`: a game and a workbench, each a repository with a README and a page built in
/// `dist` (the game's); the bot set to an agent that plays its part by a script; the summary model one that may read.
struct Looks {
    d: Deck,
    gid: String,
    bid: String,
}

fn looks(tag: &str) -> Looks {
    let d = Deck::new(
        tag,
        json!({"models": {"bot": {"source": "scripted"}, "summary": {"source": "claude"}, "assist": {"source": "pi"}}}),
    );
    let readme = [
        (
            "touhu",
            "# 一壶千年（工作标题）\n\n![shot](a.png)\n\n投壶：把箭投进壶里。HTML + Three.js 的网页游戏。\n\n## 怎么玩\n",
        ),
        (
            "game-workbench",
            "# Game workbench\n\nA place to try games and publish them. Runs at http://localhost:5180 when started.\n",
        ),
    ];
    let mut ids = vec![];
    for (i, (name, text)) in readme.iter().enumerate() {
        let repo = d.at(name);
        std::fs::create_dir_all(format!("{repo}/dist")).unwrap();
        std::fs::write(format!("{repo}/README.md"), text).unwrap();
        std::fs::write(format!("{repo}/package.json"), r#"{"name": "x"}"#).unwrap();
        let mid = Matters::mid("repo", &repo);
        d.book
            .tx(|c| {
                c.execute(
                    "INSERT INTO matters (id, kind, key, title, made, pos) VALUES (?, 'repo', ?, ?, ?, ?)",
                    rusqlite::params![mid, repo, name, sturnus_base::now() - 86400.0, i as i64 + 1],
                )?;
                Ok(())
            })
            .unwrap();
        ids.push(mid);
    }
    std::fs::write(
        d.at("touhu/dist/index.html"),
        "<!doctype html><title>一壶千年</title><canvas></canvas>",
    )
    .unwrap();
    lock(&d.wide.runners).push("scripted".into());
    d.model.set(|_, _| Ok(r#"{"kind": "idea"}"#.into()));
    d.with_bot();
    let (gid, bid) = (ids[0].clone(), ids[1].clone());
    Looks { d, gid, bid }
}

#[test]
fn test_the_game_is_found_by_its_working_title_and_its_built_page_opens_in_a_card() {
    let _one = serial();
    let t = looks("bot1");
    let gid = t.gid.clone();
    *lock(&t.d.bot.read) = Arc::new(move |_| {
        // (as the bot's part gives it: read by `judge_read`, which names the span)
        let j = json!({"kind": "show", "card": "product", "span": "day", "matter": gid, "url": "file:dist/index.html", "why": "一壶千年就是 touhu",
                       "note": "touhu 打包好的页面，在桌面的卡片里打开了"});
        Ok((
            obj(j),
            vec![
                json!({"tool": "matters", "args": {}}),
                json!({"tool": "pages", "args": {"id": gid}}),
            ],
        ))
    });
    *lock(&t.d.bot.take) = Some("打包的页面（dist/index.html）".into());
    let got =
        t.d.act(json!({"do": "tell", "text": "在控制台打开新做的一壶千年的游戏"}));
    let v = r(&got);
    assert!(got.0);
    assert_eq!(
        (&v["kind"], &v["card"], &v["matter"], &v["note"], &v["page"]),
        (
            &json!("show"),
            &json!("product"),
            &json!(t.gid),
            &json!("touhu 打包好的页面，在桌面的卡片里打开了"),
            &json!("打包的页面（dist/index.html）")
        )
    );
    // (the address it found, kept among the matter's pages by the bot's own part)
    assert_eq!(
        lock(&t.d.bot.taken).clone(),
        vec![(t.gid.clone(), "file:dist/index.html".to_string())]
    );
    // (what it looked at, kept with the words it read)
    let a = t.d.m.asks(0.0, Some("show"), 100).unwrap()[0].clone();
    assert_eq!(
        a["looked"],
        json!({"steps": [{"tool": "matters", "arg": ""}, {"tool": "pages", "arg": t.gid}], "note": "touhu 打包好的页面，在桌面的卡片里打开了"})
    );
    // (no judging once: the bot read it)
    assert!(t.d.model.asked().is_empty());
    // (an address found that could not be kept: the page shown is none, and the person is told so)
    *lock(&t.d.bot.take) = None;
    let v = r(&t.d.act(json!({"do": "tell", "text": "再打开一次一壶千年"})));
    assert_eq!(
        (&v["page"], &v["note"]),
        (
            &json!(""),
            &json!(format!("{}file:dist/index.html", "找到的地址没能打开："))
        )
    );
}

#[test]
fn test_an_address_it_was_not_given_is_not_taken() {
    let _one = serial();
    let t = looks("bot2");
    for url in [
        "http://evil.example/",
        "file:../secret.txt",
        "file:dist/leak.txt",
    ] {
        let (m, gid) = (t.d.m.clone(), t.gid.clone());
        // (the bot's reading of what the agent said, as its part reads it: only what its look-ups offered is taken)
        *lock(&t.d.bot.read) = Arc::new(move |_| {
            let reply =
                json!({"kind": "show", "card": "product", "matter": gid, "url": url}).to_string();
            let ids: std::collections::HashSet<String> = [gid.clone()].into();
            let pages = m.pages_of(None).unwrap();
            Ok((
                obj(m.judge_read(&reply, &ids, Some(&pages), Some("- file:dist/index.html"))),
                vec![json!({"tool": "pages", "args": {"id": gid}})],
            ))
        });
        let got = t.d.act(json!({"do": "tell", "text": "打开一壶千年"}));
        let v = r(&got);
        assert!(got.0);
        assert_eq!(
            (&v["card"], &v["matter"], &v["page"]),
            (&json!("product"), &json!(t.gid), &json!("")),
            "{url}"
        );
        assert_eq!(
            t.d.m.product(&t.gid).unwrap().unwrap()["pages"],
            json!([]),
            "{url}"
        );
        assert!(lock(&t.d.bot.taken).is_empty());
    }
}

#[test]
fn test_when_the_agent_fails_it_is_judged_once_as_before() {
    let _one = serial();
    let t = looks("bot3");
    *lock(&t.d.bot.read) = Arc::new(|_| Err(py::raise("RuntimeError", "Not logged in")));
    let got = t.d.act(json!({"do": "tell", "text": "maybe a dark mode"}));
    assert!(got.0);
    assert_eq!(t.d.model.roles(), ["summary"]);
    let notes = lock(&t.d.sessions.notes).clone();
    assert!(notes[0].0.contains("Not logged in"));
    assert!(!notes[0].1);
}

#[test]
fn test_where_a_product_can_be_seen_is_found_with_no_model() {
    let _one = serial();
    let t = looks("bot4");
    t.d.model.never();
    // (what the bot's part finds is given as it is; one of those taken: kept among the matter's pages by it)
    *lock(&t.d.bot.found) = vec![obj(
        json!({"url": "file:dist/index.html", "what": "1 KB", "kind": "built"}),
    )];
    let got = t.d.act(json!({"do": "product_find", "id": t.gid}));
    assert_eq!(
        said(&got),
        json!([true, {"found": [{"url": "file:dist/index.html", "what": "1 KB", "kind": "built"}]}])
    );
    *lock(&t.d.bot.take) = Some("打包的页面（dist/index.html）".into());
    // (only a place it found: not one it did not)
    let got =
        t.d.act(json!({"do": "product_take", "id": t.gid, "url": "file:dist/leak.txt"}));
    assert_eq!((got.0, lock(&t.d.bot.taken).len()), (false, 0));
    let got =
        t.d.act(json!({"do": "product_take", "id": t.gid, "url": "file:dist/index.html"}));
    assert_eq!(
        said(&got),
        json!([true, {"page": "打包的页面（dist/index.html）"}])
    );
    // (found, but it could not be kept now)
    *lock(&t.d.bot.take) = None;
    let got =
        t.d.act(json!({"do": "product_take", "id": t.bid, "url": "file:dist/index.html"}));
    assert!(!got.0);
}

/// An address typed into a matter's card on the desk, or on its product's own page, over what the deck answers here
/// (`product_page.js`): it is there, and the keyboard with it, whatever comes meanwhile (what a search found, a page a
/// session gave the matter, a reading of before); a press on 「打开」 is not lost to a drawing; one refused can be put
/// right; and the address that was kept is the one shown.
#[test]
fn an_address_being_typed_is_there_whatever_comes_meanwhile() {
    let _one = serial();
    let t = looks("bot6");
    let id = t.gid.as_str();
    // (an action's answer as the page is given it)
    let act = |b: Value| {
        let mut j = json!({"msg": ""});
        match said(&t.d.act(b)).as_array().unwrap().as_slice() {
            [ok, Value::Object(o)] => {
                j.as_object_mut().unwrap().extend(o.clone());
                j["ok"] = ok.clone();
            }
            [ok, msg] => j = json!({"ok": ok, "msg": msg}),
            _ => unreachable!(),
        }
        j
    };
    let is = || t.d.m.product(id).unwrap().unwrap();
    let none = is();
    *lock(&t.d.bot.found) = vec![obj(
        json!({"url": "http://127.0.0.1:5180/", "what": "node", "kind": "running"}),
    )];
    let found = act(json!({"do": "product_find", "id": id}));
    let refused = act(json!({"do": "product", "id": id, "url": "nowhere"}));
    let kept = act(json!({"do": "product", "id": id, "url": "http://127.0.0.1:5181/"}));
    let has = is();
    let more =
        act(json!({"do": "product", "id": id, "url": "http://127.0.0.1:5182/", "name": "控制台"}));
    let two = is();
    let typed = "http://127.0.0.1:59";
    let set =
        act(json!({"do": "product", "id": id, "url": typed, "name": "控制台", "was": "控制台"}));
    let put = is();
    assert_eq!(
        [
            &found["ok"],
            &refused["ok"],
            &kept["ok"],
            &more["ok"],
            &set["ok"]
        ],
        [true, false, true, true, true].map(Value::Bool).each_ref()
    );
    let (first, second) = (has["url"].clone(), two["url"].clone());
    let input = json!({"none": none, "found": found, "refused": refused, "kept": kept, "has": has, "two": two, "put": put});
    let Some(d) = page::page("product_page.js", input) else {
        return;
    };
    assert_eq!(
        d,
        json!({
            "typing": [[true, "http://127", true], 0], "left": [[true, "http://127", false], 1],
            "held": [[true, first, false], 0], "sent": first, "shown": first,
            "later": [first, 0],
            "refused": [true, "nowhere", true],
            "given": [[true, "http://127", true], ""], "given_left": first,
            "page": first, "page_typing": [true, typed, true], "page_left": second,
            "page_anew": [false, typed, false], "page_keyboard": [true, 1, 2, typed], "page_sent": [typed, true, true],
            "page_put": [typed, typed],
            "brief": ["", 1, false, 1], "brief_in": [true, 0, true, 0],
        })
    );
}

#[test]
fn test_a_reading_names_a_matter_only_by_its_id_and_keeps_a_note() {
    let _one = serial();
    let t = looks("bot5");
    let ids: std::collections::HashSet<String> = [t.gid.clone()].into();
    let none = Default::default();
    // (a card that needs a matter, with none: answered instead)
    let j = t.d.m.judge_read(
        r#"{"kind": "show", "card": "product", "matter": "m-none", "url": "http://127.0.0.1:1/"}"#,
        &ids,
        Some(&none),
        Some("http://127.0.0.1:1/"),
    );
    assert_eq!((&j["kind"], &j["matter"]), (&json!("ask"), &json!("")));
    let j = t.d.m.judge_read(
        &format!(
            r#"{{"kind": "say", "matter": "{}", "note": "给 touhu 的"}}"#,
            t.gid
        ),
        &ids,
        Some(&none),
        Some(""),
    );
    assert_eq!(
        (&j["kind"], &j["matter"], &j["note"]),
        (&json!("say"), &json!(t.gid), &json!("给 touhu 的"))
    );
    // (a judging once has nothing to say to the person)
    let j = t.d.m.judge_read(
        r#"{"kind": "idea", "note": "x"}"#,
        &Default::default(),
        Some(&none),
        None,
    );
    assert!(j.get("note").is_none());
}

// ---------- what the Python's tests do not hold ----------

/// The bot's part not loaded (at the start, or while it reloads), with the role `bot` on an agent that can look: the
/// words are judged once, and the person is told the bot could not look first.
#[test]
fn without_the_bot_s_part_the_words_are_judged_once() {
    let _one = serial();
    let t = secretary("nobot");
    t.d.cfg(json!({"models": {"bot": {"source": "claude"}}}));
    t.reply(json!({"kind": "say", "matter": t.mid, "why": "x"}));
    let got = t.tell("ship it");
    assert_eq!(
        (got.0, &r(&got)["kind"], t.d.model.roles()),
        (true, &json!("say"), vec!["summary".to_string()])
    );
    let notes = lock(&t.d.sessions.notes).clone();
    assert_eq!(
        notes,
        vec![(
            "bot 没能先查再定，这次只判断了一次：the bot is not loaded".to_string(),
            false
        )]
    );
    // (where a product can be seen: nothing found, nothing taken)
    assert_eq!(
        said(&t.d.act(json!({"do": "product_find", "id": t.mid}))),
        json!([true, {"found": []}])
    );
    assert_eq!(
        said(&t.d.act(json!({"do": "product_take", "id": t.mid, "url": "http://127.0.0.1:1/"}))),
        json!([false, "这个地方现在打不开了：再找一次"])
    );
}

/// A page of this machine handed on, or no longer; and what is no address is no action.
#[test]
fn a_page_is_relayed_as_the_page_asked() {
    let _one = serial();
    let t = secretary("relay");
    let relayed = |b: Value| t.d.act(b);
    assert!(
        relayed(
            json!({"do": "relay", "url": "http://127.0.0.1:8790/", "from": "http://127.0.0.1:7788"})
        )
        .0
    );
    assert!(
        relayed(json!({"do": "relay", "url": "http://127.0.0.1:8790/", "on": false, "from": 7})).0
    );
    assert!(relayed(json!({"do": "relay", "url": "http://127.0.0.1:8790/", "on": 0})).0);
    assert_eq!(
        said(&relayed(json!({"do": "relay", "url": 7}))),
        json!([false, "不认识的操作"])
    );
    assert_eq!(
        lock(&t.d.pages.relayed).clone(),
        vec![
            (
                "http://127.0.0.1:8790/".to_string(),
                true,
                "http://127.0.0.1:7788".to_string()
            ),
            ("http://127.0.0.1:8790/".to_string(), false, String::new()),
            ("http://127.0.0.1:8790/".to_string(), true, String::new())
        ]
    );
}

/// Words that are no text are refused as the Python refuses them (its `.strip()`), and judged words that did not go are
/// judged words again.
#[test]
fn words_that_are_no_text_raise_as_the_python_s_do() {
    let _one = serial();
    let t = secretary("notext");
    let e =
        t.d.d
            .matter_act(&obj(json!({"do": "tell", "text": 5})))
            .err()
            .unwrap();
    assert_eq!(
        sturnus_deck::util::repr_of(&e),
        "AttributeError(\"'int' object has no attribute 'strip'\")"
    );
    t.reply(json!({"kind": "say", "matter": t.mid, "why": "x"}));
    let jid = s(&r(&t.tell("5"))["judged"]);
    let e =
        t.d.d
            .matter_act(&obj(
                json!({"do": "say", "id": t.mid, "text": 5, "judged": jid}),
            ))
            .err()
            .unwrap();
    assert_eq!(
        sturnus_deck::util::repr_of(&e),
        "AttributeError(\"'int' object has no attribute 'strip'\")"
    );
    assert_eq!(t.ask(&jid)["state"], json!("judged"));
    // (an unknown word, and one that is no text)
    assert_eq!(
        said(&t.d.act(json!({"do": "what"}))),
        json!([false, "不认识的操作"])
    );
    assert_eq!(
        said(&t.d.act(json!({"do": 7}))),
        json!([false, "不认识的操作"])
    );
}

/// The numbers in the words are written as the Python writes them (`{n:,}`), in both languages.
#[test]
fn the_limits_are_said_with_their_thousands() {
    let _one = serial();
    let t = secretary("limits");
    let long = "x".repeat(20001);
    assert_eq!(
        said(&t.tell(&long)),
        json!([
            false,
            "太长了（20,001 字，最多 20,000），没有保存。分成几条，或者放进文件里"
        ])
    );
    let en = sturnus_base::with_lang(Some(sturnus_base::Lang::En), || said(&t.tell(&long)));
    assert_eq!(
        en,
        json!([
            false,
            "Too long (20,001 characters, 20,000 at most): not kept. Split it, or put it in a file"
        ])
    );
    let q = "x".repeat(4001);
    assert_eq!(
        said(&t.d.act(json!({"do": "ask", "text": q}))),
        json!([false, "问题太长了（4,001 字，最多 4,000）"])
    );
    let v =
        r(&t.d.act(json!({"do": "note", "id": t.mid, "text": "y".repeat(2001)})));
    assert_eq!(v, json!("太长了（最多 2,000 字）"));
}

// ---------- the part as a plugin ----------

#[test]
fn the_plugin_answers_its_routes_and_its_action_and_goes_with_them() {
    use sturnus_deck::access::Access;
    use sturnus_deck::api;
    use sturnus_deck::matters::{Parts, plugin};
    use sturnus_deck::tailnet::NoTailnet;
    use sturnus_deck::web::{Answer, Req, Web};
    use sturnus_kernel::{Inject, plugin_fn};

    let _one = serial();
    let d = secretary("plugin");
    let mut env = p21::EnvGuard::new();
    for (k, v) in [
        ("HOME", "home"),
        ("CLAUDE_CONFIG_DIR", "home/.claude"),
        ("CODEX_HOME", "home/.codex"),
        ("STURNUS_CONF", "conf/config.json"),
        ("STURNUS_CACHE", "cache"),
        ("AMAIL_HOME", "mail"),
        ("STURNUS_TASKS", "tasks.db"),
    ] {
        env.set(k, d.d.at(v));
    }
    let page = d.d.dir.join("web");
    std::fs::create_dir_all(&page).unwrap();
    std::fs::write(page.join("index.html"), "<title>Sturnus</title>").unwrap();
    std::fs::write(page.join("login.html"), "<title>sign in</title>").unwrap();
    let web = Arc::new(Web::new(
        Arc::new(Access::open(&d.d.dir.join("access.json")).unwrap()),
        Arc::new(NoTailnet),
        page,
    ));
    let cookie = format!(
        "deck={}",
        web.access.login(&web.access.token(), "browser").0.unwrap()
    );
    *lock(&d.d.wide.probe_answer) = obj(json!({"ok": false, "why": "cert"}));
    *lock(&d.d.pages.way) = obj(json!({"relay": "can"}));
    let (mid, wide) = (d.mid.clone(), d.d.wide.world());
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .unwrap();
    rt.block_on(sturnus_kernel::run(|root| async move {
        let ask = |method: &str, path: &str, body: Option<Value>, etag: Option<&str>| -> Answer {
            let mut h = vec![
                ("Host", "127.0.0.1:7788"),
                ("Cookie", cookie.as_str()),
                ("X-Deck", "1"),
            ];
            if let Some(e) = etag {
                h.push(("If-None-Match", e));
            }
            let mut req = Req::new(method, path, "127.0.0.1", &h);
            req.body = body.map(|b| b.to_string().into_bytes()).unwrap_or_default();
            web.handle(&req)
        };
        let get = |path: &str| {
            let a = ask("GET", path, None, None);
            (
                a.status,
                serde_json::from_slice::<Value>(&a.body).unwrap_or(Value::Null),
            )
        };
        let post = |b: Value| {
            let a = ask("POST", "/api/matter", Some(b), None);
            serde_json::from_slice::<Value>(&a.body).unwrap()
        };
        let (cfg, book, model, sessions, pages, tasks, kept, web_) = (
            d.d.cfg.clone(),
            d.d.book.clone(),
            d.d.model.clone(),
            d.d.sessions.clone(),
            d.d.pages.clone(),
            d.d.tasks.clone(),
            d.d.kept.clone(),
            web.clone(),
        );
        let below = plugin_fn("below", Inject::default(), move |ctx, _| {
            ctx.provide(api::CONFIG, cfg.clone())?;
            ctx.provide(api::STORE, book.clone())?;
            ctx.provide(api::WEB, web_.clone())?;
            ctx.provide(api::MODELS, Arc::new(model.clone() as Arc<dyn api::Model>))?;
            ctx.provide(
                api::SESSIONS,
                Arc::new(sessions.clone() as Arc<dyn api::Sessions>),
            )?;
            ctx.provide(api::PAGES, Arc::new(pages.clone() as Arc<dyn api::Pages>))?;
            ctx.provide(api::TASKS, Arc::new(tasks.clone() as Arc<dyn api::Tasks>))?;
            ctx.provide(api::KEPT, Arc::new(kept.clone() as Arc<dyn api::Kept>))?;
            Ok(())
        });
        root.plugin(&below, Value::Null)
            .unwrap()
            .settled()
            .await
            .unwrap();
        let here = p21::here("").to_string_lossy().into_owned();
        let part = plugin(Parts { world: wide, here });
        let fiber = root.plugin(&part, Value::Null).unwrap();
        fiber.settled().await.unwrap();
        let the = root.get::<Arc<dyn api::Matters>>(api::MATTERS).unwrap();
        assert_eq!(the.record().rows().unwrap().len(), 2);

        // (nobody signed in gets nothing)
        let bare = Req::new(
            "GET",
            "/api/desk",
            "127.0.0.1",
            &[("Host", "127.0.0.1:7788")],
        );
        assert_eq!(web.handle(&bare).status, 401);
        // the desk, and "not changed" when nothing but its clock is new
        let a = ask("GET", "/api/desk", None, None);
        let desk: Value = serde_json::from_slice(&a.body).unwrap();
        assert_eq!(
            (
                a.status,
                desk["shows"].clone(),
                desk["teams"].clone(),
                desk["now"].is_number()
            ),
            (200, json!([]), json!([]), true)
        );
        let etag = a.header("ETag").unwrap().to_string();
        let again = ask("GET", "/api/desk", None, Some(&etag));
        assert_eq!(
            (again.status, again.header("X-Apart").is_some()),
            (304, true)
        );
        // a matter opened, a thread pulled further; none, and what is no path of these
        let (code, v) = get(&format!("/api/matter?id={mid}"));
        assert_eq!(
            (code, &v["id"], &v["title"]),
            (200, &json!(mid), &json!("The App"))
        );
        for path in [
            "/api/matter?id=m-none",
            "/api/desks",
            "/api/matter/turn?kept=x&seg=a&n=1",
            "/api/ask?id=a-none",
            "/api/matter/part?id=m-none&p=x",
        ] {
            assert_eq!(get(path), (404, json!({"error": "none"})), "{path}");
        }
        let (code, v) = get("/api/words?since=0&limit=5");
        let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(
            (code, keys),
            (
                200,
                vec![
                    "words", "shown", "ideas", "asks", "work", "unsaid", "matters"
                ]
            )
        );
        assert_eq!(
            v["matters"][0],
            json!({"id": mid, "title": "The App", "into": null, "hidden": false})
        );
        let (code, v) = get(&format!("/api/team?matter={mid}"));
        assert_eq!(
            (
                code,
                &v["teams"],
                &v["check"],
                v["workflows"].get("build").is_some()
            ),
            (200, &json!([]), &json!(""), true)
        );
        assert_eq!(get("/api/team?id=t-none"), (404, json!({"error": "none"})));
        assert_eq!(
            get("/api/team?matter=m-none"),
            (404, json!({"error": "none"}))
        );
        for path in [
            "/api/mem",
            "/api/model",
            &format!("/api/sync?id={mid}"),
            &format!("/api/product?id={mid}"),
        ] {
            assert_eq!(get(path).0, 200, "{path}");
        }
        // every workflow of every layer (情报 → 「工作流」): the path exactly, what the program ships among them
        let (code, v) = get("/api/flows");
        assert_eq!(
            (
                code,
                &v["groups"][0]["from"],
                v["groups"][0]["flows"].as_array().map(Vec::len)
            ),
            (200, &json!("shipped"), Some(2)),
            "{v}"
        );
        assert_eq!(get("/api/flowsx").0, 404);
        // (a page of here with a certificate of its own: asked again without the check, and said so; and the way the
        // deck has to it)
        let (code, v) = get(
            "/api/web?url=https%3A%2F%2F127.0.0.1%3A8443%2F&from=http%3A%2F%2F127.0.0.1%3A7788",
        );
        assert_eq!(
            (code, v),
            (
                200,
                json!({"ok": false, "why": "cert", "cert": "own", "relay": "can"})
            )
        );
        let probed = lock(&d.d.wide.probed).clone();
        assert_eq!(
            probed
                .iter()
                .map(|(u, o, v, owns)| (u.as_str(), o.as_str(), *v, owns.len()))
                .collect::<Vec<_>>(),
            vec![
                ("https://127.0.0.1:8443/", "http://127.0.0.1:7788", true, 2),
                ("https://127.0.0.1:8443/", "http://127.0.0.1:7788", false, 2)
            ]
        );
        // the action
        let v = post(json!({"do": "add", "title": "A third"}));
        assert_eq!(
            (&v["ok"], &v["msg"], v["matter"].is_string()),
            (&json!(true), &json!(""), true)
        );
        assert_eq!(
            post(json!({"do": "nonsense"})),
            json!({"ok": false, "msg": "不认识的操作"})
        );
        assert_eq!(
            post(json!({"do": "tell", "text": 5})),
            json!({"ok": false, "msg": "AttributeError(\"'int' object has no attribute 'strip'\")"})
        );
        // the bot, taken late: what it finds is had while it is loaded
        let found = d.d.bot.clone();
        *lock(&found.found) = vec![obj(
            json!({"url": "http://127.0.0.1:5180/", "what": "node", "kind": "running"}),
        )];
        assert_eq!(
            post(json!({"do": "product_find", "id": mid}))["found"],
            json!([])
        );
        let bot = plugin_fn("bot", Inject::new([api::MATTERS]), move |ctx, _| {
            ctx.provide(api::BOT, Arc::new(found.clone() as Arc<dyn api::Bot>))?;
            Ok(())
        });
        let bot = root.plugin(&bot, Value::Null).unwrap();
        bot.settled().await.unwrap();
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }
        assert_eq!(
            post(json!({"do": "product_find", "id": mid}))["found"][0]["url"],
            json!("http://127.0.0.1:5180/")
        );
        bot.dispose().await;
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }
        assert_eq!(
            post(json!({"do": "product_find", "id": mid}))["found"],
            json!([])
        );
        // an error of the record: 503, with its name and words
        d.d.book
            .tx(|c| {
                c.execute("DROP TABLE asks", [])?;
                Ok(())
            })
            .unwrap();
        assert_eq!(
            get("/api/ask?id=a-1"),
            (
                503,
                json!({"error": "OperationalError: no such table: asks"})
            )
        );
        // the part goes, and its routes and its action with it
        fiber.dispose().await;
        assert!(!root.has(api::MATTERS));
        assert_eq!(get("/api/desk").0, 404);
        assert_eq!(
            post(json!({"do": "add", "title": "X"})),
            json!({"ok": false, "msg": "不认识的操作 matter"})
        );
    }));
}

// ---------- Fixed in 0.45.1 (faults the port had kept from the Python) ----------

/// A page address in the record that `urlsplit` refuses (only a record changed by hand holds one) made every page a
/// session asked to have shown fail, ValueError, where the pages kept are looked through for one beside it. Such a
/// page is passed over.
#[test]
fn fixed_a_page_address_in_the_record_that_urlsplit_refuses_is_passed_over() {
    let _one = serial();
    let t = secretary("fix-show");
    let d = &t.d;
    d.cfg(json!({"port": 7788}));
    d.book
        .tx(|c| {
            c.execute(
                "INSERT INTO pages (matter, name, url, made, at) VALUES (?, 'odd', 'http://[::1', 1, 1)",
                [&t.other],
            )?;
            c.execute(
                "INSERT INTO pages (matter, name, url, made, at) VALUES (?, 'console', 'http://127.0.0.1:8790/', 2, 2)",
                [&t.mid],
            )?;
            Ok(())
        })
        .unwrap();
    let show = |now: f64, r: Value| d.d.show_page(&obj(r), None, Some(now));
    // (the page beside one kept, at the same host and port: that matter's, as before)
    let ev = show(
        100.0,
        json!({"from": "agent-1", "url": "http://127.0.0.1:8790/admin", "name": "admin"}),
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        (&ev["matter"], &ev["name"]),
        (&json!(t.mid), &json!("admin"))
    );
    // (with nothing beside it: shown all the same, as nobody's)
    let ev = show(
        101.0,
        json!({"from": "agent-1", "url": "http://127.0.0.1:6300/"}),
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        (&ev["matter"], &ev["url"]),
        (&json!(""), &json!("http://127.0.0.1:6300/"))
    );
    // (the odd page is left as it is: nothing of the record is changed by passing it over)
    let odd: Vec<String> = d
        .book
        .read(|c| {
            let mut s = c.prepare("SELECT url FROM pages WHERE name = 'odd'")?;
            let rows = s.query_map([], |r| r.get::<_, String>(0))?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
        .unwrap();
    assert_eq!(odd, ["http://[::1"]);
}

/// A bot's judging that names no span (the bot's part always gives one, through `judge_read`; a part in its place
/// need not) raised KeyError after the ask was written, so the words were noted as shown and nothing was shown. The
/// span is decided before anything is written: the usual one, a day, as `judge_read` gives it.
#[test]
fn fixed_a_judging_with_no_span_is_shown_for_a_day_and_written_once() {
    let _one = serial();
    let t = looks("fix-span");
    for (card, what) in [("board", "board"), ("review", "review:day")] {
        let gid = t.gid.clone();
        *lock(&t.d.bot.read) = Arc::new(move |_| {
            Ok((
                obj(json!({"kind": "show", "card": card, "matter": gid, "why": "asked"})),
                vec![],
            ))
        });
        let before = t.d.m.asks(0.0, Some("show"), 100).unwrap().len();
        let got =
            t.d.act(json!({"do": "tell", "text": format!("show me the {card}")}));
        let v = r(&got);
        assert!(got.0, "{card}: {v}");
        assert_eq!(
            (&v["kind"], &v["card"], &v["span"]),
            (&json!("show"), &json!(card), &json!("day")),
            "{card}"
        );
        let asks = t.d.m.asks(0.0, Some("show"), 100).unwrap();
        assert_eq!(asks.len(), before + 1, "{card}: written once");
        let a = asks
            .iter()
            .find(|a| a["text"] == json!(format!("show me the {card}")))
            .unwrap();
        assert_eq!((&a["state"], &a["why"]), (&json!("shown"), &json!(what)));
    }
    // (a judging with no reason given is refused before anything is written, as one with no matter or card is)
    let gid = t.gid.clone();
    *lock(&t.d.bot.read) = Arc::new(move |_| {
        Ok((
            obj(json!({"kind": "show", "card": "board", "matter": gid, "span": "day"})),
            vec![],
        ))
    });
    let before = t.d.m.asks(0.0, Some("show"), 100).unwrap().len();
    let got = t.d.d.matter_act(&obj(
        json!({"do": "tell", "text": "show me the board again"}),
    ));
    assert_eq!(got.err().map(|e| py::str_of(&e)), Some("'why'".to_string()));
    assert_eq!(t.d.m.asks(0.0, Some("show"), 100).unwrap().len(), before);
}

/// New with the setup command: a team's session whose terminal still runs the person's setup command (no agent in it
/// yet, so no session seen there) is at work for as long as that runs, longer than a step may be without its session:
/// the plan step does not fail, and a piece's session is neither taken for lost nor followed by a second one in the
/// same worktree. Once the command has ended, the agent has its two minutes to come up. A job stopped meanwhile ends
/// the setup.
#[test]
fn a_team_s_session_whose_setup_runs_is_at_work_and_its_piece_is_not_given_again() {
    let _one = serial();
    let t = team("prep", &[]);
    let d = &t.d;
    d.d.teams
        .settle
        .store(0, std::sync::atomic::Ordering::SeqCst);
    let done =
        d.d.team_act(&obj(
            json!({"do": "team", "id": t.mid, "goal": "add a thing", "n": 1, "check": "true"}),
        ))
        .unwrap();
    let jid = r(&done)["team"].as_str().unwrap().to_string();
    let job = || d.d.teams.job(&jid).unwrap().unwrap();
    let (planner, began) = (py::text(&job()["lead"]), sturnus_base::now());
    lock(&d.kept.preparing).push(planner.clone());
    let tick = |at: f64| {
        *lock(&d.wide.clock) = Some(at);
        d.d.teams.tick(Some(at), true).unwrap();
    };
    // (well past the time a step may be without its session: still planning, nobody else started)
    let later = began + sturnus_teams::START_SECONDS + 300.0;
    tick(later);
    assert_eq!(
        (
            job()["state"].clone(),
            d.kept.started().len(),
            d.d.team_standing(&planner).unwrap()
        ),
        (json!("planning"), 1, ("working".into(), 0.0))
    );
    // (its setup ends; a minute on, its agent not seen yet, it is still coming up)
    lock(&d.kept.preparing).clear();
    tick(later + 60.0);
    assert_eq!(job()["state"], json!("planning"));
    // (the agent came up and wrote the plan)
    std::fs::write(
        format!("{}/PLAN.json", d.d.teams.dir(&jid)),
        json!({"pieces": [{"id": "p1", "title": "the first", "brief": "write one.txt"}]})
            .to_string(),
    )
    .unwrap();
    d.running(
        &planner,
        "claude:1",
        "idle",
        json!({"replied": later + 61.0}),
    );
    tick(later + 62.0);
    assert_eq!(job()["state"], json!("working"));
    let started = d.kept.started();
    assert_eq!(started.len(), 2);
    let piece = py::text(&job()["pieces"][0]["by"]);
    assert!(!piece.is_empty() && piece != planner);
    // (the piece's session prepares for longer than a step may be without its session)
    lock(&d.kept.preparing).push(piece.clone());
    let much_later = later + 62.0 + sturnus_teams::START_SECONDS + 300.0;
    tick(much_later);
    tick(much_later + 5.0);
    let p = job()["pieces"][0].clone();
    assert_eq!(
        (
            p["state"].clone(),
            py::text(&p["by"]),
            p["tries"].clone(),
            d.kept.started().len()
        ),
        (json!("doing"), piece.clone(), json!(0), 2),
        "{:?}",
        job()["log"]
    );
    // (the job stopped meanwhile: its setup is what is ended, with what it started)
    assert!(act_ok(&t, json!({"do": "team_stop", "team": jid})));
    assert_eq!(*lock(&d.kept.setups_stopped), [piece]);
    assert_eq!(job()["state"], json!("stopped"));
}

/// A team's stop stops a session's running agent the usual way, whatever the part that keeps the sessions found and
/// ended of a setup (fixed in the second review: a setup found ended the stop there, and the agent went on).
#[test]
fn a_team_s_stop_stops_the_running_agent_whatever_was_found_of_a_setup() {
    let _one = serial();
    let t = team("both", &[]);
    let d = &t.d;
    let done =
        d.d.team_act(&obj(
            json!({"do": "team", "id": t.mid, "goal": "add a thing", "n": 1, "check": "true"}),
        ))
        .unwrap();
    let jid = r(&done)["team"].as_str().unwrap().to_string();
    let lead = py::text(&d.d.teams.job(&jid).unwrap().unwrap()["lead"]);
    lock(&d.kept.preparing).push(lead.clone());
    d.running(&lead, "claude:1", "working", json!({}));
    assert!(act_ok(&t, json!({"do": "team_stop", "team": jid})));
    assert_eq!(
        (
            lock(&d.kept.setups_stopped).clone(),
            lock(&d.kept.stopped).clone()
        ),
        (
            vec![lead.clone()],
            vec![("claude:1".to_string(), Some(lead))]
        )
    );
}

/// A team stopped while the terminal of its session is only being opened: that one is ended as soon as the deck sees it
/// run. (The team was over, and its session came up and worked on.)
#[test]
fn a_team_stopped_before_its_session_is_up_has_it_ended_once_it_runs() {
    let _one = serial();
    let t = team("early", &[]);
    let d = &t.d;
    let done =
        d.d.team_act(&obj(
            json!({"do": "team", "id": t.mid, "goal": "add a thing", "n": 1, "check": "true"}),
        ))
        .unwrap();
    let jid = r(&done)["team"].as_str().unwrap().to_string();
    let lead = py::text(&d.d.teams.job(&jid).unwrap().unwrap()["lead"]);
    lock(&d.sessions.awaited).push(lead.clone());
    assert!(act_ok(&t, json!({"do": "team_stop", "team": jid})));
    assert_eq!(
        d.d.teams.job(&jid).unwrap().unwrap()["state"],
        json!("stopped")
    );
    d.d.session_unwanted_pass();
    assert!(lock(&d.kept.stopped).is_empty());
    lock(&d.sessions.awaited).clear();
    d.running(&lead, "claude:late", "working", json!({}));
    d.d.session_unwanted_pass();
    assert_eq!(
        *lock(&d.kept.stopped),
        [("claude:late".to_string(), Some(lead))]
    );
}

/// New with `.worktreeinclude`: the line of a team's log that says what was brought into one of its worktrees is shown
/// in the page's language, as the page's own words for the other lines are; agents read it in English.
#[test]
fn the_log_line_of_files_brought_over_is_in_the_page_s_language() {
    let _one = serial();
    let t = team("tongues", &[]);
    let d = &t.d;
    let done =
        d.d.team_act(&obj(
            json!({"do": "team", "id": t.mid, "goal": "add a thing", "n": 1, "check": "true"}),
        ))
        .unwrap();
    let jid = r(&done)["team"].as_str().unwrap().to_string();
    let line = json!({"zh": "team-x-plan：从主工作区带过来 1 个 git 不管的文件（按 .worktreeinclude）",
                      "en": "team-x-plan: 1 file git ignores brought over from the main checkout (as .worktreeinclude says)"});
    d.book
        .tx(|c| {
            d.d.teams
                .log(c, &jid, sturnus_teams::CARRIED, &line.to_string())
        })
        .unwrap();
    let said = |lang| {
        sturnus_base::with_lang(Some(lang), || {
            let v = d.d.team_view(&jid).unwrap().unwrap();
            v["log"]
                .as_array()
                .unwrap()
                .iter()
                .find(|x| x["what"] == sturnus_teams::CARRIED)
                .map(|x| x["text"].clone())
                .unwrap()
        })
    };
    assert_eq!(said(sturnus_base::Lang::Zh), line["zh"]);
    assert_eq!(said(sturnus_base::Lang::En), line["en"]);
    assert!(act_ok(&t, json!({"do": "team_stop", "team": jid})));
}

/// Projects made one, or parted, on the page: from that moment on their sessions are told accordingly, with nothing
/// else done.
#[test]
fn projects_made_one_on_the_page_are_told_as_one_at_once() {
    let _one = serial();
    let t = team("told", &[]);
    let other = t.d.repo("lib", &[]);
    let lib = t.d.repo_matter(&other, "Lib");
    let act = |b: Value| assert!(t.d.d.matter_act(&obj(b)).unwrap().0);
    for (id, words) in [(&t.mid, "Of the app"), (&lib, "Of the library")] {
        assert!(sturnus_deck::prefs::set_words_of(&t.d.cfg, &t.d.m, id, words).unwrap());
    }
    // (a project with no folder has no session that would be told)
    assert!(!sturnus_deck::prefs::set_words_of(&t.d.cfg, &t.d.m, &t.talk, "x").unwrap());
    let told = |place: &str| {
        sturnus_deck::prefs::Near::by_places(&t.d.cfg.all(), "", "", &[place])
            .words()
            .project
    };
    assert_eq!(told(&other), "Of the library");
    act(json!({"do": "set", "id": lib, "into": t.mid}));
    assert_eq!(
        (told(&other), told(&t.repo)),
        ("Of the app".into(), "Of the app".into())
    );
    // (taken out of the one it was seen in, and of no other it is in by now)
    let out = |from: &str| {
        let b = json!({"do": "set", "id": lib, "into": "", "from": from});
        t.d.d.matter_act(&obj(b)).unwrap()
    };
    let real = || t.d.m.real(&t.d.m.rows().unwrap(), &lib);
    act(json!({"do": "set", "id": lib, "into": t.talk}));
    assert!(!out(&t.mid).0);
    assert_eq!(real(), t.talk);
    act(json!({"do": "set", "id": lib, "into": t.mid}));
    assert!(out(&t.mid).0);
    assert_eq!(real(), lib);
    assert!(!out(&t.mid).0, "it is out already");
    assert_eq!(
        (told(&other), told(&t.repo)),
        ("Of the library".into(), "Of the app".into())
    );
}
