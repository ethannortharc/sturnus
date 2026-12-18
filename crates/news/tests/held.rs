//! What an independent review of the plugin found (2026-12-17), held by a test each: a newsletter removed while a
//! model answers stays removed; what the person put back is not written over by the next issue; search words that
//! read as a blank stay words; a site is judged by its average, not by the figure shown; the daily clearing leaves
//! alone what a run has just kept; a slot of the clock taken out of the line is not made after a restart; a key said
//! back in another form is taken out of a reason too.

mod w;

use serde_json::json;
use sturnus_news::rate::{self, Rating};
use sturnus_news::search::{self, Blanks};
use sturnus_news::store::{self, Issue, Item};
use sturnus_news::{Letter, News, fetch};
use w::{KEY, W, letter_body};

/// K items of an issue of L, in the record.
fn items(w: &W, l: &Letter, k: usize) -> Vec<Item> {
    let i = Issue {
        id: "i-0000000001".into(),
        letter: l.id.clone(),
        by: "hand".into(),
        begun: w.now(),
        ended: w.now(),
        ..Default::default()
    };
    store::issue_begin(&w.book, &i).unwrap();
    let xs: Vec<Item> = (0..k)
        .map(|n| Item {
            id: format!("m-{n:012}"),
            issue: i.id.clone(),
            letter: l.id.clone(),
            topic: l.topics[0].id.clone(),
            title: format!("S{n}"),
            url: format!("https://n.example/{n}"),
            host: "n.example".into(),
            ..Default::default()
        })
        .collect();
    store::issue_done(&w.book, &i, &xs, &[]).unwrap();
    xs
}

fn idle(n: &News) {
    for _ in 0..500 {
        let idle = {
            let l = n.live.lock().unwrap();
            !l.working && l.queue.is_empty()
        };
        if idle {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the plugin did not come to rest");
}

/// The file P as if written two hours ago.
fn aged(p: &std::path::Path) {
    let f = std::fs::File::options().write(true).open(p).unwrap();
    f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(7200))
        .unwrap();
}

#[test]
fn a_newsletter_removed_while_its_lesson_is_written_stays_removed() {
    let w = W::new();
    let n: News = w.news();
    let l = n
        .letter_set(&letter_body("L", &[("Rust", "")], json!({})))
        .unwrap()
        .unwrap();
    for x in &items(&w, &l, 5) {
        n.rate(&x.id, "up", 0, "").unwrap().unwrap();
    }
    let (book, id) = (w.book.clone(), l.id.clone());
    w.said.answer_by(move |_| {
        // (the person removes the newsletter while the model is answering)
        assert!(store::letter_drop(&book, &id).unwrap());
        Ok(r#"{"learned": "Likes Rust."}"#.into())
    });
    assert!(n.learn(&l.id).unwrap().is_err());
    assert!(n.letter(&l.id).unwrap().is_none());
    assert!(n.letters().unwrap().is_empty());
    // (nor by any other change that was under way: a weight, a blocked site, the form saved once more)
    assert!(n.block(&l.id, "n.example", true).unwrap().is_err());
    let mut again = letter_body("L", &[("Rust", "")], json!({}));
    again.insert("id".into(), json!(l.id));
    assert!(n.letter_set(&again).unwrap().is_err());
    assert!(n.letters().unwrap().is_empty());
    // (and an issue that was being made for it leaves nothing)
    let i = Issue {
        id: "i-0000000002".into(),
        letter: l.id.clone(),
        by: "hand".into(),
        begun: w.now(),
        ended: w.now(),
        ..Default::default()
    };
    store::issue_begin(&w.book, &i).unwrap();
    let x = Item {
        id: "m-late".into(),
        issue: i.id.clone(),
        letter: l.id.clone(),
        ..Default::default()
    };
    store::issue_done(&w.book, &i, &[x], &["k".into()]).unwrap();
    assert!(store::issue(&w.book, &i.id).unwrap().is_none());
    let left: i64 = w
        .book
        .read(|c| {
            Ok(c.query_row(
                "SELECT (SELECT count(*) FROM nw_items) + (SELECT count(*) FROM nw_seen)",
                [],
                |r| r.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(left, 0);
}

#[test]
fn what_was_put_back_is_written_anew_only_from_ratings_given_since() {
    let w = W::new();
    let n = w.news();
    let l = n
        .letter_set(&letter_body("L", &[("Rust", "")], json!({})))
        .unwrap()
        .unwrap();
    let xs = items(&w, &l, 15);
    for x in &xs[..5] {
        n.rate(&x.id, "up", 0, "").unwrap().unwrap();
    }
    w.later(10.0);
    w.said.give(r#"{"learned": "First."}"#);
    n.learn(&l.id).unwrap().unwrap();
    w.later(10.0);
    for x in &xs[5..10] {
        n.rate(&x.id, "down", 0, "").unwrap().unwrap();
    }
    w.later(10.0);
    w.said.give(r#"{"learned": "Second."}"#);
    let second = n.learn(&l.id).unwrap().unwrap();
    assert!(!n.learn_due(&n.letter(&l.id).unwrap().unwrap()));
    // (the person puts the first one back: it shows when it was written, and no issue writes over it)
    w.later(10.0);
    n.learned_set(&l.id, false).unwrap().unwrap();
    let now = n.letter(&l.id).unwrap().unwrap();
    assert_eq!(now.learned.text, "First.");
    assert!(now.learned.at < second.at && now.learned.since > second.at);
    assert!(!n.learn_due(&now));
    // (until as many new ratings came as it takes)
    w.later(10.0);
    for x in &xs[10..14] {
        n.rate(&x.id, "up", 0, "").unwrap().unwrap();
    }
    assert!(!n.learn_due(&n.letter(&l.id).unwrap().unwrap()));
    n.rate(&xs[14].id, "up", 0, "").unwrap().unwrap();
    assert!(n.learn_due(&n.letter(&l.id).unwrap().unwrap()));
    // (emptied: the same)
    n.learned_set(&l.id, true).unwrap().unwrap();
    assert!(!n.learn_due(&n.letter(&l.id).unwrap().unwrap()));
}

#[test]
fn search_words_that_read_as_a_blank_stay_words() {
    let brave = search::shipped()
        .into_iter()
        .find(|s| s.id == "brave")
        .unwrap();
    let b = Blanks {
        q: "{{key}} {{n}} {{lang}}".into(),
        n: 10,
        fresh: "day".into(),
        lang: "en".into(),
        key: Some(KEY.into()),
        ..Blanks::default()
    };
    let built = search::request(&brave, &b);
    assert!(!built.url.contains(KEY), "the key is in the address");
    assert!(
        built
            .url
            .contains("q=%7B%7Bkey%7D%7D%20%7B%7Bn%7D%7D%20%7B%7Blang%7D%7D")
    );
    assert!(built.url.contains("count=10"));
    // (the key where the file puts it, and only there)
    assert_eq!(
        built
            .headers
            .iter()
            .filter(|(_, v)| v.contains(KEY))
            .count(),
        1
    );
    assert!(built.body.is_none());
}

#[test]
fn a_site_is_judged_by_its_average_not_by_the_figure_shown() {
    let of = |scores: &[(i64, usize)]| -> Vec<Rating> {
        scores
            .iter()
            .flat_map(|(score, k)| {
                (0..*k).map(move |n| Rating {
                    item: format!("m-{score}-{n}"),
                    host: "s.example".into(),
                    score: *score,
                    ..Default::default()
                })
            })
            .collect()
    };
    // (2.04 is shown as 2.0 and is not "2 or less"; 3.96 is shown as 4.0 and is not "4 or more")
    let low = rate::sites(&of(&[(2, 24), (3, 1)]));
    assert!(low[0].2 > 2.0 && rate::tenth(low[0].2) == 2.0);
    assert_eq!(rate::site_how(low[0].2), "");
    let high = rate::sites(&of(&[(4, 24), (3, 1)]));
    assert!(high[0].2 < 4.0 && rate::tenth(high[0].2) == 4.0);
    assert_eq!(rate::site_how(high[0].2), "");
    assert_eq!(rate::site_how(rate::sites(&of(&[(2, 5)]))[0].2), "less");
    assert_eq!(rate::site_how(rate::sites(&of(&[(4, 5)]))[0].2), "liked");
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x06\x00\x00\x00\x1f\x15\xc4\x89";
const GIF: &[u8] = b"GIF89a\x01\x00\x01\x00\x00\x00\x00;";

#[test]
fn the_daily_clearing_leaves_alone_what_a_run_has_just_kept() {
    let w = W::new();
    let n = w.news();
    let dir = fetch::img_dir(&n.state);
    // (a run at its pictures: one kept, its item not yet in the record; one being written)
    let fresh = fetch::keep(&dir, "png", PNG).unwrap();
    std::fs::write(dir.join(".being-written.part"), b"half").unwrap();
    // (and what an earlier run left behind without an item)
    let stray = fetch::keep(&dir, "gif", GIF).unwrap();
    aged(&dir.join(&stray));
    std::fs::write(dir.join(".left-behind.part"), b"half").unwrap();
    aged(&dir.join(".left-behind.part"));
    // (the clock's pass, the first of the day)
    n.pass_once().unwrap();
    assert!(dir.join(&fresh).exists() && dir.join(".being-written.part").exists());
    assert!(!dir.join(&stray).exists() && !dir.join(".left-behind.part").exists());
}

#[test]
fn what_the_record_no_longer_needs_goes_with_the_daily_clearing() {
    let w = W::new();
    let n = w.news();
    let now = w.now();
    w.book
        .tx(|c| {
            for (key, days) in [("k-old", 181.0), ("k-new", 179.0)] {
                c.execute(
                    "INSERT INTO nw_seen (letter, key, at) VALUES ('l-00000000', ?, ?)",
                    rusqlite::params![key, now - days * 86400.0],
                )?;
            }
            for (slot, days) in [("s-old", 41.0), ("s-new", 39.0)] {
                c.execute(
                    "INSERT INTO nw_slots (letter, slot, at, tries, how) VALUES ('l-00000000', ?, ?, 1, 'done')",
                    rusqlite::params![slot, now - days * 86400.0],
                )?;
            }
            Ok(())
        })
        .unwrap();
    fetch::prune(&w.book, &fetch::img_dir(&n.state), now).unwrap();
    let left: Vec<String> = w
        .book
        .read(|c| {
            let mut st = c.prepare(
                "SELECT key FROM nw_seen UNION ALL SELECT slot FROM nw_slots ORDER BY 1",
            )?;
            let rows = st.query_map([], |r| r.get::<_, String>(0))?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
        .unwrap();
    assert_eq!(left, ["k-new", "s-new"]);
}

#[test]
fn a_clock_issue_taken_out_of_the_line_is_not_made_after_a_restart() {
    let w = W::new();
    let n = w.news();
    let a = n
        .letter_set(&letter_body("A", &[("Rust", "")], json!({})))
        .unwrap()
        .unwrap();
    let b = n
        .letter_set(&letter_body("B", &[("Go", "")], json!({})))
        .unwrap()
        .unwrap();
    w.said.answer_by(|_| Err("no".into()));
    let waiting = {
        let hold = w.said.gate.lock().unwrap();
        n.pass_once().unwrap();
        for _ in 0..200 {
            if n.run_now().is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let running = n.run_now().unwrap().letter;
        let waiting = if running == a.id {
            b.id.clone()
        } else {
            a.id.clone()
        };
        // (the person takes the one waiting out of the line)
        assert!(n.stop(&waiting));
        drop(hold);
        waiting
    };
    idle(&n);
    assert!(store::issues(&w.book, &waiting, 5).unwrap().is_empty());
    let day = sturnus_news::make::day_text(w.now());
    assert_eq!(
        store::slot(&w.book, &waiting, &day).unwrap().unwrap().how,
        "stopped"
    );
    // (the deck starts again; half an hour later the clock passes)
    let again = w.news();
    again.note_interrupted().unwrap();
    w.later(1801.0);
    again.pass_once().unwrap();
    idle(&again);
    assert!(store::issues(&w.book, &waiting, 5).unwrap().is_empty());
}

#[test]
fn a_key_said_back_in_another_form_is_taken_out_of_a_reason() {
    let key = concat!("ab+cd/", "ef==", "gh\"ij\\", "kl");
    let said = format!(
        "refused: {} or {} or {key}",
        search::pct(key),
        serde_json::to_string(key).unwrap()
    );
    let kept = search::hidden(&said, Some(key));
    assert_eq!(kept, r#"refused: [the key] or "[the key]" or [the key]"#);
}
