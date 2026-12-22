//! A newsletter's sending: where it goes, judged (one address or one number each, five at most); an issue sent by
//! hand to each recipient, one request each, and a test message; four sendings an hour; the one more try exactly where
//! it cannot send a message twice (a stand-in service that counts requests proves it), the id made once the same on
//! the second try; by the clock once, also across a restart and when it failed, and not when off or by hand; the link
//! back only when switched on and only where the deck has a private-network address; nothing in a deck to try things
//! on; the key and the account in no answer, record, log or error, whatever the service says back.

mod w;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use sturnus_news::files::{Built, Failed, Fault};
use sturnus_news::store::{self, Issue, Item};
use sturnus_news::{Letter, News};
use w::{KEY, Named, Reply, Stand, W, holds, letter_body};

const ACCOUNT: &str = concat!("AC", "made", "up", "0123456789", "abcdef", "0123456789");
const A1: &str = "reader.one@mail.example";
const A2: &str = "reader.two@mail.example";
const N1: &str = "+12025550142";

/// A newsletter whose email goes by Resend to two readers and SMS by Twilio to one, every service set (key, account,
/// sender), with an issue made by the clock of three items.
fn world(w: &W, n: &News, when: &str) -> (Letter, Issue) {
    let l = n
        .letter_set(&letter_body(
            "Daily",
            &[("Rust", ""), ("Go", "")],
            json!({}),
        ))
        .unwrap()
        .unwrap();
    for (id, account) in [("resend", false), ("twilio", true)] {
        n.send_secret_set(id, false, Some(KEY)).unwrap();
        if account {
            n.send_secret_set(id, true, Some(ACCOUNT)).unwrap();
        }
    }
    n.send_from_set("resend", "News <news@mail.example>")
        .unwrap()
        .unwrap();
    n.send_from_set("twilio", "+12025550123").unwrap().unwrap();
    n.send_set(
        &l.id,
        json!({"email": {"service": "resend", "to": format!("{A1}\n{A2}\n")},
               "sms": {"service": "twilio", "to": [N1]}, "when": when})
        .as_object()
        .unwrap(),
    )
    .unwrap()
    .unwrap();
    let i = issue(w, &l, "clock", "i-0000000001");
    (n.letter(&l.id).unwrap().unwrap(), i)
}

/// An issue of L by BY, made now, of three items.
fn issue(w: &W, l: &Letter, by: &str, id: &str) -> Issue {
    let i = Issue {
        id: id.into(),
        letter: l.id.clone(),
        by: by.into(),
        begun: w.now(),
        ended: w.now(),
        until: "2026-03-10".into(),
        title: "Today".into(),
        lead: "Lead.".into(),
        ..Issue::default()
    };
    store::issue_begin(&w.book, &i).unwrap();
    let items: Vec<Item> = (0..3)
        .map(|k| Item {
            id: format!("m-{}{k:02}", &id[2..]),
            issue: i.id.clone(),
            letter: l.id.clone(),
            pos: k,
            topic: l.topics[k as usize % 2].id.clone(),
            topic_name: l.topics[k as usize % 2].name.clone(),
            title: format!("Story {k}"),
            url: format!("https://news.example/{k}"),
            host: "news.example".into(),
            image_url: "https://img.example/a.png".into(),
            ..Item::default()
        })
        .collect();
    store::issue_done(
        &w.book,
        &Issue {
            state: "done".into(),
            ..i.clone()
        },
        &items,
        &[],
    )
    .unwrap();
    store::issue(&w.book, id).unwrap().unwrap()
}

/// Waits until no sending of L is under way.
fn sent(n: &News, l: &Letter) {
    for _ in 0..500 {
        if !n.sending_now(&l.id) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the sending did not end");
}

fn kept(w: &W, issue: &str) -> Vec<store::Sent> {
    store::sent_of_issue(&w.book, issue).unwrap()
}

#[test]
fn where_an_issue_goes_is_judged_and_kept_apart_from_the_newsletter_s_form() {
    let w = W::new();
    let n = w.news();
    let (l, _) = world(&w, &n, "hand");
    assert_eq!(l.send.email.to, vec![A1, A2]);
    assert_eq!((l.send.when.as_str(), l.send.link), ("hand", false));
    let set = |b: Value| {
        sturnus_base::with_lang(Some(sturnus_base::Lang::En), || {
            n.send_set(&l.id, b.as_object().unwrap()).unwrap()
        })
    };
    for (b, says) in [
        (
            json!({"email": {"service": "resend", "to": [format!("{A1},{A2}")]}}),
            "not one email address",
        ),
        (
            json!({"email": {"service": "resend", "to": format!("{A1}\nBcc <x@mail.example>")}}),
            "not one email address",
        ),
        (
            json!({"email": {"service": "resend", "to": ["a b@mail.example"]}}),
            "not one email address",
        ),
        (
            json!({"sms": {"service": "twilio", "to": ["2025550142"]}}),
            "not one number",
        ),
        (
            json!({"sms": {"service": "twilio", "to": ["+1 (202) 555-0142"]}}),
            "not one number",
        ),
        (
            json!({"email": {"service": "resend", "to": (1..=6).map(|k| format!("r{k}@mail.example")).collect::<Vec<_>>()}}),
            "5 recipients",
        ),
        (
            json!({"email": {"service": "twilio", "to": [A1]}}),
            "no email send service twilio",
        ),
        (
            json!({"sms": {"service": "made-up", "to": [N1]}}),
            "no SMS send service",
        ),
        (json!({"when": "always"}), "When to send"),
    ] {
        let e = set(b.clone()).unwrap_err();
        assert!(e.1.contains(says), "{b}: {e:?}");
    }
    // (nothing changed by a refusal; the same address twice is once; spaces and - in a number taken out)
    assert_eq!(n.letter(&l.id).unwrap().unwrap().send, l.send);
    let s = set(json!({"email": {"service": "resend", "to": [A1, A1, "", A2]},
                       "sms": {"service": "twilio", "to": "+1 202-555-0142"}, "when": "clock", "link": true}))
    .unwrap();
    assert_eq!(
        (s.email.to.len(), s.sms.to.clone(), s.link),
        (2, vec![N1.to_string()], true)
    );
    assert_eq!(s.at, w.now());
    // (the newsletter's own form keeps it as it was, whatever it sends)
    let mut body = letter_body("Renamed", &[("Rust", "")], json!({"send": {"when": "off"}}));
    body.insert("id".into(), json!(l.id));
    let kept = n.letter_set(&body).unwrap().unwrap();
    assert_eq!(
        (kept.name.as_str(), kept.send.when.as_str()),
        ("Renamed", "clock")
    );
    assert_eq!(
        n.letter(&l.id).unwrap().unwrap().send.email.to,
        vec![A1, A2]
    );
}

#[test]
fn an_issue_is_sent_by_hand_one_request_a_recipient_and_kept() {
    let w = W::new();
    let n = w.news();
    let (l, i) = world(&w, &n, "hand");
    n.send_issue(&l.id, &i.id).unwrap().unwrap();
    sent(&n, &l);
    let posted = w.posted.lock().unwrap().clone();
    assert_eq!(posted.len(), 3, "one request a recipient");
    let to: Vec<String> = posted
        .iter()
        .map(|b| {
            let body = String::from_utf8(b.body.clone().unwrap().1).unwrap();
            if b.url.contains("twilio") {
                body.split('&').next().unwrap().to_string()
            } else {
                serde_json::from_str::<Value>(&body).unwrap()["to"]
                    .as_str()
                    .unwrap()
                    .to_string()
            }
        })
        .collect();
    assert_eq!(
        to,
        vec![
            A1.to_string(),
            A2.to_string(),
            "To=%2B12025550142".to_string()
        ]
    );
    let email: Value = serde_json::from_slice(&posted[0].body.clone().unwrap().1).unwrap();
    assert_eq!(email["subject"], "Daily · 2026年3月10日 · Today");
    assert!(
        email["html"]
            .as_str()
            .unwrap()
            .contains("src=\"https://img.example/a.png\"")
    );
    assert!(email["text"].as_str().unwrap().contains("Story 0"));
    // (each message its own id made once)
    let once: Vec<&str> = posted[..2]
        .iter()
        .map(|b| {
            b.headers
                .iter()
                .find(|(k, _)| k == "Idempotency-Key")
                .unwrap()
                .1
                .as_str()
        })
        .collect();
    assert!(
        once.iter()
            .all(|o| o.len() == 32 && o.bytes().all(|b| b.is_ascii_hexdigit()))
    );
    assert_ne!(once[0], once[1]);
    let rows = kept(&w, &i.id);
    assert_eq!(rows.len(), 2);
    let email_row = rows.iter().find(|r| r.kind == "email").unwrap();
    assert_eq!(
        (
            email_row.state.as_str(),
            email_row.by.as_str(),
            email_row.count,
            email_row.name.as_str()
        ),
        ("sent", "hand", 2, "Resend")
    );
    assert_eq!(email_row.results[1]["to"], A2);
    assert_eq!(email_row.results[1]["ok"], true);
    // (sent again by hand: a new message with a new id, so that a service which keeps ids delivers it)
    w.later(60.0);
    n.send_issue(&l.id, &i.id).unwrap().unwrap();
    sent(&n, &l);
    let again = w.posted.lock().unwrap().clone();
    assert_eq!(again.len(), 6);
    let second = &again[3]
        .headers
        .iter()
        .find(|(k, _)| k == "Idempotency-Key")
        .unwrap()
        .1;
    assert!(second.len() == 32 && !once.contains(&second.as_str()));
    // (a test message: says it is one, to that kind's recipients, its own id each time)
    w.later(3601.0);
    n.send_test(&l.id, "email").unwrap().unwrap();
    sent(&n, &l);
    let t = w.posted.lock().unwrap()[6].clone();
    let body: Value = serde_json::from_slice(&t.body.unwrap().1).unwrap();
    assert!(
        body["subject"].as_str().unwrap().contains("测试邮件"),
        "{body}"
    );
    assert_eq!(
        store::sent_tests(&w.book, &l.id, 5).unwrap()[0].state,
        "sent"
    );
    // (an issue not made, a newsletter whose sending is off, a kind not set: refused, nothing sent)
    assert!(n.send_issue(&l.id, "i-9999999999").unwrap().is_err());
    n.send_set(
        &l.id,
        json!({"email": {"service": "resend", "to": [A1]}, "when": "off"})
            .as_object()
            .unwrap(),
    )
    .unwrap()
    .unwrap();
    assert!(n.send_issue(&l.id, &i.id).unwrap().is_err());
    assert!(n.send_test(&l.id, "sms").unwrap().is_err());
    assert_eq!(w.posted.lock().unwrap().len(), 8);
}

#[test]
fn four_sendings_an_hour_a_newsletter() {
    let w = W::new();
    let n = w.news();
    let (l, i) = world(&w, &n, "hand");
    // (an issue by email and SMS: two; two tests: four)
    n.send_issue(&l.id, &i.id).unwrap().unwrap();
    sent(&n, &l);
    n.send_test(&l.id, "email").unwrap().unwrap();
    sent(&n, &l);
    n.send_test(&l.id, "sms").unwrap().unwrap();
    sent(&n, &l);
    let e = sturnus_base::with_lang(Some(sturnus_base::Lang::En), || {
        n.send_test(&l.id, "email").unwrap().unwrap_err()
    });
    assert!(e.1.contains("4 sendings an hour"), "{e:?}");
    assert!(n.send_issue(&l.id, &i.id).unwrap().is_err());
    w.later(3601.0);
    n.send_test(&l.id, "email").unwrap().unwrap();
    sent(&n, &l);
}

/// The one more try, exactly in the cases where it cannot send a message twice: no connection made at all; 429 or
/// 503; and, for a service whose file gives each message an id made once, also no answer in time, a connection broken
/// or any 5xx; never after another 4xx, a redirect, or a 2xx its file does not take.
#[test]
fn one_more_try_only_where_it_cannot_send_a_message_twice() {
    let w = W::new();
    let mut n = w.news();
    world(&w, &n, "hand");
    let calls = Arc::new(AtomicUsize::new(0));
    let fail: Arc<Mutex<Option<sturnus_news::send::Posted>>> = Arc::default();
    let (c2, f2) = (calls.clone(), fail.clone());
    n.post = Arc::new(move |_, _| {
        c2.fetch_add(1, Ordering::SeqCst);
        f2.lock().unwrap().clone().unwrap()
    });
    let resend = n.send_ready("resend", "email").unwrap();
    let twilio = n.send_ready("twilio", "sms").unwrap();
    let postmark = {
        n.send_secret_set("postmark", false, Some(KEY)).unwrap();
        n.send_from_set("postmark", "news@mail.example")
            .unwrap()
            .unwrap();
        n.send_ready("postmark", "email").unwrap()
    };
    assert!(resend.service.uses("once") && !twilio.service.uses("once"));
    let m = sturnus_news::send::Message {
        to: A1.into(),
        once: "0".repeat(32),
        ..Default::default()
    };
    let ok = |s: u16| Ok((s, b"{}".to_vec()));
    let no = |f: Fault| Err(Failed::new("made-up", f));
    // (MAYBE: the service may have taken the message, and it is said so, never as not handed over)
    for (got, tries_once, tries_not, maybe) in [
        (no(Fault::Unreached), 2, 2, false),
        (ok(429), 2, 2, false),
        (ok(503), 2, 2, false),
        (ok(500), 2, 1, true),
        (ok(502), 2, 1, true),
        (no(Fault::Late), 2, 1, true),
        (no(Fault::Cut), 2, 1, true),
        (no(Fault::Other), 1, 1, false),
        (ok(400), 1, 1, false),
        (ok(401), 1, 1, false),
        (ok(404), 1, 1, false),
        (ok(422), 1, 1, false),
        // (307 and 308 ask for the same request elsewhere: not carried out. Another 3xx may answer one that was)
        (ok(307), 1, 1, false),
        (ok(308), 1, 1, false),
        (ok(302), 1, 1, true),
        (ok(303), 1, 1, true),
        (ok(304), 1, 1, true),
    ] {
        for (r, tries) in [(&resend, tries_once), (&twilio, tries_not)] {
            *fail.lock().unwrap() = Some(got.clone());
            calls.store(0, Ordering::SeqCst);
            let o = n.try_one(r, &m, &[]);
            assert!(!o.ok);
            assert_eq!(
                (calls.load(Ordering::SeqCst), o.tries as usize, o.maybe),
                (tries, tries, maybe),
                "{} {got:?}",
                r.service.id
            );
            let (zh, en) = o.why.clone().unwrap();
            assert_eq!(
                (
                    en.contains("it may have taken the message"),
                    zh.contains("可能已经收下了")
                ),
                (maybe, maybe),
                "{en} / {zh}"
            );
            assert!(
                maybe || !en.contains("may have"),
                "what was not taken is not said as perhaps taken: {en}"
            );
            assert!(
                !maybe || (!en.contains("Not handed") && !zh.contains("没交给")),
                "what may have been taken is never said as not handed over: {en} / {zh}"
            );
        }
    }
    // (no connection: nothing left the machine, and it says so)
    *fail.lock().unwrap() = Some(no(Fault::Unreached));
    let o = n.try_one(&twilio, &m, &[]);
    assert!(
        o.why
            .as_ref()
            .unwrap()
            .1
            .starts_with("Twilio: made-up; nothing was handed over"),
        "{o:?}"
    );
    // (an answer that began with a status and did not come through whole is read by that status: a 200 is taken,
    // a 500 may have been)
    let cut = |status: u16| {
        Err(Failed {
            status,
            ..Failed::new("made-up", Fault::Cut)
        })
    };
    *fail.lock().unwrap() = Some(cut(200));
    assert!(n.try_one(&twilio, &m, &[]).ok);
    *fail.lock().unwrap() = Some(cut(500));
    let o = n.try_one(&twilio, &m, &[]);
    assert!(!o.ok && o.maybe && o.status == 500, "{o:?}");
    // (Postmark takes only 200: a 201 is not taken, and not tried again, as it may have been taken)
    *fail.lock().unwrap() = Some(ok(201));
    calls.store(0, Ordering::SeqCst);
    let o = n.try_one(&postmark, &m, &[]);
    assert!(!o.ok && o.maybe && o.tries == 1 && calls.load(Ordering::SeqCst) == 1);
    *fail.lock().unwrap() = Some(ok(201));
    assert!(n.try_one(&resend, &m, &[]).ok);
    // (the first try may have been taken and the second fails another way, with no connection, a 429, a refusal:
    // the message is still one that may have been taken, and both reasons are said. It was said as not handed over,
    // by the second try alone, and a person sends again on that)
    let two = |first: sturnus_news::send::Posted, second: sturnus_news::send::Posted| {
        let k = Arc::new(AtomicUsize::new(0));
        let post: sturnus_news::send::Post = Arc::new(move |_, _| {
            if k.fetch_add(1, Ordering::SeqCst) == 0 {
                first.clone()
            } else {
                second.clone()
            }
        });
        post
    };
    for first in [no(Fault::Late), no(Fault::Cut), ok(500)] {
        for second in [no(Fault::Unreached), ok(429), ok(401), ok(404), ok(307)] {
            n.post = two(first.clone(), second.clone());
            let o = n.try_one(&resend, &m, &[]);
            assert_eq!(
                (o.ok, o.tries, o.maybe),
                (false, 2, true),
                "{first:?} then {second:?}: {o:?}"
            );
            let (zh, en) = o.why.unwrap();
            assert!(
                en.starts_with("Resend: ")
                    && en.contains("; tried once more: ")
                    && en.ends_with(
                        ". The first time it may have taken the message; it is not sent again"
                    )
                    && zh.contains("；又试了一次：")
                    && zh.ends_with("。第一次它可能已经收下了；不会再发"),
                "{en} / {zh}"
            );
            // (and nothing in it says of the message what is true of the second try only: that is what a person
            // sends again on)
            for not in ["nothing was handed over", "Not handed", "not handed"] {
                assert!(!en.contains(not), "{en}");
            }
            for not in ["没交给", "什么都没交出去"] {
                assert!(!zh.contains(not), "{zh}");
            }
        }
        // (taken on the second try: taken)
        n.post = two(first.clone(), ok(200));
        let o = n.try_one(&resend, &m, &[]);
        assert_eq!((o.ok, o.tries, o.maybe), (true, 2, false), "{first:?}");
    }
    // (a first try that took nothing leaves nothing behind: no connection, then a refusal, is not handed over)
    n.post = two(no(Fault::Unreached), ok(401));
    let o = n.try_one(&resend, &m, &[]);
    assert_eq!((o.ok, o.tries, o.maybe), (false, 2, false), "{o:?}");
}

/// A whole sending whose every first try may have been taken and whose second try finds no connection is kept, and so
/// shown, as one that may have been handed over: never as failed, which the page says as 「没交给」.
#[test]
fn a_sending_whose_first_try_may_have_been_taken_is_never_kept_as_not_handed_over() {
    let w = W::new();
    let mut n = w.news();
    let (l, i) = world(&w, &n, "hand");
    let seen: Arc<Mutex<Vec<Vec<u8>>>> = Arc::default();
    n.post = Arc::new(move |b: &Built, _| {
        let body = b.body.clone().map(|(_, b)| b).unwrap_or_default();
        let mut seen = seen.lock().unwrap();
        let again = seen.contains(&body);
        seen.push(body);
        Err(Failed::new(
            "made-up",
            if again { Fault::Unreached } else { Fault::Late },
        ))
    });
    n.send_issue(&l.id, &i.id).unwrap().unwrap();
    sent(&n, &l);
    let rows = kept(&w, &i.id);
    assert_eq!(rows.len(), 2);
    for r in &rows {
        assert_eq!(r.state, "maybe", "{}: {:?}", r.kind, r.why);
        for x in r.results.as_array().unwrap() {
            assert_eq!(x["maybe"], json!(true), "{x}");
            // (Resend's messages carry an id made once and were tried again; Twilio's were not)
            assert_eq!(x["tries"], json!(if r.kind == "email" { 2 } else { 1 }));
        }
    }
    let email = rows.iter().find(|r| r.kind == "email").unwrap();
    let shown = serde_json::to_string(&json!([email.why, email.results])).unwrap();
    assert!(
        shown.contains("又试了一次")
            && !shown.contains("没交给")
            && !shown.contains("什么都没交出去"),
        "{shown}"
    );
}

/// A stand-in service on 127.0.0.1 that counts what it is sent: a message it fails is sent once more only where it
/// cannot arrive twice, and then with the same id.
#[test]
fn a_stand_in_service_is_never_sent_the_same_message_twice() {
    let w = W::new();
    let mut n = w.news();
    let stand = Stand::new();
    n.post = Arc::new(sturnus_news::send::post);
    let dir = sturnus_news::send::own_folder();
    std::fs::create_dir_all(&dir).unwrap();
    for (id, once) in [("plain", false), ("with-once", true)] {
        let mut heads = json!({});
        if once {
            heads["X-Once"] = json!("{{once}}");
        }
        std::fs::write(
            dir.join(format!("{id}.json")),
            json!({"format": "sturnus.news.send/1", "id": id, "kind": "email", "name": id,
                   "request": {"method": "POST", "url": format!("http://127.0.0.1:{}/{id}", stand.port), "headers": heads,
                               "json": {"to": "{{to}}", "subject": "{{subject}}", "text": "{{text}}"}}})
            .to_string(),
        )
        .unwrap();
        let (all, _) = n.send_services();
        let s = all.into_iter().find(|s| s.id == id).unwrap();
        assert!(s.usable(), "{:?}", s.faults);
        n.send_trust_set(id, &s.sha, true).unwrap().unwrap();
    }
    let l = n
        .letter_set(&letter_body(
            "Daily",
            &[("Rust", ""), ("Go", "")],
            json!({}),
        ))
        .unwrap()
        .unwrap();
    let i = issue(&w, &l, "hand", "i-0000000002");
    let count = |path: &str| stand.got().iter().filter(|g| g.path == path).count();
    // (a 500 may have been taken: the sending is kept as that; a 503 and a 400 took nothing)
    for (status, id, each, state) in [
        (500, "plain", 1, "maybe"),
        (500, "with-once", 2, "maybe"),
        (503, "plain", 2, "failed"),
        (400, "with-once", 1, "failed"),
    ] {
        stand.on(&format!("/{id}"), Reply::status(status));
        let before = count(&format!("/{id}"));
        n.send_set(
            &l.id,
            json!({"email": {"service": id, "to": [A1, A2]}, "when": "hand"})
                .as_object()
                .unwrap(),
        )
        .unwrap()
        .unwrap();
        w.later(3601.0);
        n.send_issue(&l.id, &i.id).unwrap().unwrap();
        sent(&n, &l);
        assert_eq!(count(&format!("/{id}")) - before, 2 * each, "{status} {id}");
        let row = &kept(&w, &i.id)[0];
        assert_eq!(
            (
                row.state.as_str(),
                row.results[0]["tries"].clone(),
                row.results[0]["maybe"].clone()
            ),
            (state, json!(each), json!(state == "maybe"))
        );
    }
    // (the two tries of one message carry one id)
    let ids: Vec<String> = stand
        .got()
        .iter()
        .filter(|g| g.path == "/with-once")
        .filter_map(|g| g.head("x-once").map(String::from))
        .collect();
    assert_eq!(ids[0], ids[1]);
    assert_ne!(ids[1], ids[2]);
    assert_eq!(ids[0].len(), 32);
    // (the same issue sent again by hand is a new message to each: a service must not take it for the failed one)
    assert_eq!((ids.len(), &ids[2]), (6, &ids[3]));
    assert!(ids[4] != ids[0] && ids[5] != ids[2] && ids[4] != ids[5]);
}

#[test]
fn an_issue_goes_out_by_the_clock_once_whatever_becomes_of_it() {
    let w = W::new();
    let n = w.news();
    let (l, i) = world(&w, &n, "clock");
    let posted = || w.posted.lock().unwrap().len();
    n.send_pass(w.now()).unwrap();
    sent(&n, &l);
    assert_eq!(posted(), 3);
    let rows = kept(&w, &i.id);
    assert!(
        rows.iter().all(|r| r.by == "clock" && r.state == "sent"),
        "{rows:?}"
    );
    // (once: again, and in a plugin begun anew over the same record)
    w.later(60.0);
    n.send_pass(w.now()).unwrap();
    sent(&n, &l);
    let again = w.news();
    again.send_pass(w.now()).unwrap();
    sent(&again, &l);
    assert_eq!(posted(), 3);
    // (by hand besides: always there)
    n.send_issue(&l.id, &i.id).unwrap().unwrap();
    sent(&n, &l);
    assert_eq!(posted(), 6);
    // (one the service may have taken, a 500: kept as that, not sent again by the clock)
    w.later(3601.0);
    let mut f = w.news();
    f.post = Arc::new(|_, _| Ok((500, b"down".to_vec())));
    let j = issue(&w, &l, "clock", "i-0000000003");
    f.send_pass(w.now()).unwrap();
    sent(&f, &l);
    assert!(kept(&w, &j.id).iter().all(|r| r.state == "maybe"));
    w.later(600.0);
    n.send_pass(w.now()).unwrap();
    sent(&n, &l);
    assert_eq!(posted(), 6);
    // (one a deck that ended left being sent: kept as maybe handed over when the plugin begins, and not sent again)
    let k = issue(&w, &l, "clock", "i-0000000004");
    store::sent_begin(
        &w.book,
        &[store::Sent {
            id: "s-left00000000".into(),
            letter: l.id.clone(),
            issue: k.id.clone(),
            kind: "email".into(),
            service: "resend".into(),
            by: "clock".into(),
            state: "sending".into(),
            begun: w.now(),
            ..Default::default()
        }],
        false,
    )
    .unwrap();
    assert_eq!(w.news().note_interrupted_sendings().unwrap(), 1);
    // (some of it may have been handed over: said as that)
    assert_eq!(kept(&w, &k.id)[0].state, "maybe");
    n.send_pass(w.now()).unwrap();
    sent(&n, &l);
    assert_eq!(posted(), 6);
    // (one the person sent by hand before the clock's pass: not sent again by the clock)
    w.later(3601.0);
    let h = issue(&w, &l, "clock", "i-0000000008");
    n.send_issue(&l.id, &h.id).unwrap().unwrap();
    sent(&n, &l);
    assert_eq!(posted(), 9);
    n.send_pass(w.now()).unwrap();
    sent(&n, &l);
    assert_eq!(posted(), 9);
    assert!(kept(&w, &h.id).iter().all(|r| r.by == "hand"));
    // (an issue made by hand, one made before the sending was set, one too old: not by the clock)
    issue(&w, &l, "hand", "i-0000000005");
    n.send_pass(w.now()).unwrap();
    sent(&n, &l);
    assert_eq!(posted(), 9);
    let m = issue(&w, &l, "clock", "i-0000000006");
    w.later(1.0);
    n.send_set(
        &l.id,
        json!({"email": {"service": "resend", "to": [A1]}, "when": "clock"})
            .as_object()
            .unwrap(),
    )
    .unwrap()
    .unwrap();
    n.send_pass(w.now()).unwrap();
    sent(&n, &l);
    assert!(kept(&w, &m.id).is_empty());
    w.later(1.0);
    let old = issue(&w, &l, "clock", "i-0000000007");
    w.later(13.0 * 3600.0);
    n.send_pass(w.now()).unwrap();
    sent(&n, &l);
    assert!(kept(&w, &old.id).is_empty());
    assert_eq!(posted(), 9);
    // (several made by hand since the clock's do not hide it)
    let c = issue(&w, &l, "clock", "i-0000000009");
    for k in 10..16 {
        w.later(1.0);
        issue(&w, &l, "hand", &format!("i-00000000{k}"));
    }
    n.send_pass(w.now()).unwrap();
    sent(&n, &l);
    assert_eq!((kept(&w, &c.id).len(), posted()), (1, 10));
}

#[test]
fn not_by_the_clock_when_off_or_by_hand_and_nothing_in_a_deck_to_try_things_on() {
    let w = W::new();
    let mut n = w.news();
    for when in ["off", "hand"] {
        let (l, i) = world(&w, &n, when);
        n.send_pass(w.now()).unwrap();
        sent(&n, &l);
        assert!(kept(&w, &i.id).is_empty(), "{when}");
        n.letter_drop(&l.id).unwrap();
    }
    assert_eq!(w.posted.lock().unwrap().len(), 0);
    // (STURNUS_DRY: refused in plain words, nothing kept, and the clock sends nothing)
    let (l, i) = world(&w, &n, "clock");
    n.dry = true;
    let e = sturnus_base::with_lang(Some(sturnus_base::Lang::En), || {
        n.send_issue(&l.id, &i.id).unwrap().unwrap_err()
    });
    assert!(e.1.contains("nothing is sent"), "{e:?}");
    assert!(n.send_test(&l.id, "email").unwrap().is_err());
    assert_eq!(n.pass(), sturnus_news::make::PASS);
    sent(&n, &l);
    assert!(kept(&w, &i.id).is_empty());
    assert!(store::sent_tests(&w.book, &l.id, 5).unwrap().is_empty());
    assert_eq!(w.posted.lock().unwrap().len(), 0);
}

#[test]
fn the_link_back_only_when_switched_on_and_known() {
    let w = W::new();
    let mut n = w.news();
    w.config
        .set_saved(
            json!({"https": true, "https_port": 7443, "port": 7788})
                .as_object()
                .unwrap()
                .clone(),
        )
        .unwrap();
    let (l, i) = world(&w, &n, "hand");
    let html_of = |w: &W, k: usize| -> String {
        let b = w.posted.lock().unwrap()[k].clone();
        let v: Value = serde_json::from_slice(&b.body.unwrap().1).unwrap();
        v["html"].as_str().unwrap().to_string()
    };
    let sms_of = |w: &W, k: usize| -> String {
        String::from_utf8(w.posted.lock().unwrap()[k].clone().body.unwrap().1).unwrap()
    };
    // (not switched on, though the deck has an address)
    n.tailnet = Arc::new(Named("deck.tail.example".into()));
    n.send_issue(&l.id, &i.id).unwrap().unwrap();
    sent(&n, &l);
    assert!(!html_of(&w, 0).contains("#/news") && !sms_of(&w, 2).contains("%23%2Fnews"));
    w.later(3601.0);
    // (switched on: the issue on the deck, by its name on the private network)
    n.send_set(
        &l.id,
        json!({"email": {"service": "resend", "to": [A1]}, "sms": {"service": "twilio", "to": [N1]}, "when": "hand", "link": true})
            .as_object()
            .unwrap(),
    )
    .unwrap()
    .unwrap();
    n.send_issue(&l.id, &i.id).unwrap().unwrap();
    sent(&n, &l);
    let to = format!(
        "https://deck.tail.example:7443/#/news/l/{}/i/{}",
        l.id, i.id
    );
    assert!(
        html_of(&w, 3).contains(&format!("href=\"{to}\"")),
        "{}",
        html_of(&w, 3)
    );
    assert!(sms_of(&w, 4).contains(&sturnus_news::files::pct(&to)));
    // (switched on, and the deck on no tailnet: none)
    w.later(3601.0);
    n.tailnet = Arc::new(sturnus_deck::tailnet::NoTailnet);
    n.send_issue(&l.id, &i.id).unwrap().unwrap();
    sent(&n, &l);
    assert!(!html_of(&w, 5).contains("#/news"));
}

/// The key and the account are in no answer, record, log or error, also when the service says the whole request back.
#[test]
fn the_key_and_the_account_are_in_no_record_log_or_reason() {
    let w = W::new();
    let mut n = w.news();
    let (l, i) = world(&w, &n, "hand");
    n.post = Arc::new(|b: &Built, _| {
        Ok((
            401,
            format!("{{\"error\": \"bad credentials in {b:?}\"}}").into_bytes(),
        ))
    });
    n.send_issue(&l.id, &i.id).unwrap().unwrap();
    sent(&n, &l);
    let rows = kept(&w, &i.id);
    let shown = serde_json::to_string(
        &rows
            .iter()
            .map(|r| json!([r.results, r.why]))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    assert!(shown.contains("401"), "{shown}");
    let basic = sturnus_news::send::basic(ACCOUNT, KEY);
    for secret in [
        KEY,
        ACCOUNT,
        &KEY[..12],
        &ACCOUNT[..14],
        basic.trim_start_matches("Basic "),
    ] {
        assert!(!shown.contains(secret), "{secret} in {shown}");
        assert!(!w::log().contains(secret), "{secret} in the log");
        assert!(!holds(&w.record_bytes(), secret), "{secret} in the record");
    }
    // (the service said the recipients back, and the reason kept for the person quotes it: the log says how the
    // sending went and names no recipient)
    assert!(shown.contains(A1) || shown.contains(N1), "{shown}");
    let log = w::log();
    assert!(
        log.contains("through resend") || log.contains("through twilio"),
        "{log}"
    );
    for to in [A1, A2, N1] {
        assert!(!log.contains(to), "{to} in the log");
    }
}

/// What a sending came to is summed from what became of each message: one the service may have taken is never
/// counted, nor said, as not handed over.
#[test]
fn a_sending_is_summed_from_what_became_of_each_message() {
    use sturnus_news::sending::{Outcome, summed};
    let o = |ok: bool, maybe: bool, w: &str| Outcome {
        ok,
        status: 0,
        tries: 1,
        why: (!ok).then(|| (format!("{w}（中文）"), w.to_string())),
        maybe,
    };
    let (taken, refused, late) = (
        o(true, false, ""),
        o(false, false, "refused"),
        o(false, true, "late"),
    );
    let said = |all: &[Outcome]| {
        let (state, w) = summed(all);
        (state, w.map(|w| w.1).unwrap_or_default())
    };
    assert_eq!(
        said(&[taken.clone(), taken.clone()]),
        ("sent", String::new())
    );
    assert_eq!(
        said(std::slice::from_ref(&refused)),
        ("failed", "refused".into())
    );
    assert_eq!(said(std::slice::from_ref(&late)), ("maybe", "late".into()));
    assert_eq!(
        said(&[refused.clone(), o(false, false, "other")]),
        ("failed", "refused".into())
    );
    assert_eq!(
        said(&[refused.clone(), late.clone()]),
        ("maybe", "1 of 2 may have been handed over: late".into())
    );
    assert_eq!(
        said(&[taken.clone(), refused.clone()]),
        ("partly", "1 of 2 handed over; of the rest: refused".into())
    );
    assert_eq!(
        said(&[taken.clone(), refused.clone(), late.clone()]),
        (
            "partly",
            "1 of 3 handed over, and 1 more may have been: late".into()
        )
    );
    assert_eq!(
        summed(&[refused, late]).1.unwrap().0,
        "2 个里有 1 个可能已经交出去：late（中文）"
    );
}

/// What does not count against the hour's bound: a sending that ended before any request was made (its service not
/// set up). And a recipient written twice, also in another case, is one.
#[test]
fn only_what_was_tried_counts_and_a_recipient_twice_is_one() {
    let w = W::new();
    let n = w.news();
    let (l, _) = world(&w, &n, "clock");
    // (the key of the email's service taken away: by the clock, the email is kept as failed with no request made,
    // the SMS goes out)
    n.send_secret_set("resend", false, None).unwrap();
    w.later(60.0);
    let i = issue(&w, &l, "clock", "i-0000000002");
    n.send_pass(w.now()).unwrap();
    sent(&n, &l);
    let rows = kept(&w, &i.id);
    let state = |kind: &str| rows.iter().find(|r| r.kind == kind).unwrap().state.clone();
    assert_eq!(
        (state("email"), state("sms")),
        ("failed".to_string(), "sent".to_string())
    );
    assert_eq!(w.posted.lock().unwrap().len(), 1);
    assert_eq!(
        store::sent_since(&w.book, &l.id, w.now() - 3600.0).unwrap(),
        1
    );
    // (the plugin switched off before the first message: every recipient is kept as not sent, no request was made,
    // and nothing of it counts)
    n.send_secret_set("resend", false, Some(KEY)).unwrap();
    n.off.store(true, Ordering::SeqCst);
    n.send_issue(&l.id, &i.id).unwrap().unwrap();
    sent(&n, &l);
    n.off.store(false, Ordering::SeqCst);
    let rows = kept(&w, &i.id);
    assert_eq!(rows.len(), 4);
    assert_eq!(
        rows.iter()
            .filter(|r| r.by == "hand" && r.state == "failed" && r.results != json!([]))
            .count(),
        2,
        "{rows:?}"
    );
    assert_eq!(w.posted.lock().unwrap().len(), 1);
    assert_eq!(
        store::sent_since(&w.book, &l.id, w.now() - 3600.0).unwrap(),
        1
    );
    // (the same address in another case, and the same number written apart: one each)
    let kept = n
        .send_set(
            &l.id,
            json!({"email": {"service": "resend", "to": format!("{A1}\nReader.One@Mail.Example\n{A2}")},
                   "sms": {"service": "twilio", "to": [N1, "+1 202 555 0142"]}, "when": "hand"})
            .as_object()
            .unwrap(),
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        (kept.email.to, kept.sms.to),
        (vec![A1.to_string(), A2.to_string()], vec![N1.to_string()])
    );
}

/// A newsletter saved from its form does not put back a sending changed meanwhile: what the form never sets is taken
/// from what is kept at that moment. (It was written back whole from a copy read a moment earlier, so a recipient
/// just taken away could come back.) A form is saved over and over on one thread while the sending is changed on
/// another: each change is still there after a save that was under way when it was made.
#[test]
fn a_form_saved_meanwhile_does_not_put_back_a_sending_just_changed() {
    let w = W::new();
    let n = w.news();
    let (l, _) = world(&w, &n, "hand");
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let saves = Arc::new(AtomicUsize::new(0));
    let saver = {
        let (n, id, stop, saves) = (n.clone(), l.id.clone(), stop.clone(), saves.clone());
        std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                let k = saves.fetch_add(1, Ordering::SeqCst);
                n.letter_set(&letter_body(
                    &format!("Daily {k}"),
                    &[("Rust", ""), ("Go", "")],
                    json!({"id": id}),
                ))
                .unwrap()
                .unwrap();
                // (and the other writers of a newsletter: a site blocked or let in, what was learned emptied)
                n.block(&id, "spam.example", k % 2 == 0).unwrap().unwrap();
                n.learned_set(&id, true).unwrap().unwrap();
            }
        })
    };
    for k in 0..60 {
        let to: Vec<&str> = if k % 2 == 0 { vec![A1] } else { vec![A1, A2] };
        n.send_set(
            &l.id,
            json!({"email": {"service": "resend", "to": to}, "when": "hand"})
                .as_object()
                .unwrap(),
        )
        .unwrap()
        .unwrap();
        // (two more saves begun: any save under way when the sending was set has ended by then)
        let seen = saves.load(Ordering::SeqCst);
        while saves.load(Ordering::SeqCst) < seen + 2 {
            assert!(!saver.is_finished(), "the saving thread ended early");
            std::thread::yield_now();
        }
        assert_eq!(
            n.letter(&l.id).unwrap().unwrap().send.email.to,
            to,
            "after change {k}"
        );
    }
    stop.store(true, Ordering::SeqCst);
    saver.join().unwrap();
    // (and the form's own fields were kept each time)
    assert!(n.letter(&l.id).unwrap().unwrap().name.starts_with("Daily "));
}
