//! What is sent: the email of an issue (its HTML built from escaped text only, a link or a picture only from a whole
//! address, no script, no handler, no `javascript:`, whatever the issue holds; its plain text; its subject on one
//! line), the SMS (320 characters at most, cut on a character), the test messages, the link back only when given.

use sturnus_news::Letter;
use sturnus_news::letter::When;
use sturnus_news::message::{self, SMS_MOST, SUBJECT_MOST};
use sturnus_news::store::{Issue, Item};

const MARKUP: &str = "<script>alert(1)</script><img src=x onerror=alert(1)>\"onmouseover=x' &amp;";

fn letter(name: &str, lang: &str) -> Letter {
    Letter {
        id: "l-0123abcd".into(),
        name: name.into(),
        lang: lang.into(),
        when: When::Hand,
        paused: false,
        size: 8,
        source: "claude".into(),
        topics: vec![],
        wish: String::new(),
        blocked: vec![],
        learned: Default::default(),
        learned_before: None,
        made: 0.0,
        send: Default::default(),
        rest: Default::default(),
    }
}

fn issue(title: &str) -> Issue {
    Issue {
        id: "i-0123456789".into(),
        letter: "l-0123abcd".into(),
        n: 7,
        until: "2026-03-10".into(),
        title: title.into(),
        lead: format!("Lead {MARKUP}"),
        state: "done".into(),
        ..Issue::default()
    }
}

fn item(k: usize, topic: &str, title: &str, url: &str, image_url: &str) -> Item {
    Item {
        id: format!("m-{k:012}"),
        pos: k as i64,
        topic: format!("t-{k:08}"),
        topic_name: topic.into(),
        title: title.into(),
        summary: format!("Summary {MARKUP}"),
        why: format!("Why {MARKUP}"),
        url: url.into(),
        host: "news.example".into(),
        site: format!("Site {MARKUP}"),
        when: "2026-03-09T08:00:00Z".into(),
        image_url: image_url.into(),
        ..Item::default()
    }
}

/// The tags of HTML: each `<…>` with its attributes as (name, value), the quotes of a value read as such.
fn tags(html: &str) -> Vec<(String, Vec<(String, String)>)> {
    let b = html.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        i += 1;
        let s = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' {
            i += 1;
        }
        let name = html[s..i].to_ascii_lowercase();
        let mut attrs = vec![];
        loop {
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= b.len() || b[i] == b'>' {
                i += 1;
                break;
            }
            let s = i;
            while i < b.len() && !matches!(b[i], b'=' | b'>') && !b[i].is_ascii_whitespace() {
                i += 1;
            }
            let k = html[s..i].to_ascii_lowercase();
            let mut v = String::new();
            if i < b.len() && b[i] == b'=' {
                i += 1;
                assert_eq!(b[i], b'"', "an attribute's value is quoted: {}", &html[s..]);
                i += 1;
                let s = i;
                while b[i] != b'"' {
                    i += 1;
                }
                v = html[s..i].to_string();
                i += 1;
            }
            attrs.push((k, v));
        }
        out.push((name, attrs));
    }
    out
}

#[test]
fn an_email_is_made_of_escaped_text_whatever_the_issue_holds() {
    let l = letter(&format!("Daily {MARKUP}"), "en");
    let i = issue(&format!("Today {MARKUP}\nsecond line"));
    let items = vec![
        item(
            0,
            &format!("Rust {MARKUP}"),
            &format!("First {MARKUP}"),
            "https://news.example/a?b=1&c=2",
            "https://img.example/a.png",
        ),
        item(
            1,
            "Go",
            "Second",
            "javascript:alert(1)",
            "http://img.example/plain.png",
        ),
        item(
            2,
            &format!("Rust {MARKUP}"),
            "Third",
            "https://news.example/\"onmouseover=x",
            "javascript:alert(1)",
        ),
        item(
            3,
            "Go",
            "Fourth",
            "news.example/no-scheme",
            "/api/news/img?f=x.png",
        ),
    ];
    let link = "https://deck.tail.example:7443/#/news/l/l-0123abcd/i/i-0123456789";
    let html = message::html(&l, &i, &items, Some(link));
    let lower = html.to_ascii_lowercase();
    assert!(!lower.contains("<script"), "{html}");
    assert!(!lower.contains("<style") && !lower.contains("<form") && !lower.contains("<link"));
    assert!(
        !lower.contains("background"),
        "no background of its own: {html}"
    );
    for (name, attrs) in tags(&html) {
        for (k, v) in &attrs {
            assert!(!k.starts_with("on"), "<{name} {k}=…> in {html}");
            assert!(!v.to_ascii_lowercase().contains("javascript:"), "{v}");
            if k == "href" || k == "src" {
                assert!(v.starts_with("https://"), "{name} {k}={v}");
            }
        }
        assert!(
            [
                "!doctype", "html", "head", "meta", "title", "/title", "/head", "body", "div",
                "/div", "p", "/p", "h1", "/h1", "h2", "/h2", "h3", "/h3", "a", "/a", "b", "/b",
                "img", "hr", "/body", "/html"
            ]
            .contains(&name.as_str()),
            "<{name}>"
        );
    }
    // (every text from the issue as text)
    for t in [
        "Daily &lt;script&gt;alert(1)&lt;/script&gt;&lt;img src=x onerror=alert(1)&gt;&quot;onmouseover=x&#39; &amp;amp;",
        "Today &lt;script&gt;",
        "Lead &lt;script&gt;",
        "Rust &lt;script&gt;",
        "First &lt;script&gt;",
        "Summary &lt;script&gt;",
        "Why &lt;script&gt;",
        "Site &lt;script&gt;",
        "No. 7",
        "10 Mar 2026",
        "9 Mar",
        "Why it matters",
        "Made by Sturnus on your own machine.",
    ] {
        assert!(html.contains(t), "{t} in {html}");
    }
    // (a link and a picture only from a whole address; a picture only by https)
    assert!(html.contains("href=\"https://news.example/a?b=1&amp;c=2\""));
    assert_eq!(
        html.matches("<a href=").count(),
        2,
        "the first item and the link back: {html}"
    );
    assert!(html.contains("src=\"https://img.example/a.png\""));
    assert_eq!(html.matches("<img ").count(), 1, "{html}");
    assert!(html.contains(&format!("href=\"{link}\"")));
    // (one column, 640 px at most; the topics in the order their first items come, each once)
    assert!(html.contains("max-width:640px"));
    assert_eq!(html.matches("<h2 ").count(), 2);
    assert!(html.find("Rust &lt;script").unwrap() < html.find(">Go</h2>").unwrap());
    // (without the link back: none)
    let html = message::html(&l, &i, &items, None);
    assert!(!html.contains("#/news") && !html.contains("deck.example"));
    // ---------- the plain text: the same ----------
    let text = message::text(&l, &i, &items, Some(link));
    for t in [
        "Today <script>alert(1)</script>",
        "== Rust <script>",
        "== Go ==",
        "First <script>",
        "https://news.example/a?b=1&c=2",
        "Why it matters: Why",
        "Made by Sturnus on your own machine.",
        link,
    ] {
        assert!(text.contains(t), "{t} in {text}");
    }
    assert!(!text.contains("javascript:") && !text.contains("onmouseover=x\n"));
    assert!(!message::text(&l, &i, &items, None).contains("#/news"));
    // ---------- the subject: one line ----------
    let s = message::subject(
        &l,
        &issue(&format!("{}\nmore\r\n{}", "T".repeat(120), "U".repeat(120))),
    );
    assert!(
        !s.contains(['\n', '\r']) && s.chars().count() == SUBJECT_MOST,
        "{s}"
    );
    assert!(s.starts_with("Daily <script>") && s.contains(" · 10 Mar 2026 · TTT"));
    // ---------- in Chinese ----------
    let zh = letter("每日资讯", "zh");
    let html = message::html(&zh, &i, &items, None);
    assert!(
        html.contains("2026年3月10日") && html.contains("第 7 期") && html.contains("为什么值得看")
    );
    assert!(
        html.contains("lang=\"zh\"") && html.contains("这一期由 Sturnus 在你自己的机器上生成。")
    );
}

#[test]
fn an_sms_is_short_and_cut_on_a_character() {
    let l = letter("每日资讯", "zh");
    let i = issue("Today");
    let items: Vec<Item> = (0..5)
        .map(|k| {
            item(
                k,
                "AI",
                &format!("{k}{}", "长".repeat(150)),
                "https://n.example/",
                "",
            )
        })
        .collect();
    let s = message::sms(&l, &i, &items, None);
    assert_eq!(s.chars().count(), SMS_MOST);
    assert!(s.starts_with("每日资讯 3月10日\n1. 0长长"), "{s}");
    assert!(!s.contains("\n4. "));
    // (with the link back: it stands whole at the end, the titles cut before it)
    let link = "https://deck.tail.example:7443/#/news/l/l-0123abcd/i/i-0123456789";
    let s = message::sms(&l, &i, &items, Some(link));
    assert!(
        s.chars().count() <= SMS_MOST && s.ends_with(&format!("\n{link}")),
        "{s}"
    );
    // (short titles: all three, nothing cut)
    let short: Vec<Item> = (0..4)
        .map(|k| item(k, "AI", &format!("T{k}"), "", ""))
        .collect();
    assert_eq!(
        message::sms(&letter("Daily", "en"), &i, &short, None),
        "Daily 10 Mar\n1. T0\n2. T1\n3. T2"
    );
}

#[test]
fn a_test_message_says_it_is_a_test() {
    let l = letter(&format!("Daily {MARKUP}"), "en");
    let (subject, html, text) = message::test(&l, "email", None);
    assert!(subject.contains("a test message") && !subject.contains('\n'));
    assert!(html.contains("This is a test message") && html.contains("Daily &lt;script&gt;"));
    assert!(!html.to_ascii_lowercase().contains("<script"));
    assert!(text.contains("This is a test message") && !text.contains("#/news"));
    let link = "https://deck.tail.example:7443/#/news/l/l-0123abcd";
    let (_, html, text) = message::test(&l, "email", Some(link));
    assert!(html.contains(&format!("href=\"{link}\"")) && text.contains(link));
    let (_, _, sms) = message::test(&letter("每日", "zh"), "sms", None);
    assert!(sms.contains("测试短信") && sms.chars().count() <= SMS_MOST);
}
