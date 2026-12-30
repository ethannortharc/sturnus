//! What is asked of a task by a page that is not the only one: the act is for what the person had in front of them, it is
//! done once however often it is sent, and an older one does nothing after a newer one.

mod w;

use std::time::Duration;

use serde_json::{Value, json};
use sturnus_todo::{No, Seen};
use w::{DEMO, OLD, OTHER, W, any, at, by_web};

/// What an act of a page is answered, by the web's own way.
fn act(w: &W, body: Value) -> Value {
    let v = by_web(&w.t, "/api/todo", Some(&body));
    // (the list comes with every answer, a refusal too: what was refused is most often no longer as the page has it)
    assert!(v["view"]["rows"].is_array(), "{v}");
    v
}

fn why<T: std::fmt::Debug>(r: Result<T, No>) -> String {
    r.unwrap_err().en
}

#[test]
fn an_act_is_for_the_time_that_was_shown() {
    let w = W::new(); // (Wednesday, the 23rd)
    let daily = json!({"title": "stand up", "every": "day", "to": "today"});
    let id = w.add(daily.clone()).id;
    let first = "2026-12-23";
    w.t.done_for(&id, &Seen::on(first), "").unwrap();
    let next = w.row(&id);
    assert_eq!(next["day"], json!("2026-12-24"));
    // (a window that shows the time before still: none of what it asks is done to the next one)
    let old = Seen::on(first);
    for r in [
        w.t.done_for(&id, &old, ""),
        w.t.skip(&id, &old),
        w.t.delete(&id, &old),
        w.t.take(&id, &old),
        w.t.give(&id, "s-1", true, &old),
    ] {
        assert_eq!(why(r), "That time is over: it stands on its next day");
    }
    assert_eq!(w.row(&id), next);
    assert!(w.stand.said.lock().unwrap().is_empty());
    // (made to come back no more, and the other way round: neither is the one that was shown)
    w.set(&id, json!({"every": ""})).unwrap();
    let once = w.add(json!({"title": "once", "to": "today"})).id;
    w.set(&once, json!({"every": "day"})).unwrap();
    for (id, day) in [(&id, "2026-12-24"), (&once, "")] {
        let was = w.row(id);
        for r in [
            w.t.done_for(id, &Seen::on(day), ""),
            w.t.delete(id, &Seen::on(day)),
            w.t.give(id, "s-1", false, &Seen::on(day)),
        ] {
            assert_eq!(
                why(r),
                "Its day was changed elsewhere just now: look at it again"
            );
        }
        assert_eq!(w.row(id), was);
    }
    // (as it is shown now: done)
    w.t.done_for(&id, &Seen::on(""), "").unwrap();
    w.later(1.0);
    w.t.done_for(&once, &Seen::on("2026-12-23"), "").unwrap();
    assert_eq!(w.done(), ["once", "stand up", "stand up"]);
}

/// The tick that is taken back is the one that was seen: ticked off again since, it stays ticked.
#[test]
fn an_older_untick_does_not_open_what_was_ticked_again() {
    let w = W::new();
    let id = w.add(json!({"title": "a", "to": "today"})).id;
    let first = w.t.done(&id, "").unwrap().done;
    let seen = |done: f64| Seen {
        done: Some(done),
        ..any()
    };
    w.later(1.0);
    w.t.undone(&id, &seen(first)).unwrap();
    w.later(1.0);
    let again = w.t.done(&id, "").unwrap().done;
    assert_eq!(
        why(w.t.undone(&id, &seen(first))),
        "It was ticked off again since: look at it before you take the tick back"
    );
    assert_eq!(w.done(), ["a"]);
    // (what came by way of a page may be a bit off)
    w.t.undone(&id, &seen(again + 1e-6)).unwrap();
    assert!(w.done().is_empty());
    // (asked again: it is open, and that is what was wanted)
    w.t.undone(&id, &seen(again)).unwrap();
    assert_eq!(w.on("today"), ["a"]);
}

/// What the person decided about it since stands: a tick that is taken back brings back the day it was ticked for only
/// where it still comes back, on the day that followed.
#[test]
fn a_tick_taken_back_leaves_what_was_decided_since() {
    let w = W::new();
    let id = w
        .add(json!({"title": "read", "every": "day", "to": "today"}))
        .id;
    let rec = |w: &W| w.view()["done"][0]["id"].as_str().unwrap().to_string();
    let now = |w: &W| {
        let r = w.row(&id);
        [r["at"].clone(), r["day"].clone(), r["every"].clone()]
    };
    // (no longer, and some time: that is what it is)
    w.t.done(&id, "").unwrap();
    w.set(&id, json!({"every": ""})).unwrap();
    w.set(&id, json!({"to": "later"})).unwrap();
    let was = now(&w);
    assert_eq!(was, [json!("later"), json!(""), json!("")]);
    w.t.undone(&rec(&w), &any()).unwrap();
    assert_eq!(now(&w), was);
    assert!(w.done().is_empty());
    // (another day for it, or another rule: likewise)
    for (more, day) in [
        (json!({"every": "day", "day": "2026-12-30"}), "2026-12-30"),
        (json!({"every": "week", "day": "2026-12-28"}), "2026-12-28"),
    ] {
        w.set(&id, json!({"every": "day", "day": "2026-12-23"}))
            .unwrap();
        w.t.done(&id, "").unwrap();
        w.set(&id, more).unwrap();
        w.t.undone(&rec(&w), &any()).unwrap();
        assert_eq!(w.row(&id)["day"], json!(day));
        assert!(w.done().is_empty());
    }
    // (nothing was decided: it is as it was)
    w.set(&id, json!({"every": "day", "day": "2026-12-23"}))
        .unwrap();
    let was = now(&w);
    w.t.done(&id, "").unwrap();
    assert_eq!(w.row(&id)["day"], json!("2026-12-24"));
    w.t.undone(&rec(&w), &any()).unwrap();
    assert_eq!(now(&w), was);
}

#[test]
fn it_is_taken_from_the_session_that_was_shown_and_given_with_the_words_that_were() {
    let w = W::new();
    let id = w
        .add(json!({"title": "ask  three shops", "note": "small ones", "matter": OLD}))
        .id;
    let had = |kept: &'static str| Seen {
        had: Some(kept),
        ..any()
    };
    let shown = |title: &'static str, note: &'static str, matter: &'static str| Seen {
        title: Some(title),
        note: Some(note),
        matter: Some(matter),
        ..Seen::on("")
    };
    // (in other words, or on another project: the person has not read what would be sent)
    for not in [
        shown("ask two shops", "small ones", DEMO),
        shown("ask three shops", "", DEMO),
        shown("ask three shops", "small ones", OTHER),
        shown("ask three shops", "small ones", ""),
    ] {
        assert_eq!(
            why(w.t.give(&id, "s-1", true, &not)),
            "This one was changed elsewhere just now: look at it before you give it away"
        );
    }
    assert_eq!(w.row(&id)["kept"], json!(""));
    assert!(w.stand.said.lock().unwrap().is_empty());
    // (a project that was made one with another is that one)
    w.t.give(
        &id,
        "s-1",
        true,
        &shown("ask three shops", "small ones", OLD),
    )
    .unwrap();
    assert_eq!(w.stand.said.lock().unwrap().len(), 1);
    // (another window gave it to another one since: that one keeps it)
    w.t.take(&id, &had("s-1")).unwrap();
    w.t.take(&id, &had("s-1")).unwrap();
    w.t.give(&id, "s-2", false, &any()).unwrap();
    assert_eq!(
        why(w.t.take(&id, &had("s-1"))),
        "It was given to another session since: look at it before you take it back"
    );
    assert_eq!(w.row(&id)["kept"], json!("s-2"));
    // (what a new session is told, with the project it is to begin in and the day it stands for)
    let b = w.t.brief_of(&id).unwrap();
    assert_eq!([&b["matter"], &b["day"]], [&json!(DEMO), &json!("")]);
    let daily = w.add(json!({"title": "r", "every": "day"})).id;
    assert_eq!(w.t.brief_of(&daily).unwrap()["day"], json!("2026-12-23"));
    w.t.done(&id, "").unwrap();
    assert!(w.t.brief_of(&id).is_err() && w.t.brief_of("d-0000000000").is_err());
}

#[test]
fn an_act_that_is_sent_again_is_done_once() {
    let w = W::new();
    let id = w
        .add(json!({"title": "a", "every": "day", "to": "today"}))
        .id;
    // (nothing says which time is meant: the number does)
    let skip = json!({"do": "skip", "id": id, "from": "page-1", "n": 7});
    for _ in 0..3 {
        let v = act(&w, skip.clone());
        assert_eq!(
            (&v["ok"], &v["id"], &v["old"]),
            (&json!(true), &json!(id), &Value::Null)
        );
        assert_eq!(w.row(&id)["day"], json!("2026-12-24"));
    }
    // (a newer one, and the older again: that one is over)
    act(
        &w,
        json!({"do": "set", "id": id, "title": "b", "from": "page-1", "n": 9}),
    );
    let v = act(
        &w,
        json!({"do": "set", "id": id, "title": "a bit", "from": "page-1", "n": 8}),
    );
    assert_eq!((&v["ok"], &v["old"]), (&json!(true), &json!(true)));
    assert_eq!(w.row(&id)["title"], json!("b"));
    // (another page counts for itself, as does another task of the same page)
    let other = w.add(json!({"title": "o"})).id;
    for body in [
        json!({"do": "set", "id": id, "title": "c", "from": "page-2", "n": 1}),
        json!({"do": "set", "id": other, "title": "c", "from": "page-1", "n": 1}),
    ] {
        assert_eq!(act(&w, body.clone())["old"], Value::Null, "{body}");
    }
    assert_eq!(
        [&w.row(&id)["title"], &w.row(&other)["title"]],
        [&json!("c"), &json!("c")]
    );
    // (without a mark, or with a number that is none, each is an act of its own)
    for (n, from) in [
        (json!(1), json!("")),
        (json!(0), json!("page-1")),
        (json!("8"), json!("page-1")),
        (json!(1), json!("p".repeat(41))),
        (Value::Null, json!("page-1")),
    ] {
        let was = w.row(&id)["day"].clone();
        let v = act(&w, json!({"do": "skip", "id": id, "from": from, "n": n}));
        assert_eq!(v["old"], Value::Null, "{n} {from}");
        assert_ne!(w.row(&id)["day"], was, "{n} {from}");
    }
    // (a long name for a task is none, and is not kept)
    let v = act(
        &w,
        json!({"do": "done", "id": "x".repeat(9000), "from": "page-1", "n": 1}),
    );
    assert_eq!(v["ok"], json!(false));
}

/// A page that is closed sends what is written and what is ticked at once: neither is lost, whichever is here first.
#[test]
fn the_words_of_a_task_and_its_tick_do_not_wait_for_each_other() {
    for late in [0, 1] {
        let w = W::new();
        let id = w.add(json!({"title": "a", "to": "today"})).id;
        let mut both = [
            json!({"do": "set", "id": id, "title": "b", "note": "n", "from": "page-1", "n": 3}),
            json!({"do": "done", "id": id, "day": "", "from": "page-1", "n": 4}),
        ];
        both.rotate_left(late);
        for b in both {
            let v = act(&w, b);
            assert_eq!((&v["ok"], &v["old"]), (&json!(true), &Value::Null), "{v}");
        }
        let d = &w.view()["done"][0];
        assert_eq!([&d["title"], &d["note"]], [&json!("b"), &json!("n")]);
        // (what was written before that is over, and so is what was asked before; a day is no word of it)
        for b in [
            json!({"do": "set", "id": id, "title": "c", "from": "page-1", "n": 2}),
            json!({"do": "undone", "id": id, "from": "page-1", "n": 2}),
            json!({"do": "set", "id": id, "title": "c", "day": "2026-12-30", "from": "page-1", "n": 3}),
        ] {
            assert_eq!(act(&w, b.clone())["old"], json!(true), "{b}");
        }
        assert_eq!(w.done(), ["b"]);
    }
}

/// What was refused may be asked again, by the same number: it is refused or done by how things are then.
#[test]
fn what_was_refused_is_asked_again() {
    let w = W::new();
    let id = w.add(json!({"title": "a", "to": "today"})).id;
    let give =
        json!({"do": "give", "id": id, "kept": "s-1", "tell": true, "from": "page-1", "n": 3});
    *w.stand.deaf.lock().unwrap() = Some("busy".into());
    for _ in 0..2 {
        let v = act(&w, give.clone());
        assert_eq!((&v["ok"], &v["msg"]), (&json!(false), &json!("busy")));
        assert_eq!(v["view"]["rows"][0]["kept"], json!(""));
    }
    *w.stand.deaf.lock().unwrap() = None;
    for _ in 0..2 {
        let v = act(&w, give.clone());
        assert_eq!(v["ok"], json!(true), "{v}");
        assert_eq!(v["view"]["rows"][0]["kept"], json!("s-1"));
    }
    assert_eq!(w.stand.said.lock().unwrap().len(), 1);
    // (what the session said since is not cleared by the same act coming late)
    w.t.ready(&id, "s-1", "look at a.md").unwrap();
    act(&w, give);
    assert_eq!(w.row(&id)["ready"], json!("look at a.md"));
}

/// Every order V can come in, and every one with some of it missing, but for its last.
fn orders(v: &[Value]) -> Vec<Vec<Value>> {
    fn go(left: &[Value], so_far: &mut Vec<Value>, last: &Value, out: &mut Vec<Vec<Value>>) {
        if so_far.contains(last) {
            out.push(so_far.clone());
        }
        for i in 0..left.len() {
            let mut rest = left.to_vec();
            so_far.push(rest.remove(i));
            go(&rest, so_far, last, out);
            so_far.pop();
        }
    }
    let mut out = vec![];
    go(v, &mut vec![], v.last().unwrap(), &mut out);
    out
}

/// A tick thought better of, more than once, over a line on which some requests are lost and others late: whatever is here
/// and in whichever order, it is as the person had it last; done once, for its own day.
#[test]
fn what_became_of_a_tick_is_final() {
    for (every, day, next) in [("", "", ""), ("day", "2026-12-23", "2026-12-24")] {
        for presses in 1..=4 {
            let w = W::new();
            let is = |done: bool, said: &str| {
                let v = w.view();
                let did = v["done"].as_array().unwrap();
                assert_eq!(did.len(), usize::from(done), "{said}: {v}");
                let open = v["rows"].as_array().unwrap();
                let on = if every.is_empty() || !done {
                    "2026-12-23"
                } else {
                    next
                };
                let there = usize::from(!done || !every.is_empty());
                assert_eq!(open.len(), there, "{said}: {v}");
                assert!(open.iter().all(|r| r["day"] == json!(on)), "{said}: {v}");
                assert!(
                    did.iter().all(|d| d["was"] == json!("2026-12-23")),
                    "{said}: {v}"
                );
            };
            let mut nth = 0;
            for numbered in [false, true] {
                // (a tick, that taken back, ticked again, and so on: as a page asks for them)
                let asked = |id: &str, page: &str| -> Vec<Value> {
                    let mark = |i: usize| format!("{page}-{i}");
                    let before = |i: usize| (1..i).map(mark).collect::<Vec<_>>();
                    (1..=presses)
                        .map(|p| {
                            let i = p / 2 + p % 2;
                            let mut b = match p % 2 {
                                1 => json!({"do": "done", "id": id, "day": day, "tick": mark(i), "instead": before(i)}),
                                _ => json!({"do": "undone", "id": id, "ticks": before(i + 1)}),
                            };
                            if numbered {
                                (b["from"], b["n"]) = (json!(page), json!(p));
                            }
                            b
                        })
                        .collect()
                };
                let n = orders(&asked("d", "p")).len();
                for i in 0..n {
                    nth += 1;
                    let page = format!("p{nth}");
                    let id = w
                        .add(json!({"title": "a", "to": "today", "every": every}))
                        .id;
                    let these = orders(&asked(&id, &page)).swap_remove(i);
                    let said = format!("{these:?}");
                    for b in these {
                        assert_eq!(act(&w, b)["ok"], json!(true), "{said}");
                    }
                    is(presses % 2 == 1, &said);
                    if presses % 2 == 1 {
                        let own = w.view()["done"][0]["tick"].clone();
                        assert_eq!(own, json!(format!("{page}-{}", presses / 2 + 1)), "{said}");
                        let b = json!({"do": "undone", "id": w.view()["done"][0]["id"]});
                        assert_eq!(act(&w, b)["ok"], json!(true));
                    }
                    is(false, &said);
                    w.t.delete(&id, &any()).unwrap();
                }
            }
            assert!(nth >= 2);
        }
    }
}

/// Only its own ticks are a page's to take back by their marks; and one taken back from what is done, on whichever page,
/// is not done again by its request that comes once more.
#[test]
fn a_page_takes_back_the_tick_it_made_and_no_other() {
    for every in ["", "day"] {
        let w = W::new();
        let id = w
            .add(json!({"title": "a", "to": "today", "every": every}))
            .id;
        let day = if every.is_empty() { "" } else { "2026-12-23" };
        let tick = |mark: &str, n: u64| json!({"do": "done", "id": id, "day": day, "tick": mark, "from": "phone", "n": n});
        // (ticked elsewhere since: a page that never got its own there finds none of its)
        w.t.done_for(&id, &Seen::on(day), "").unwrap();
        let v = act(
            &w,
            json!({"do": "undone", "id": id, "ticks": ["phone-1"], "from": "phone", "n": 1}),
        );
        assert_eq!((&v["ok"], &v["none"]), (&json!(true), &json!(true)), "{v}");
        assert_eq!(w.done(), ["a"]);
        // (and that one, late as it is, does nothing)
        assert_eq!(act(&w, tick("phone-1", 2))["off"], json!(true));
        let rec = w.view()["done"][0]["id"].clone();
        act(&w, json!({"do": "undone", "id": rec}));
        assert_eq!(act(&w, tick("phone-1", 3))["off"], json!(true));
        assert!(w.done().is_empty());
        // (done, and no answer; taken back from what is done; and asked for once more, as it was)
        let v = act(&w, tick("phone-2", 4));
        let rec = v["id"].clone();
        assert_eq!(v["view"]["done"][0]["tick"], json!("phone-2"));
        assert_eq!(act(&w, tick("phone-2", 5))["id"], rec);
        assert_eq!(w.done(), ["a"]);
        act(
            &w,
            json!({"do": "undone", "id": rec, "from": "phone", "n": 6}),
        );
        for n in [7, 8] {
            assert_eq!(act(&w, tick("phone-2", n))["off"], json!(true));
        }
        assert!(w.done().is_empty());
        assert_eq!(w.on("today"), ["a"]);
        // (what is no mark is none: done, as by one that says nothing of it)
        for mark in [json!(""), json!("x".repeat(41)), json!(7), json!([])] {
            let v = act(
                &w,
                json!({"do": "done", "id": id, "day": day, "tick": mark}),
            );
            assert_eq!(
                (&v["ok"], &v["off"]),
                (&json!(true), &Value::Null),
                "{mark}"
            );
            assert_eq!(v["view"]["done"][0]["tick"], json!(""));
            act(&w, json!({"do": "undone", "id": v["id"]}));
            assert!(w.done().is_empty());
        }
        // (what it was ticked for is gone since: it is another time, or none)
        w.t.delete(&id, &any()).unwrap();
        assert_eq!(act(&w, tick("phone-3", 9))["ok"], json!(false));
    }
}

/// Which session has a task is one thing, its day another: given to a new one whose answer did not come, and put on another
/// day meanwhile, it is given when that is asked again; taken back or given to another since, it is not.
#[test]
fn it_is_given_though_its_day_was_changed_meanwhile() {
    let w = W::new();
    let id = w.add(json!({"title": "a", "to": "today"})).id;
    let give = |n: u64| json!({"do": "give", "id": id, "kept": "s-1", "day": "", "from": "page-1", "n": n});
    act(
        &w,
        json!({"do": "set", "id": id, "to": "week", "from": "page-1", "n": 2}),
    );
    let v = act(&w, give(1));
    assert_eq!(
        (&v["old"], &w.row(&id)["kept"]),
        (&Value::Null, &json!("s-1"))
    );
    assert_eq!(w.on("week"), ["a"]);
    for b in [
        json!({"do": "take", "id": id, "day": "", "from": "page-1", "n": 4}),
        json!({"do": "give", "id": id, "kept": "s-2", "day": "", "from": "page-1", "n": 5}),
    ] {
        assert_eq!(act(&w, b)["ok"], json!(true));
        assert_eq!(act(&w, give(3))["old"], json!(true));
    }
    assert_eq!(w.row(&id)["kept"], json!("s-2"));
}

/// Words take their time to get to a session. The page asks again meanwhile, and the person goes on with the task: what is
/// asked of it waits, and is done in its order; another task does not wait.
#[test]
fn what_is_asked_of_one_task_is_done_one_after_another() {
    let w = W::new();
    let id = w.add(json!({"title": "a", "to": "today"})).id;
    let other = w.add(json!({"title": "o"})).id;
    *w.stand.slow.lock().unwrap() = 700;
    let give =
        json!({"do": "give", "id": id, "kept": "s-1", "tell": true, "from": "page-1", "n": 1});
    let wait = || std::thread::sleep(Duration::from_millis(150));
    let (t, said) = (&w.t, &w.stand.said);
    let ask = |b: Value| by_web(t, "/api/todo", Some(&b));
    std::thread::scope(|s| {
        let one = s.spawn(|| ask(give.clone()));
        wait();
        let two = s.spawn(|| ask(give.clone()));
        let tick = s.spawn(|| {
            wait();
            ask(json!({"do": "done", "id": id, "day": "", "from": "page-1", "n": 2}))
        });
        // (its words are not there yet: this one is of another task, and is done)
        let v = ask(json!({"do": "set", "id": other, "title": "p", "from": "page-1", "n": 1}));
        assert_eq!(v["ok"], json!(true));
        assert!(said.lock().unwrap().is_empty());
        for j in [one, two, tick] {
            let v = j.join().unwrap();
            assert_eq!(v["ok"], json!(true), "{v}");
        }
    });
    assert_eq!(said.lock().unwrap().len(), 1);
    assert_eq!(w.done(), ["a"]);
    assert_eq!(w.view()["done"][0]["kept"], json!("s-1"));
}

/// By the clock the list goes by, and the end of its day, a page that hears nothing more knows what day it is.
#[test]
fn the_list_says_what_time_it_is_and_when_its_day_is_over() {
    let w = W::new();
    for (now, today, until) in [
        (
            at(2026, 12, 23, 12, 0),
            "2026-12-23",
            at(2026, 12, 24, 4, 0),
        ),
        (
            at(2026, 12, 24, 3, 59),
            "2026-12-23",
            at(2026, 12, 24, 4, 0),
        ),
        (at(2026, 12, 24, 4, 0), "2026-12-24", at(2026, 12, 25, 4, 0)),
        (at(2026, 12, 31, 23, 0), "2026-12-31", at(2027, 1, 1, 4, 0)),
    ] {
        w.set_now(now);
        let v = w.view();
        assert_eq!(
            [&v["now"], &v["today"], &v["until"]],
            [&json!(now), &json!(today), &json!(until)]
        );
        // (asked only whether it has changed: the clock comes along)
        let rev = v["rev"].as_str().unwrap();
        assert_eq!(
            by_web(&w.t, &format!("/api/todo?rev={rev}"), None),
            json!({"ok": true, "same": true, "now": now})
        );
    }
}
