//! A newsletter's fields and their bounds: what the page sends is judged whole before anything is kept; at most twelve
//! newsletters; the deck's search words of a topic stay while its name and line do; what this version does not know
//! of a newsletter is kept as it was; removing one takes its issues and ratings with it.

mod w;

use serde_json::{Value, json};
use sturnus_news::letter::{self, When};
use w::{W, letter_body};

fn refused(w: &W, body: Value) -> (String, String) {
    let n = w.news();
    sturnus_base::with_lang(Some(sturnus_base::Lang::En), || {
        n.letter_set(body.as_object().unwrap())
            .unwrap()
            .unwrap_err()
    })
}

#[test]
fn a_newsletter_is_kept_with_every_field_as_the_page_sent_it() {
    let w = W::new();
    let n = w.news();
    let body = letter_body(
        "Rust weekly",
        &[
            ("Rust releases", "new versions and what changed"),
            ("Async", ""),
        ],
        json!({"lang": "en", "when": {"kind": "week", "days": [5, 1, 5], "at": "08:15"}, "size": 12,
               "source": "brave", "wish": "No funding news.", "paused": true}),
    );
    let l = n.letter_set(&body).unwrap().unwrap();
    assert!(letter::an_id(&l.id, "l-"), "{}", l.id);
    assert_eq!(l.name, "Rust weekly");
    assert_eq!(l.lang, "en");
    assert_eq!(
        l.when,
        When::Week {
            days: vec![1, 5],
            at: 495
        }
    );
    assert_eq!((l.size, l.source.as_str(), l.paused), (12, "brave", true));
    assert_eq!(l.wish, "No funding news.");
    assert_eq!(l.topics.len(), 2);
    assert!(
        l.topics
            .iter()
            .all(|t| letter::an_id(&t.id, "t-") && t.on && t.weight == 0)
    );
    assert_eq!(n.letters().unwrap(), vec![l.clone()]);
    assert_eq!(n.letter(&l.id).unwrap(), Some(l.clone()));
    // (a new one is written in the page's language, eight items, Claude's own search, made by the clock)
    let zh = sturnus_base::with_lang(Some(sturnus_base::Lang::Zh), || {
        n.letter_set(&letter_body("每日", &[("模型", "")], json!({})))
            .unwrap()
            .unwrap()
    });
    assert_eq!(
        (zh.lang.as_str(), zh.size, zh.source.as_str()),
        ("zh", 8, "claude")
    );
    assert_eq!(zh.when, When::Day { at: 450 });
}

#[test]
fn what_is_out_of_bounds_is_refused_and_nothing_is_kept() {
    let w = W::new();
    let long = "x".repeat(61);
    let topic = |o: Value| json!({"name": "Topic", "topics": [o], "when": {"kind": "hand"}});
    for (body, says) in [
        (json!({"name": "", "topics": [{"name": "a"}]}), "a name"),
        (json!({"name": long, "topics": [{"name": "a"}]}), "60"),
        (json!({"name": "a", "topics": []}), "one topic"),
        (
            json!({"name": "a", "topics": (0..13).map(|i| json!({"name": format!("t{i}")})).collect::<Vec<_>>()}),
            "12 topics",
        ),
        (
            json!({"name": "a", "topics": [{"name": "a"}], "size": 2}),
            "3 to 20",
        ),
        (
            json!({"name": "a", "topics": [{"name": "a"}], "size": 21}),
            "3 to 20",
        ),
        (
            json!({"name": "a", "topics": [{"name": "a"}], "size": "many"}),
            "3 to 20",
        ),
        (
            json!({"name": "a", "topics": [{"name": "a"}], "wish": "w".repeat(2001)}),
            "2000",
        ),
        (
            json!({"name": "a", "topics": [{"name": "a"}], "lang": "fr"}),
            "Chinese or English",
        ),
        (
            json!({"name": "a", "topics": [{"name": "a"}], "source": "../x"}),
            "search service",
        ),
        (
            json!({"name": "a", "topics": [{"name": "a"}], "when": {"kind": "day", "at": "7:30"}}),
            "07:30",
        ),
        (
            json!({"name": "a", "topics": [{"name": "a"}], "when": {"kind": "week", "days": [0, 8], "at": "07:30"}}),
            "one day",
        ),
        (
            json!({"name": "a", "topics": [{"name": "a"}], "when": {"kind": "monthly"}}),
            "every day",
        ),
        (topic(json!({"name": ""})), "no name"),
        (topic(json!({"name": "a", "want": "w".repeat(301)})), "300"),
        (
            topic(json!({"name": "a", "words": ["a", "b", "c", "d"]})),
            "3 lines",
        ),
        (
            topic(json!({"name": "a", "words": ["w".repeat(121)]})),
            "120",
        ),
        (topic(json!({"name": "a", "weight": 3})), "+2"),
        (topic(json!({"name": "a", "weight": -3})), "+2"),
    ] {
        let (_, en) = refused(&w, body.clone());
        assert!(en.contains(says), "{body}: {en}");
    }
    assert!(w.news().letters().unwrap().is_empty());
    // (a line with a break in it is one line: what is wanted keeps its words)
    let l = w
        .news()
        .letter_set(
            topic(json!({"name": "a", "want": "one\ntwo"}))
                .as_object()
                .unwrap(),
        )
        .unwrap()
        .unwrap();
    assert_eq!(l.topics[0].want, "one two");
}

#[test]
fn twelve_newsletters_at_most() {
    let w = W::new();
    let n = w.news();
    for i in 0..12 {
        n.letter_set(&letter_body(&format!("n{i}"), &[("t", "")], json!({})))
            .unwrap()
            .unwrap();
    }
    let (_, en) = refused(
        &w,
        Value::Object(letter_body("one more", &[("t", "")], json!({}))),
    );
    assert!(en.contains("12 newsletters at most"), "{en}");
    assert_eq!(n.letters().unwrap().len(), 12);
    // (one that is there is still changed)
    let first = n.letters().unwrap()[0].clone();
    let mut b = letter_body("renamed", &[("t", "")], json!({}));
    b.insert("id".into(), json!(first.id));
    assert_eq!(n.letter_set(&b).unwrap().unwrap().name, "renamed");
    let mut b = letter_body("gone", &[("t", "")], json!({}));
    b.insert("id".into(), json!("l-00000000"));
    assert!(n.letter_set(&b).unwrap().is_err());
}

/// A topic keeps the search words the deck wrote for it while its name and its line stay; changed, they are written
/// anew. A newsletter keeps what the page does not send (blocked sites, what was learned), where its issues are sent
/// (set by its own action only), and every field this version does not know.
#[test]
fn a_change_keeps_what_it_does_not_touch() {
    let w = W::new();
    let n = w.news();
    let l = n
        .letter_set(&letter_body(
            "L",
            &[("Rust", "releases"), ("Go", "")],
            json!({}),
        ))
        .unwrap()
        .unwrap();
    // (the deck's words, as a run keeps them; a field of a later version; a blocked site; what was learned)
    let mut kept = l.clone();
    for t in &mut kept.topics {
        t.deck_words = vec![format!("{} news", t.name)];
        t.deck_for = letter::words_key(&t.name, &t.want);
    }
    kept.blocked = vec!["spam.example".into()];
    kept.learned.text = "More on releases.".into();
    kept.rest
        .insert("later".into(), json!({"a field of a later version": 1}));
    kept.send = letter::Sending {
        email: letter::Way {
            service: "resend".into(),
            to: vec!["a@mail.example".into()],
        },
        when: "hand".into(),
        ..letter::Sending::default()
    };
    sturnus_news::store::letter_put(&w.book, &kept).unwrap();
    let again = n.letter(&l.id).unwrap().unwrap();
    assert_eq!(again, kept);
    // (the page changes the second topic's line and nothing of the first)
    let mut b = letter_body("L2", &[], json!({}));
    b.insert("id".into(), json!(l.id));
    b.insert(
        "topics".into(),
        json!([
            {"id": kept.topics[0].id, "name": "Rust", "want": "releases", "weight": 2},
            {"id": kept.topics[1].id, "name": "Go", "want": "generics"},
            {"name": "New", "on": false},
        ]),
    );
    b.insert("send".into(), json!("from the page: not taken"));
    let changed = n.letter_set(&b).unwrap().unwrap();
    assert_eq!(changed.topics[0].search_words(), vec!["Rust news"]);
    assert_eq!(changed.topics[0].weight, 2);
    assert!(changed.topics[1].needs_words());
    assert!(!changed.topics[2].on && letter::an_id(&changed.topics[2].id, "t-"));
    assert_eq!(changed.blocked, vec!["spam.example"]);
    assert_eq!(changed.learned.text, "More on releases.");
    assert_eq!(
        changed.rest.get("later"),
        Some(&json!({"a field of a later version": 1}))
    );
    assert_eq!(changed.send, kept.send);
    assert!(!changed.rest.contains_key("send"));
    // (the person's own words win over the deck's)
    let mut b = letter_body("L2", &[], json!({}));
    b.insert("id".into(), json!(l.id));
    b.insert(
        "topics".into(),
        json!([{"id": kept.topics[0].id, "name": "Rust", "want": "releases", "words": "rust 1.9\nrustc"}]),
    );
    let mine = n.letter_set(&b).unwrap().unwrap();
    assert_eq!(mine.topics[0].search_words(), vec!["rust 1.9", "rustc"]);
}

#[test]
fn what_the_record_holds_is_read_with_the_same_bounds() {
    let w = W::new();
    let n = w.news();
    let l = n
        .letter_set(&letter_body("L", &[("t", "")], json!({})))
        .unwrap()
        .unwrap();
    // (written by hand into the record: out of bounds, of another kind, no newsletter at all)
    w.book
        .tx(|c| {
            let mut v = l.json();
            v["size"] = json!(500);
            v["topics"][0]["weight"] = json!(9);
            v["blocked"] = json!(["ok.example", "not a host", 7, "ok.example"]);
            v["source"] = json!("../../x");
            c.execute(
                "UPDATE nw_letters SET body = ? WHERE id = ?",
                rusqlite::params![v.to_string(), l.id],
            )?;
            c.execute(
                "INSERT INTO nw_letters (id, made, body) VALUES ('x', 0, '{\"id\": \"x\"}'), ('y', 0, 'no json')",
                [],
            )?;
            Ok(())
        })
        .unwrap();
    let got = n.letters().unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].size, 20);
    assert_eq!(got[0].topics[0].weight, 2);
    assert_eq!(got[0].blocked, vec!["ok.example"]);
    assert_eq!(got[0].source, "claude");
}

#[test]
fn a_newsletter_removed_takes_what_was_of_it() {
    let w = W::new();
    let n = w.news();
    let l = n
        .letter_set(&letter_body("L", &[("t", "")], json!({})))
        .unwrap()
        .unwrap();
    let other = n
        .letter_set(&letter_body("M", &[("t", "")], json!({})))
        .unwrap()
        .unwrap();
    w.book
        .tx(|c| {
            for id in [&l.id, &other.id] {
                c.execute(
                    "INSERT INTO nw_seen (letter, key, at) VALUES (?, 'https://a.example/x', 1)",
                    [id],
                )?;
            }
            Ok(())
        })
        .unwrap();
    assert!(n.letter_drop(&l.id).unwrap());
    assert!(!n.letter_drop(&l.id).unwrap());
    let left: i64 = w
        .book
        .read(|c| Ok(c.query_row("SELECT COUNT(*) FROM nw_seen", [], |r| r.get(0))?))
        .unwrap();
    assert_eq!(left, 1);
    assert_eq!(n.letters().unwrap(), vec![other]);
}

/// A topic's fixed sources: kept as sent, each once, named by the site where no name is given; more than eight, or what
/// is no address, is refused; a page that sends none of them leaves those kept, an empty list takes them away.
#[test]
fn a_topic_keeps_its_fixed_sources() {
    let w = W::new();
    let n = w.news();
    let body = |feeds: Option<Value>, id: &str, topic: &str| {
        let mut t = json!({"name": "Apps"});
        if !topic.is_empty() {
            t["id"] = json!(topic);
        }
        if let Some(f) = feeds {
            t["feeds"] = f;
        }
        let v = json!({"id": id, "name": "Makers", "topics": [t], "when": {"kind": "hand"}});
        v.as_object().unwrap().clone()
    };
    let l = n
        .letter_set(&body(
            Some(json!([
                {"url": "https://launches.example/feed", "name": " Launches "},
                {"url": "https://www.launches.example/feed/", "name": "The same"},
                {"url": "https://forum.example/rss?tag=new"}])),
            "",
            "",
        ))
        .unwrap()
        .unwrap();
    let of = |l: &letter::Letter| -> Vec<(String, String)> {
        l.topics[0]
            .feeds
            .iter()
            .map(|f| (f.url.clone(), f.name.clone()))
            .collect()
    };
    let want = vec![
        (
            "https://launches.example/feed".to_string(),
            "Launches".to_string(),
        ),
        (
            "https://forum.example/rss?tag=new".to_string(),
            "forum.example".to_string(),
        ),
    ];
    assert_eq!(of(&l), want);
    let t = l.topics[0].id.clone();
    assert_eq!(of(&n.letter(&l.id).unwrap().unwrap()), want);
    let same = n.letter_set(&body(None, &l.id, &t)).unwrap().unwrap();
    assert_eq!(of(&same), want);
    let many: Vec<Value> = (0..9)
        .map(|i| json!({"url": format!("https://s{i}.example/feed")}))
        .collect();
    for bad in [
        json!(many),
        json!([{"url": "javascript:alert(1)"}]),
        json!([{"url": "https://a.example/", "name": "x".repeat(61)}]),
        json!([{"name": "no address"}]),
    ] {
        let w = refused(&w, Value::Object(body(Some(bad), &l.id, &t)));
        assert!(w.1.contains("fixed sources"), "{w:?}");
    }
    assert_eq!(of(&n.letter(&l.id).unwrap().unwrap()), want);
    let none = n
        .letter_set(&body(Some(json!([])), &l.id, &t))
        .unwrap()
        .unwrap();
    assert!(none.topics[0].feeds.is_empty());
}

/// Fixed sources not sent with a form stay as they are kept when it is, not as they were when it was read: another
/// window's, kept in between, is not taken away.
#[test]
fn sources_another_window_added_meanwhile_stay() {
    let w = W::new();
    let mut n = w.news();
    let l = n
        .letter_set(&letter_body("Daily", &[("Makers", "")], json!({})))
        .unwrap()
        .unwrap();
    let form = |feeds: Option<Value>| {
        let mut t = json!({"id": l.topics[0].id, "name": "Makers", "want": ""});
        if let Some(f) = feeds {
            t["feeds"] = f;
        }
        let mut b = letter_body("Daily", &[], json!({"id": l.id}));
        b.insert("topics".into(), json!([t]));
        b
    };
    let other = w.news();
    let added = form(Some(
        json!([{"url": "https://forum.example/rss", "name": "Forum"}]),
    ));
    let clock = w.clock_fn();
    // (the time is asked for after the newsletter was read and before it is kept)
    n.clock = std::sync::Arc::new(move || {
        other.letter_set(&added).unwrap().unwrap();
        clock()
    });
    n.letter_set(&form(None)).unwrap().unwrap();
    let kept = w.news().letter(&l.id).unwrap().unwrap();
    assert_eq!(kept.topics[0].feeds[0].name, "Forum");
    // (no topics sent at all: they stay as they are kept then, too)
    let more = form(Some(json!([
        {"url": "https://forum.example/rss", "name": "Forum"},
        {"url": "https://second.example/rss", "name": "Second"},
    ])));
    let (other, clock) = (w.news(), w.clock_fn());
    n.clock = std::sync::Arc::new(move || {
        other.letter_set(&more).unwrap().unwrap();
        clock()
    });
    let mut only = letter_body("Weekly", &[], json!({"id": l.id}));
    only.remove("topics");
    n.letter_set(&only).unwrap().unwrap();
    let kept = w.news().letter(&l.id).unwrap().unwrap();
    assert_eq!(
        (kept.name.as_str(), kept.topics[0].feeds.len()),
        ("Weekly", 2)
    );
    // (none sent as none: that is the person taking them away)
    w.news()
        .letter_set(&form(Some(json!([]))))
        .unwrap()
        .unwrap();
    assert!(
        w.news().letter(&l.id).unwrap().unwrap().topics[0]
            .feeds
            .is_empty()
    );
}
