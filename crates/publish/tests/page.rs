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
    w.ok(w.press("version_ready", &hn));
    w.ok(json!({"do": "posted", "id": hn, "url": "https://news.ycombinator.com/item?id=99", "at": w.v(&hn).at}));
    w.ok(json!({"do": "stat_hand", "id": hn, "name": "views", "value": 10}));
    let x = w.version(&p, "x");
    w.ok(json!({"do": "version_set", "id": x, "text": format!("One {MARK}\n---\nTwo {MARK}"), "tags": [MARK]}));
    let mine = w.version(&p, "mine");
    w.ok(json!({"do": "version_set", "id": mine, "title": MARK, "where": MARK}));
    w.ok(w.press("version_ready", &mine));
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
    check_drawn(&out, &[&hn, &x, &mine, &r]);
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

/// Nothing that came from outside stands in what was drawn as markup; the pictures and films in it are those the page
/// shows of the project's files, read from the deck. How often the mark came out as text.
fn all_text(out: &[(String, String)]) -> usize {
    let own = regex::Regex::new(concat!(
        r#"<img data-pb-media="[^"<>]*" src="/api/file\?id=[^"<>]*" alt="[^"<>]*" loading="lazy" decoding="async">"#,
        r#"|<x-show class="pb-film" kind="media" data-pb-media="[^"<>]*" data-from="file:[^"<>]*" data-src="\./file\.(?:mp4|mov)">"#
    ))
    .unwrap();
    let mut shown = 0;
    for (what, html) in out {
        let rest = own.replace_all(html, "");
        for raw in [
            "<xss",
            "<img",
            "<x-show",
            "a=\"1\"",
            "[object",
            "undefined",
            "NaN",
            "=\"javascript:",
        ] {
            assert!(
                !rest.contains(raw),
                "{what}: {raw} comes out as it is: {html}"
            );
        }
        shown += html.matches("&lt;xss a=&quot;1&quot;&gt;&amp;").count();
    }
    shown
}

/// What was drawn under the name WHAT.
fn one(out: &[(String, String)], what: &str) -> String {
    out.iter()
        .find(|(w, _)| w == what)
        .map(|(_, h)| h.clone())
        .unwrap_or_else(|| panic!("{what} not drawn"))
}

fn check_drawn(out: &[(String, String)], ids: &[&String; 4]) {
    let [hn, x, mine, r] = *ids;
    assert!(out.len() > 40, "{}", out.len());
    let shown = all_text(out);
    assert!(shown > 60, "{shown}");
    let drawn = |what: &str| one(out, what);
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
    assert!(plats.contains("我的 &lt;xss"), "{plats}");
    assert!(
        plats.contains("这个文件有错"),
        "the faulty file is listed with its faults: {plats}"
    );
    // how a post gets out is said first (the person's own browser, no password), each platform's page and the account
    // on its row; a key, what it takes and its file only once it is pulled open
    assert!(
        plats.contains("这里不用填密码，也不存密码")
            && plats.contains("href=\"https://creator.xiaohongshu.com/publish/publish\"")
            && plats.contains("data-pb-acctform=\"xiaohongshu\"")
            && !plats.contains("type=\"password\"")
            && !plats.contains("--from xiaohongshu"),
        "{plats}"
    );
    let opened = drawn("real · zh · platforms, pulled open");
    assert!(
        opened.contains("type=\"password\"") && opened.contains("--from xiaohongshu"),
        "{opened}"
    );
    // (a file that sets no most has none said: not a most of nothing; one at fault is called by its id where it gives
    // no name, and nothing is promised of its numbers)
    assert!(
        !opened.contains("≤ 0") && !opened.contains("最多 0") && opened.contains("合计 ≤ 500 字"),
        "{opened}"
    );
    assert!(
        plats.contains("<b>bad</b>") && plats.matches("文件修好之前不读").count() == 1,
        "{plats}"
    );
    // the steps from the first sign-in to the numbers are a press away once there are pieces, and name the platforms
    // whose numbers are read by themselves
    let closed = drawn("real · zh · content, closed");
    assert!(
        closed.contains("data-pb-how") && !closed.contains("class=\"pb-how\""),
        "{closed}"
    );
    let how = drawn("real · zh · content, the steps shown");
    assert!(
        how.contains("class=\"pb-how\"")
            && how.contains("每天自动读数字的有 Hacker News、YouTube（要先设密钥），")
            && how.contains("要先在 Chrome 里装好 Claude 扩展")
            && how.contains(">小红书</a>"),
        "{how}"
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
    // each has the acts of its state (what they send, and when: live.rs); 对，确认 has the address drawn
    assert!(drawn(&format!("real · en · version {r}")).contains("data-pb-ready"));
    let mv = drawn(&format!("real · en · version {mine}"));
    assert!(
        mv.contains("data-pb-fill") && mv.contains(&format!("data-pb-urlform=\"{mine}\"")),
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
    // beside it too: which agent fills, and for which account; the piece's link stands among the fields it goes out with
    assert!(
        mv.contains("Claude Code fills it, for the account <b>&lt;xss")
            && drawn(&format!("real · zh · version {x}"))
                .contains("由 Claude Code 来填，账号没有写，用浏览器里登录着的那个"),
        "{mv}"
    );
    let rv = drawn(&format!("real · en · version {r}"));
    assert!(
        rv.contains("data-pb-f=\"link\" value=\"https://github.com/OWNER/REPO\" readonly"),
        "{rv}"
    );
    // (one that takes no more words has no fields: the link stands beside what will be posted)
    for of in [hn, x] {
        let v = drawn(&format!("real · en · version {of}"));
        assert!(
            !v.contains("data-pb-f=")
                && v.contains(
                    "<dt>The piece’s link</dt><dd><a href=\"https://github.com/OWNER/REPO\""
                )
                && v == drawn(&format!("real · en · look {of}")),
            "{v}"
        );
    }
    // a form whose fields were changed elsewhere too says what is kept now under each; files not read are said, not "none"
    let of_piece = |what: &str| {
        let head = format!("real · zh · {what} ");
        let found = out.iter().find(|(w, _)| w.starts_with(&head));
        &found.unwrap_or_else(|| panic!("{head}")).1
    };
    let twice = of_piece("piece form, changed twice");
    assert_eq!(
        twice
            .matches("你改的时候这里也被改过，现在存着的是：")
            .count(),
        3,
        "the title, what to say and the link (the files are those kept): {twice}"
    );
    assert!(twice.contains("没能重新读取文件"), "{twice}");
    let unread = of_piece("piece form, no files read");
    assert!(
        unread.contains("没能读到这件事的文件") && !unread.contains("还没有文件"),
        "{unread}"
    );
}

#[test]
fn a_version_is_drawn_as_it_will_look_with_its_pictures_and_its_video() {
    let w = W::new();
    let file = |id: &str, name: &str| {
        let f = w.file(id, name);
        let mut all = w.stand.files.lock().unwrap();
        let (_, last) = all.last_mut().unwrap();
        last.name = format!("{MARK} {name}");
        f.id
    };
    let [cover, two, film] = [
        file("f-00000001", "cover.png"),
        file("f-00000002", "two.png"),
        file("f-00000003", "film.mov"),
    ];
    let p = w.ok(
        json!({"do": "piece_add", "matter": MID, "title": "T", "say": "s",
                        "link": "https://example.invalid/demo", "files": [cover, two, film]}),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    let set = |platform: &str, mut b: Value| {
        let v = w.version(&p, platform);
        b["do"] = json!("version_set");
        b["id"] = json!(v);
        w.ok(b);
        v
    };
    let article = format!(
        "## Part {MARK}\n\nWords **{MARK}** [here](javascript:alert(1)) ![a](https://example.invalid/a.png)\n\n（图 2：{MARK}）\n\nMore.\n\n(Picture 7: {MARK})\n\n```\n(Picture 2: {MARK})\n```"
    );
    let title = format!("Title {MARK}");
    let hn = set(
        "hn",
        json!({"title": title, "text": format!("See https://example.invalid/a?b=1&c=\"{MARK}\".")}),
    );
    let reddit = set(
        "reddit",
        json!({"title": title, "text": article, "where": "demo", "files": [film]}),
    );
    let x = set(
        "x",
        json!({"text": format!("One {MARK}\n---\n{}", "long ".repeat(60)), "files": [cover, two]}),
    );
    let yt = set(
        "youtube",
        json!({"title": title, "text": "Words", "tags": [MARK], "files": [film, cover]}),
    );
    let xhs = set(
        "xiaohongshu",
        json!({"title": "标题", "text": format!("正文 {MARK}"), "tags": ["工具"], "files": [two, cover]}),
    );
    let mp = set(
        "wechat-mp",
        json!({"title": title, "text": article, "summary": MARK, "files": [cover, two]}),
    );
    let files: Value =
        serde_json::from_slice(&w.get_raw(&format!("?files={}", urlenc(MID))).1).unwrap();
    assert_eq!(files["files"][0]["v"], "f-00000001-1");
    let out = drawn_by_node(&w.get(), &files, &[], &json!({}));
    let shown = all_text(&out);
    assert!(shown > 100, "{shown}");
    let look = |v: &str| one(&out, &format!("real · en · look {v}"));
    let edit = |v: &str| one(&out, &format!("real · en · version {v}"));
    let src = |id: &str| {
        format!(
            "src=\"/api/file?id={}&amp;item={id}&amp;v={id}-1\"",
            urlenc(MID)
        )
    };
    // an article: its cover as the list shows it, at its shape, with the title and the summary; the second picture in the
    // place of its line, between the words before and after it; a line that names none there is kept, and said
    let h = look(&mp);
    let (post, card) = h.split_once("<aside>").unwrap();
    assert!(
        card.contains("aspect-ratio:2.35")
            && card.contains(&src(&cover))
            && card.contains("&lt;xss"),
        "{card}"
    );
    let at = |s: &str| post.find(s).unwrap_or_else(|| panic!("{s} not in {post}"));
    assert!(
        at("Part &lt;xss") < at("<b>&lt;xss")
            && at("<b>&lt;xss") < at(&src(&two))
            && at(&src(&two)) < at("More.")
            && at("More.") < at("There is no picture 7 yet")
            && at("There is no picture 7 yet") < at("<pre><code>(Picture 2: &lt;xss"),
        "{post}"
    );
    assert_eq!(post.matches("<img ").count(), 1, "{post}");
    assert!(!post.contains("pb-loose"), "{post}");
    // (nothing somewhere else is fetched, nor a link of another kind followed)
    assert!(
        !post.contains("src=\"https:") && !post.contains("href=\"javascript"),
        "{post}"
    );
    // a film: played by the page's own player, from the deck
    let from = format!("data-from=\"file:{}:{film}:{film}-1\"", urlenc(MID));
    for v in [&reddit, &yt] {
        let h = look(v);
        assert!(
            h.contains(&from) && h.contains("data-src=\"./file.mov\""),
            "{h}"
        );
    }
    let h = look(&yt);
    assert!(
        h.contains("aspect-ratio:1.7778")
            && h.contains(&src(&cover))
            && h.contains("<span>Tags: &lt;xss"),
        "{h}"
    );
    // a thread: a card for each post, the pictures with the first, each post counted as X counts it, one too long marked
    let h = look(&x);
    let posts: Vec<&str> = h.split("<li ").skip(1).collect();
    assert_eq!(posts.len(), 2, "{h}");
    assert!(
        posts[0].contains(&src(&cover))
            && posts[0].contains(&src(&two))
            && posts[0].contains("<figcaption>2</figcaption>")
            && posts[0].contains("<span>1 / 2</span>")
            && !posts[1].contains("<img ")
            && posts[1].contains("<span class=\"over\">299 / 280</span>"),
        "{h}"
    );
    // a note: its pictures in the order they go out in, then its words and tags; an address in it is a link
    let h = look(&xhs);
    assert!(
        h.find(&src(&two)).unwrap() < h.find(&src(&cover)).unwrap()
            && h.find(&src(&cover)).unwrap() < h.find("正文 &lt;xss").unwrap()
            && h.contains("<span>#工具</span>")
            && !h.contains("<aside>"),
        "{h}"
    );
    let h = look(&hn);
    assert!(
        h.contains("<a href=\"https://example.invalid/a?b=1&amp;c=\""),
        "{h}"
    );
    // to be changed: each file with its box, a picture shown small; how to write there, and what of X is counted
    let h = edit(&x);
    assert!(
        h.contains(&src(&two))
            && h.contains(&format!("data-pb-file=\"{two}\" checked"))
            && h.contains(&format!("data-pb-file=\"{film}\">"))
            && h.contains("How to write there")
            && h.contains("(as X counts)")
            && h.contains(
                "X shows a card for the first link. Every version of the piece shares it"
            ),
        "{h}"
    );
    assert!(!h.contains("pb-look") && !look(&x).contains("data-pb-f="));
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

/// What the page takes for the same words is what the deck keeps as the same: each text typed into a field is kept by the
/// deck, and the page says of it and of what was kept that they are one, so that nobody is asked to choose between their
/// own words and what became of them; of two the deck keeps apart it does not.
#[test]
fn the_page_takes_for_the_same_what_the_deck_keeps_as_the_same() {
    let w = W::new();
    let long = "标题 ".repeat(20);
    let cases: Vec<(&str, &str)> = vec![
        ("title", "  Show HN:\t a\u{3000}thing \n"),
        ("title", "a\u{200b}b\u{feff}c\u{202e}d"),
        ("title", "a \u{200b} b\u{1c}c\u{85}d\u{7}"),
        ("title", &long),
        ("title", "e\u{301}"),
        ("text", "\n one\r\ntwo \u{7}three\t\n\n"),
        ("text", "e\u{301} 👨\u{200d}👩\u{200d}👧"),
        ("text", "\u{a0}one\u{a0}"),
        ("text", "\u{feff}one e\u{7}\u{301}\u{feff}"),
        ("summary", " 一段\n 两行 "),
        ("where", " r/rust "),
        ("where", "rust"),
        ("where", "r/r/rust"),
        ("tags", "#猫，狗"),
        ("tags", " ＃#a b\u{3000}c ,, ，#, d "),
        ("tags", ""),
    ];
    let p = w.piece("A thing", "What it does", "");
    let v = w.version(&p, "reddit");
    let mut same: Vec<Value> = vec![];
    let mut want: Vec<bool> = vec![];
    for (f, typed) in &cases {
        w.ok(json!({"do": "version_set", "id": v, *f: typed}));
        let shown = w.get()["pieces"][0]["versions"][0].clone();
        let kept = match *f {
            "tags" => {
                let list: Vec<&str> = shown["tags"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|t| t.as_str().unwrap())
                    .collect();
                list.join(", ")
            }
            f => shown[f].as_str().unwrap().to_string(),
        };
        same.push(json!([f, typed, kept]));
        want.push(true);
        // (one word more is another text, wherever it is)
        same.push(json!([f, typed, format!("{kept} more")]));
        want.push(false);
    }
    for (f, a, b) in [
        ("title", "a b", "ab"),
        ("text", "a\nb", "a b"),
        ("text", "\u{feff}one", "one"),
        ("link", "https://a.b/c", "https://a.b/C"),
        ("where", "Rust", "rust"),
        ("tags", "a, b", "b, a"),
    ] {
        same.push(json!([f, a, b]));
        want.push(false);
    }
    let out = drawn_by_node(&w.get(), &json!({"files": []}), &[], &json!({"same": same}));
    let page: Vec<bool> = serde_json::from_str(
        &out.iter()
            .find(|(w, _)| w == "same")
            .expect("the page compared")
            .1,
    )
    .unwrap();
    for ((s, want), got) in same.iter().zip(want).zip(page) {
        assert_eq!(got, want, "{s}");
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
