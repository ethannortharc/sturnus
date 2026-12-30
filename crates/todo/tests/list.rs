//! The list itself: what the person writes, moves, ticks and takes back, and what the page is given of it. (The days are
//! worked out by `when`, which has its own tests.)

mod w;

use serde_json::{Value, json};
use sturnus_todo::store::{self, Task};
use sturnus_todo::{BY_SESSIONS_A_DAY, OPEN_MOST, SHOWN_MOST, Seen, Todo};
use w::{DEMO, MARK, OLD, OTHER, W, any, at, f};

#[test]
fn what_is_written_is_put_down_whole() {
    let w = W::new();
    let t = w.add(json!({"title": "  给狗买药  "}));
    assert_eq!((t.title.as_str(), t.note.as_str()), ("给狗买药", ""));
    // (nothing said of a day or a project: under 以后, on none)
    let r = w.row(&t.id);
    for (k, v) in [
        ("at", json!("later")),
        ("day", json!("")),
        ("span", json!("")),
        ("every", json!("")),
        ("left", json!(false)),
        ("matter", json!("")),
        ("list", json!("")),
        ("where", json!("")),
        ("by", json!("")),
        ("kept", json!("")),
    ] {
        assert_eq!(r[k], v, "{k}");
    }
    // (past the first line it is the note's)
    let t = w.add(json!({"title": "寄合同\n用顺丰\n\n不要折", "note": "原件"}));
    assert_eq!(t.title, "寄合同");
    assert_eq!(t.note, "用顺丰\n\n不要折\n\n原件");
    // (a title that is too long is cut where it is shown, and stands whole in the note)
    let fits = "长".repeat(300);
    let t = w.add(json!({"title": fits}));
    assert_eq!((t.title.as_str(), t.note.as_str()), (fits.as_str(), ""));
    let long = "长".repeat(301);
    let t = w.add(json!({"title": long, "note": "下面"}));
    assert_eq!(t.title, format!("{}…", "长".repeat(120)));
    assert_eq!(t.note, format!("{long}\n\n下面"));
    // (nothing a terminal would obey)
    let t = w.add(json!({"title": "a\u{1b}[31mb\u{202e}c\td", "note": "x\r\ny\u{7}"}));
    assert_eq!((t.title.as_str(), t.note.as_str()), ("a[31mbc d", "x\ny"));
    // (what a page could take for markup stays the person's words: the page escapes them)
    assert_eq!(w.add(json!({"title": MARK})).title, MARK);
    let n = w.view()["rows"].as_array().unwrap().len();
    for no in [
        json!({}),
        json!({"title": " \n\t"}),
        json!({"title": 5}),
        json!({"title": "x", "matter": "m-nobody"}),
        json!({"title": "x", "to": "tomorrow"}),
        json!({"title": "x", "day": "2026-02-30", "span": "day"}),
        json!({"title": "x", "day": "2026-12-24", "span": "month"}),
        json!({"title": "x", "every": "fortnight"}),
        json!({"title": "x", "every": "month", "on": 32}),
        json!({"title": "x", "src": "t-nothing"}),
    ] {
        assert!(w.t.add(&f(no.clone()), "").is_err(), "{no}");
    }
    assert_eq!(w.view()["rows"].as_array().unwrap().len(), n);
}

/// The page gives a new one its id, and sends the same again when no answer came: it is put down once.
#[test]
fn what_is_sent_twice_is_put_down_once() {
    let w = W::new();
    let one = json!({"id": "d-00aa11bb22", "title": "a", "to": "today"});
    assert_eq!(w.add(one.clone()).id, "d-00aa11bb22");
    // (as it is there by then, whatever was changed in it or done with it)
    w.set("d-00aa11bb22", json!({"title": "b"})).unwrap();
    assert_eq!(w.add(one.clone()).title, "b");
    w.t.done("d-00aa11bb22", "").unwrap();
    assert_eq!(w.add(one.clone()).title, "b");
    assert_eq!(
        (w.view()["rows"].clone(), w.done()),
        (json!([]), vec!["b".to_string()])
    );
    // (an id of no such shape is none; and a session gives none)
    let t = w.add(json!({"id": "d-1'; --", "title": "c"}));
    assert!(sturnus_todo::is_id(&t.id));
    let t =
        w.t.add(&f(json!({"id": "d-0000000001", "title": "d"})), "demo-a")
            .unwrap();
    assert_ne!(t.id, "d-0000000001");
}

#[test]
fn a_task_is_on_a_project_or_a_list_or_on_neither() {
    let w = W::new();
    let t = w.add(json!({"title": "a", "matter": DEMO}));
    assert_eq!(w.row(&t.id)["where"], json!(format!("Demo {MARK}")));
    // (a project made one with another: on that one)
    assert_eq!(w.add(json!({"title": "b", "matter": OLD})).matter, DEMO);
    let l = w.add(json!({"title": "c", "list": " 生活\n的事 "}));
    assert_eq!(l.list, "生活 的事");
    assert_eq!(
        w.add(json!({"title": "d", "list": "名".repeat(50)})).list,
        "名".repeat(40)
    );
    // (one or the other)
    let t = w.set(&t.id, json!({"list": "生活"})).unwrap();
    assert_eq!((t.matter.as_str(), t.list.as_str()), ("", "生活"));
    let t = w.set(&t.id, json!({"matter": OTHER})).unwrap();
    assert_eq!((t.matter.as_str(), t.list.as_str()), (OTHER, ""));
    assert!(
        w.set(&t.id, json!({"matter": "m-nobody", "title": "new"}))
            .is_err()
    );
    let r = w.row(&t.id);
    assert_eq!((&r["matter"], &r["title"]), (&json!(OTHER), &json!("a")));
    let t = w.set(&t.id, json!({"matter": "", "list": ""})).unwrap();
    assert_eq!((t.matter.as_str(), t.list.as_str()), ("", ""));
    // (what the page offers: the projects as the deck has them, then the lists, those with something open first)
    let v = w.view();
    let names: Vec<&Value> = v["places"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| &p["matter"])
        .collect();
    assert_eq!(names, [&json!(DEMO), &json!(OTHER)]);
    w.t.done(&l.id, "").unwrap();
    w.later(1.0);
    w.add(json!({"title": "e", "list": "工作"}));
    assert_eq!(
        w.view()["lists"],
        json!(["工作", "名".repeat(40), "生活 的事"])
    );
}

#[test]
fn the_lists_follow_from_the_day_and_nothing_is_moved_by_hand() {
    let w = W::new(); // (Wednesday, the 23rd)
    let day = |t: &str, d: &str| w.add(json!({"title": t, "day": d, "span": "day"}));
    w.add(json!({"title": "以后的", "to": "later"}));
    w.add(json!({"title": "这周的", "to": "week"}));
    let first = w.add(json!({"title": "今天的", "to": "today"}));
    day("周五的", "2026-12-25");
    day("下周一的", "2026-12-28");
    w.add(json!({"title": "下周的", "day": "2026-12-30", "span": "week"}));
    w.add(json!({"title": "后来的", "to": "later"}));
    assert_eq!(w.on("today"), ["今天的"]);
    // (of a week, what has a day first)
    assert_eq!(w.on("week"), ["周五的", "这周的"]);
    // (of 以后 what has none last, and of those the last one put down first)
    assert_eq!(w.on("later"), ["下周一的", "下周的", "后来的", "以后的"]);
    assert_eq!(w.row(&first.id)["left"], json!(false));
    // (the day begins at four)
    w.set_now(at(2026, 12, 24, 3, 59));
    assert_eq!(w.view()["today"], json!("2026-12-23"));
    assert_eq!(w.row(&first.id)["left"], json!(false));
    w.set_now(at(2026, 12, 24, 4, 0));
    assert_eq!(w.view()["today"], json!("2026-12-24"));
    assert_eq!(w.row(&first.id)["left"], json!(true));
    w.on_day(25);
    assert_eq!(w.on("today"), ["今天的", "周五的"]);
    assert_eq!(w.on("week"), ["这周的"]);
    w.on_day(28); // (Monday: what was of the week before stands there still, before this one's)
    assert_eq!(w.on("today"), ["今天的", "周五的", "下周一的"]);
    assert_eq!(w.on("week"), ["这周的", "下周的"]);
    assert_eq!(w.view()["week"], json!("2026-12-28"));
    // (put on another list, one stands at its end; changed in its words, it stays where it is)
    w.set(&first.id, json!({"title": "第一件"})).unwrap();
    assert_eq!(w.on("today"), ["第一件", "周五的", "下周一的"]);
    w.set(&first.id, json!({"to": "week"})).unwrap();
    w.later(1.0);
    w.set(&first.id, json!({"to": "today"})).unwrap();
    assert_eq!(w.on("today"), ["周五的", "下周一的", "第一件"]);
    assert_eq!(w.row(&first.id)["left"], json!(false));
}

#[test]
fn one_that_comes_back_goes_on_and_what_was_done_is_kept() {
    let w = W::new();
    let t = w.add(
        json!({"title": "交周报", "note": "给组里", "day": "2026-12-23", "span": "day",
        "every": "week", "matter": DEMO}),
    );
    assert_eq!(w.on("today"), ["交周报"]);
    let d = w.t.done(&t.id, "").unwrap();
    assert_ne!(d.id, t.id);
    assert_eq!(
        (d.of.as_str(), d.note.as_str(), d.matter.as_str()),
        (t.id.as_str(), "给组里", DEMO)
    );
    assert_eq!(w.done(), ["交周报"]);
    let where_now = |w: &W| {
        let r = w.row(&t.id);
        (
            r["day"].as_str().unwrap().to_string(),
            r["at"].as_str().unwrap().to_string(),
        )
    };
    let is = |day: &str, at: &str| (day.to_string(), at.to_string());
    assert_eq!(where_now(&w), is("2026-12-30", "again"));
    // (sent again for the day it was shown for, or from a window that still shows that day: it was once)
    assert!(w.t.done_for(&t.id, &Seen::on("2026-12-23"), "").is_err());
    assert!(w.t.skip(&t.id, &Seen::on("2026-12-23")).is_err());
    assert_eq!(where_now(&w), is("2026-12-30", "again"));
    // (the tick taken back brings the day back)
    let own = w.t.undone(&d.id, &any()).unwrap();
    assert_eq!(own.id, t.id);
    assert_eq!(where_now(&w), is("2026-12-23", "today"));
    assert!(w.done().is_empty());
    // (done late: the next one is the next Wednesday; days missed do not pile up)
    w.on_day(25);
    let first = w.t.done(&t.id, "").unwrap();
    assert_eq!(where_now(&w), is("2026-12-30", "again"));
    w.on_day(28);
    assert_eq!(where_now(&w), is("2026-12-30", "week"));
    w.on_day(31);
    let second = w.t.done(&t.id, "").unwrap();
    assert_eq!(where_now(&w), is("2027-01-06", "again"));
    assert_eq!(w.done().len(), 2);
    // (an old tick taken back: it has gone on since, and its day stays)
    w.t.undone(&first.id, &any()).unwrap();
    assert_eq!(where_now(&w), is("2027-01-06", "again"));
    assert_eq!(w.done().len(), 1);
    w.t.undone(&second.id, &any()).unwrap();
    assert_eq!(where_now(&w), is("2026-12-30", "today"));
    // (passed over once)
    w.t.skip(&t.id, &any()).unwrap();
    assert_eq!(where_now(&w), is("2027-01-06", "again"));
    assert!(w.done().is_empty());
    // (it goes by its own days: moved to a list by a press it is not, unless it is no longer to come back)
    assert!(w.set(&t.id, json!({"to": "today"})).is_err());
    let once = w.set(&t.id, json!({"to": "today", "every": ""})).unwrap();
    assert_eq!(
        (once.every.word(), once.when.text()),
        ("", "2026-12-31".to_string())
    );
    assert!(w.t.skip(&t.id, &any()).is_err());
}

#[test]
fn how_often_and_from_when() {
    let w = W::new();
    let of = |o: Value| {
        let t = w.t.add(&f(o), "").unwrap();
        (t.when.text(), t.when.span(), t.every.word(), t.every.on())
    };
    let day = |d: &str, e: &'static str, on: i64| (d.to_string(), "day", e, on);
    // (a rule with no day begins today, or on its first day after)
    assert_eq!(
        of(json!({"title": "x", "every": "day"})),
        day("2026-12-23", "day", 0)
    );
    assert_eq!(
        of(json!({"title": "x", "every": "week"})),
        day("2026-12-23", "week", 0)
    );
    assert_eq!(
        of(json!({"title": "x", "every": "month"})),
        day("2026-12-23", "month", 23)
    );
    assert_eq!(
        of(json!({"title": "x", "every": "month", "on": 5})),
        day("2027-01-05", "month", 5)
    );
    assert_eq!(
        of(json!({"title": "x", "every": "month", "on": 31})),
        day("2026-12-31", "month", 31)
    );
    w.on_day(26); // (a Saturday)
    assert_eq!(
        of(json!({"title": "x", "every": "weekday"})),
        day("2026-12-28", "weekday", 0)
    );
    // (a month's rule goes by the day it is set for)
    let t = w.add(json!({"title": "x", "day": "2027-01-08", "span": "day", "every": "month"}));
    assert_eq!(t.every.on(), 8);
    let t = w
        .set(&t.id, json!({"day": "2027-01-20", "span": "day"}))
        .unwrap();
    assert_eq!((t.every.on(), t.when.text()), (20, "2027-01-20".into()));
    // (made one of every month without a word of the day: it stays on the day it is on, also on one left over; of a week,
    // on its first day that is not over)
    for (is, day, on) in [
        (
            json!({"day": "2027-03-31", "span": "day"}),
            "2027-03-31",
            31,
        ),
        (
            json!({"day": "2026-12-24", "span": "day"}),
            "2026-12-24",
            24,
        ),
        (json!({"to": "week"}), "2026-12-26", 26),
        (
            json!({"day": "2027-01-04", "span": "week"}),
            "2027-01-04",
            4,
        ),
        (json!({}), "2026-12-26", 26),
    ] {
        let mut o = f(is.clone());
        o.insert("title".into(), json!("x"));
        let t = w.t.add(&o, "").unwrap();
        let t = w.set(&t.id, json!({"every": "month"})).unwrap();
        assert_eq!(
            (t.every.on(), t.when.text().as_str(), t.when.span()),
            (on, day, "day"),
            "{is}"
        );
    }
    // (of a week by itself: every week; every day of one begins with today)
    let t = w.add(json!({"title": "x", "to": "week"}));
    let t = w.set(&t.id, json!({"every": "week"})).unwrap();
    assert_eq!(
        (t.when.span(), t.when.text()),
        ("week", "2026-12-21".into())
    );
    let t = w.set(&t.id, json!({"every": "day"})).unwrap();
    assert_eq!((t.when.span(), t.when.text()), ("day", "2026-12-26".into()));
    // (its day taken away: it comes back no more)
    let t = w.set(&t.id, json!({"day": ""})).unwrap();
    assert_eq!((t.every.word(), t.when.span()), ("", ""));
    // (what is said of a part of it leaves the rest)
    let t = w
        .add(json!({"title": "x", "day": "2026-12-31", "span": "day", "every": "month", "on": 31}));
    let t = w.set(&t.id, json!({"title": "y"})).unwrap();
    assert_eq!((t.every.on(), t.when.text()), (31, "2026-12-31".into()));
    // (31: the last day of a month that has fewer)
    w.on_day(31);
    w.t.done(&t.id, "").unwrap();
    assert_eq!(w.row(&t.id)["day"], json!("2027-01-31"));
    w.set_now(at(2027, 1, 31, 12, 0));
    w.t.done(&t.id, "").unwrap();
    assert_eq!(w.row(&t.id)["day"], json!("2027-02-28"));
}

/// What is taken back is as it was: whatever stands on the list, each act that can be taken back is done and taken back,
/// and the page is given what it was given before; then it is done for good, and time goes on.
#[test]
fn whatever_is_taken_back_is_as_it_was() {
    // (a number from another, by the rule of a linear generator: the same runs each time)
    struct Dice(u64);
    impl Dice {
        fn of(&mut self, n: u64) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 33) % n
        }
    }
    // (all the page is given, but for the word it is known by, what time it is and when a row was last changed)
    let seen = |w: &W| {
        let mut v = w.view();
        (v["rev"], v["now"]) = (Value::Null, Value::Null);
        for r in v["rows"].as_array_mut().unwrap() {
            r["changed"] = Value::Null;
        }
        // (the names of the lists stand by their latest change)
        v["lists"]
            .as_array_mut()
            .unwrap()
            .sort_by_key(|x| x.to_string());
        v
    };
    let mut went = [0; 4];
    for seed in 0..60 {
        let (w, mut d) = (W::new(), Dice(seed * 7919 + 1));
        for step in 0..60 {
            let ids: Vec<String> = {
                let v = w.view();
                let rows = v["rows"].as_array().unwrap();
                rows.iter()
                    .map(|r| r["id"].as_str().unwrap().to_string())
                    .collect()
            };
            let one = |d: &mut Dice| ids[d.of(ids.len() as u64) as usize].clone();
            let day = |d: &mut Dice| format!("2027-01-{:02}", 1 + d.of(28));
            let every = |d: &mut Dice| ["", "day", "weekday", "week", "month"][d.of(5) as usize];
            let act = if ids.len() < 3 { 0 } else { d.of(9) };
            let here = || format!("seed {seed}, step {step}");
            match act {
                0 | 1 => {
                    let (y, e) = (day(&mut d), every(&mut d));
                    let span = ["day", "week"][d.of(2) as usize];
                    let mut o = json!({"title": format!("t{step}"), "every": e});
                    if d.of(3) > 0 {
                        (o["day"], o["span"]) = (json!(y), json!(span));
                    }
                    w.add(o);
                }
                2 | 3 => {
                    let id = one(&mut d);
                    if d.of(3) == 0 {
                        w.t.give(&id, "s-1", false, &any()).unwrap();
                        w.t.ready(&id, "s-1", "look").unwrap();
                    }
                    let was = seen(&w);
                    let t = w.t.done(&id, "").unwrap();
                    w.later(1.0);
                    w.t.undone(&t.id, &any()).unwrap();
                    assert_eq!(seen(&w), was, "ticked and taken back: {}", here());
                    w.t.done(&id, "").unwrap();
                    went[0] += 1;
                }
                4 => {
                    let (was, some) = (seen(&w), vec![one(&mut d), one(&mut d), one(&mut d)]);
                    let moved = w.t.later(&some).unwrap();
                    w.t.back(&moved).unwrap();
                    assert_eq!(seen(&w), was, "put under 以后 and back: {}", here());
                    went[1] += usize::from(!moved.is_empty());
                }
                5 => {
                    let (was, id) = (seen(&w), one(&mut d));
                    w.t.delete(&id, &any()).unwrap();
                    assert_eq!(w.row(&id), Value::Null);
                    w.t.restore(&id).unwrap();
                    assert_eq!(seen(&w), was, "deleted and brought back: {}", here());
                    went[2] += 1;
                }
                6 => {
                    let id = one(&mut d);
                    let e = every(&mut d);
                    let o = if d.of(2) == 0 {
                        json!({"every": e})
                    } else {
                        json!({"day": day(&mut d), "span": "day"})
                    };
                    w.set(&id, o).unwrap();
                }
                7 => {
                    // (one that comes back is still there, on a later day)
                    let id = one(&mut d);
                    let was = w.row(&id);
                    if w.t.skip(&id, &any()).is_ok() {
                        let now = w.row(&id);
                        assert!(was["day"].as_str() < now["day"].as_str(), "{}", here());
                        assert!(
                            w.view()["today"].as_str() < now["day"].as_str()
                                || now["span"] == json!("week"),
                            "{}",
                            here()
                        );
                        went[3] += 1;
                    }
                }
                _ => w.later(86400.0 * (1 + d.of(4)) as f64),
            }
            w.later(1.0);
        }
    }
    assert!(went.iter().all(|n| *n > 60), "{went:?}");
}

#[test]
fn many_left_over_are_put_away_together_and_back() {
    let w = W::new();
    let a = w.add(json!({"title": "a", "to": "today"}));
    let b = w.add(json!({"title": "b", "to": "week"}));
    let c = w.add(json!({"title": "c", "to": "later"}));
    let r = w.add(json!({"title": "r", "every": "day"}));
    let d = w.add(json!({"title": "d", "to": "today"}));
    w.t.done(&d.id, "").unwrap();
    let ids: Vec<String> = [&a, &b, &c, &r, &d].map(|t| t.id.clone()).into();
    let was = w.t.later(&ids).unwrap();
    // (what comes back, what is done and what has no day are left as they are)
    assert_eq!(
        was.iter()
            .map(|x| x["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [&a.id, &b.id]
    );
    assert_eq!(w.on("later"), ["c", "b", "a"]);
    assert_eq!(w.on("today"), ["r"]);
    // (one was given a day since: it keeps that one)
    w.set(&b.id, json!({"day": "2026-12-26", "span": "day"}))
        .unwrap();
    assert_eq!(w.t.back(&was).unwrap(), 1);
    assert_eq!(w.row(&a.id)["at"], json!("today"));
    assert_eq!(w.row(&b.id)["day"], json!("2026-12-26"));
    // (what is no such thing is passed over)
    let odd = [
        json!(5),
        json!({"id": "d-0000000000"}),
        json!({"id": a.id, "span": "day", "day": "x"}),
        Value::Null,
    ];
    assert_eq!(w.t.back(&odd).unwrap(), 0);
    assert!(
        w.t.later(&["nobody".into(), String::new()])
            .unwrap()
            .is_empty()
    );
}

/// Ticked off or deleted in another window, a task stays so, whatever this one still asks of it; only what the person had
/// written in it is kept with it.
#[test]
fn what_is_done_or_gone_is_not_changed_but_in_its_words() {
    let w = W::new();
    let t = w.add(json!({"title": "a", "to": "today", "matter": DEMO}));
    w.t.give(&t.id, "s-1", false, &any()).unwrap();
    let d = w.t.done(&t.id, "").unwrap();
    assert_eq!(d.id, t.id);
    for no in [
        w.set(&t.id, json!({"title": "b", "to": "later"})),
        w.set(&t.id, json!({"list": "x"})),
        w.set(&t.id, json!({"title": " "})),
        w.t.done(&t.id, ""),
        w.t.skip(&t.id, &any()),
        w.t.give(&t.id, "s-1", true, &any()),
        w.t.take(&t.id, &any()),
        w.t.ready(&t.id, "s-1", "x"),
        w.t.delete(&t.id, &any()),
    ] {
        assert!(no.is_err());
    }
    assert!(w.stand.said.lock().unwrap().is_empty());
    assert_eq!(w.view()["done"][0]["title"], json!("a"));
    w.set(&t.id, json!({"title": "b", "note": "n"})).unwrap();
    let v = w.view();
    assert_eq!(
        (&v["rows"], &v["done"][0]["title"], &v["done"][0]["note"]),
        (&json!([]), &json!("b"), &json!("n"))
    );
    // (the tick taken back it is as it was, with whom it was given to; and of one that has none)
    w.t.undone(&t.id, &any()).unwrap();
    assert_eq!(w.t.undone(&t.id, &any()).unwrap().done, 0.0);
    let r = w.row(&t.id);
    assert_eq!(
        [&r["title"], &r["kept"], &r["at"]],
        [&json!("b"), &json!("s-1"), &json!("today")]
    );
    // (deleted: once, however often it is sent)
    w.t.delete(&t.id, &any()).unwrap();
    w.t.delete(&t.id, &any()).unwrap();
    for no in [
        w.set(&t.id, json!({"title": "c", "to": "later"})),
        w.t.done(&t.id, ""),
        w.t.undone(&t.id, &any()),
        w.t.take(&t.id, &any()),
        w.t.task(&t.id),
    ] {
        assert!(no.is_err());
    }
    w.set(&t.id, json!({"note": "written before one knew"}))
        .unwrap();
    assert_eq!(w.view()["rows"], json!([]));
    w.t.restore(&t.id).unwrap();
    assert_eq!(w.row(&t.id)["note"], json!("written before one knew"));
    for id in ["", "nobody", "d-0000000000", "d-%"] {
        assert!(w.set(id, json!({"title": "b"})).is_err(), "{id}");
        assert!(
            w.t.delete(id, &any()).is_err()
                && w.t.restore(id).is_err()
                && w.t.take(id, &any()).is_err(),
            "{id}"
        );
    }
}

/// A name is of one line, and so the same however often it is sent; what is written over several is not cut into the note.
#[test]
fn a_name_written_over_two_lines_is_one() {
    let w = W::new();
    let t = w.add(json!({"title": "a", "note": "n"}));
    for _ in 0..2 {
        let t = w
            .set(&t.id, json!({"title": "buy  pears\n and\tapples "}))
            .unwrap();
        assert_eq!(
            (t.title.as_str(), t.note.as_str()),
            ("buy pears and apples", "n")
        );
    }
}

/// The time that was ticked off by mistake is there again, also when more has happened to the task since.
#[test]
fn a_tick_taken_back_leaves_what_came_after() {
    let w = W::new();
    let daily = json!({"title": "r", "every": "day", "to": "today", "matter": DEMO});
    // (its next time was given to another session meanwhile: that one has it)
    let t = w.add(daily.clone());
    w.t.give(&t.id, "s-1", false, &any()).unwrap();
    let first = w.t.done_for(&t.id, &Seen::on("2026-12-23"), "").unwrap();
    assert_eq!(w.row(&t.id)["kept"], json!(""));
    w.t.give(&t.id, "s-2", false, &any()).unwrap();
    w.t.undone(&first.id, &any()).unwrap();
    let r = w.row(&t.id);
    assert_eq!(
        [&r["kept"], &r["day"]],
        [&json!("s-2"), &json!("2026-12-23")]
    );
    // (nobody has it: whoever had it has it again)
    w.t.take(&t.id, &any()).unwrap();
    w.t.give(&t.id, "s-1", false, &any()).unwrap();
    let again = w.t.done(&t.id, "").unwrap();
    w.t.undone(&again.id, &any()).unwrap();
    assert_eq!(w.row(&t.id)["kept"], json!("s-1"));
    // (each time says which day it was of, and not only when it was done)
    let d = w.t.done(&t.id, "").unwrap();
    w.later(1.0);
    w.t.done_for(&t.id, &Seen::on("2026-12-24"), "").unwrap();
    let v = w.view();
    let of = |k: &str| [v["done"][0][k].clone(), v["done"][1][k].clone()];
    assert_eq!(of("was"), [json!("2026-12-24"), json!("2026-12-23")]);
    assert_eq!(of("day"), [json!("2026-12-23"), json!("2026-12-23")]);
    // (deleted since, it comes back no more: the time taken back is there by itself, and is ticked off as any)
    w.t.delete(&t.id, &any()).unwrap();
    let own = w.t.undone(&d.id, &any()).unwrap();
    assert_eq!((own.id.as_str(), own.of.as_str()), (d.id.as_str(), ""));
    let r = w.row(&d.id);
    assert_eq!(
        [&r["day"], &r["every"], &r["at"], &r["kept"]],
        [
            &json!("2026-12-23"),
            &json!(""),
            &json!("today"),
            &json!("s-1")
        ]
    );
    assert_eq!(w.view()["rows"].as_array().unwrap().len(), 1);
    assert_eq!(w.t.done(&d.id, "").unwrap().id, d.id);
    assert_eq!(w.view()["done"].as_array().unwrap().len(), 2);
}

#[test]
fn what_is_given_to_a_session_stays_the_person_s() {
    let w = W::new();
    let t = w.add(
        json!({"title": "查三家云盘的价格", "note": "只看个人版", "matter": DEMO, "to": "today"}),
    );
    // (the words did not get there: nothing has changed)
    *w.stand.deaf.lock().unwrap() = Some("它已经退出了".into());
    assert_eq!(
        w.t.give(&t.id, "s-1", true, &any()).unwrap_err().zh,
        "它已经退出了"
    );
    assert_eq!(w.row(&t.id)["kept"], json!(""));
    *w.stand.deaf.lock().unwrap() = None;
    assert!(w.t.give(&t.id, "", true, &any()).is_err());
    w.t.give(&t.id, "s-1", true, &any()).unwrap();
    let said = |w: &W| w.stand.said.lock().unwrap().clone();
    let (to, words, deck) = said(&w).pop().unwrap();
    assert_eq!((to.as_str(), deck), ("s-1", false));
    assert!(
        words.starts_with("查三家云盘的价格\n\n只看个人版\n\n"),
        "{words}"
    );
    assert!(
        words.contains(&format!("amail todo ready {} ", t.id)),
        "{words}"
    );
    assert_eq!(json!(words), w.t.brief_of(&t.id).unwrap()["brief"]);
    // (only the one that has it says that there is something to look at; it is still to be ticked off)
    for other in ["s-2", ""] {
        assert!(w.t.ready(&t.id, other, "看这里").is_err());
    }
    w.t.ready(&t.id, "s-1", " 看 a.md\n第二行 \u{1b}[0m")
        .unwrap();
    let r = w.row(&t.id);
    assert_eq!(
        (&r["ready"], &r["at"], &r["kept"]),
        (&json!("看 a.md 第二行 [0m"), &json!("today"), &json!("s-1"))
    );
    assert!(r["ready_at"].as_f64().unwrap() > 0.0);
    // (the same again, as when no answer came: it has it, and is told nothing more; what it said stands)
    w.t.give(&t.id, "s-1", true, &any()).unwrap();
    let r = w.row(&t.id);
    assert_eq!(
        (said(&w).len(), &r["ready"], &r["kept"]),
        (1, &json!("看 a.md 第二行 [0m"), &json!("s-1"))
    );
    // (another has it only once it was taken back; what the first one said is over then)
    assert!(w.t.give(&t.id, "s-2", true, &any()).is_err());
    assert_eq!(w.row(&t.id)["kept"], json!("s-1"));
    w.t.take(&t.id, &any()).unwrap();
    w.t.give(&t.id, "s-2", false, &any()).unwrap();
    let r = w.row(&t.id);
    assert_eq!(
        (&r["ready"], &r["ready_at"], &r["kept"]),
        (&json!(""), &json!(0.0), &json!("s-2"))
    );
    assert_eq!(said(&w).len(), 1);
    w.t.take(&t.id, &any()).unwrap();
    assert_eq!(w.row(&t.id)["kept"], json!(""));
    // (given to nobody, no session has it: also not one the deck does not know)
    assert!(w.t.ready(&t.id, "", "x").is_err());
    // (words an agent put down are not told as the person's)
    let a = w.t.add(&f(json!({"title": "x"})), "demo-a").unwrap();
    w.t.give(&a.id, "s-1", true, &any()).unwrap();
    assert!(said(&w).pop().unwrap().2);
    // (of one that comes back, whoever had it had it this once; and has it again when the tick is taken back)
    let r = w.add(json!({"title": "y", "every": "day"}));
    w.t.give(&r.id, "s-1", false, &any()).unwrap();
    let d = w.t.done(&r.id, "").unwrap();
    assert_eq!(
        (w.row(&r.id)["kept"].clone(), d.kept.as_str()),
        (json!(""), "s-1")
    );
    w.t.undone(&d.id, &any()).unwrap();
    assert_eq!(w.row(&r.id)["kept"], json!("s-1"));
}

#[test]
fn there_is_an_end_to_what_it_holds() {
    let w = W::new();
    let now = w.t.now();
    // (sessions together put down so many a day; the person as many as they like. One of every day is one, however often
    // the person ticks it off)
    let daily = f(json!({"title": "daily", "every": "day", "to": "today"}));
    let daily = w.t.add(&daily, "demo-a").unwrap();
    for d in 23..30 {
        w.t.done_for(&daily.id, &Seen::on(&format!("2026-12-{d}")), "")
            .unwrap();
    }
    for i in 1..BY_SESSIONS_A_DAY {
        w.t.add(&f(json!({"title": format!("s{i}")})), "demo-a")
            .unwrap();
    }
    assert!(w.t.add(&f(json!({"title": "one more"})), "demo-b").is_err());
    w.t.add(&f(json!({"title": "mine"})), "").unwrap();
    w.t.delete(&daily.id, &any()).unwrap();
    w.later(86401.0);
    w.t.add(&f(json!({"title": "the next day"})), "demo-b")
        .unwrap();
    // (so many open ones; one ticked off makes room)
    let many = |from: i64, to: i64, done: f64| {
        w.book
            .tx(|c| {
                for i in from..to {
                    let id = format!("d-{i:010x}");
                    store::put(
                        c,
                        &Task {
                            id,
                            title: "x".into(),
                            made: now,
                            at: now,
                            pos: now,
                            done,
                            ..Task::default()
                        },
                    )?;
                }
                Ok(())
            })
            .unwrap()
    };
    many(0, OPEN_MOST - BY_SESSIONS_A_DAY - 1, 0.0);
    assert!(w.t.add(&f(json!({"title": "full"})), "").is_err());
    w.t.done("d-0000000000", "").unwrap();
    w.t.add(&f(json!({"title": "room"})), "").unwrap();
    assert_eq!(w.view()["rows"].as_array().unwrap().len() as i64, OPEN_MOST);
    // (of what was done the page is given the latest, and told how many there are)
    many(100_000, 100_000 + SHOWN_MOST as i64 + 20, w.t.now() - 5.0);
    let v = w.view();
    assert_eq!(v["done"].as_array().unwrap().len(), SHOWN_MOST);
    assert_eq!(v["done_shown_of"], json!(SHOWN_MOST + 21 + 7));
    assert_eq!(v["done"][0]["id"], json!("d-0000000000"));
}

#[test]
fn what_is_long_over_is_let_go_of() {
    let w = W::new();
    let now = w.t.now();
    let day = 86400.0;
    let put = |id: &str, done: f64, gone: f64| {
        let t = Task {
            id: id.into(),
            title: "x".into(),
            pos: 1.0,
            made: 1.0,
            at: 1.0,
            done,
            gone,
            ..Task::default()
        };
        w.book.tx(|c| store::put(c, &t)).unwrap();
    };
    put("d-00000000a0", now - 401.0 * day, 0.0);
    put("d-00000000a1", now - 399.0 * day, 0.0);
    put("d-00000000b0", 0.0, now - 31.0 * day);
    put("d-00000000b1", 0.0, now - 29.0 * day);
    put("d-00000000c0", 0.0, 0.0);
    w.view();
    let left = |id: &str| w.book.read(|c| store::get(c, id)).unwrap().is_some();
    assert!(!left("d-00000000a0") && left("d-00000000a1"));
    assert!(!left("d-00000000b0") && left("d-00000000b1"));
    assert!(left("d-00000000c0"));
    w.t.restore("d-00000000b1").unwrap();
    assert!(w.t.restore("d-00000000b0").is_err());
}

#[test]
fn a_page_is_told_when_something_changed() {
    // (a page keeps the newest list by it: with every change the number in its middle goes up, and only then)
    let w = W::new();
    let n = |w: &W| {
        let rev = w.view()["rev"].as_str().unwrap().to_string();
        let p: Vec<&str> = rev.split('.').collect();
        assert_eq!((p.len(), p[0].len()), (3, 8), "{rev}");
        (p[0].to_string(), p[1].parse::<u64>().unwrap())
    };
    let mut last = n(&w);
    assert_eq!(n(&w), last);
    let id = w
        .add(json!({"title": "a", "to": "today", "every": "day"}))
        .id;
    let up = |w: &W, last: &mut (String, u64)| {
        let now = n(w);
        assert!(now.0 == last.0 && now.1 > last.1, "{last:?} {now:?}");
        *last = now;
    };
    up(&w, &mut last);
    w.set(&id, json!({"title": "b"})).unwrap();
    up(&w, &mut last);
    let done = w.t.done(&id, "").unwrap();
    up(&w, &mut last);
    w.t.undone(&done.id, &any()).unwrap();
    up(&w, &mut last);
    w.t.skip(&id, &any()).unwrap();
    up(&w, &mut last);
    w.t.give(&id, "s-1", false, &any()).unwrap();
    up(&w, &mut last);
    w.t.take(&id, &any()).unwrap();
    up(&w, &mut last);
    w.t.delete(&id, &any()).unwrap();
    up(&w, &mut last);
    w.t.restore(&id).unwrap();
    up(&w, &mut last);
    let w = W::new();
    let mut last = w.t.rev();
    let mut anew = |w: &W, what: &str| {
        let now = w.t.rev();
        assert_ne!(now, last, "{what}");
        assert_eq!(w.view()["rev"], json!(now), "{what}");
        last = now;
    };
    let a = w.add(json!({"title": "a", "to": "today"}));
    anew(&w, "added");
    w.set(&a.id, json!({"title": "b"})).unwrap();
    anew(&w, "changed");
    w.t.give(&a.id, "s-1", false, &any()).unwrap();
    anew(&w, "given");
    w.t.ready(&a.id, "s-1", "x").unwrap();
    anew(&w, "something to look at");
    w.t.take(&a.id, &any()).unwrap();
    anew(&w, "taken back");
    let was = w.t.later(std::slice::from_ref(&a.id)).unwrap();
    anew(&w, "put off");
    w.t.back(&was).unwrap();
    anew(&w, "and back");
    w.t.done(&a.id, "").unwrap();
    anew(&w, "ticked");
    w.t.undone(&a.id, &any()).unwrap();
    anew(&w, "unticked");
    w.t.delete(&a.id, &any()).unwrap();
    anew(&w, "deleted");
    w.t.restore(&a.id).unwrap();
    anew(&w, "brought back");
    w.on_day(24);
    anew(&w, "a new day");
    // (reading, and what was refused, changes nothing)
    let _ = w.set(&a.id, json!({"title": ""}));
    w.view();
    assert_eq!(w.t.rev(), last);
    // (loaded anew, over the same record: what it was known by before says nothing)
    let c = w.clock.clone();
    let again = Todo::new(
        w.book.clone(),
        std::sync::Arc::new(move || *c.lock().unwrap()),
        w.stand.clone(),
    )
    .unwrap();
    assert_ne!(again.rev(), last);
    assert_eq!(again.view().unwrap()["rows"], w.view()["rows"]);
}

#[test]
fn what_agents_noted_is_taken_onto_the_list() {
    let w = W::new();
    let n = sturnus_todo::Noted {
        title: format!("Fix {MARK}"),
        note: "where it stands\nwhat is next".into(),
        matter: DEMO.into(),
    };
    w.stand.noted.lock().unwrap().push(("t-0a1b2c".into(), n));
    let t = w.add(json!({"src": "t-0a1b2c", "to": "week"}));
    assert_eq!(
        (
            t.title.clone(),
            t.note.clone(),
            t.matter.as_str(),
            t.src.as_str()
        ),
        (
            format!("Fix {MARK}"),
            "where it stands\nwhat is next".into(),
            DEMO,
            "t-0a1b2c"
        )
    );
    // (it stands there once while it is open, wherever it is put; once it is done it can be taken again, with the person's
    // own words where they gave some)
    let id = t.id;
    let twice = json!({"id": "d-00aa11bb22", "src": "t-0a1b2c", "title": "Mine", "matter": OTHER});
    let t = w.add(twice.clone());
    assert_eq!((&t.id, t.matter.as_str()), (&id, DEMO));
    assert_eq!(w.view()["rows"].as_array().unwrap().len(), 1);
    w.t.done(&id, "").unwrap();
    let t = w.add(twice);
    assert_eq!(
        (t.id.as_str(), t.title.as_str(), t.matter.as_str()),
        ("d-00aa11bb22", "Mine", OTHER)
    );
    let t = w.add(json!({"src": "s-0011aabb", "title": "In a talk"}));
    assert_eq!((t.src.as_str(), t.matter.as_str()), ("s-0011aabb", ""));
}
