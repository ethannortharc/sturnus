//! Pieces and versions: what a piece holds and is refused; a version's states, moved only by the person to `ready`
//! and to `posted`; the limits enforced on `ready`; a version handed to a session that fills it; what a session can
//! do through the door (draft, version, posted as a proposal only, the daily limits) and what it cannot.

mod w;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::json;
use sturnus_publish::store;
use w::{MID, W};

#[test]
fn a_piece_is_made_changed_and_held_to_its_bounds() {
    let w = W::new();
    let f = w.file("f-00000001", "shot.png");
    w.file("f-00000002", "notes.txt");
    let id = w.ok(
        json!({"do": "piece_add", "matter": MID, "title": "  Version 0.5  ", "say": "It is out.",
                         "link": "https://example.invalid/demo", "files": [f.id]}),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    let p =
        w.p.book
            .read(|c| store::piece_get(c, &id))
            .unwrap()
            .unwrap();
    assert_eq!(
        (p.title.as_str(), p.state.as_str(), p.by.as_str()),
        ("Version 0.5", "open", "")
    );
    assert_eq!(p.files, vec!["f-00000001".to_string()]);
    for (bad, what) in [
        (
            json!({"do": "piece_add", "matter": "no-such", "title": "t"}),
            "matter",
        ),
        (
            json!({"do": "piece_add", "matter": MID, "title": ""}),
            "title",
        ),
        (
            json!({"do": "piece_add", "matter": MID, "title": "t", "say": "x".repeat(8001)}),
            "8001",
        ),
        (
            json!({"do": "piece_add", "matter": MID, "title": "t", "link": "javascript:alert(1)"}),
            "link",
        ),
        (
            json!({"do": "piece_add", "matter": MID, "title": "t", "files": ["f-99999999"]}),
            "file",
        ),
        (
            json!({"do": "piece_add", "matter": MID, "title": "a\u{202e}b".repeat(200)}),
            "title",
        ),
    ] {
        let why = w.refused(bad.clone());
        assert!(why.to_lowercase().contains(what), "{bad}: {why}");
    }
    w.ok(json!({"do": "piece_set", "id": id, "say": "It is out, at last."}));
    w.ok(json!({"do": "piece_done", "id": id}));
    let g = w.get();
    assert_eq!(g["pieces"][0]["state"], "done");
    assert_eq!(g["pieces"][0]["files"][0]["kind"], "image");
    assert_eq!(g["per_matter"][MID]["pieces"], json!(1));
    w.refused(json!({"do": "versions_draft", "id": id, "platforms": ["hn"]}));
}

#[test]
fn a_version_is_made_final_only_within_its_limits() {
    let w = W::new();
    let p = w.piece("A thing", "What it does", "");
    let v = w.version(&p, "hn");
    // nothing in it: the title is missing, and one of a link and a text
    let why = w.refused(w.press("version_ready", &v));
    assert!(why.contains("title") && why.contains("link"), "{why}");
    w.ok(json!({"do": "version_set", "id": v, "title": "x".repeat(81), "text": "Some words"}));
    let why = w.refused(w.press("version_ready", &v));
    assert!(why.contains("81") && why.contains("80"), "{why}");
    assert_eq!(w.v(&v).state, "draft");
    w.ok(json!({"do": "version_set", "id": v, "title": "Show HN: A thing"}));
    w.ok(w.press("version_ready", &v));
    assert_eq!(w.v(&v).state, "ready");
    // changed once final: a draft again, to be said final anew
    w.ok(json!({"do": "version_set", "id": v, "text": "Other words"}));
    // (saved from what the page showed: refused once it has changed since, and nothing of it is kept)
    let seen = w.v(&v).at;
    w.ok(json!({"do": "version_set", "id": v, "text": "Yet other words", "at": seen}));
    for stale in [json!(seen), serde_json::Value::Null] {
        let why = w.refused(
            json!({"do": "version_set", "id": v, "text": "From an older look", "at": stale}),
        );
        assert!(why.contains("while you were changing it"), "{why}");
    }
    assert_eq!(w.v(&v).text, "Yet other words");
    assert_eq!(w.v(&v).state, "draft");
    w.ok(w.press("version_ready", &v));
    // one live version a platform
    w.refused(json!({"do": "version_add", "id": p, "platform": "hn"}));
    // a thread, post by post; pictures and a video not together
    let f1 = w.file("f-00000011", "a.png");
    let f2 = w.file("f-00000012", "b.mp4");
    let x = w.version(&p, "x");
    w.ok(json!({"do": "version_set", "id": x, "text": format!("first\n---\n{}", "y".repeat(281)), "files": [f1.id, f2.id]}));
    let why = w.refused(w.press("version_ready", &x));
    assert!(why.contains("post 2") && why.contains("together"), "{why}");
    let g = w.get();
    let xv = g["pieces"][0]["versions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["platform"] == "x")
        .unwrap();
    assert_eq!(xv["can_ready"], json!(false));
    assert_eq!(xv["check"]["over"][0]["post"], json!(2));
    // a place of another shape
    let r = w.version(&p, "reddit");
    w.ok(
        json!({"do": "version_set", "id": r, "title": "t", "text": "x", "where": "no such place!"}),
    );
    let why = w.refused(w.press("version_ready", &r));
    assert!(why.contains("shape"), "{why}");
    w.ok(json!({"do": "version_set", "id": r, "where": "r/rust"}));
    assert_eq!(w.v(&r).place, "rust");
    w.ok(w.press("version_ready", &r));
}

#[test]
fn a_version_goes_from_final_to_posted_only_by_the_person() {
    let w = W::new();
    let p = w.piece("A thing", "What it does", "https://example.invalid/demo");
    let v = w.version(&p, "hn");
    w.ok(json!({"do": "version_set", "id": v, "title": "Show HN: A thing"}));
    w.refused(json!({"do": "posted", "id": v, "url": "https://news.ycombinator.com/item?id=1", "at": w.v(&v).at}));
    w.ok(w.press("version_ready", &v));
    w.ok(json!({"do": "account_set", "platform": "hn", "account": "someone", "note": ""}));
    // handed to a session that fills the compose page
    let r = w.ok(w.press("version_fill", &v));
    assert_eq!(r["kept"], "s-00000001");
    assert_eq!(w.v(&v).state, "filling");
    let started = w.stand.started.lock().unwrap().clone();
    let (agent, cwd, prompt, _title, _) = &started[0];
    assert_eq!(
        (agent.as_str(), cwd.as_str()),
        ("claude", w.work().as_str())
    );
    for want in [
        "Show HN: A thing",
        "https://example.invalid/demo",
        "news.ycombinator.com/submit",
        "Do not press the button that publishes",
        "stop and say so",
        &format!("amail publish posted {v} --url URL"),
        "only what you said",
        "someone",
        "[post begins ",
    ] {
        assert!(prompt.contains(want), "{want} not in:\n{prompt}");
    }
    // taken back, and handed again with codex
    w.ok(w.press("version_back", &v));
    assert_eq!(w.v(&v).state, "ready");
    w.ok(json!({"do": "fill_set", "agent": "codex"}));
    w.refused(json!({"do": "fill_set", "agent": "sh -c x"}));
    w.refused(json!({"do": "fill_set", "agent": "claude", "mode": "--dangerously"}));
    w.ok(w.press("version_fill", &v));
    assert_eq!(w.stand.started.lock().unwrap()[1].0, "codex");
    // a session that cannot be started: said, and the version stays final
    w.ok(w.press("version_back", &v));
    w.stand.start_fails.store(true, Ordering::SeqCst);
    let why = w.refused(w.press("version_fill", &v));
    assert!(why.contains("&lt;b&gt;") || why.contains("<b>"), "{why}");
    assert_eq!(w.v(&v).state, "ready");
    // posted: only a link the platform's posts have
    w.refused(json!({"do": "posted", "id": v, "url": "https://example.invalid/item?id=1", "at": w.v(&v).at}));
    w.ok(json!({"do": "posted", "id": v, "url": "https://news.ycombinator.com/item?id=4242", "at": w.v(&v).at}));
    let post = w.p.book.read(|c| store::post_get(c, &v)).unwrap().unwrap();
    assert_eq!((post.pid.as_str(), post.by.as_str()), ("4242", ""));
    assert_eq!(w.v(&v).state, "posted");
    w.refused(w.press("version_drop", &v));
    // a number written down by hand
    w.ok(json!({"do": "stat_hand", "id": v, "name": "views", "value": "120"}));
    w.refused(json!({"do": "stat_hand", "id": v, "name": "Views<", "value": 1}));
    w.refused(json!({"do": "stat_hand", "id": v, "name": "views", "value": "-3"}));
    let g = w.get();
    let gv = &g["pieces"][0]["versions"][0];
    assert_eq!(gv["post"]["numbers"][0]["value"], json!(120.0));
    assert_eq!(gv["post"]["numbers"][0]["by"], "hand");
    assert_eq!(g["per_matter"][MID]["posts"], json!(1));
    // not posted after all: the post and its numbers go, it is final again
    w.ok(w.press("unposted", &v));
    assert_eq!(w.v(&v).state, "ready");
    assert!(w.p.book.read(|c| store::post_get(c, &v)).unwrap().is_none());
    assert!(
        w.p.book
            .read(|c| store::stats_of(c, &v, 0))
            .unwrap()
            .is_empty()
    );
    w.ok(w.press("version_back", &v));
    w.ok(w.press("version_drop", &v));
    // dropped: a new one for the platform may be made
    w.version(&p, "hn");
}

#[test]
fn a_session_drafts_writes_and_proposes_through_the_door() {
    let w = W::new();
    let (code, text) = w.session(
        "claude-a",
        "draft",
        json!({"title": "Release <b>0.5</b>", "say": "It is out.", "to": ["hn", "x"]}),
    );
    assert_eq!(code, 0, "{text}");
    let g = w.get();
    let pc = &g["pieces"][0];
    assert_eq!(pc["by"], "claude-a");
    assert_eq!(pc["versions"].as_array().unwrap().len(), 2);
    assert!(
        pc["versions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|v| v["state"] == "draft" && v["by"] == "claude-a")
    );
    let piece = pc["id"].as_str().unwrap().to_string();
    // a version written by the session: a draft, said to be its own
    let (code, text) = w.session(
        "claude-a",
        "version",
        json!({"piece": piece, "to": "hn", "title": "Show HN: Demo", "text": "A demo."}),
    );
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("Nothing is over a limit"), "{text}");
    let hn = g["pieces"][0]["versions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["platform"] == "hn")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(w.v(&hn).by, "claude-a");
    assert_eq!(w.v(&hn).state, "draft");
    // too long: written all the same, and said what is to mend
    let (code, text) = w.session(
        "claude-b",
        "version",
        json!({"piece": piece, "to": "x", "text": "z".repeat(300)}),
    );
    assert_eq!(code, 0);
    assert!(
        text.contains("Still to mend") && text.contains("300"),
        "{text}"
    );
    // the person changes it: a session no longer writes over it
    w.ok(json!({"do": "version_set", "id": hn, "title": "Show HN: Demo, by me"}));
    let (code, text) = w.session(
        "claude-a",
        "version",
        json!({"piece": piece, "to": "hn", "title": "mine again"}),
    );
    assert_eq!(code, 1, "{text}");
    assert_eq!(w.v(&hn).title, "Show HN: Demo, by me");
    // the session cannot make it final, nor post it: the person does; what it says of a post is a proposal
    w.ok(w.press("version_ready", &hn));
    let (code, _) = w.session(
        "claude-a",
        "posted",
        json!({"version": hn, "url": "https://example.invalid/x"}),
    );
    assert_eq!(code, 1);
    let (code, text) = w.session(
        "claude-a",
        "posted",
        json!({"version": hn, "url": "https://news.ycombinator.com/item?id=77"}),
    );
    assert_eq!(code, 0, "{text}");
    assert_eq!(w.v(&hn).state, "ready", "a session's word makes no post");
    assert!(
        w.p.book
            .read(|c| store::post_get(c, &hn))
            .unwrap()
            .is_none()
    );
    let g = w.get();
    let gv = g["pieces"][0]["versions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == hn.as_str())
        .unwrap()
        .clone();
    assert_eq!(gv["proposed"]["by"], "claude-a");
    // the person confirms it, as the page drew it
    w.ok(json!({"do": "proposal_confirm", "id": hn, "url": gv["proposed"]["url"]}));
    assert_eq!(w.v(&hn).state, "posted");
    assert_eq!(w.v(&hn).proposed, "");
    // the session reads what there is
    let (code, text) = w.session("claude-c", "list", json!({}));
    assert_eq!(code, 0);
    assert!(
        text.starts_with("[from Sturnus's record of publish") && text.contains("posted"),
        "{text}"
    );
    let (code, text) = w.session("claude-c", "show", json!({"piece": piece}));
    assert_eq!(code, 0);
    assert!(
        text.contains("It is out.") && text.contains("Show HN: Demo, by me"),
        "{text}"
    );
    // a name that is the person's is no session's
    let (code, _) = w.session("user", "draft", json!({"title": "t", "say": "s"}));
    assert_eq!(code, 2);
    // a folder of no matter
    let q = sturnus_mail::answered::Asked {
        id: "0".repeat(32),
        kind: "publish-draft".into(),
        from: "claude-a".into(),
        cwd: "/nowhere".into(),
        body: json!({"title": "t", "say": "s"}),
    };
    assert_eq!(w.p.asked_answer(&q)["code"], json!(1));
}

#[test]
fn a_session_names_the_pictures_and_video_a_version_goes_out_with() {
    let w = W::new();
    let one = w.file("f-00000001", "one.png").id;
    // (a name of two spaces, and one that macOS writes with its accent apart: named as a person writes them)
    let two = w.file("f-00000002", "two  cafe\u{301}.jpg").id;
    let film = w.file("f-00000003", "film.mp4").id;
    w.file("f-00000004", "notes.pdf");
    // a piece's own, which each version it is begun with has as far as its platform takes such
    let (code, text) = w.session(
        "claude-a",
        "draft",
        json!({"title": "T", "say": "s", "to": ["xiaohongshu", "hn"], "files": ["one.png"]}),
    );
    assert_eq!(code, 0, "{text}");
    let g = w.get();
    let piece = g["pieces"][0]["id"].as_str().unwrap().to_string();
    let vid = |platform: &str| {
        let all = g["pieces"][0]["versions"].as_array().unwrap();
        let v = all.iter().find(|v| v["platform"] == platform).unwrap();
        v["id"].as_str().unwrap().to_string()
    };
    let (xhs, hn) = (vid("xiaohongshu"), vid("hn"));
    let of_piece = || {
        w.p.book
            .read(|c| store::piece_get(c, &piece))
            .unwrap()
            .unwrap()
            .files
    };
    assert_eq!(of_piece(), [&*one]);
    assert_eq!(
        (w.v(&xhs).files, w.v(&hn).files),
        (vec![one.clone()], vec![])
    );
    // a version's, in the order they are named, by name or by id: those the piece has not are its too, after its own
    let write = |mut b: serde_json::Value| {
        b["piece"] = json!(piece);
        b["to"] = json!("xiaohongshu");
        w.session("claude-a", "version", b)
    };
    let (code, text) = write(
        json!({"title": "Title", "text": "Words", "files": ["two café.jpg", one, "one.png"]}),
    );
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("It goes out with: 1 two caf")
            && text.contains(".jpg (image, f-00000002); 2 one.png (image, f-00000001). "),
        "{text}"
    );
    assert_eq!(w.v(&xhs).files, [&*two, &*one]);
    assert_eq!(of_piece(), [&*one, &*two]);
    // its words changed, its files stay; its files changed, its words stay
    assert_eq!(write(json!({"text": "Newer"})).0, 0);
    assert_eq!(w.v(&xhs).files, [&*two, &*one]);
    assert_eq!(write(json!({"files": ["film.mp4"]})).0, 0);
    let v = w.v(&xhs);
    assert_eq!(
        (v.title.as_str(), v.text.as_str()),
        ("Title", "Newer"),
        "the words are as they were"
    );
    assert_eq!(v.files, [&*film]);
    // what a session reads says which they are
    let (_, text) = w.session("claude-b", "show", json!({"piece": piece}));
    assert!(
        text.contains("  files: 1 one.png (image, f-00000001); 2 two")
            && text.contains("    files: 1 film.mp4 (video, f-00000003)"),
        "{text}"
    );
    // named as none: the version has none, and the piece keeps its own
    assert_eq!(write(json!({"files": []})).0, 0);
    assert_eq!(w.v(&xhs).files, Vec::<String>::new());
    assert_eq!(of_piece(), [&*one, &*two, &*film]);
    // the person changed the version: its files are theirs as its words are
    w.ok(json!({"do": "version_set", "id": xhs, "files": [one]}));
    let (code, text) = write(json!({"files": ["film.mp4"]}));
    assert!(code == 1 && text.contains("by hand"), "{text}");
    assert_eq!(w.v(&xhs).files, [&*one]);
}

#[test]
fn a_file_a_session_names_and_that_cannot_go_is_refused_and_nothing_is_written() {
    let w = W::new();
    let one = w.file("f-00000001", "one.png").id;
    w.file("f-00000002", "same.png");
    w.file("f-00000003", "same.png");
    w.file("f-00000004", "notes.pdf");
    let mut other = w.file("f-00000005", "elsewhere.png");
    other.id = "f-00000006".into();
    other.name = "of another.png".into();
    w.stand
        .files
        .lock()
        .unwrap()
        .push(("repo:/x/other".into(), other));
    let (code, _) = w.session(
        "claude-a",
        "draft",
        json!({"title": "T", "say": "s", "to": ["xiaohongshu"], "files": [one]}),
    );
    assert_eq!(code, 0);
    let before = w.get();
    let piece = before["pieces"][0]["id"].as_str().unwrap().to_string();
    for (named, why) in [
        (
            "two.png",
            "no file two.png among the project's pages and files: hand it in first (amail file PATH --name NAME)",
        ),
        (
            "two.png",
            "The pictures and videos there: one.png (f-00000001); same.png (f-00000002)",
        ),
        // (another project's, by its name or its id: not there)
        ("of another.png", "no file of another.png"),
        ("f-00000006", "no file f-00000006"),
        (
            "same.png",
            "2 files are called same.png: name the one you mean by its id (f-00000002, f-00000003)",
        ),
        ("notes.pdf", "notes.pdf is neither a picture"),
    ] {
        for (kind, body) in [
            (
                "version",
                json!({"piece": piece, "to": "xiaohongshu", "title": "Not kept", "files": ["one.png", named]}),
            ),
            (
                "draft",
                json!({"title": "Not kept", "say": "s", "files": ["one.png", named]}),
            ),
        ] {
            let (code, text) = w.session("claude-a", kind, body);
            assert!(code == 1 && text.contains(why), "{kind} {named}: {text}");
        }
    }
    // (by its id, the one of two that is meant)
    let (code, text) = w.session(
        "claude-a",
        "version",
        json!({"piece": piece, "to": "xiaohongshu", "files": ["f-00000003"]}),
    );
    assert_eq!(code, 0, "{text}");
    // 20 at most, of a version and of its piece: this one has two
    let more: Vec<String> = (0..20)
        .map(|i| {
            w.file(
                &format!("f-0000001{}", (b'a' + i) as char),
                &format!("p{i}.png"),
            )
            .id
        })
        .collect();
    let write = |files: &[String]| {
        w.session(
            "claude-a",
            "version",
            json!({"piece": piece, "to": "xiaohongshu", "files": files}),
        )
    };
    let all: Vec<String> = more.iter().cloned().chain([one.clone()]).collect();
    let (code, text) = write(&all);
    assert!(code == 1 && text.contains("20 files at most"), "{text}");
    let (code, text) = write(&more[..19]);
    assert!(
        code == 1 && text.contains("this one has 2: with these it would have 21"),
        "{text}"
    );
    let of = |g: &serde_json::Value| g["pieces"][0]["files"].as_array().unwrap().len();
    assert_eq!((of(&before), of(&w.get())), (1, 2));
    assert_eq!(write(&more[..18]).0, 0);
    assert_eq!(of(&w.get()), 20);
    // with none there yet, that is what is said; with many, how many more there are
    w.stand.files.lock().unwrap().clear();
    let (_, text) = write(&["two.png".into()]);
    assert!(
        text.contains("There is no picture or video there yet."),
        "{text}"
    );
    for i in 0..33 {
        w.file(&format!("f-000001{i:02}"), &format!("many {i}.png"));
    }
    let (_, text) = write(&["two.png".into()]);
    assert!(text.contains("; and 3 more."), "{text}");
}

#[test]
fn sessions_together_have_their_daily_limits() {
    let w = W::new();
    for i in 0..10 {
        let (code, text) = w.session(
            &format!("claude-{i}"),
            "draft",
            json!({"title": format!("piece {i}"), "say": "s"}),
        );
        assert_eq!(code, 0, "{text}");
    }
    let (code, text) = w.session(
        "claude-x",
        "draft",
        json!({"title": "one more", "say": "s"}),
    );
    assert_eq!(code, 1);
    assert!(text.contains("10 pieces a day"), "{text}");
    // a day later, another
    w.later(86401.0);
    let (code, _) = w.session("claude-x", "draft", json!({"title": "one more", "say": "s", "to": ["hn", "reddit", "x", "youtube", "xiaohongshu", "wechat-mp"]}));
    assert_eq!(code, 0);
    let piece = w.get()["pieces"][0]["id"].as_str().unwrap().to_string();
    // versions: 60 a day from all sessions together (the six empty drafts count)
    let mut n = 6;
    let ps = ["hn", "reddit", "x", "youtube", "xiaohongshu", "wechat-mp"];
    let mut refused = None;
    for i in 0..80 {
        let (code, text) = w.session(
            "claude-y",
            "version",
            json!({"piece": piece, "to": ps[i % 6], "text": format!("draft {i}")}),
        );
        if code != 0 {
            refused = Some(text);
            break;
        }
        n += 1;
    }
    assert_eq!(n, 60);
    assert!(refused.unwrap().contains("60 versions a day"));
}

#[test]
fn amail_publish_asks_the_deck_through_the_mail_home() {
    let w = W::new();
    w.deck_runs();
    let stop = Arc::new(AtomicBool::new(false));
    let (s, p) = (stop.clone(), w.p.clone());
    let deck = std::thread::spawn(move || {
        while !s.load(Ordering::SeqCst) {
            p.asked_pass();
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    let say = w.dir.path().join("say.md");
    std::fs::write(&say, "Version 0.5 is out.\nIt does more.").unwrap();
    let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let (said, code) = sturnus_publish::cli::run(
        Some("claude-a"),
        &w.work(),
        &args(&[
            "draft",
            "--title",
            "0.5",
            "--say-file",
            say.to_str().unwrap(),
            "--to",
            "hn",
        ]),
    );
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("drafted"), "{said}");
    let (said, code) =
        sturnus_publish::cli::run(Some("claude-a"), &w.work(), &args(&["platforms"]));
    assert_eq!(code, 0);
    assert!(
        said.contains("Hacker News") && said.contains("xiaohongshu"),
        "{said}"
    );
    // a picture handed in by the command before: this one waits until the deck has taken it in, then names it, though it
    // is written down only a moment after it is gone from there
    let handed = w.dir.path().join("mail/files");
    std::fs::create_dir_all(&handed).unwrap();
    std::fs::write(handed.join("abc.data"), "x").unwrap();
    std::fs::write(
        handed.join("abc.json"),
        json!({"name": "late.png", "file": "a.png"}).to_string(),
    )
    .unwrap();
    let piece = w.get()["pieces"][0]["id"].as_str().unwrap().to_string();
    let named = std::thread::scope(|s| {
        s.spawn(|| {
            std::thread::sleep(Duration::from_millis(600));
            std::fs::remove_file(handed.join("abc.json")).unwrap();
            std::fs::remove_file(handed.join("abc.data")).unwrap();
            std::thread::sleep(Duration::from_millis(1200));
            w.file("f-00000007", "late, but there.png");
            w.file("f-00000008", "late.png");
        });
        sturnus_publish::cli::run(
            Some("claude-a"),
            &w.work(),
            &args(&[
                "version",
                &piece,
                "--to",
                "x",
                "--files",
                "late.png, f-00000007",
            ]),
        )
    });
    assert_eq!(named.1, 0, "{}", named.0);
    let v = w.get()["pieces"][0]["versions"].clone();
    let x = v.as_array().unwrap().iter().find(|v| v["platform"] == "x");
    assert_eq!(x.unwrap()["files"], json!(["f-00000008", "f-00000007"]));
    // what is no word of it is said so, and asks nothing
    for bad in [
        vec!["ready", "v-0123456789"],
        vec!["draft", "--title", "t", "--say", "s", "--ready"],
        vec!["post", "x"],
    ] {
        let (_, code) = sturnus_publish::cli::run(Some("claude-a"), &w.work(), &args(&bad));
        assert_eq!(code, 2, "{bad:?}");
    }
    stop.store(true, Ordering::SeqCst);
    deck.join().unwrap();
    assert_eq!(
        w.get()["pieces"][0]["say"],
        json!("Version 0.5 is out.\nIt does more.")
    );
    // with no deck, said at once
    std::fs::remove_file(w.dir.path().join("mail/deck.json")).unwrap();
    let (_, code) = sturnus_publish::cli::run(Some("claude-a"), &w.work(), &args(&["list"]));
    assert_eq!(code, 3);
}

#[test]
fn the_page_s_answer_is_bounded_and_says_what_it_left_out() {
    let w = W::new();
    for i in 0..110 {
        w.piece(&format!("piece {i}"), &"说".repeat(8000), "");
        w.later(1.0);
    }
    let (status, raw) = w.get_raw("");
    assert_eq!(status, 200);
    assert!(raw.len() <= 2 << 20, "{}", raw.len());
    let g: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    let shown = g["pieces"].as_array().unwrap().len();
    let left = g["left_out"].as_u64().unwrap() as usize;
    assert!(left > 0 && shown + left == 110, "{shown} + {left}");
    // the newest first; the count of each matter's pieces is of all of them
    assert_eq!(g["pieces"][0]["title"], "piece 109");
    assert_eq!(g["per_matter"][MID]["pieces"], json!(110));
}
