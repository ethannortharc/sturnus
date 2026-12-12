//! The page's drawing, through node as `crates/deck/tests/flows_page.js` does it: publish.js run whole on the deck's
//! own answer, in which every text from outside (a title, a text, a session's name, a model's note, a platform file's
//! words, a file's name, a post's fault, an account) holds markup: all of it drawn as text.

mod w;

use serde_json::{Map, Value, json};
use sturnus_publish::{platforms, store};
use w::{MARK, MID, W};

#[test]
fn every_text_from_outside_is_drawn_as_text() {
    let w = W::new();
    // a platform file of the person's with markup in every word of it
    std::fs::create_dir_all(w.own()).unwrap();
    let mut own = platforms::starting_file("mine");
    own["name"] = json!(format!("Mine {MARK}"));
    own["name_zh"] = json!(format!("我的 {MARK}"));
    own["voice"] = json!(format!("Write {MARK}"));
    own["fill"] = json!(format!("Fill {MARK}. Do not press it."));
    own["takes"]["title"]["about"] = json!(MARK);
    own["takes"]["where"] = json!({"what": MARK, "what_zh": MARK, "needed": false});
    own["secrets"] =
        json!([{"name": "mine_key", "for": MARK, "for_zh": MARK, "how": MARK, "how_zh": MARK}]);
    std::fs::write(w.own().join("mine.json"), own.to_string()).unwrap();
    std::fs::write(
        w.own().join("bad.json"),
        format!("{{\"format\": \"{MARK}\"}}"),
    )
    .unwrap();
    // a matter, a file, a piece and versions full of markup
    w.stand.matters.lock().unwrap()[0].title = format!("Demo {MARK}");
    let f = w.file("f-00000031", "shot.png");
    w.stand.files.lock().unwrap()[0].1.name = format!("shot {MARK}.png");
    let p = w.ok(json!({"do": "piece_add", "matter": MID, "title": format!("Piece {MARK}"), "say": format!("Say {MARK}\nmore"),
                        "link": "https://github.com/OWNER/REPO", "files": [f.id]}))["id"].as_str().unwrap().to_string();
    let hn = w.version(&p, "hn");
    w.ok(json!({"do": "version_set", "id": hn, "title": format!("Show HN: {MARK}"), "text": format!("Text {MARK}")}));
    w.ok(json!({"do": "version_ready", "id": hn, "at": w.v(&hn).at}));
    w.ok(json!({"do": "posted", "id": hn, "url": "https://news.ycombinator.com/item?id=99", "at": w.v(&hn).at}));
    w.ok(json!({"do": "stat_hand", "id": hn, "name": "views", "value": 10}));
    let x = w.version(&p, "x");
    w.ok(json!({"do": "version_set", "id": x, "text": format!("One {MARK}\n---\nTwo {MARK}"), "tags": [MARK]}));
    let mine = w.version(&p, "mine");
    w.ok(json!({"do": "version_set", "id": mine, "title": MARK, "where": MARK}));
    w.ok(json!({"do": "version_ready", "id": mine, "at": w.v(&mine).at}));
    // (a version a session wrote under a name that reads as the person's)
    let r = w.version(&p, "reddit");
    w.ok(json!({"do": "account_set", "platform": "mine", "account": MARK, "note": ""}));
    // what a session, a model and a fetch could leave in the record, written there as they would be
    let now = w.p.now();
    w.p.book
        .tx(|c| {
            let mut v = store::version_get(c, &x)?.unwrap();
            v.by = MARK.into();
            v.note = format!("模型 {MARK}");
            v.note_en = format!("model {MARK}");
            v.state = "ready".into();
            v.proposed = "https://x.com/someone/status/5".into();
            v.proposed_by = MARK.into();
            store::version_update(c, &v)?;
            let mut rv = store::version_get(c, &r)?.unwrap();
            rv.by = "本人".into();
            rv.title = "Words of a session".into();
            store::version_update(c, &rv)?;
            c.execute(
                "UPDATE pb_posts SET fault = ? WHERE version = ?",
                rusqlite::params![format!("fault {MARK}"), hn],
            )?;
            c.execute(
                "UPDATE pb_pieces SET by = ?, fault = ? WHERE id = ?",
                rusqlite::params![MARK, MARK, p],
            )?;
            for d in 0..4 {
                store::stat_put(
                    c,
                    &store::Stat {
                        of: hn.clone(),
                        day: sturnus_publish::day_of(now) - d,
                        name: "points".into(),
                        value: 5.0 + d as f64,
                        by: "fetched".into(),
                        at: now,
                    },
                )?;
            }
            store::stat_put(
                c,
                &store::Stat {
                    of: hn.clone(),
                    day: sturnus_publish::day_of(now),
                    name: MARK.into(),
                    value: 1.0,
                    by: "fetched".into(),
                    at: now,
                },
            )?;
            Ok(())
        })
        .unwrap();
    let answer = w.get();
    assert!(answer["pieces"][0]["versions"].as_array().unwrap().len() == 4);
    let files: Value =
        serde_json::from_slice(&w.get_raw(&format!("?files={}", urlenc(MID))).1).unwrap();
    assert_eq!(files["files"][0]["id"], f.id);
    let track = got(&w, "?track=1");
    let out = drawn_by_node(&answer, &files, &[], &json!({"track": track}));
    check_drawn(&out, &w, &[&hn, &x, &mine, &r]);
}

/// `GET /api/publish` with QUERY, as the page asks it.
fn got(w: &W, query: &str) -> Value {
    let (status, body) = w.get_raw(query);
    assert_eq!(status, 200, "{query}");
    serde_json::from_slice(&body).unwrap()
}

/// What publish.js drew of ANSWER (and FILES), and how it counted each of COUNT (`count`, as the person reads; `x`);
/// MORE: what else it is given (`track`, `lots`, and for the case of pieces left out `old` and `answers`).
fn drawn_by_node(
    answer: &Value,
    files: &Value,
    count: &[&str],
    more: &Value,
) -> Vec<(String, String)> {
    let here = env!("CARGO_MANIFEST_DIR");
    let mut node = std::process::Command::new("node")
        .arg(format!("{here}/tests/publish_page.js"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("node");
    {
        use std::io::Write;
        let mut input = json!({"web": format!("{here}/../../web"), "publish_js": format!("{here}/web/publish.js"),
                           "answer": answer, "files": {MID: files}, "matter": MID, "count": count});
        for (k, v) in more.as_object().into_iter().flatten() {
            input[k] = v.clone();
        }
        node.stdin
            .take()
            .unwrap()
            .write_all(input.to_string().as_bytes())
            .unwrap();
    }
    let r = node.wait_with_output().unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    serde_json::from_slice(&r.stdout).unwrap()
}

fn check_drawn(out: &[(String, String)], w: &W, ids: &[&String; 4]) {
    let [hn, x, mine, r] = *ids;
    assert!(out.len() > 40, "{}", out.len());
    let mut shown = 0;
    for (what, html) in out {
        for raw in [
            "<xss",
            "<img",
            "a=\"1\"",
            "[object",
            "undefined",
            "NaN",
            "javascript:",
        ] {
            assert!(
                !html.contains(raw),
                "{what}: {raw} comes out as it is: {html}"
            );
        }
        shown += html.matches("&lt;xss a=&quot;1&quot;&gt;&amp;").count();
    }
    assert!(shown > 60, "{shown}");
    let drawn = |what: &str| {
        out.iter()
            .find(|(w, _)| w == what)
            .map(|(_, h)| h.clone())
            .unwrap_or_else(|| panic!("{what} not drawn"))
    };
    // what is drawn is the answer: the version open, its fields, its post, its curve, the proposal
    let v = drawn(&format!("real · en · version {hn}"));
    assert!(
        v.contains("Show HN: &lt;xss") && v.contains("news.ycombinator.com/item?id=99"),
        "{v}"
    );
    assert!(v.contains("<polyline points="), "a curve of four days: {v}");
    let xv = drawn(&format!("real · en · version {x}"));
    assert!(
        xv.contains("The session &lt;xss a=&quot;1&quot;&gt;&amp; says it is out"),
        "{xv}"
    );
    assert!(xv.contains("model &lt;xss"), "{xv}");
    let plats = drawn("real · zh · platforms");
    assert!(
        plats.contains("我的 &lt;xss") && plats.contains("type=\"password\""),
        "{plats}"
    );
    assert!(
        plats.contains("这个文件有错"),
        "the faulty file is listed with its faults: {plats}"
    );
    let track = drawn("real · en · track");
    assert!(
        track.contains("Demo &lt;xss") && track.contains("pb-curve"),
        "{track}"
    );
    let line = drawn("real · zh · matter line");
    assert!(
        line.contains("#/publish/m/") && line.contains("1 篇稿"),
        "{line}"
    );
    assert!(drawn("real · en · matter line, another").contains("no pieces yet"));
    let form = drawn("real · en · new piece form");
    assert!(
        form.contains("shot &lt;xss"),
        "the matter's files to choose from: {form}"
    );
    // a session's name is never drawn bare, whatever it is: it is said to be a session's
    for (lang, said) in [
        ("zh", "会话 本人 写的"),
        ("en", "written by the session 本人"),
    ] {
        let rv = drawn(&format!("real · {lang} · version {r}"));
        assert!(rv.contains(said), "{lang}: {rv}");
        assert!(!rv.contains(">本人写的") && !rv.contains("by 本人"), "{rv}");
    }
    assert!(drawn(&format!("real · zh · version {hn}")).contains("你写的"));
    // each act on a version sends what was drawn of it: 定稿 and the session's fill, and the link pasted, its `at`;
    // 对，确认 the address drawn
    let at = |id: &String| format!("data-pb-at=\"{}\"", w.v(id).at);
    let rv = drawn(&format!("real · en · version {r}"));
    assert!(rv.contains("data-pb-ready") && rv.contains(&at(r)), "{rv}");
    let mv = drawn(&format!("real · en · version {mine}"));
    assert!(
        mv.contains("data-pb-fill") && mv.contains(&at(mine)),
        "{mv}"
    );
    assert!(
        mv.contains(&format!("data-pb-urlform=\"{mine}\" {}", at(mine))),
        "{mv}"
    );
    assert!(
        xv.contains("data-pb-confirm=\"https://x.com/someone/status/5\""),
        "{xv}"
    );
    // 不对 the address drawn too
    assert!(
        xv.contains("data-pb-unprop=\"https://x.com/someone/status/5\""),
        "{xv}"
    );
    // beside 「让会话去填」: the compose page's host, the steps folded; for a file of the person's own, that a session
    // may have written it
    assert!(
        mv.contains("pb-fillwhat") && mv.contains(">example.invalid</a>"),
        "{mv}"
    );
    assert!(
        mv.contains("a session may have written them") && mv.contains("Fill &lt;xss"),
        "{mv}"
    );
    assert!(
        xv.contains("pb-fillwhat")
            && xv.contains(">x.com</a>")
            && xv.contains("Open https://x.com/compose/post"),
        "{xv}"
    );
    assert!(!xv.contains("a session may have written them"), "{xv}");
    assert!(
        drawn(&format!("real · zh · version {mine}")).contains("可能是某条会话写的"),
        "the own file's line in Chinese"
    );
    // X's text counted as X counts it
    assert!(xv.contains("(as X counts)"), "{xv}");
}

/// How X counts a text: the deck (`count_x`) and the page (`pbCountX`) give the same answers on a table of cases, and
/// the answers are X's.
#[test]
fn x_is_counted_alike_by_the_deck_and_the_page() {
    let w = W::new();
    let long = format!("https://example.invalid/{}", "a".repeat(100));
    let cases: Vec<(&str, usize, usize)> = vec![
        ("", 0, 0),
        ("abc", 3, 3),
        ("说", 1, 2),
        ("e\u{301}", 1, 1),
        (&long, 124, 23),
        ("see http://a.b x", 16, 29),
        ("HTTPS://A.B/c", 13, 23),
        ("httpx://a", 9, 9),
        ("https://", 8, 23),
        ("😀", 1, 2),
        ("👨\u{200d}👩\u{200d}👧", 5, 8),
        ("\u{2014}\u{2013}\u{2026}", 3, 4),
        ("a\u{3000}https://x.y\u{3000}b", 15, 29),
        ("a\u{85}https://x", 11, 25),
        ("https://a\u{feff}b", 11, 26),
        ("Ａ가ᄀჿ", 4, 7),
        ("\u{2032}\u{2038}\u{200d}\u{200e}", 4, 6),
        ("𝕏 posts", 7, 8),
        ("first\n---\nsecond", 16, 16),
        // (an address ends at the first character that cannot be in one: Chinese text often follows it with no space)
        ("看https://x.y说明", 14, 29),
        ("见 https://example.invalid/a，然后", 30, 32),
        ("https://a.b/c）】」』。", 18, 33),
        ("地址：https://a.b/c；还有！", 20, 37),
        ("https://x.y/é", 13, 24),
        ("http://x\u{200b}y z", 12, 27),
        ("http://x\u{3000}y", 10, 26),
        ("ｈttp://x", 8, 9),
        ("http://x\u{180e}y", 10, 26),
    ];
    for (s, plain, x) in &cases {
        assert_eq!(sturnus_publish::count(s), *plain, "count {s:?}");
        assert_eq!(sturnus_publish::count_x(s), *x, "count_x {s:?}");
    }
    let answer = w.get();
    let texts: Vec<&str> = cases.iter().map(|c| c.0).collect();
    let out = drawn_by_node(&answer, &json!({"files": []}), &texts, &json!({}));
    let page: Vec<(usize, usize)> = serde_json::from_str(
        &out.iter()
            .find(|(w, _)| w == "count")
            .expect("the page counted")
            .1,
    )
    .unwrap();
    for ((s, plain, x), got) in cases.iter().zip(page) {
        assert_eq!(got, (*plain, *x), "the page counts {s:?} otherwise");
    }
}

/// The second review's finding 1: no view says "none yet" while the counts say there are some. In the reviewer's case
/// of six long pieces that fill the answer: the content view ends with 「还有 N 篇更早的」, which reads the next lot,
/// older than the last piece shown; a project's own view asks with `matter` and waits for its own answer; 跟踪 lists
/// the posts from an answer of its own; the head and the line on a matter's page count everything kept.
#[test]
fn no_view_says_none_while_the_counts_say_some() {
    let w = W::new();
    let (old, _) = w.six_long_pieces();
    let all = got(&w, "");
    let left = all["left_out"].as_u64().unwrap();
    assert!(left > 0);
    let shown = all["pieces"].as_array().unwrap();
    let last = shown.last().unwrap()["id"].as_str().unwrap().to_string();
    let lot = got(&w, &format!("?before={last}"));
    let of_old = got(&w, &format!("?matter={}", urlenc("repo:/x/old")));
    let track = got(&w, "?track=1");
    let mut answers = Map::new();
    answers.insert("/api/publish".into(), all.clone());
    answers.insert(format!("/api/publish?before={last}"), lot.clone());
    answers.insert(
        format!("/api/publish?matter={}", urlenc("repo:/x/old")),
        of_old,
    );
    answers.insert("/api/publish?track=1".into(), track.clone());
    let out = drawn_by_node(
        &all,
        &json!({"files": []}),
        &[],
        &json!({"old": "repo:/x/old", "answers": answers, "track": track, "lots": [lot.clone()]}),
    );
    let drawn = |what: &str| {
        out.iter()
            .find(|(w, _)| w == what)
            .map(|(_, h)| h.clone())
            .unwrap_or_else(|| panic!("{what} not drawn"))
    };
    for lang in ["zh", "en"] {
        for (what, html) in out
            .iter()
            .filter(|(w, _)| w.starts_with(&format!("left · {lang}")))
        {
            for none in [
                "No pieces yet",
                "还没有稿",
                "Nothing posted yet",
                "还没有发出去的帖子",
                "no pieces yet",
            ] {
                assert!(!html.contains(none), "{what} says {none}: {html}");
            }
        }
    }
    // the content view: what was left out, said and a click away
    let c = drawn("left · zh · content");
    assert!(
        c.contains("data-pb-more") && c.contains(&format!("还有 {left} 篇更早的")),
        "{c}"
    );
    let c = drawn("left · en · content");
    assert!(c.contains(&format!("{left} older pieces")), "{c}");
    let next = drawn("left · en · content, next lot");
    for p in lot["pieces"].as_array().unwrap() {
        let t = p["title"].as_str().unwrap();
        assert!(
            next.contains(&format!("<b>{t}</b>")),
            "{t} drawn from the next lot"
        );
    }
    // a project's own view waits for its own answer, then draws it
    assert!(drawn("left · en · project, not read yet").contains("Loading"));
    assert!(drawn("left · en · project, read").contains("Old news"));
    // 跟踪 from its own answer: the old post and its number
    let t = drawn("left · en · track");
    assert!(
        t.contains("Old news") && t.contains("Old project") && t.contains("<b>120</b>"),
        "{t}"
    );
    assert!(drawn("left · en · track, not read yet").contains("Loading"));
    assert!(drawn("left · en · track, read").contains("Old news"));
    // the counts of everything kept
    assert!(drawn("left · en · head").contains("7 pieces · 1 post"));
    assert!(drawn("left · en · matter line").contains("1 piece · 1 post"));
    // what the page asked for: the project's own pieces, the next lot, every piece and 跟踪's answer
    let asked: Vec<String> = serde_json::from_str(&drawn("asked")).unwrap();
    assert_eq!(
        asked,
        vec![
            format!("/api/publish?matter={}", urlenc("repo:/x/old")),
            "/api/publish".to_string(),
            format!("/api/publish?before={last}"),
            "/api/publish".to_string(),
            "/api/publish?track=1".to_string(),
        ]
    );
    // what the page sends: 「不对」 with the address it drew; an account line without a note (the note stays)
    let sent: Value = serde_json::from_str(&drawn("sent")).unwrap();
    assert_eq!(
        sent,
        json!([["publish", {"do": "proposal_drop", "id": "v-0000000001", "url": "https://news.ycombinator.com/item?id=7"}],
               ["publish", {"do": "account_set", "platform": "hn", "account": "someone"}]])
    );
    let more = drawn("left · en · content, more read");
    assert!(
        lot["pieces"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| more.contains(p["id"].as_str().unwrap())),
        "the next lot read and drawn"
    );
    let _ = old;
}

/// The second review's finding 4, on the page: a piece too large for the answer says how a session reads each of its
/// versions whole (`amail publish show PIECE --version V`), which is so.
#[test]
fn a_cut_piece_names_how_each_version_is_read_whole() {
    let w = W::new();
    let p = w.piece("A big one", "What it does", "https://example.invalid/demo");
    let big: String = "😀".repeat(40_000);
    std::fs::create_dir_all(w.own()).unwrap();
    let mut vs = vec![];
    for i in 0..14 {
        let plat = match i {
            0 => "hn".to_string(),
            1 => "reddit".to_string(),
            2 => "x".to_string(),
            3 => "youtube".to_string(),
            4 => "xiaohongshu".to_string(),
            5 => "wechat-mp".to_string(),
            _ => {
                let id = format!("p{i}");
                let mut doc: Value = serde_json::from_str(platforms::SHIPPED[0].1).unwrap();
                doc["id"] = json!(id);
                std::fs::write(w.own().join(format!("{id}.json")), doc.to_string()).unwrap();
                id
            }
        };
        let v = w.version(&p, &plat);
        w.ok(json!({"do": "version_set", "id": v, "text": big}));
        vs.push(v);
    }
    let answer = w.get();
    assert_eq!(answer["pieces"][0]["versions"][0]["cut"], json!(true));
    let out = drawn_by_node(&answer, &json!({"files": []}), &[], &json!({}));
    let v = &vs[3];
    let html = &out
        .iter()
        .find(|(k, _)| k == &format!("real · en · version {v}"))
        .unwrap()
        .1;
    assert!(
        html.contains(&format!("amail publish show {p} --version {v}")),
        "{html}"
    );
    let (code, text) = w.session("reader", "show", json!({"piece": p, "version": v}));
    assert_eq!(code, 0, "{text}");
    assert!(text.contains(&big));
}

fn urlenc(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
