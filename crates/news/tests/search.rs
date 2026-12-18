//! Search services as files: a file read and its faults said one by one; the request built byte for byte from its
//! blanks; the answer read by its paths, within bounds; a file of the person's own used only once switched on for its
//! bytes, off again when it changes, and its key read for nothing meanwhile; no redirect followed; the key in no
//! answer, log, error or record.

mod w;

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use sturnus_news::search::{self, Blanks, Built};
use w::{KEY, Reply, Stand, W, holds};

/// A file of a service, of the test's own, as JSON.
fn file(id: &str, url: &str, more: Value) -> Value {
    let mut f = json!({
        "format": "sturnus.news.search/1", "id": id, "name": "Made-up Search",
        "about": "A service of the test's own.", "docs": "https://docs.search.example/api",
        "key": {"label": "API key"},
        "request": {"method": "POST", "url": url, "headers": {"Authorization": "Bearer {{key}}"},
                    "json": {"query": "{{q}}", "max_results": "{{n}}", "freshness": "{{fresh}}", "since": "{{since}}",
                             "lang": "{{lang}}", "deep": {"list": ["{{q}}", "{{fresh}}", 3], "on": true}}},
        "fresh": {"day": "pd", "week": "pw"},
        "read": {"items": "data.results", "title": "t", "url": "link.href", "text": "snippet", "when": "date",
                 "image": "img.0", "site": "source"},
        "later": {"a field of a later version": 1},
    });
    if let (Some(o), Value::Object(m)) = (f.as_object_mut(), more) {
        for (k, v) in m {
            if v.is_null() {
                o.remove(&k);
            } else {
                o.insert(k, v);
            }
        }
    }
    f
}

fn read(doc: &Value, id: &str) -> sturnus_news::Service {
    let b = doc.to_string();
    search::read_doc(doc, id, "own", "/x", b.as_bytes())
}

#[test]
fn a_file_is_read_and_its_faults_are_said_one_by_one() {
    let ok = read(
        &file("made-up", "https://api.search.example/v1/s", json!({})),
        "made-up",
    );
    assert!(ok.usable(), "{:?}", ok.faults);
    assert_eq!(ok.raw["later"], json!({"a field of a later version": 1}));
    assert_eq!(ok.key.as_deref(), Some("API key"));
    assert_eq!(ok.blanks(), vec!["key", "q", "n", "fresh", "since", "lang"]);
    for (more, id, says) in [
        (
            json!({"format": "sturnus.news.search/2"}),
            "made-up",
            "not one this version reads",
        ),
        (json!({"format": null}), "made-up", "format is"),
        (json!({"id": "other"}), "made-up", "not the file's name"),
        (json!({}), "Made_Up", "28 at most"),
        (json!({}), &"a".repeat(29), "28 at most"),
        (json!({"name": null}), "made-up", "name is"),
        (json!({"name": "a\nb"}), "made-up", "name is one line"),
        (
            json!({"docs": "http://docs.search.example"}),
            "made-up",
            "docs is the https",
        ),
        (json!({"key": "yes"}), "made-up", "key is an object"),
        (
            json!({"request": {"method": "PUT", "url": "https://api.search.example/s?q={{q}}"}}),
            "made-up",
            "request.method",
        ),
        (
            json!({"request": {"method": "GET", "url": "https://api.search.example/{{q}}", "query": {"k": "{{key}}"}}}),
            "made-up",
            "blanks stand only in values",
        ),
        (
            json!({"request": {"method": "GET", "url": "ftp://api.search.example/s", "query": {"q": "{{q}}", "k": "{{key}}"}}}),
            "made-up",
            "whole http or https",
        ),
        (
            json!({"request": {"method": "GET", "url": "http://api.search.example/s", "query": {"q": "{{q}}", "k": "{{key}}"}}}),
            "made-up",
            "https only",
        ),
        (
            json!({"request": {"method": "GET", "url": "https://api.search.example/s", "query": {"q": "{{q}}", "k": "{{key}}"}, "json": {"a": 1}}}),
            "made-up",
            "no json",
        ),
        (
            json!({"request": {"method": "POST", "url": "https://api.search.example/s", "query": {"q": "{{q}}", "k": "{{key}}"}, "json": {"a": 1}, "form": {"b": "c"}}}),
            "made-up",
            "not both",
        ),
        (
            json!({"request": {"method": "GET", "url": "https://api.search.example/s", "query": {"q": "{{q}}", "k": "{{key}}", "x": "{{home}}"}}}),
            "made-up",
            "is no blank",
        ),
        (
            json!({"request": {"method": "GET", "url": "https://api.search.example/s", "query": {"q": "{{q}}"}}}),
            "made-up",
            "stands nowhere",
        ),
        (
            json!({"request": {"method": "GET", "url": "https://api.search.example/s", "query": {"x": "{{key}}"}}}),
            "made-up",
            "the search words",
        ),
        (json!({"key": null}), "made-up", "no key is asked for"),
        (
            json!({"request": {"method": "GET", "url": "https://api.search.example/s", "query": {"q": "{{q}}"}, "headers": {"Cookie": "{{key}}"}}}),
            "made-up",
            "no header a file may set",
        ),
        (
            json!({"request": {"method": "GET", "url": "https://api.search.example/s", "query": {"q": "{{q}}", "x": {"y": "{{key}}"}}}}),
            "made-up",
            "one line of text",
        ),
        (json!({"fresh": {"year": "py"}}), "made-up", "fresh."),
        (
            json!({"read": {"items": "results"}}),
            "made-up",
            "read.title",
        ),
        (
            json!({"read": {"items": "a..b", "title": "t", "url": "u"}}),
            "made-up",
            "read.items",
        ),
    ] {
        let s = read(
            &file(id, "https://api.search.example/v1/s", more.clone()),
            id,
        );
        assert!(!s.usable(), "{more}");
        assert!(
            s.faults.iter().any(|f| f.contains(says)),
            "{more}: {:?}",
            s.faults
        );
        assert!(s.faults.len() <= 8 && s.faults.iter().all(|f| f.chars().count() <= 300));
    }
    // (what a file says is quoted short, on one line)
    let s = read(
        &file(
            "made-up",
            "https://api.search.example/v1/s",
            json!({"id": format!("x\n{}", "y".repeat(500))}),
        ),
        "made-up",
    );
    assert!(
        s.faults
            .iter()
            .all(|f| !f.contains('\n') && f.chars().count() <= 300)
    );
    // (no JSON object at all)
    let s = search::read_doc(&json!([1]), "made-up", "own", "/x", b"[1]");
    assert_eq!(s.faults, vec!["the file is not a JSON object"]);
}

#[test]
fn the_request_is_built_byte_for_byte_from_the_blanks() {
    let s = read(
        &file("made-up", "https://api.search.example/v1/s?v=2", json!({})),
        "made-up",
    );
    let b = Blanks {
        q: "rust \"async\" & 1.9".into(),
        n: 12,
        fresh: "week".into(),
        since: "2026-03-03".into(),
        lang: "en".into(),
        key: Some(KEY.into()),
    };
    let r = search::request(&s, &b);
    assert_eq!(r.method, "POST");
    assert_eq!(r.url, "https://api.search.example/v1/s?v=2");
    assert_eq!(
        r.headers,
        vec![("Authorization".to_string(), format!("Bearer {KEY}"))]
    );
    let (kind, body) = r.body.clone().unwrap();
    assert_eq!(kind, "application/json");
    assert_eq!(
        String::from_utf8(body).unwrap(),
        r#"{"query":"rust \"async\" & 1.9","max_results":12,"freshness":"pw","since":"2026-03-03","lang":"en","deep":{"list":["rust \"async\" & 1.9","pw",3],"on":true}}"#
    );
    // (no word for a month: the pairs that hold it are left out, in an object and in a list)
    let month = search::request(
        &s,
        &Blanks {
            fresh: "month".into(),
            ..b.clone()
        },
    );
    assert_eq!(
        String::from_utf8(month.body.unwrap().1).unwrap(),
        r#"{"query":"rust \"async\" & 1.9","max_results":12,"since":"2026-03-03","lang":"en","deep":{"list":["rust \"async\" & 1.9",3],"on":true}}"#
    );
    // (a GET: the query percent-encoded after what the address has)
    let g = read(
        &json!({"format": "sturnus.news.search/1", "id": "g", "name": "G", "key": {"label": "k"},
                "request": {"method": "GET", "url": "https://api.search.example/s",
                            "query": {"q": "{{q}}", "count": "{{n}}", "freshness": "{{fresh}}"},
                            "headers": {"X-Subscription-Token": "{{key}}"}},
                "fresh": {"day": "pd"},
                "read": {"items": "results", "title": "title", "url": "url"}}),
        "g",
    );
    assert!(g.usable(), "{:?}", g.faults);
    let r = search::request(
        &g,
        &Blanks {
            fresh: "day".into(),
            ..b.clone()
        },
    );
    assert_eq!(
        r,
        Built {
            method: "GET".into(),
            url: "https://api.search.example/s?q=rust%20%22async%22%20%26%201.9&count=12&freshness=pd".into(),
            headers: vec![("X-Subscription-Token".into(), KEY.into())],
            body: None,
        }
    );
    // (a form, and a search word that looks like a blank stays words)
    let f = read(
        &json!({"format": "sturnus.news.search/1", "id": "f", "name": "F",
                "request": {"method": "POST", "url": "http://127.0.0.1:9/s", "form": {"q": "{{q}}", "n": "{{n}}"}},
                "read": {"items": "r", "title": "t", "url": "u"}}),
        "f",
    );
    let r = search::request(
        &f,
        &Blanks {
            q: "{{key}} a=b".into(),
            key: None,
            ..b
        },
    );
    assert_eq!(
        r.body,
        Some((
            "application/x-www-form-urlencoded".into(),
            b"q=%7B%7Bkey%7D%7D%20a%3Db&n=12".to_vec()
        ))
    );
}

#[test]
fn the_answer_is_read_by_its_paths_within_bounds() {
    let s = read(
        &file("made-up", "https://api.search.example/v1/s", json!({})),
        "made-up",
    );
    let mut results: Vec<Value> = (0..25)
        .map(|i| {
            json!({"t": format!("Title {i}"), "link": {"href": format!("https://news.example/{i}")},
                   "snippet": "s", "date": 1767225600, "img": [format!("https://img.example/{i}.jpg")],
                   "source": "News"})
        })
        .collect();
    results[0] = json!({"t": "No link", "link": {"href": "javascript:alert(1)"}});
    results[1] = json!({"t": "", "link": {"href": "https://news.example/no-title"}});
    results[2] = json!({"t": format!("long {}\n<b>", "x".repeat(400)), "link": {"href": "https://news.example/long"},
                        "snippet": "y".repeat(900), "img": ["not a link"]});
    let finds = search::finds(&s, &json!({"data": {"results": results}}));
    assert_eq!(finds.len(), 20);
    assert_eq!(finds[0].url, "https://news.example/long");
    assert_eq!(finds[0].title.chars().count(), 300);
    assert!(!finds[0].title.contains('\n'));
    assert_eq!(finds[0].text.chars().count(), 600);
    assert_eq!(finds[0].image, "");
    assert_eq!(finds[1].when, "1767225600");
    assert_eq!(finds[1].image, "https://img.example/3.jpg");
    assert_eq!(finds[1].site, "News");
    assert!(search::finds(&s, &json!({"data": {"results": "none"}})).is_empty());
    assert!(search::finds(&s, &json!([])).is_empty());
}

/// The shipped files read what their services' documentation says they answer.
#[test]
fn the_shipped_files_read_their_services_answers() {
    let all = search::shipped();
    let get = |id: &str| all.iter().find(|s| s.id == id).unwrap().clone();
    let brave = get("brave");
    let b = Blanks {
        q: "q".into(),
        n: 10,
        fresh: "week".into(),
        since: "2026-03-03".into(),
        lang: "en".into(),
        key: Some(KEY.into()),
    };
    let r = search::request(&brave, &b);
    assert_eq!(
        r.url,
        "https://api.search.brave.com/res/v1/news/search?q=q&count=10&freshness=pw"
    );
    let f = search::finds(
        &brave,
        &json!({"type": "news", "results": [{"type": "news_result", "title": "T", "url": "https://n.example/a",
                 "description": "D", "page_age": "2026-03-09T10:00:00", "thumbnail": {"src": "https://imgs.example/t.jpg"},
                 "profile": {"name": "N"}}]}),
    );
    assert_eq!(f[0].image, "https://imgs.example/t.jpg");
    assert_eq!(
        (f[0].site.as_str(), f[0].when.as_str()),
        ("N", "2026-03-09T10:00:00")
    );
    let tavily = get("tavily");
    let r = search::request(&tavily, &b);
    let body: Value = serde_json::from_slice(&r.body.unwrap().1).unwrap();
    assert_eq!(
        body,
        json!({"query": "q", "topic": "news", "max_results": 10, "time_range": "week", "include_published_date": true})
    );
    let f = search::finds(
        &tavily,
        &json!({"results": [{"title": "T", "url": "https://n.example/a", "content": "C", "published_date": "x"}]}),
    );
    assert_eq!((f[0].text.as_str(), f[0].when.as_str()), ("C", "x"));
    let deepseek = get("deepseek");
    let r = search::request(&deepseek, &b);
    assert_eq!(r.url, "https://api.deepseek.com/v1/tools/search");
    let body: Value = serde_json::from_slice(&r.body.unwrap().1).unwrap();
    assert_eq!(body, json!({"query": "q", "count": 10}));
    let f = search::finds(
        &deepseek,
        &json!({"results": [{"rerank_score": 0.9, "title": "T", "url": "https://n.example/a", "snippet": "S",
                 "summary": "", "content": "", "site_name": "N", "site_icon": "https://n.example/i.png",
                 "date": "2026-03-09T00:00:00+00:00", "authority": 1}]}),
    );
    assert_eq!(
        (f[0].title.as_str(), f[0].url.as_str(), f[0].text.as_str()),
        ("T", "https://n.example/a", "S")
    );
    assert_eq!(
        (f[0].site.as_str(), f[0].when.as_str()),
        ("N", "2026-03-09T00:00:00+00:00")
    );
}

/// A file of the person's own is used only once switched on, at the page, for its bytes as they are; changed, it is
/// off again, and its key is not even read until it is switched on anew. A shipped one needs only its key.
#[test]
fn an_own_file_is_used_only_once_switched_on_for_its_bytes() {
    let w = W::new();
    let mut n = w.news();
    let sent: Arc<Mutex<Vec<Built>>> = Arc::default();
    let s2 = sent.clone();
    n.send = Arc::new(move |b, _| {
        s2.lock().unwrap().push(b.clone());
        Ok((
            200,
            br#"{"data": {"results": [{"t": "A", "link": {"href": "https://n.example/a"}}]}}"#
                .to_vec(),
        ))
    });
    let dir = sturnus_news::search::own_folder();
    std::fs::create_dir_all(&dir).unwrap();
    let doc = file("made-up", "https://api.search.example/v1/s", json!({}));
    std::fs::write(dir.join("made-up.json"), doc.to_string()).unwrap();
    n.key_set("made-up", Some(KEY)).unwrap();
    let used = || {
        n.secrets
            .list()
            .iter()
            .find(|k| k.name == "news_search_made_up")
            .unwrap()
            .about
            .used
    };
    assert_eq!(used(), 0.0);
    // (not switched on: not ready, its key not read)
    let (all, _) = n.services();
    let mine = all.iter().find(|s| s.id == "made-up").unwrap().clone();
    assert!(mine.own() && !n.trusted(&mine));
    let e = sturnus_base::with_lang(Some(sturnus_base::Lang::En), || {
        n.service_ready("made-up").unwrap_err()
    });
    assert!(e.1.contains("not switched on"), "{e:?}");
    assert_eq!(used(), 0.0);
    // (switched on for other bytes than these: refused)
    assert!(
        n.trust_set("made-up", "0".repeat(64).as_str(), true)
            .unwrap()
            .is_err()
    );
    // (for these: ready, with its key)
    n.trust_set("made-up", &mine.sha, true).unwrap().unwrap();
    let (s, key) = n.service_ready("made-up").unwrap();
    assert_eq!(key.as_deref(), Some(KEY));
    assert!(used() > 0.0);
    let found = search::search(
        &s,
        &Blanks {
            q: "q".into(),
            n: 5,
            fresh: "day".into(),
            key,
            ..Blanks::default()
        },
        &n.send,
        n.search_wait,
    )
    .unwrap();
    assert_eq!(found[0].url, "https://n.example/a");
    assert_eq!(sent.lock().unwrap().len(), 1);
    // (changed: off again, its key not read)
    let was_used = used();
    w.later(60.0);
    let doc2 = file("made-up", "https://elsewhere.example/v1/s", json!({}));
    std::fs::write(dir.join("made-up.json"), doc2.to_string()).unwrap();
    assert!(n.service_ready("made-up").is_err());
    assert_eq!(used(), was_used);
    let (all, _) = n.services();
    assert!(!n.trusted(all.iter().find(|s| s.id == "made-up").unwrap()));
    // (one with a shipped one's id takes its place, under the same rule; one with a fault is used for nothing)
    std::fs::write(
        dir.join("brave.json"),
        file("brave", "https://api.search.example/v1/s", json!({})).to_string(),
    )
    .unwrap();
    let (all, _) = n.services();
    let brave = all.iter().find(|s| s.id == "brave").unwrap();
    assert!(brave.own() && !n.trusted(brave));
    std::fs::write(dir.join("brave.json"), "{not json").unwrap();
    let (all, _) = n.services();
    assert!(!all.iter().find(|s| s.id == "brave").unwrap().usable());
    assert!(n.trust_set("brave", "", true).unwrap().is_err());
    std::fs::remove_file(dir.join("brave.json")).unwrap();
    // (a shipped one: no switch, only its key)
    let e = n.service_ready("tavily").unwrap_err();
    assert!(e.0.contains("密钥"), "{e:?}");
    assert!(n.trust_set("tavily", "", true).unwrap().is_err());
    n.key_set("tavily", Some(KEY)).unwrap();
    assert!(n.service_ready("tavily").is_ok());
    assert_eq!(sent.lock().unwrap().len(), 1);
}

/// Nothing an answer sends elsewhere is followed: a redirect could carry the key to another address.
#[test]
fn no_redirect_is_followed() {
    let w = W::new();
    let n = w.news();
    let stand = Stand::new();
    stand.on(
        "/s",
        Reply::to(302, &format!("http://127.0.0.1:{}/other", stand.port)),
    );
    stand.on("/other", Reply::ok("application/json", r#"{"r": []}"#));
    let s = read(
        &json!({"format": "sturnus.news.search/1", "id": "local", "name": "Local",
                "request": {"method": "GET", "url": format!("http://127.0.0.1:{}/s", stand.port), "query": {"q": "{{q}}"}},
                "read": {"items": "r", "title": "t", "url": "u"}}),
        "local",
    );
    let e = sturnus_base::with_lang(Some(sturnus_base::Lang::En), || {
        search::search(
            &s,
            &Blanks {
                q: "q".into(),
                ..Blanks::default()
            },
            &n.send,
            n.search_wait,
        )
        .unwrap_err()
    });
    assert!(e.1.contains("302") && e.1.contains("not followed"), "{e:?}");
    let got = stand.got();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].path, "/s?q=q");
    assert_eq!(got[0].head("user-agent"), Some("sturnus-news"));
    // (an answer that is no JSON, or too large)
    stand.on("/s", Reply::ok("text/html", "<html>"));
    assert!(
        search::search(
            &s,
            &Blanks {
                q: "q".into(),
                ..Blanks::default()
            },
            &n.send,
            n.search_wait
        )
        .is_err()
    );
}

/// The key is in no answer, no log line, no error and nothing of the record, whatever the service sends back.
#[test]
fn the_key_is_in_no_answer_log_error_or_record() {
    let w = W::new();
    let mut n = w.news();
    n.send = Arc::new(|b, _| {
        let echoed = format!("{:?}", b);
        Ok((
            401,
            format!("{{\"error\": \"bad key {echoed}\"}}").into_bytes(),
        ))
    });
    n.key_set("tavily", Some(KEY)).unwrap();
    let (s, key) = n.service_ready("tavily").unwrap();
    let e = search::search(
        &s,
        &Blanks {
            q: "q".into(),
            n: 3,
            key,
            ..Blanks::default()
        },
        &n.send,
        n.search_wait,
    )
    .unwrap_err();
    assert!(e.1.contains("401"), "{e:?}");
    for t in [&e.0, &e.1] {
        assert!(!t.contains(KEY) && !t.contains(&KEY[..12]), "{t}");
        assert!(t.chars().count() <= 400, "{t}");
    }
    let (all, _) = n.services();
    let views: Vec<Value> = all
        .iter()
        .map(|s| search::view(s, n.key_is_set(&s.id), n.trusted(s)))
        .collect();
    let shown = serde_json::to_string(&views).unwrap();
    assert!(!shown.contains(KEY));
    assert!(shown.contains("\"key_set\":true"));
    assert!(!w::log().contains(KEY));
    assert!(!holds(&w.record_bytes(), KEY));
    // (a key too short to be told apart in an error is not kept)
    assert!(n.key_set("tavily", Some("short")).is_err());
    // (taken away)
    n.key_set("tavily", None).unwrap();
    assert!(!n.key_is_set("tavily"));
    assert!(n.key_set("made-up-none", Some(KEY)).is_err());
}
