//! The page's drawing, through node as the publish and usage plugins test theirs: news.js run whole on the deck's own
//! answer (`News::answer`, never a fixture written from memory), in which every text that came from the web, a model or
//! a file holds markup: all of it drawn as text; a link only where it is a whole http(s) address, a picture only from
//! the deck's own route; the views (the issue, 调整, the first newsletter's form, the settings' section), an issue being
//! made, a run that failed; the sending (the send services in the settings, 调整's section signed in and not, the
//! confirmation that names the recipients before anything is sent, what became of a sending); 调整's 模型 (who writes, the
//! agents' own searches' models: a line each, the fields behind a press, signed in only), Codex's own search offered
//! where Codex is found or already chosen, a search service's own model beside its key; the page's addresses; what its
//! own handlers send, taken by the deck's own code.

mod w;

use serde_json::{Value, json};
use sturnus_news::letter::FeedAt;
use sturnus_news::make::{Cand, FeedRead, Looked};
use sturnus_news::store::{self, Issue, Item};
use w::{KEY, W, letter_body};

const MARK: &str = "<xss a=\"1\">&";

/// `GET /api/news` as the signed-in browser asks it, from the plugin's own code.
fn answer(w: &W, n: &sturnus_news::News, path: &str) -> Value {
    answer_as(w, n, path, true)
}

/// `GET /api/news` as the signed-in browser (SIGNED) or a reader not signed in (a phone) is answered.
fn answer_as(w: &W, n: &sturnus_news::News, path: &str, signed: bool) -> Value {
    let cookie = w.cookie.clone();
    let mut heads = vec![("Host", "127.0.0.1:7788")];
    if signed {
        heads.push(("Cookie", cookie.as_str()));
    }
    let req = sturnus_deck::web::Req::new("GET", path, "127.0.0.1", &heads);
    let came = sturnus_deck::web::Came {
        via: "本机".into(),
        https: false,
    };
    let body = Value::Null;
    let a = sturnus_deck::web::Asked {
        req: &req,
        came: &came,
        body: &body,
    };
    let got = n.answer(&w.web, &a);
    assert_eq!(got.status, 200);
    serde_json::from_slice(&got.body).unwrap()
}

fn drawn_by_node(
    answers: &Value,
    first: &str,
    empty: &str,
    unsigned: &str,
) -> Option<Vec<(String, String)>> {
    if std::process::Command::new("node")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("no node here: the page is not run");
        return None;
    }
    let here = env!("CARGO_MANIFEST_DIR");
    let mut node = std::process::Command::new("node")
        .arg(format!("{here}/tests/news_page.js"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("node");
    {
        use std::io::Write;
        let input = json!({"web": format!("{here}/../../web"), "news_js": format!("{here}/web/news.js"),
                           "answers": answers, "first": first, "empty": empty, "unsigned": unsigned});
        node.stdin
            .take()
            .unwrap()
            .write_all(input.to_string().as_bytes())
            .unwrap();
    }
    let r = node.wait_with_output().unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    Some(serde_json::from_slice(&r.stdout).unwrap())
}

#[test]
fn every_text_from_outside_is_drawn_as_text_in_every_view() {
    let w = W::new();
    let n = w.news();
    // ---------- nothing yet ----------
    let empty = answer(&w, &n, "/api/news");
    assert_eq!(empty["letters"], json!([]));
    // (Claude Code's own list of its models, made up: one wants a newer program than the page is told of, one does not)
    let lists = w.dir.join("home/.claude/cache/model-catalog");
    std::fs::create_dir_all(&lists).unwrap();
    let one = |id: &str, name: &str, needs: &str| json!({"id": id, "name": name, "min_claude_code_version": needs});
    let list = json!({"fetchedAt": 1, "catalog": {"config": {
        "models": [one("claude-opus-5-6", "Opus 5.6", "9.1.0"), one("claude-haiku-5-5", "Haiku 5.5", "2.1.300")],
        "provider_alias_targets": {"opus": {"default": "claude-opus-5-6"}, "haiku": {"default": "claude-haiku-5-5"}}}}});
    std::fs::write(lists.join("a-cc.json"), list.to_string()).unwrap();
    // ---------- a newsletter, an issue, ratings, services: markup wherever text came from outside ----------
    let l = n
        .letter_set(&letter_body(
            &format!("Daily {MARK}"),
            &[(&format!("Rust {MARK}"), &format!("want {MARK}")), ("Go", "")],
            json!({"wish": format!("No funding {MARK}"), "when": {"kind": "week", "days": [1, 4], "at": "08:15"}}),
        ))
        .unwrap()
        .unwrap();
    let mut kept = n.letter(&l.id).unwrap().unwrap();
    kept.topics[0].deck_words = vec![format!("rust {MARK}")];
    kept.topics[0].deck_for =
        sturnus_news::letter::words_key(&kept.topics[0].name, &kept.topics[0].want);
    kept.learned = sturnus_news::Learned {
        since: 0.0,
        text: format!("More {MARK}"),
        at: w.now(),
        from: 7,
    };
    kept.learned_before = Some(sturnus_news::Learned {
        since: 0.0,
        text: format!("Before {MARK}"),
        at: w.now() - 99.0,
        from: 3,
    });
    kept.blocked = vec!["spam.example".into()];
    kept.topics[0].feeds = vec![FeedAt {
        url: "https://launches.example/feed?a=1&b=2".into(),
        name: format!("Launches {MARK}"),
    }];
    store::letter_put(&w.book, &kept).unwrap();
    let dir = sturnus_news::fetch::img_dir(&n.state);
    let pic =
        sturnus_news::fetch::keep(&dir, "png", b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR").unwrap();
    let long = "W".repeat(200);
    // (what the issue looked through, as a run keeps it)
    let feed = |name: &str, fault: bool| FeedRead {
        topic: format!("Rust {MARK}"),
        site: usize::from(fault),
        name: format!("{name} {MARK}"),
        // (one that could not be read has nothing)
        read: if fault { 0 } else { 50 },
        fresh: if fault { 0 } else { 21 },
        wide: !fault,
        used: if fault { 0 } else { 9 },
        taken: usize::from(!fault),
        fault: fault.then(|| (format!("太慢 {MARK}"), format!("too slow {MARK}"))),
    };
    let left_out = |k: usize, url: &str| Cand {
        find: sturnus_news::search::Find {
            title: format!("Left {k} {MARK}"),
            url: url.into(),
            text: String::new(),
            when: String::new(),
            image: String::new(),
            site: String::new(),
        },
        host: format!("l{k}.example"),
        via: if k == 0 {
            format!("Launches {MARK}")
        } else {
            String::new()
        },
        ..Cand::default()
    };
    let looked = Looked {
        feeds: vec![
            feed("Launches", false),
            feed("Quiet", true),
            // (the same source in another topic, which had nothing of it left)
            FeedRead {
                topic: format!("Go {MARK}"),
                used: 0,
                taken: 0,
                ..feed("Launches", false)
            },
        ],
        search: 7,
        again: vec![format!("Go {MARK}")],
        size: 8,
        given: 14,
        taken: 3,
        left: format!("The rest repeat {MARK}"),
        others: vec![
            left_out(0, "https://l0.example/a"),
            left_out(1, "javascript:alert(2)"),
        ],
    };
    let i = Issue {
        id: "i-0000000001".into(),
        letter: l.id.clone(),
        by: "clock".into(),
        begun: w.now(),
        ended: w.now() + 30.0,
        since: "2026-03-09".into(),
        until: "2026-03-10".into(),
        title: format!("Today {MARK}"),
        lead: format!("Lead {MARK}"),
        took: json!({"searches": 4, "calls": 2, "pages": 12, "pictures": 3, "secs": 41.5, "ratings": 7, "learned_at": w.now(), "none_for": [format!("Go {MARK}")], "looked": looked.json()}),
        ..Issue::default()
    };
    store::issue_begin(&w.book, &i).unwrap();
    let item = |k: usize, topic: usize, title: String, url: &str, image: &str| Item {
        id: format!("m-{k:012}"),
        issue: i.id.clone(),
        letter: l.id.clone(),
        pos: k as i64,
        topic: kept.topics[topic].id.clone(),
        topic_name: kept.topics[topic].name.clone(),
        title,
        summary: format!("Summary {MARK}"),
        why: format!("Why {MARK}"),
        url: url.into(),
        host: format!("s{k}.example"),
        site: format!("Site {MARK}"),
        when: "2026-03-09T08:00:00Z".into(),
        image: image.into(),
        image_url: if image.is_empty() {
            String::new()
        } else {
            format!("https://img.example/{k}.png")
        },
        checked: k != 2,
        at: w.now(),
    };
    let items = vec![
        item(
            0,
            0,
            format!("First {MARK}"),
            "https://s0.example/a?b=1",
            &pic,
        ),
        item(1, 1, long.clone(), "javascript:alert(1)", ""),
        item(
            2,
            0,
            format!("Third {MARK}"),
            "https://s2.example/\"onmouseover=x",
            "../../etc/passwd",
        ),
    ];
    store::issue_done(&w.book, &i, &items, &[]).unwrap();
    n.rate("m-000000000000", "up", 4, &format!("clear {MARK}"))
        .unwrap()
        .unwrap();
    for k in 0..3 {
        store::rating_put(
            &w.book,
            &sturnus_news::rate::Rating {
                item: format!("m-old{k}"),
                letter: l.id.clone(),
                topic: kept.topics[0].id.clone(),
                host: "s0.example".into(),
                thumb: 1,
                at: w.now(),
                ..Default::default()
            },
        )
        .unwrap();
    }
    // (the person's own search files: one with markup, one with faults; a key set)
    let own = sturnus_news::search::own_folder();
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(
        own.join("mine.json"),
        json!({"format": "sturnus.news.search/1", "id": "mine", "name": format!("Mine {MARK}"), "about": format!("About {MARK}"),
               "docs": "https://docs.search.example/x", "key": {"label": format!("Key {MARK}")},
               "request": {"method": "POST", "url": "https://search.example/s", "headers": {"Authorization": "Bearer {{key}}"}, "json": {"q": "{{q}}"}},
               "read": {"items": "r", "title": "t", "url": "u"}})
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        own.join("bad.json"),
        format!("{{\"format\": \"{}\"}}", MARK.replace('"', "\\\"")),
    )
    .unwrap();
    n.key_set("mine", Some(KEY)).unwrap();
    // (sending: a send file of the person's own with markup, the services set, where the issues go, what became of
    // a sending of the issue and of a test)
    let own_send = sturnus_news::send::own_folder();
    std::fs::create_dir_all(&own_send).unwrap();
    std::fs::write(
        own_send.join("mine-mail.json"),
        json!({"format": "sturnus.news.send/1", "id": "mine-mail", "kind": "email", "name": format!("Mine mail {MARK}"),
               "about": format!("About mail {MARK}"), "docs": "https://docs.mail.example/x",
               "key": {"label": format!("Mail key {MARK}")}, "from": {"label": format!("From {MARK}"), "hint": format!("hint {MARK}")},
               "request": {"method": "POST", "url": "https://mail.example/send", "headers": {"X-Key": "{{key}}", "X-Extra": "1"},
                           "json": {"from": "{{from}}", "to": "{{to}}", "subject": "{{subject}}", "text": "{{text}}",
                                    "bcc": format!("copy {MARK}"), "track": {"opens": true}}}})
        .to_string(),
    )
    .unwrap();
    n.send_secret_set("resend", false, Some(KEY)).unwrap();
    n.send_from_set("resend", &format!("News {MARK}"))
        .unwrap()
        .unwrap();
    n.send_set(
        &l.id,
        json!({"email": {"service": "resend", "to": "reader.one@mail.example
reader.two@mail.example"},
               "sms": {"service": "twilio", "to": ["+12025550142"]}, "when": "hand", "link": true})
        .as_object()
        .unwrap(),
    )
    .unwrap()
    .unwrap();
    let row = |id: &str, issue: &str, by: &str, state: &str| store::Sent {
        id: id.into(),
        letter: l.id.clone(),
        issue: issue.into(),
        kind: "email".into(),
        service: "resend".into(),
        name: "Resend".into(),
        by: by.into(),
        state: state.into(),
        begun: w.now() + 60.0,
        ended: w.now() + 61.0,
        count: 2,
        results: json!([{"to": "reader.one@mail.example", "ok": true, "status": 200, "tries": 1, "why": null},
                        {"to": "reader.two@mail.example", "ok": false, "status": 422, "tries": 1,
                         "why": [format!("拒收 {MARK}"), format!("Refused {MARK}")]}]),
        why: Some((format!("交出去一部分 {MARK}"), format!("Partly {MARK}"))),
    };
    store::sent_begin(
        &w.book,
        &[
            row("s-000000000001", &i.id, "hand", "partly"),
            row("s-000000000002", "", "test", "sent"),
            // (one the service may have taken: a connection made, no answer)
            store::Sent {
                kind: "sms".into(),
                service: "twilio".into(),
                name: "Twilio".into(),
                count: 1,
                results: json!([{"to": "+12025550142", "ok": false, "status": 0, "tries": 1, "maybe": true,
                                 "why": [format!("可能 {MARK}"), format!("Perhaps {MARK}")]}]),
                why: Some((format!("可能 {MARK}"), format!("Perhaps {MARK}"))),
                ..row("s-000000000003", &i.id, "clock", "maybe")
            },
        ],
        false,
    )
    .unwrap();
    // (the models: Codex on this machine, a writer at an address with its key)
    w.codex.store(true, std::sync::atomic::Ordering::SeqCst);
    n.writer_set(
        json!({"source": "api", "url": "https://models.example/v1", "model": "vendor/m-1"})
            .as_object()
            .unwrap(),
    )
    .unwrap()
    .unwrap();
    n.writer_key_set(Some(KEY)).unwrap();
    let first = answer(&w, &n, "/api/news");
    assert_eq!(first["issue"]["items"].as_array().unwrap().len(), 3);
    assert!(!first.to_string().contains(KEY));
    let unsigned = answer_as(&w, &n, "/api/news", false);
    for hidden in [
        "reader.one@mail.example",
        "News <xss",
        "拒收",
        "launches.example",
    ] {
        assert!(!unsigned.to_string().contains(hidden), "{hidden}");
    }
    // (the empty answer under a name of its own: the page asks only for /api/news)
    let answers = json!({"/api/news": first, "(none yet)": empty, "(unsigned)": unsigned});
    let Some(out) = drawn_by_node(&answers, "/api/news", "(none yet)", "(unsigned)") else {
        return;
    };
    // ---------- nothing from outside comes out as markup ----------
    let mut shown = 0;
    for (what, html) in &out {
        // (what is sent, not drawn)
        if [
            "routes",
            "sent",
            "form body",
            "opened at",
            "feeds added",
            "form saved",
            "form held",
        ]
        .contains(&what.as_str())
        {
            continue;
        }
        for raw in [
            "<xss",
            "<img src=x",
            "a=\"1\"",
            "[object",
            "undefined",
            "NaN",
            "javascript:",
            "onmouseover",
            "etc/passwd",
        ] {
            assert!(
                !html.contains(raw),
                "{what}: {raw} comes out as it is: {html}"
            );
        }
        shown += html.matches("&lt;xss a=&quot;1&quot;&gt;&amp;").count();
    }
    assert!(shown > 80, "{shown}");
    let drawn = |what: &str| {
        out.iter()
            .find(|(w, _)| w == what)
            .map(|(_, h)| h.clone())
            .unwrap_or_else(|| panic!("{what} not drawn"))
    };
    // ---------- the issue: a magazine ----------
    let issue = drawn("real · en · issue");
    for has in [
        "Today &lt;xss",
        "Lead &lt;xss",
        "Issue 1",
        "10 Mar 2026",
        "Why it matters",
        "Read it",
        "href=\"https://s0.example/a?b=1\" target=\"_blank\" rel=\"noopener noreferrer\"",
        &format!("src=\"/api/news/img?f={pic}\""),
        "nw-card big",
        "nw-pic drawn",
        "not checked",
        "Nothing new found: Go &lt;xss a=&quot;1&quot;&gt;&amp;</span> · ",
        "4 searches · 2 model calls · 12 pages fetched · 3 pictures · 42 s · made with 7 ratings",
    ] {
        assert!(issue.contains(has), "{has} in {issue}");
    }
    assert!(
        issue.contains(&long),
        "a title of 200 unbroken characters is drawn whole: {issue}"
    );
    assert_eq!(
        issue.matches("nw-card big").count(),
        1,
        "the first item alone is drawn large"
    );
    // (the rating drawn as kept: 赞 on, a score of four; the why line behind one more press)
    assert!(
        issue.contains("class=\"nw-th on\" data-nw-thumb=\"up\" aria-pressed=\"true\""),
        "{issue}"
    );
    let why = drawn("real · en · issue, why open");
    assert!(
        why.contains("value=\"clear &lt;xss") && why.contains("Not this site"),
        "{why}"
    );
    assert!(drawn("real · zh · issue").contains("为什么值得看"));
    // ---------- what the issue looked through ----------
    for has in [
        "Looked through 2 fixed sources and the web search: 28 new, 14 to choose from without doubles, those carried before and dead links, 3 taken.",
        "3 of at most 8: The rest repeat &lt;xss",
        "See what was found",
    ] {
        assert!(issue.contains(has), "{has} in {issue}");
    }
    assert!(!issue.contains("nw-looked-t"));
    let open = drawn("real · en · issue, looked open");
    for has in [
        "<th scope=\"row\"><span>Launches &lt;xss a=&quot;1&quot;&gt;&amp;</span><small>Rust &lt;xss a=&quot;1&quot;&gt;&amp;</small></th><td>21<small>last week</small></td><td>9</td><td>1</td>",
        "<td colspan=\"3\" class=\"bad\">Not read: too slow &lt;xss",
        "<span>Web search</span></th><td>7</td><td>5</td><td>2</td>",
        "looked for once more over a week: Go &lt;xss",
        "<a href=\"https://l0.example/a\" target=\"_blank\" rel=\"noopener noreferrer\">Left 0 &lt;xss",
        "<span>Left 1 &lt;xss a=&quot;1&quot;&gt;&amp;</span><small>l1.example</small>",
    ] {
        assert!(open.contains(has), "{has} in {open}");
    }
    // ---------- 调整 ----------
    let adj = drawn("real · en · adjust");
    for has in [
        "Rust &lt;xss",
        "want &lt;xss",
        "No funding &lt;xss",
        "What it has learned",
        "More &lt;xss",
        "From 7 ratings",
        "Put back the one before",
        "rust &lt;xss",
        "spam.example",
        "Let it in again",
        "4 rated, average 4.8",
        "data-nw-weight",
        "Mine &lt;xss",
        "s0.example",
        "liked",
        "not rated yet",
        " · 1 fixed source",
        "<span class=\"h\">Launches &lt;xss",
        "<span class=\"u\">https://launches.example/feed?a=1&amp;b=2</span>",
        "data-nw-feedadd=\"0\"",
        "data-nw-feedcommon=\"0\"",
    ] {
        assert!(adj.contains(has), "{has} in {adj}");
    }
    // (a reader not signed in: the names, nothing to press)
    let phone = drawn("unsigned · en · adjust");
    assert!(
        phone.contains("<span class=\"h\">Launches &lt;xss"),
        "{phone}"
    );
    assert!(!phone.contains("data-nw-feed"), "{phone}");
    // ---------- the first newsletter's form, and another ----------
    assert!(drawn("empty · zh · issue").contains("还没有资讯"));
    assert!(drawn("empty · en · issue").contains("data-nw-firstform"));
    assert!(drawn("real · en · new").contains("Another newsletter"));
    // ---------- the settings' section ----------
    let row = drawn("real · en · settings row");
    for has in [
        "Mine &lt;xss",
        "About &lt;xss",
        "Sends to POST https://search.example/s",
        "data-nw-trust=\"mine\"",
        "type=\"password\"",
        "Key &lt;xss",
        // (the searching model moved to 调整 → 模型; the settings say where)
        "under a newsletter’s Adjust → Models",
        "Brave Search (news)",
        "file has faults",
    ] {
        assert!(row.contains(has), "{has} in {row}");
    }
    assert!(!row.contains(KEY));
    // ---------- sending: by the issue's foot, signed in; asked once more, naming to whom ----------
    let issue = drawn("real · en · issue");
    for has in [
        "data-nw-send=\"i-0000000001\"",
        "Send this issue",
        "Partly handed to Resend",
        "email · 2 recipients · by hand",
        // (one that may have been taken is said as that, never as not handed over)
        "May have been handed to Twilio",
        "SMS · 1 recipient · by the clock",
        "可能 &lt;xss a=&quot;1&quot;&gt;&amp;",
        // (the reasons in the deck's language: the test's is Chinese)
        "交出去一部分 &lt;xss a=&quot;1&quot;&gt;&amp;",
        "<b>reader.two@mail.example</b> 拒收 &lt;xss",
    ] {
        assert!(issue.contains(has), "{has} in {issue}");
    }
    assert!(
        !issue.contains("data-nw-sendgo"),
        "nothing is sent before it asks"
    );
    assert!(!issue.contains("Not handed to Twilio"), "{issue}");
    let ask = drawn("real · en · issue, confirm");
    assert!(
        ask.contains("Send this issue to reader.one@mail.example, reader.two@mail.example (Resend); +12025550142 (Twilio)?")
            && ask.contains("data-nw-sendgo=\"i-0000000001\"")
            && ask.contains("data-nw-sendno")
            // (it went out before, or may have: the bar that asks says what sending again means)
            && ask.contains("This issue was handed over before, or may have been: sent again, the recipients get one more copy."),
        "{ask}"
    );
    assert!(drawn("real · zh · issue, confirm").contains("把这一期发给 reader.one@mail.example、reader.two@mail.example（Resend）；+12025550142（Twilio）？"));
    let adj = drawn("real · en · adjust");
    for has in [
        "data-nw-sendform",
        "Email through",
        "SMS through",
        "reader.one@mail.example\nreader.two@mail.example",
        "Send a test email",
        "Send a test SMS",
        "As soon as one is made by the clock",
        "class=\"on\">Only when I press “Send this issue”",
        "The link holds this machine’s name on the private network, and the send service sees it.",
        "4 sendings an hour at most",
        "Recent tests",
        "Handed to Resend",
        "Save sending",
    ] {
        assert!(adj.contains(has), "{has} in {adj}");
    }
    // ---------- a reader not signed in: one line, and nothing to send ----------
    let un = drawn("unsigned · en · adjust");
    assert!(
        un.contains(
            "Sending is set in a browser signed in on this machine. It goes to 3 recipients now."
        ) && !un.contains("data-nw-sendform")
            && !un.contains("reader.one"),
        "{un}"
    );
    let un = drawn("unsigned · en · issue");
    assert!(
        !un.contains("data-nw-send") && !un.contains("Handed to"),
        "{un}"
    );
    // ---------- the send services under the plugin's row ----------
    let row = drawn("real · en · settings row");
    for has in [
        "Send services",
        "Resend",
        "Postmark",
        "Twilio",
        "Account SID",
        "Auth Token",
        "Mine mail &lt;xss",
        "About mail &lt;xss",
        "Mail key &lt;xss",
        "value=\"News &lt;xss a=&quot;1&quot;&gt;&amp;\"",
        "placeholder=\"hint &lt;xss",
        "data-nw-strust=\"mine-mail\"",
        "Sends to POST https://mail.example/send",
        // (all the file writes out itself, beside where it sends: a second recipient cannot ride along unseen)
        "All a request is made of, 8 lines ({{…}} is filled in when it is sent). Look first at the values the file writes out itself",
        "<code>header X-Extra: 1</code>",
        "<code>header X-Key: {{key}}</code>",
        "<code>to = {{to}}</code>",
        "<code>bcc = copy &lt;xss a=&quot;1&quot;&gt;&amp;",
        "<code>track.opens = true</code>",
        "seen where it sends and what with",
        "There is no SMTP",
    ] {
        assert!(row.contains(has), "{has} in {row}");
    }
    // (what the file writes out itself before what is only a blank)
    assert!(row.find("header X-Extra: 1").unwrap() < row.find("<code>to = {{to}}").unwrap());
    assert!(!drawn("unsigned · en · settings row").contains("News &lt;xss"));
    // ---------- an issue being made; a run that failed ----------
    let made = drawn("made · en");
    assert!(
        made.contains("Checking links")
            && made.contains("links 4 of 9")
            && made.contains("data-nw-stop"),
        "{made}"
    );
    assert!(drawn("made · zh").contains("检查链接"));
    let failed = drawn("failed · en");
    assert!(
        failed.contains("The last one failed")
            && failed.contains("&lt;xss a=&quot;1&quot;&gt;&amp; the search failed")
            && failed.contains("Try again"),
        "{failed}"
    );
    for (what, said) in [
        ("failed long ago", false),
        ("missed once", false),
        ("missed four", true),
        ("missed, no issue yet", true),
        ("stopped", false),
    ] {
        let html = drawn(&format!("{what} · en"));
        assert_eq!(html.contains("The last one failed"), said, "{what}: {html}");
    }
    // ---------- opened at one of its addresses (a reload, a bookmark), the page stands there ----------
    let opened: Value = serde_json::from_str(&drawn("opened at")).unwrap();
    assert_eq!(
        opened,
        json!({"name": "news", "view": "new", "l": "", "i": ""})
    );
    // ---------- the page's addresses: only its own shapes ----------
    let routes: Value = serde_json::from_str(&drawn("routes")).unwrap();
    assert_eq!(
        routes[0],
        json!({"name": "news", "view": "issue", "l": "", "i": ""})
    );
    assert_eq!(routes[1]["view"], "new");
    assert_eq!(
        routes[3],
        json!({"name": "news", "view": "adjust", "l": "l-0123abcd", "i": ""})
    );
    assert_eq!(routes[4]["i"], "i-0123456789");
    assert_eq!(routes[5]["name"], "");
    assert_eq!(routes[6]["name"], "");
    // ---------- what 调整 sends is what the deck takes: the newsletter kept as the page had it, a topic added ----------
    let body: Value = serde_json::from_str(&drawn("form body")).unwrap();
    assert_eq!(body["do"], "letter_set");
    assert_eq!(body["id"], json!(l.id));
    let kept_now = n.letter_set(body.as_object().unwrap()).unwrap().unwrap();
    assert_eq!(kept_now.name, kept.name);
    assert_eq!(kept_now.when, sturnus_news::When::Day { at: 6 * 60 + 45 });
    assert_eq!(kept_now.topics.len(), 3);
    assert_eq!(
        (kept_now.topics[0].id.as_str(), kept_now.topics[0].weight),
        (kept.topics[0].id.as_str(), 2)
    );
    assert_eq!(
        kept_now.topics[0].search_words(),
        vec![format!("rust {MARK}")],
        "the deck's words kept"
    );
    assert_eq!(kept_now.topics[0].feeds, kept.topics[0].feeds);
    assert_eq!(
        kept_now.topics[2].feeds,
        vec![FeedAt {
            url: "https://forum.example/rss".into(),
            name: "Forum".into()
        }]
    );
    assert_eq!(kept_now.topics[2].words, vec!["one", "two"]);
    assert!(!kept_now.topics[2].on);
    assert_eq!(kept_now.wish, kept.wish);
    assert_eq!(kept_now.learned, kept.learned);
    assert_eq!(kept_now.blocked, kept.blocked);
    // ---------- 调整's 模型 (brief 58): a line each, the fields behind a press ----------
    let adj = drawn("real · en · adjust");
    for has in [
        "Models<small>for every newsletter</small>",
        "<dt>Who writes</dt><dd>vendor/m-1 · models.example</dd>",
        "<dt>Claude Code’s own search</dt><dd>newest Sonnet</dd>",
        "<dt>Codex’s own search</dt><dd>its own default model</dd>",
        "data-nw-mopen",
        // (Codex's own search offered: Codex is on this machine)
        "<option value=\"codex\">Codex’s own search (your Codex allowance, no key)</option>",
    ] {
        assert!(adj.contains(has), "{has} in {adj}");
    }
    assert!(!adj.contains("data-nw-mform") && !adj.contains("Codex’s command line"));
    let adj = drawn("real · zh · adjust");
    for has in [
        "模型<small>所有资讯共用</small>",
        "<dt>谁来写</dt>",
        "Codex 自带的搜索（用你的 Codex 额度，不用密钥）",
    ] {
        assert!(adj.contains(has), "{has} in {adj}");
    }
    let api = drawn("models open · api · en");
    for has in [
        "data-nw-mform",
        "data-nw-msrc=\"api\" class=\"on\">An API address",
        "data-nw-mf=\"url\" maxlength=\"300\" autocomplete=\"off\" spellcheck=\"false\" value=\"https://models.example/v1\"",
        "value=\"vendor/m-1\"",
        "data-nw-openrouter",
        "Key: <em class=\"ok\">set</em>",
        "type=\"password\" name=\"key\"",
        "data-nw-mkeydrop",
        "The key is sent to this address only and never shown",
        "data-nw-mf=\"xsearch\"",
        "Save the models",
    ] {
        assert!(api.contains(has), "{has} in {api}");
    }
    const CODEX_EN: &str = "Codex’s command line comes with tools: Sturnus runs it in a sandbox where it reads none of your files and reaches no network; each call uses 10,000 to 60,000 tokens more.";
    const CODEX_ZH: &str = "Codex 的命令行自带工具：Sturnus 把它关在一个读不到你的文件、连不了网络的沙箱里运行；每次调用要多用 1–6 万 token。";
    let codex = drawn("models open · codex · en");
    assert!(
        codex.contains("data-nw-mf=\"codex\"")
            && codex.contains(CODEX_EN)
            && !codex.contains("not found"),
        "{codex}"
    );
    assert!(drawn("models open · codex · zh").contains(CODEX_ZH));
    let claude = drawn("models open · claude · en");
    assert!(
        claude.contains("data-nw-mf=\"claude\"")
            && claude.contains(">newest Opus (5.6 from Claude Code 9.1.0 on)</option>")
            && claude.contains("<option value=\"haiku\">newest Haiku (5.5)</option>")
            && claude.contains(">newest Sonnet</option>")
            && !claude.contains("data-nw-mf=\"url\""),
        "{claude}"
    );
    let deck = drawn("models open · deck · en");
    assert!(
        deck.contains("The briefing model chosen under Settings → Assistant &amp; models: sonnet · Claude Code."),
        "{deck}"
    );
    assert!(drawn("models open · deck · zh").contains(
        "用 设置 → 助手与模型 里给简报选的模型：sonnet · Claude Code。它得是碰不到这台机器的模型"
    ));
    let codex_writes = drawn("models, codex writes · en");
    assert!(
        codex_writes.contains("<dd>Codex · its own default model</dd>")
            && codex_writes.contains(CODEX_EN),
        "{codex_writes}"
    );
    // (Codex not on this machine: not offered, but where a newsletter already has it, kept and said)
    assert!(!drawn("no codex · en").contains("value=\"codex\""));
    let open = drawn("no codex, models open · en");
    assert!(
        !open.contains("data-nw-msrc=\"codex\"") && open.contains("data-nw-msrc=\"api\""),
        "{open}"
    );
    assert!(drawn("models open · api · en").contains("data-nw-msrc=\"codex\""));
    let chosen = drawn("no codex, chosen · en");
    assert!(
        chosen.contains("<option value=\"codex\" selected>Codex’s own search (your Codex allowance, no key) (codex is not found on this machine)</option>")
            && chosen.contains(CODEX_EN),
        "{chosen}"
    );
    assert!(drawn("no codex, chosen · zh").contains("（这台机器上没找到 codex）"));
    // (a reader not signed in: one line, none of the settings, not where the writer is)
    let un = drawn("unsigned · en · adjust");
    assert!(
        un.contains("Who writes, and the models the agents’ own searches run on, are set in a browser signed in on this machine.")
            && !un.contains("data-nw-mopen")
            && !un.contains("models.example"),
        "{un}"
    );
    assert!(!unsigned.to_string().contains("models.example"));
    // (OpenRouter's search, shipped: its own model beside its key)
    let row = drawn("real · en · settings row");
    for has in [
        "OpenRouter web search",
        "data-nw-smodelform=\"openrouter\"",
        "Model (as OpenRouter names it): ",
        "placeholder=\"openai/gpt-5.2\"",
    ] {
        assert!(row.contains(has), "{has} in {row}");
    }
    assert!(!row.contains(KEY));
    // ---------- what the handlers send ----------
    // (a source typed is looked at first, by its button or by Enter, and then a source of the form; one of the common
    // ones by its own name; nothing is saved by it)
    let fed: Value = serde_json::from_str(&drawn("feeds added")).unwrap();
    assert_eq!(
        fed["sent"],
        json!([
            ["news", {"do": "feed_look", "url": "makers.example"}],
            ["news", {"do": "feed_look", "url": "makers.example"}],
            ["news", {"do": "feed_look", "url": "https://news.ycombinator.com/showrss"}],
        ])
    );
    let names = |v: &Value| -> Vec<String> {
        let fs = v.as_array().unwrap().iter();
        fs.map(|f| f["name"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(
        names(&fed["feeds"]),
        [
            format!("Launches {MARK}"),
            "Makers".to_string(),
            "Show HN".to_string()
        ]
    );
    assert_eq!(names(&fed["dropped"]), ["Makers", "Show HN"]);
    let saved: Value = serde_json::from_str(&drawn("form saved")).unwrap();
    let of = |k: &str| (saved[k]["did"].clone(), saved[k]["feeds"][0][0].clone());
    assert_eq!(of("same"), (json!(["letter_set"]), Value::Null), "{saved}");
    for (k, name) in [("busy", "one.example"), ("typed", "two.example")] {
        let (did, feeds) = of(k);
        assert_eq!(did, json!(["feed_look", "letter_set"]), "{k}: {saved}");
        assert_eq!(feeds[1], json!(name), "{k}: {saved}");
        assert_eq!(saved[k]["open"], json!(false), "{k}: {saved}");
    }
    assert_eq!(of("refused").0, json!(["feed_look"]), "{saved}");
    assert_eq!(
        (&saved["refused"]["typed"], &saved["refused"]["open"]),
        (&json!("no.example"), &json!(true))
    );
    assert_eq!(saved["gone"]["left"][0], json!(1), "{saved}");
    assert_eq!(saved["dropped"]["left"], json!([0]), "{saved}");
    assert_eq!(saved["typing"]["typed"], json!("next.exam"), "{saved}");
    assert_eq!(saved["typing"]["left"][0], json!(2), "{saved}");
    // (each saved once, with all that was read or typed until then; none where one could not be read)
    let kept = |k: &str| {
        let sets = saved[k]["did"].as_array().unwrap();
        let sets = sets.iter().filter(|d| **d == json!("letter_set")).count();
        (sets, saved[k]["feeds"][0].clone())
    };
    let launches = format!("Launches {MARK}");
    let (had, one, two) = (launches.as_str(), "one.example", "two.example");
    for k in ["first", "second"] {
        assert_eq!(kept(k), (1, json!([[had, one], [two]])), "{k}: {saved}");
    }
    let all = json!([[had, one], [two, "more.example"]]);
    assert_eq!(kept("began"), (1, all), "{saved}");
    assert_eq!(kept("away"), (1, json!([[had, one]])), "{saved}");
    assert_eq!(kept("twice"), (1, json!([[had, two], null])), "{saved}");
    assert_eq!(
        (kept("unread").0, &saved["unread"]["open"]),
        (0, &json!(true))
    );
    let once = json!(["feed_look", "feed_look", "letter_set"]);
    assert_eq!(saved["still"]["did"], once, "{saved}");
    assert_eq!(kept("still"), (1, json!([[had, one], [two]])), "{saved}");
    let held: Value = serde_json::from_str(&drawn("form held")).unwrap();
    assert_eq!(
        held,
        json!({"inert": true, "drawn": true, "added": false, "after": false, "fields": ["", ""]})
    );
    assert_eq!(kept("posting"), (1, json!([null, null])), "{saved}");
    // (发送这一期 asked first and sent nothing; 发送 sent it)
    let asked: Value = serde_json::from_str(&drawn("asked before sending")).unwrap();
    assert_eq!(asked["sent"], json!(4));
    assert!(asked["html"].as_str().unwrap().contains("data-nw-sendgo"));
    let sent: Value = serde_json::from_str(&drawn("sent")).unwrap();
    // (the sending set again while the bar was open: the bar is closed and the page says why)
    let gone = drawn("asked, then the sending changed");
    assert!(
        !gone.contains("data-nw-sendgo")
            && gone.contains("The sending was just changed, and nothing was sent"),
        "{gone}"
    );
    // (on another newsletter the bar is closed and nothing is said of a change)
    let other: Value = serde_json::from_str(&drawn("asked, then another newsletter")).unwrap();
    assert_eq!(
        other,
        json!({"confirm": "", "gone": "", "other": true}),
        "{other}"
    );
    // (with when the sending the page showed was set: the server sends only to what the person saw)
    assert_eq!(
        (
            &sent[4][0],
            &sent[4][1]["do"],
            &sent[4][1]["letter"],
            &sent[4][1]["issue"]
        ),
        (
            &json!("news"),
            &json!("send"),
            &json!(l.id),
            &json!("i-0000000001")
        )
    );
    assert_eq!(
        sent[4][1]["at"].as_f64(),
        Some(n.letter(&l.id).unwrap().unwrap().send.at)
    );
    assert_eq!(sent[4][1].as_object().unwrap().len(), 4);
    assert_eq!(
        sent[0],
        json!(["news", {"do": "rate", "item": "m-000000000000", "thumb": "", "score": 4, "why": format!("clear {MARK}")}])
    );
    assert!(
        sent.as_array()
            .unwrap()
            .iter()
            .any(|s| s[1]["do"] == "block" && s[1]["host"] == "spam.example" && s[1]["on"] == true)
    );
    // (模型: OpenRouter's button filled the address; saved, it sent who writes, then the key typed (and left none in its
    // field), then the searches' models that changed; each taken by the deck's own code)
    let filled: Value = serde_json::from_str(&drawn("openrouter filled")).unwrap();
    assert_eq!(filled["url"], "https://openrouter.ai/api/v1");
    let m: Value = serde_json::from_str(&drawn("models sent")).unwrap();
    let typed = concat!("sk-", "or-", "madeup", "K3y9");
    assert_eq!(
        m["sent"],
        json!([
            ["news", {"do": "writer_set", "source": "api", "url": "https://openrouter.ai/api/v1", "model": "openai/gpt-5.2"}],
            ["news", {"do": "writer_key_set", "key": typed, "url": "https://openrouter.ai/api/v1"}],
            ["news", {"do": "search_model", "model": "haiku"}],
            ["news", {"do": "codex_model", "model": "gpt-5.2-codex"}]
        ])
    );
    assert_eq!(
        (m["key_left"].clone(), m["open"].clone()),
        (json!(""), json!(false))
    );
    n.writer_set(m["sent"][0][1].as_object().unwrap())
        .unwrap()
        .unwrap();
    n.writer_key_set(m["sent"][1][1]["key"].as_str()).unwrap();
    n.codex_model_set(m["sent"][3][1]["model"].as_str().unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(n.writer().source(), "api");
    assert_eq!(n.codex_model(), "gpt-5.2-codex");
    let s: Value = serde_json::from_str(&drawn("service model sent")).unwrap();
    assert_eq!(
        s,
        json!([["news", {"do": "service_model", "service": "openrouter", "model": "vendor/x"}]])
    );
    n.service_model_set("openrouter", "vendor/x")
        .unwrap()
        .unwrap();
}

/// An issue the record holds as being made, of no run of this deck's (a deck run to try things on shows the record as
/// it finds it): given to the page as the run, with its steps as kept; a run of this deck's comes first.
#[test]
fn an_issue_the_record_holds_as_being_made_is_given_as_the_run() {
    let w = W::new();
    let n = w.news();
    let l = n
        .letter_set(&letter_body("L", &[("Rust", "")], json!({})))
        .unwrap()
        .unwrap();
    let i = Issue {
        id: "i-0000000007".into(),
        letter: l.id.clone(),
        by: "clock".into(),
        begun: w.now() - 30.0,
        ..Issue::default()
    };
    store::issue_begin(&w.book, &i).unwrap();
    store::issue_steps(
        &w.book,
        &i.id,
        &json!({"step": "links", "counts": {"links": [3, 9]}}),
    )
    .unwrap();
    let a = answer(&w, &n, "/api/news");
    assert_eq!(
        a["run"],
        json!({"letter": l.id, "issue": "i-0000000007", "step": "links", "counts": {"links": [3, 9]}, "since": w.now() - 30.0})
    );
    assert_eq!(a["latest"]["state"], "making");
    // (said as failed when a plugin that is not a trial's begins: then no run)
    assert_eq!(n.note_interrupted().unwrap(), 1);
    assert_eq!(answer(&w, &n, "/api/news")["run"], Value::Null);
}

/// How many runs of the clock failed one after another: one made by hand is not among them, and one the person stopped
/// ends the row as an issue that was made does.
#[test]
fn the_clock_s_failures_are_counted_since_it_last_did_as_told() {
    let w = W::new();
    let n = w.news();
    let l = n
        .letter_set(&letter_body("L", &[("Rust", "")], json!({})))
        .unwrap()
        .unwrap();
    let mut k = 0;
    let mut run = |by: &str, state: &str| {
        k += 1;
        let i = Issue {
            id: format!("i-00000000{k:02}"),
            letter: l.id.clone(),
            by: by.into(),
            begun: w.now() + f64::from(k),
            ..Issue::default()
        };
        store::issue_begin(&w.book, &i).unwrap();
        let why = ("没有".to_string(), "none".to_string());
        store::issue_end(&w.book, &i.id, state, i.begun, &why, &json!({})).unwrap();
        answer(&w, &n, "/api/news")["latest"]["misses"].clone()
    };
    let got = [
        run("clock", "failed"),
        run("clock", "failed"),
        run("hand", "stopped"),
        run("clock", "failed"),
        run("clock", "stopped"),
        run("clock", "failed"),
        run("hand", "failed"),
        run("clock", "failed"),
    ];
    assert_eq!(json!(got), json!([1, 2, 2, 3, 0, 1, 1, 2]));
}

/// The models there are to choose from are this machine's (a preview may be among them): only a browser signed in, which
/// alone chooses, is given them.
#[test]
fn only_who_chooses_a_model_is_given_the_list_of_them() {
    let w = W::new();
    let n = w.news();
    let of = |signed: bool| answer_as(&w, &n, "/api/news", signed)["services"].clone();
    assert!(
        of(true)["models"]
            .as_array()
            .unwrap()
            .contains(&json!("opus"))
    );
    assert_eq!(
        (&of(false)["models"], &of(false)["names"]),
        (&json!([]), &json!({}))
    );
}
