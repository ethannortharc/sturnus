//! Who may do what, through the deck's own tables: reading, rating, changing a newsletter and making an issue are open
//! to whoever the gate lets in (a paired phone's key too); keys, the switch of an own search file and the models (who
//! writes and its key, the models the agents' own searches and a search service run on) only to the person in a browser
//! signed in, who alone is told where the writer is; and so every action of the sending (its services' keys, accounts,
//! senders and switches, where an issue goes, the sending itself), whose recipients, senders and record no other reader
//! is given; a topic's fixed sources, whose addresses no other reader is told and whose list no other reader's save
//! changes; no word of `amail`. The `do` words declared are those the action takes. Off until the person switches it
//! on: no route, no action, no loop, no page file, no table; on and off again with the deck running, as any plugin.

mod w;

use std::sync::Arc;

use serde_json::{Value, json};
use sturnus_deck::builtins;
use sturnus_news::routes::{DOS, SIGNED_ONLY};
use w::{KEY, W, holds, letter_body, rt, until_async};

#[test]
fn a_phone_reads_and_rates_and_only_a_signed_in_browser_sets_keys_and_switches() {
    let w = W::new();
    let w = &w;
    let key = w.phone_key();
    // (an own search file, to be switched on)
    let dir = sturnus_news::search::own_folder();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("mine.json"),
        json!({"format": "sturnus.news.search/1", "id": "mine", "name": "Mine",
               "request": {"method": "GET", "url": "https://search.example/s", "query": {"q": "{{q}}"}},
               "read": {"items": "r", "title": "t", "url": "u"}})
        .to_string(),
    )
    .unwrap();
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&w.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        let fiber = root.plugin(&sturnus_news::plugin(w.parts()), Value::Null).unwrap();
        fiber.settled().await.unwrap();
        let bearer = format!("Bearer {key}");
        let phone = [("Authorization", bearer.as_str())];
        let cookie = w.cookie.clone();
        let signed = [("Cookie", cookie.as_str())];
        // (nobody signed in, on this machine: not let in at all)
        assert_ne!(w.get_as("/api/news", &[]).0, 200);
        // (a phone: reads, makes and changes a newsletter, rates)
        let (st, j) = w.get_as("/api/news", &phone);
        assert_eq!((st, j["signed"].clone()), (200, json!(false)), "{j}");
        let body = Value::Object(letter_body("Phone's", &[("Rust", "")], json!({"do": "letter_set", "when": {"kind": "hand"}})));
        let (_, j) = w.post_as("/api/news", body, &phone);
        assert_eq!(j["ok"], json!(true), "{j}");
        let id = j["id"].as_str().unwrap().to_string();
        let n = w.news();
        let l = n.letter(&id).unwrap().unwrap();
        let (_, j) = w.post_as("/api/news", json!({"do": "weight", "letter": id, "topic": l.topics[0].id, "by": 1}), &phone);
        assert_eq!(j["ok"], json!(true), "{j}");
        assert_eq!(n.letter(&id).unwrap().unwrap().topics[0].weight, 1);
        let (_, j) = w.post_as("/api/news", json!({"do": "block", "letter": id, "host": "spam.example"}), &phone);
        assert_eq!(j["ok"], json!(true), "{j}");
        // (an item to rate)
        let i = sturnus_news::store::Issue { id: "i-0000000001".into(), letter: id.clone(), by: "hand".into(), begun: w.now(), ended: w.now(), ..Default::default() };
        sturnus_news::store::issue_begin(&w.book, &i).unwrap();
        let item = sturnus_news::store::Item { id: "m-000000000001".into(), issue: i.id.clone(), letter: id.clone(), topic: l.topics[0].id.clone(), title: "T".into(), url: "https://n.example/a".into(), host: "n.example".into(), ..Default::default() };
        sturnus_news::store::issue_done(&w.book, &i, &[item], &[]).unwrap();
        let (_, j) = w.post_as("/api/news", json!({"do": "rate", "item": "m-000000000001", "thumb": "up", "score": 4, "why": "clear"}), &phone);
        assert_eq!(j["ok"], json!(true), "{j}");
        let (_, j) = w.get_as(&format!("/api/news?letter={id}"), &phone);
        assert_eq!(j["issue"]["items"][0]["rating"]["score"], json!(4));
        // (keys, own files' switches, the searching model: refused to the phone, and nothing changed)
        let conf = std::fs::read(w.dir.join("conf/config.json")).unwrap();
        let (_, all) = w.get_as("/api/news", &phone);
        let sha = all["services"]["list"].as_array().unwrap().iter().find(|s| s["id"] == "mine").unwrap()["sha"].clone();
        for body in [
            json!({"do": "key_set", "service": "brave", "key": KEY}),
            json!({"do": "key_drop", "service": "brave"}),
            json!({"do": "trust", "service": "mine", "sha": sha, "on": true}),
            json!({"do": "search_model", "model": "opus"}),
            json!({"do": "feed_look", "url": "https://launches.example/feed"}),
        ] {
            let (st, j) = w.post_as("/api/news", body.clone(), &phone);
            assert_eq!((st, j["ok"].clone()), (200, json!(false)), "{body}: {j}");
            assert!(j["msg"].as_str().unwrap().contains("signed-in browser"), "{j}");
        }
        assert!(!n.key_is_set("brave"));
        assert_eq!(std::fs::read(w.dir.join("conf/config.json")).unwrap(), conf);
        let (all, _) = n.services();
        assert!(!n.trusted(all.iter().find(|s| s.id == "mine").unwrap()));
        // (the fixed sources: set in the browser; the phone is told their names, and its save leaves them)
        let of = |url: &str| json!([{"name": "Rust", "id": l.topics[0].id, "feeds": [{"url": url, "name": "Launches"}]}]);
        let set = |topics: Value| json!({"do": "letter_set", "id": id, "name": "Phone's", "when": {"kind": "hand"}, "topics": topics});
        let (_, j) = w.post_as("/api/news", set(of("https://launches.example/feed?key=k1")), &signed);
        assert_eq!(j["ok"], json!(true), "{j}");
        let (_, j) = w.get_as("/api/news", &phone);
        assert_eq!(j["letters"][0]["topics"][0]["feeds"], json!([{"name": "Launches"}]));
        assert!(!j.to_string().contains("launches.example"), "{j}");
        for topics in [of("https://other.example/feed"), json!([{"name": "Rust", "id": l.topics[0].id, "feeds": []}])] {
            let (_, j) = w.post_as("/api/news", set(topics), &phone);
            assert_eq!(j["ok"], json!(true), "{j}");
            let feeds = n.letter(&id).unwrap().unwrap().topics[0].feeds.clone();
            assert_eq!((feeds.len(), feeds[0].url.as_str()), (1, "https://launches.example/feed?key=k1"));
        }
        let (_, j) = w.get_as("/api/news", &signed);
        assert_eq!(j["letters"][0]["topics"][0]["feeds"][0]["url"], "https://launches.example/feed?key=k1");
        // (the browser signed in: all of it)
        for body in [
            json!({"do": "key_set", "service": "brave", "key": KEY}),
            json!({"do": "trust", "service": "mine", "sha": sha, "on": true}),
            json!({"do": "search_model", "model": "opus"}),
        ] {
            let (_, j) = w.post_as("/api/news", body.clone(), &signed);
            assert_eq!(j["ok"], json!(true), "{body}: {j}");
        }
        assert!(n.key_is_set("brave"));
        assert_eq!(n.search_model(), "opus");
        let (_, j) = w.get("/api/news");
        assert_eq!(j["signed"], json!(true));
        let brave = j["services"]["list"].as_array().unwrap().iter().find(|s| s["id"] == "brave").unwrap().clone();
        assert_eq!((brave["key_set"].clone(), brave["usable"].clone()), (json!(true), json!(true)));
        assert!(j["services"]["list"].as_array().unwrap().iter().find(|s| s["id"] == "mine").unwrap()["trusted"] == json!(true));
        // (the key in no answer and nothing of the record; the plugin's switch kept beside its settings)
        assert!(!j.to_string().contains(KEY));
        assert!(!holds(&w.record_bytes(), KEY));
        let (_, j) = w.post_as("/api/news", json!({"do": "key_drop", "service": "brave"}), &signed);
        assert_eq!(j["ok"], json!(true), "{j}");
        // (the plugin's own switch is as every plugin's: not the phone's)
        fiber.dispose().await;
        below.dispose().await;
    }));
}

/// Every action of the sending is the person's, in a browser signed in: a phone's key and a request not signed in are
/// refused at each, change nothing, send nothing, and are not given the recipients, a sender, or what was sent to whom.
#[test]
fn only_a_signed_in_browser_sends_or_sees_to_whom() {
    let w = W::new();
    let w = &w;
    let key = w.phone_key();
    let dir = sturnus_news::send::own_folder();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("mine.json"),
        json!({"format": "sturnus.news.send/1", "id": "mine", "kind": "email", "name": "Mine",
               "request": {"method": "POST", "url": "https://mail.example/send",
                           "json": {"to": "{{to}}", "subject": "{{subject}}", "text": "{{text}}"}}})
        .to_string(),
    )
    .unwrap();
    const READER: &str = "reader.only@mail.example";
    const FROM: &str = "Sender Name <sender.only@mail.example>";
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&w.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        let fiber = root.plugin(&sturnus_news::plugin(w.parts()), Value::Null).unwrap();
        fiber.settled().await.unwrap();
        let bearer = format!("Bearer {key}");
        let phone = [("Authorization", bearer.as_str())];
        let cookie = w.cookie.clone();
        let signed = [("Cookie", cookie.as_str())];
        let n = w.news();
        // (the person, signed in: a service set, a newsletter sent by email to one reader, an issue sent)
        for body in [
            json!({"do": "send_key_set", "service": "resend", "key": KEY}),
            json!({"do": "send_from", "service": "resend", "from": FROM}),
        ] {
            let (_, j) = w.post_as("/api/news", body.clone(), &signed);
            assert_eq!(j["ok"], json!(true), "{body}: {j}");
        }
        let body = Value::Object(letter_body("Sent", &[("Rust", "")], json!({"do": "letter_set", "when": {"kind": "hand"}})));
        let (_, j) = w.post_as("/api/news", body, &signed);
        let id = j["id"].as_str().unwrap().to_string();
        let (_, j) = w.post_as(
            "/api/news",
            json!({"do": "send_set", "letter": id, "email": {"service": "resend", "to": READER}, "when": "hand"}),
            &signed,
        );
        assert_eq!(j["ok"], json!(true), "{j}");
        let i = sturnus_news::store::Issue { id: "i-0000000001".into(), letter: id.clone(), by: "hand".into(), begun: w.now(), ended: w.now(), until: "2026-03-10".into(), title: "T".into(), ..Default::default() };
        sturnus_news::store::issue_begin(&w.book, &i).unwrap();
        sturnus_news::store::issue_done(&w.book, &i, &[], &[]).unwrap();
        // (发送这一期 says when the sending the page showed was set: without it, or with another, nothing is sent)
        let at = n.letter(&id).unwrap().unwrap().send.at;
        for stale in [json!({"do": "send", "letter": id, "issue": i.id}), json!({"do": "send", "letter": id, "issue": i.id, "at": at - 5.0})] {
            let (_, j) = w.post_as("/api/news", stale, &signed);
            assert_eq!(j["ok"], json!(false), "{j}");
        }
        assert!(w.posted.lock().unwrap().is_empty());
        let (_, j) = w.post_as("/api/news", json!({"do": "send", "letter": id, "issue": i.id, "at": at}), &signed);
        assert_eq!(j["ok"], json!(true), "{j}");
        until_async("sent", || !w.posted.lock().unwrap().is_empty() && !n.sending_now(&id)).await;
        until_async("kept", || {
            sturnus_news::store::sent_of_issue(&w.book, &i.id).unwrap().iter().all(|s| s.state == "sent")
        })
        .await;
        // (signed in: to whom, from what, what became of it)
        let (_, j) = w.get(&format!("/api/news?letter={id}&issue={}", i.id));
        let all = j.to_string();
        assert!(all.contains(READER) && all.contains("sender.only@mail.example"), "{all}");
        assert!(!all.contains(KEY), "the key is given to no one");
        assert_eq!(j["issue"]["sendings"][0]["results"][0]["to"], READER);
        assert_eq!(j["letters"][0]["send"]["email"]["to"], json!([READER]));
        // (a phone: that it is set, and how many; none of the rest)
        let (st, j) = w.get_as(&format!("/api/news?letter={id}&issue={}", i.id), &phone);
        assert_eq!(st, 200);
        let all = j.to_string();
        for hidden in [READER, "sender.only@mail.example", "Sender Name", KEY] {
            assert!(!all.contains(hidden), "{hidden} given to a phone: {all}");
        }
        assert_eq!(j["letters"][0]["send"], json!({"on": true, "when": "hand", "email": 1, "sms": 0}));
        assert_eq!((j["issue"]["sendings"].clone(), j["send_tests"].clone()), (Value::Null, Value::Null));
        let resend = j["services"]["send"]["list"].as_array().unwrap().iter().find(|s| s["id"] == "resend").unwrap().clone();
        assert_eq!((resend["from_value"].clone(), resend["key_set"].clone()), (Value::Null, json!(true)));
        // (every action of the sending: refused to a phone and to a request not signed in; nothing changes)
        let (all_sh, _) = n.send_services();
        let sha = all_sh.iter().find(|s| s.id == "mine").unwrap().sha.clone();
        let posted = w.posted.lock().unwrap().len();
        let before = n.letter(&id).unwrap().unwrap().send;
        let bodies = [
            json!({"do": "send_set", "letter": id, "email": {"service": "resend", "to": "other@mail.example"}, "when": "clock"}),
            json!({"do": "send", "letter": id, "issue": i.id}),
            json!({"do": "send_test", "letter": id, "kind": "email"}),
            json!({"do": "send_key_set", "service": "postmark", "key": KEY}),
            json!({"do": "send_key_drop", "service": "resend"}),
            json!({"do": "send_account_set", "service": "twilio", "account": concat!("AC", "made", "up", "0123456789")}),
            json!({"do": "send_account_drop", "service": "twilio"}),
            json!({"do": "send_from", "service": "resend", "from": "else@mail.example"}),
            json!({"do": "send_trust", "service": "mine", "sha": sha, "on": true}),
        ];
        let words: Vec<&str> = bodies.iter().map(|b| b["do"].as_str().unwrap()).collect();
        for d in DOS.iter().filter(|d| d.starts_with("send")) {
            assert!(words.contains(d), "{d} is not tried here");
            assert!(SIGNED_ONLY.contains(d), "{d}");
        }
        for body in &bodies {
            let (st, j) = w.post_as("/api/news", body.clone(), &phone);
            assert_eq!((st, j["ok"].clone()), (200, json!(false)), "{body}: {j}");
            assert!(j["msg"].as_str().unwrap().contains("signed-in browser"), "{j}");
            let (st, j) = w.post_as("/api/news", body.clone(), &[]);
            assert!(st != 200 || j["ok"] != json!(true), "{body}: {st} {j}");
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert_eq!(w.posted.lock().unwrap().len(), posted);
        assert_eq!(n.letter(&id).unwrap().unwrap().send, before);
        assert!(n.send_secret_is_set("resend", false) && !n.send_secret_is_set("postmark", false));
        assert!(!n.send_secret_is_set("twilio", true));
        assert_eq!(n.send_from("resend"), FROM);
        let (all_sh, _) = n.send_services();
        assert!(!n.send_trusted(all_sh.iter().find(|s| s.id == "mine").unwrap()));
        assert!(!holds(&w.record_bytes(), KEY));
        fiber.dispose().await;
        below.dispose().await;
    }));
}

/// The models are the person's, in a browser signed in: who writes and its key, the model Codex's own search runs on,
/// a search service's model, Claude Code's search model. A phone's key and a request not signed in are refused at
/// each and change nothing; a phone is told whose the writer is, not where; the key is given to no one.
#[test]
fn the_models_are_set_only_in_a_signed_in_browser() {
    let w = W::new();
    let w = &w;
    let key = w.phone_key();
    const OTHER: &str = concat!("sk-", "or-", "made", "up", "Zx81", "Qp03");
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&w.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        let fiber = root.plugin(&sturnus_news::plugin(w.parts()), Value::Null).unwrap();
        fiber.settled().await.unwrap();
        let bearer = format!("Bearer {key}");
        let phone = [("Authorization", bearer.as_str())];
        let cookie = w.cookie.clone();
        let signed = [("Cookie", cookie.as_str())];
        let n = w.news();
        for body in [
            json!({"do": "writer_set", "source": "api", "url": "https://models.example/v1", "model": "vendor/m-1"}),
            json!({"do": "writer_key_set", "key": KEY}),
        ] {
            let (_, j) = w.post_as("/api/news", body.clone(), &signed);
            assert_eq!(j["ok"], json!(true), "{body}: {j}");
        }
        let conf = std::fs::read(w.dir.join("conf/config.json")).unwrap();
        let bodies = [
            json!({"do": "codex_model", "model": "gpt-5.2"}),
            json!({"do": "service_model", "service": "openrouter", "model": "vendor/m-2"}),
            json!({"do": "writer_set", "source": "api", "url": "https://elsewhere.example/v1", "model": "m"}),
            json!({"do": "writer_key_set", "key": OTHER}),
            json!({"do": "writer_key_drop"}),
            json!({"do": "search_model", "model": "opus"}),
        ];
        let words: Vec<&str> = bodies.iter().map(|b| b["do"].as_str().unwrap()).collect();
        for d in ["codex_model", "service_model", "writer_set", "writer_key_set", "writer_key_drop", "search_model"] {
            assert!(words.contains(&d) && SIGNED_ONLY.contains(&d) && DOS.contains(&d), "{d}");
        }
        for body in &bodies {
            let (st, j) = w.post_as("/api/news", body.clone(), &phone);
            assert_eq!((st, j["ok"].clone()), (200, json!(false)), "{body}: {j}");
            assert!(j["msg"].as_str().unwrap().contains("signed-in browser"), "{j}");
            let (st, j) = w.post_as("/api/news", body.clone(), &[]);
            assert!(st != 200 || j["ok"] != json!(true), "{body}: {st} {j}");
        }
        assert_eq!(std::fs::read(w.dir.join("conf/config.json")).unwrap(), conf);
        assert!(n.writer_key_is_set());
        assert_eq!(
            n.secrets.peek(sturnus_news::writer::KEY_NAME),
            Some(format!("https://models.example {KEY}"))
        );
        // (what a phone is told: whose the writer is, not where, and no model's name; the key to no one)
        let (_, j) = w.get_as("/api/news", &phone);
        assert_eq!(j["services"]["writer"], json!({"source": "api"}), "{j}");
        assert_eq!(j["services"]["briefing"], json!(""), "{j}");
        assert!(!j.to_string().contains("models.example") && !j.to_string().contains(KEY));
        let (_, j) = w.get("/api/news");
        assert!(j["services"]["briefing"].as_str().is_some_and(|b| !b.is_empty()), "{j}");
        assert_eq!(j["services"]["writer"]["url"], "https://models.example/v1");
        assert_eq!(j["services"]["writer_key_set"], json!(true));
        assert!(!j.to_string().contains(KEY));
        // (the browser signed in: all of it; the last word on the key takes it away)
        for body in &bodies {
            let (_, j) = w.post_as("/api/news", body.clone(), &signed);
            assert_eq!(j["ok"], json!(true), "{body}: {j}");
        }
        assert_eq!(n.codex_model(), "gpt-5.2");
        assert_eq!(n.service_model_chosen("openrouter"), "vendor/m-2");
        assert_eq!(n.search_model(), "opus");
        assert_eq!(n.writer().source(), "api");
        assert!(!n.writer_key_is_set());
        assert!(!holds(&w.record_bytes(), KEY) && !holds(&w.record_bytes(), OTHER));
        // (the models chosen meanwhile: to the browser signed in, not to the phone)
        let (_, j) = w.get("/api/news");
        assert_eq!(j["services"]["codex_model"], json!("gpt-5.2"));
        assert!(j.to_string().contains("vendor/m-2"));
        assert_eq!(j["services"]["search_model"], json!("opus"));
        let (_, j) = w.get_as("/api/news", &phone);
        assert_eq!(j["services"]["codex_model"], json!(""));
        assert_eq!(j["services"]["search_model"], json!(""));
        assert!(!j.to_string().contains("vendor/m-2"), "{j}");
        // (a key comes with the address it was typed for: one typed for the address the writer had before another
        // window moved it is not kept, and so is not sent to where the writer is now)
        let typed_for = |url: &str| json!({"do": "writer_key_set", "key": OTHER, "url": url});
        for stale in ["https://models.example/v1", "https://elsewhere.example:8443/v1"] {
            let (_, j) = w.post_as("/api/news", typed_for(stale), &signed);
            assert_eq!(j["ok"], json!(false), "{stale}: {j}");
            assert!(j["msg"].as_str().unwrap().contains("another address"), "{j}");
            assert!(!n.writer_key_is_set() && !n.secrets.has(sturnus_news::writer::KEY_NAME));
        }
        let (_, j) = w.post_as("/api/news", typed_for("https://Elsewhere.example/v2"), &signed);
        assert_eq!(j["ok"], json!(true), "{j}");
        assert_eq!(
            n.secrets.peek(sturnus_news::writer::KEY_NAME),
            Some(format!("https://elsewhere.example {OTHER}"))
        );
        assert_eq!(n.bare_ask(1.0).key.as_deref(), Some(OTHER));
        fiber.dispose().await;
        below.dispose().await;
    }));
}

#[test]
fn the_do_words_declared_are_those_the_action_takes_and_amail_has_none() {
    let w = W::new();
    let n = w.news();
    let b = sturnus_news::builtin();
    assert_eq!(b.dos, DOS);
    assert!(SIGNED_ONLY.iter().all(|d| DOS.contains(d)));
    assert_eq!((b.help, b.blurb, b.word()), ("", "", None));
    assert!(!b.usual_on);
    let cookie = w.cookie.clone();
    let heads = [("Host", "127.0.0.1:7788"), ("Cookie", cookie.as_str())];
    let req = sturnus_deck::web::Req::new("POST", "/api/news", "127.0.0.1", &heads);
    let came = sturnus_deck::web::Came {
        via: "本机".into(),
        https: false,
    };
    let msg = |body: Value| {
        let a = sturnus_deck::web::Asked {
            req: &req,
            came: &came,
            body: &body,
        };
        match sturnus_base::with_lang(Some(sturnus_base::Lang::En), || n.act(&w.web, &a)).unwrap() {
            (_, sturnus_deck::web::Reply::Msg(m)) => m,
            (_, sturnus_deck::web::Reply::Data(d)) => d
                .get("msg")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        }
    };
    for d in DOS {
        assert_ne!(msg(json!({"do": d})), "Unknown action", "{d}");
    }
    assert_eq!(msg(json!({"do": "made_up"})), "Unknown action");
}

/// Off until the person switches it on: with settings that say nothing, no route, no action, no page file, no table,
/// no loop; switched on, all of it, and the loop makes what is due; off again with the deck running, gone; on again,
/// as it was.
#[test]
fn off_until_switched_on_and_on_and_off_with_the_deck_running() {
    let w = W::new();
    let w = &w;
    let tables = || -> Vec<String> {
        w.book
            .read(|c| {
                let mut st = c.prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name LIKE 'nw_%' ORDER BY name")?;
                let r = st.query_map([], |r| r.get::<_, String>(0))?;
                Ok(r.collect::<Result<Vec<_>, _>>()?)
            })
            .unwrap()
    };
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&w.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        let parts = w.parts();
        let fiber = root
            .plugin(
                &builtins::plugin(vec![sturnus_news::builtin_with(move || parts.clone())]),
                Value::Null,
            )
            .unwrap();
        fiber.settled().await.unwrap();
        let mine = |list: &Value| {
            list["plugins"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["id"] == "news")
                .unwrap()
                .clone()
        };
        // (nothing said: off)
        assert_eq!(w.get("/api/news").0, 404);
        assert_eq!(w.get("/api/news/img?f=x").0, 404);
        let (_, j) = w.post("/api/news", json!({"do": "make"}));
        assert_eq!(j["msg"], json!("Unknown action news"));
        let me = mine(&w.get("/api/plugins").1);
        assert_eq!(
            (
                me["on"].clone(),
                me["scripts"].clone(),
                me["styles"].clone()
            ),
            (json!(false), json!([]), json!([]))
        );
        assert!(w.web.besides().is_empty());
        assert_eq!(w.get("/plug/news/news.js").0, 404);
        assert!(tables().is_empty(), "no table made while it is off");
        // (a newsletter due, kept by a part of the test's own: the tables are made for it)
        let n = w.news();
        let l = n
            .letter_set(&letter_body("Daily", &[("Rust", "")], json!({})))
            .unwrap()
            .unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        assert!(
            sturnus_news::store::issues(&w.book, &l.id, 5)
                .unwrap()
                .is_empty()
        );
        // (switched on: its routes, its loop: the newsletter due is made by the clock)
        let (_, j) = w.post("/api/plugin", json!({"id": "news", "on": true}));
        assert_eq!(j["ok"], json!(true), "{j}");
        until_async("news loaded", || w.get("/api/news").0 == 200).await;
        assert!(tables().contains(&"nw_letters".to_string()));
        assert_eq!(mine(&w.get("/api/plugins").1)["on"], json!(true));
        let me = mine(&w.get("/api/plugins").1);
        assert_eq!(
            (me["scripts"].clone(), me["styles"].clone()),
            (
                json!(["/plug/news/news.js"]),
                json!(["/plug/news/news.css"])
            )
        );
        assert_eq!(w.get("/plug/news/news.js").0, 200);
        assert!(builtins::is_on(&w.config, "news", false));
        until_async("made by the clock", || {
            !sturnus_news::store::issues(&w.book, &l.id, 5)
                .unwrap()
                .is_empty()
        })
        .await;
        assert_eq!(
            sturnus_news::store::issues(&w.book, &l.id, 5).unwrap()[0].by,
            "clock"
        );
        // (off again)
        let (_, j) = w.post("/api/plugin", json!({"id": "news", "on": false}));
        assert_eq!(j["ok"], json!(true), "{j}");
        until_async("news unloaded", || w.get("/api/news").0 == 404).await;
        assert!(w.web.besides().is_empty());
        assert_eq!(w.get("/plug/news/news.js").0, 404);
        let (_, j) = w.post("/api/news", json!({"do": "make"}));
        assert_eq!(j["msg"], json!("Unknown action news"));
        // (no loop while off: a newsletter due is not made)
        let m = n
            .letter_set(&letter_body("Another", &[("Go", "")], json!({})))
            .unwrap()
            .unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
        assert!(
            sturnus_news::store::issues(&w.book, &m.id, 5)
                .unwrap()
                .is_empty()
        );
        // (on again: as it was, and the loop's first pass makes what is due)
        let (_, j) = w.post("/api/plugin", json!({"id": "news", "on": true}));
        assert_eq!(j["ok"], json!(true), "{j}");
        until_async("news loaded again", || w.get("/api/news").0 == 200).await;
        assert_eq!(w.get("/api/news").1["letters"].as_array().unwrap().len(), 2);
        until_async("made by the clock again", || {
            !sturnus_news::store::issues(&w.book, &m.id, 5)
                .unwrap()
                .is_empty()
        })
        .await;
        fiber.dispose().await;
        below.dispose().await;
    }));
    let _ = Arc::new(());
}
