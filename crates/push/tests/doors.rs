//! Who may read and change the settings, and the switch: only a browser signed in, through the deck's own tables (a
//! phone's key is let in by the gate and not here, nor to the switch of any built-in plugin; this machine with no
//! sign-in is not let in at all); no word of `amail` for any of it; the `do` words declared are those the action
//! takes. What is saved is judged first, and a token kept goes when the address moves elsewhere; settings written by
//! hand are read strictly. Switched off: no loop, no route, no action, no page file; switched on again, as it was.

mod w;

use std::sync::Arc;

use serde_json::{Value, json};
use sturnus_deck::builtins::{self, Builtin};
use sturnus_deck::web::{Answer, Web};
use sturnus_deck::{api, part};
use sturnus_kernel::{Inject, plugin_fn};
use sturnus_push::{self as push, WAIT, routes::DOS};
use w::{Mode, Stand, TOKEN, W, pass, rt, until_async, waiting};

#[test]
fn only_a_signed_in_browser_reads_or_changes_the_settings() {
    let w = W::new();
    let w = &w;
    let s = Stand::new(Mode::Status(200));
    let key = w.phone_key();
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&w.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        let fiber = root.plugin(&push::plugin(w.parts()), Value::Null).unwrap();
        fiber.settled().await.unwrap();
        let cookie = w.cookie.clone();
        let signed = [("Cookie", cookie.as_str())];
        let bearer = format!("Bearer {key}");
        let phone = [("Authorization", bearer.as_str())];
        // (the browser signed in: read, set)
        assert_eq!(w.get_as("/api/push", &signed).0, 200);
        let (st, j) = w.post_as(
            "/api/push",
            json!({"do": "set", "url": s.url("/deck"), "token": TOKEN}),
            &signed,
            "en",
        );
        assert_eq!((st, j["ok"].clone()), (200, json!(true)), "{j}");
        let before = std::fs::read(w.dir.join("conf/config.json")).unwrap();
        // (a phone's key: let in by the gate, not here)
        let (st, j) = w.get_as("/api/push", &phone);
        assert_eq!(st, 403, "{j}");
        for body in [
            json!({"do": "set", "url": "http://127.0.0.1:9/elsewhere"}),
            json!({"do": "set", "url": ""}),
            json!({"do": "token_drop"}),
            json!({"do": "test"}),
        ] {
            let (st, j) = w.post_as("/api/push", body.clone(), &phone, "en");
            assert_eq!((st, j["ok"].clone()), (200, json!(false)), "{body}: {j}");
        }
        assert_eq!(
            std::fs::read(w.dir.join("conf/config.json")).unwrap(),
            before
        );
        assert!(
            push::Push::new(
                w.book.clone(),
                w.clock_fn(),
                w.config.clone(),
                Arc::new(|| (Arc::default(), Arc::default())),
                w.web.tailnet.clone(),
                sturnus_publish::secrets::Secrets::files(sturnus_publish::secrets::folder()),
            )
            .unwrap()
            .secrets
            .has(push::TOKEN)
        );
        assert!(s.got().is_empty(), "a test went out on a phone's word");
        // (this machine with no sign-in: not let in at all)
        assert_eq!(w.get_as("/api/push", &[]).0, 401);
        assert_eq!(
            w.post_as("/api/push", json!({"do": "test"}), &[], "en").0,
            401
        );
        fiber.dispose().await;
        below.dispose().await;
    }));
}

#[test]
fn what_is_set_is_judged_before_anything_is_kept() {
    let w = W::new();
    let before = std::fs::read(w.dir.join("conf/config.json")).unwrap();
    for (body, why) in [
        (json!({"url": "http://192.0.2.7/deck"}), "Plain http only"),
        (
            json!({"url": "https://a:b@ntfy.example.invalid/x"}),
            "whole http",
        ),
        // (read as the HTTP client reads it: a "name under ts.net" that is the host 203.0.113.9 and a port it does
        // not read; a port past 65535; brackets round what is no IPv6 address)
        (
            json!({"url": "http://203.0.113.9:80.ts.net/topic"}),
            "whole http",
        ),
        (
            json!({"url": "https://ntfy.example.invalid:99999/x"}),
            "whole http",
        ),
        (json!({"url": "http://[100.64.0.1]/x"}), "whole http"),
        (
            json!({"url": "https://ntfy.example.invalid/x", "form": "xml"}),
            "ntfy or json",
        ),
        (
            json!({"url": "https://ntfy.example.invalid/x", "link": "https://deck.example.invalid/#/x"}),
            "no ? or #",
        ),
        (
            json!({"url": "https://ntfy.example.invalid/x", "quiet_from": "22:00"}),
            "a beginning and an end",
        ),
        (
            json!({"url": "https://ntfy.example.invalid/x", "quiet_from": "25:00", "quiet_to": "07:00"}),
            "a beginning and an end",
        ),
        (
            json!({"url": "https://ntfy.example.invalid/x", "quiet_from": "07:00", "quiet_to": "07:00"}),
            "the same time",
        ),
        (
            json!({"url": "https://ntfy.example.invalid/x", "token": "zq7tiny"}),
            "8 characters",
        ),
    ] {
        let j = w.settle(body.clone(), "en");
        assert_eq!(j["ok"], json!(false), "{body}");
        let msg = j["msg"].as_str().unwrap();
        assert!(msg.contains(why), "{body}: {msg}");
        assert!(!msg.contains("zq7tiny"), "{msg}");
    }
    assert_eq!(
        std::fs::read(w.dir.join("conf/config.json")).unwrap(),
        before
    );
    // (saved: the settings as the page reads them back, never the token)
    let j = w.settle(
        json!({"url": "https://ntfy.example.invalid/deck", "form": "json", "names": false, "links": true,
               "link": "https://deck.example.invalid:7443/", "quiet_from": "22:00", "quiet_to": "07:30", "token": TOKEN}),
        "zh",
    );
    assert_eq!(j, json!({"ok": true, "msg": "推送设置保存了"}));
    let (_, a) = w.get_answer(&w.push());
    for (k, v) in [
        ("url", json!("https://ntfy.example.invalid/deck")),
        ("on", json!(true)),
        ("form", json!("json")),
        ("names", json!(false)),
        ("links", json!(true)),
        ("link", json!("https://deck.example.invalid:7443")),
        ("quiet_from", json!("22:00")),
        ("quiet_to", json!("07:30")),
        ("token", json!(true)),
    ] {
        assert_eq!(a[k], v, "{k}: {a}");
    }
    assert_eq!(w.config.get("push")["lang"], json!("zh"));
}

#[test]
fn no_word_of_amail_and_every_do_answered() {
    let b = push::builtin();
    assert_eq!((b.help, b.blurb, b.word()), ("", "", None));
    assert!(
        !sturnus_usage::names::AMAIL
            .iter()
            .any(|(w, _)| *w == "push"),
        "amail counts a word push"
    );
    assert_eq!(b.dos, DOS);
    assert_eq!(
        (b.routes, b.actions),
        (&[("GET", "/api/push")][..], &["push"][..])
    );
    // (each do it declares is one its action takes; another is not)
    let w = W::new();
    let p = w.push();
    let cookie = w.cookie.clone();
    for d in DOS {
        let j = w.act(&p, json!({"do": d}), &[("Cookie", cookie.as_str())], "en");
        assert_ne!(j["msg"], json!("Unknown action"), "{d}");
    }
    let j = w.act(
        &p,
        json!({"do": "read"}),
        &[("Cookie", cookie.as_str())],
        "en",
    );
    assert_eq!(j["msg"], json!("Unknown action"));
}

#[test]
fn switched_off_no_loop_no_route_no_page_file_and_on_again_as_it_was() {
    let w = W::new();
    let w = &w;
    let s = Stand::new(Mode::Status(200));
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&w.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        // (the plugin as the program has it, but with the test's clock and short tries)
        let mut b = push::builtin();
        let parts = std::cell::RefCell::new(Some(w.parts()));
        let clock = w.clock_fn();
        b.plugin = Box::new(move || {
            let p = parts.borrow_mut().take().unwrap_or(push::Parts {
                clock: clock.clone(),
                secrets: None,
                try_for: Some(std::time::Duration::from_millis(400)),
                again_after: Some(std::time::Duration::from_millis(50)),
            });
            push::plugin(p)
        });
        let fiber = root
            .plugin(&builtins::plugin(vec![b]), Value::Null)
            .unwrap();
        fiber.settled().await.unwrap();
        until_async("push loaded", || w.get("/api/push").0 == 200).await;
        let (_, list) = w.get("/api/plugins");
        let me = list["plugins"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == "push")
            .unwrap()
            .clone();
        assert_eq!(me["on"], json!(true));
        assert_eq!(me["scripts"], json!(["/plug/push/push.js"]));
        assert_eq!(
            w.get_as("/plug/push/push.js", &[("Cookie", w.cookie.as_str())])
                .0,
            200
        );
        let cookie = w.cookie.clone();
        let signed = [("Cookie", cookie.as_str())];
        w.post_as(
            "/api/push",
            json!({"do": "set", "url": s.url("/deck")}),
            &signed,
            "en",
        );
        // (the loop runs: a prompt that came due is pushed)
        w.rows
            .set(vec![waiting("claude:a1", "one", w.now())], vec![]);
        w.later(WAIT);
        until_async("pushed by the loop", || s.got().len() == 1).await;
        // (switched off)
        let (_, j) = w.post_as(
            "/api/plugin",
            json!({"id": "push", "on": false}),
            &signed,
            "en",
        );
        assert_eq!(j["ok"], json!(true), "{j}");
        until_async("push unloaded", || w.get("/api/push").0 == 404).await;
        let (_, j) = w.post_as("/api/push", json!({"do": "test"}), &signed, "en");
        assert_eq!(j["msg"], json!("Unknown action push"));
        assert_eq!(w.get_as("/plug/push/push.js", &signed).0, 404);
        let (_, list) = w.get("/api/plugins");
        let me = list["plugins"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == "push")
            .unwrap()
            .clone();
        assert_eq!(
            (me["on"].clone(), me["scripts"].clone()),
            (json!(false), json!([]))
        );
        // (no loop: a prompt that comes due now is not pushed)
        let t2 = w.now();
        w.rows.set(vec![waiting("claude:b2", "two", t2)], vec![]);
        w.later(WAIT + 60.0);
        tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
        assert_eq!(s.got().len(), 1, "pushed while switched off");
        // (on again an hour later: its settings kept; what came due while it was off, long before, is no news, and a
        // new prompt is pushed)
        w.later(3600.0);
        w.post_as(
            "/api/plugin",
            json!({"id": "push", "on": true}),
            &signed,
            "en",
        );
        until_async("push loaded again", || w.get("/api/push").0 == 200).await;
        assert_eq!(w.get("/api/push").1["url"], json!(s.url("/deck")));
        w.rows.set(
            vec![
                waiting("claude:b2", "two", t2),
                waiting("claude:c3", "three", w.now()),
            ],
            vec![],
        );
        w.later(WAIT);
        until_async("pushed again by the loop", || s.got().len() == 2).await;
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
        assert_eq!(
            s.got()
                .iter()
                .map(|g| String::from_utf8_lossy(&g.body).into_owned())
                .collect::<Vec<_>>(),
            [
                "“one” is waiting for your answer",
                "“three” is waiting for your answer"
            ]
        );
        fiber.dispose().await;
        below.dispose().await;
    }));
}

/// A built-in plugin of the test's own beside push: the switch is the same for every one of them.
fn toy() -> Builtin {
    Builtin {
        id: "toy",
        name: ("玩具", "Toy"),
        about: ("测试用的内置插件", "A built-in plugin of the test's"),
        routes: &[("GET", "/api/toy")],
        actions: &[],
        views: &[],
        dos: &[],
        files: &[],
        blurb: "",
        help: "",
        usual_on: true,
        plugin: Box::new(|| {
            plugin_fn("toy", Inject::new([api::WEB]), |ctx, _| {
                let web = ctx.get::<Web>(api::WEB)?;
                part::route_exact(
                    ctx,
                    &web,
                    300,
                    "GET",
                    "/api/toy",
                    Arc::new(|a| Answer::json(a.req, &json!({"ok": true}), 200)),
                )?;
                Ok(())
            })
        }),
        off: None,
    }
}

/// The switch of the built-in plugins (`POST /api/plugin`) is the signed-in browser's only: a paired phone's key,
/// which the deck's gate lets in, switches none of them (it could silence the pushes); the browser does.
#[test]
fn a_phone_s_key_switches_no_built_in_plugin() {
    let w = W::new();
    let w = &w;
    let key = w.phone_key();
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&w.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        let mut b = push::builtin();
        let parts = std::cell::RefCell::new(Some(w.parts()));
        b.plugin = Box::new(move || push::plugin(parts.borrow_mut().take().unwrap()));
        let fiber = root
            .plugin(&builtins::plugin(vec![b, toy()]), Value::Null)
            .unwrap();
        fiber.settled().await.unwrap();
        let cookie = w.cookie.clone();
        let signed = [("Cookie", cookie.as_str())];
        until_async("push loaded", || w.get_as("/api/push", &signed).0 == 200).await;
        until_async("toy loaded", || w.get_as("/api/toy", &signed).0 == 200).await;
        let before = std::fs::read(w.dir.join("conf/config.json")).unwrap();
        let bearer = format!("Bearer {key}");
        let phone = [("Authorization", bearer.as_str())];
        // (the key is let in by the gate: it reads what the phone reads)
        assert_eq!(w.get_as("/api/plugins", &phone).0, 200);
        for id in ["push", "toy"] {
            let (st, j) = w.post_as("/api/plugin", json!({"id": id, "on": false}), &phone, "en");
            assert_eq!(
                (st, j["ok"].clone(), j["msg"].clone()),
                (
                    200,
                    json!(false),
                    json!("Built-in plugins are switched only in a signed-in browser")
                ),
                "{id}"
            );
        }
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert_eq!(
            std::fs::read(w.dir.join("conf/config.json")).unwrap(),
            before
        );
        assert_eq!(w.get_as("/api/push", &signed).0, 200);
        assert_eq!(w.get_as("/api/toy", &signed).0, 200);
        // (the browser signed in switches them)
        for id in ["push", "toy"] {
            let (_, j) = w.post_as("/api/plugin", json!({"id": id, "on": false}), &signed, "en");
            assert_eq!(j["ok"], json!(true), "{id}: {j}");
        }
        until_async("push unloaded", || w.get_as("/api/push", &signed).0 == 404).await;
        until_async("toy unloaded", || w.get_as("/api/toy", &signed).0 == 404).await;
        fiber.dispose().await;
        below.dispose().await;
    }));
}

/// A token belongs to the address it was set for: a save that moves the address to another scheme, host or port, or
/// takes it away, with no new token, drops the one kept and says so; the same place by another path keeps it, and so
/// does a save that brings its own.
#[test]
fn the_token_belongs_to_the_address_it_was_set_for() {
    let w = W::new();
    let s = Stand::new(Mode::Status(200));
    let other = Stand::new(Mode::Status(200));
    let p = w.push();
    let has = || p.secrets.has(push::TOKEN);
    let saved = |j: &Value| j["msg"].as_str().unwrap_or("").to_string();
    // (a token set apart from the page, before any address: the first address it is saved with is its own)
    p.secrets.set(push::TOKEN, TOKEN, w.now()).unwrap();
    let j = w.settle(json!({"url": s.url("/deck")}), "en");
    assert_eq!(
        (j["ok"].clone(), saved(&j)),
        (json!(true), "Push settings saved".into())
    );
    assert!(has());
    // (the same scheme, host and port by another path, in other letters: kept)
    let j = w.settle(json!({"url": s.url("/other?x=1")}), "en");
    assert_eq!(saved(&j), "Push settings saved");
    assert!(has());
    // (another port, no new token: dropped, and said)
    let j = w.settle(json!({"url": other.url("/deck")}), "en");
    assert_eq!(j["ok"], json!(true));
    assert!(
        saved(&j).contains("token kept for the old one was removed"),
        "{j}"
    );
    assert!(!has());
    let (_, a) = w.get_answer(&p);
    assert_eq!(a["token"], json!(false));
    // (a push to the new place goes without it)
    w.rows
        .set(vec![waiting("claude:a1", "one", w.now())], vec![]);
    w.later(WAIT);
    pass(&p);
    assert_eq!(other.got().len(), 1);
    assert!(other.got()[0].head("authorization").is_none());
    // (moved, with a new token typed: the new one is kept)
    let j = w.settle(json!({"url": s.url("/deck"), "token": TOKEN}), "zh");
    assert_eq!(saved(&j), "推送设置保存了");
    assert!(has());
    // (the address taken away: the token goes with it, so that it never reaches the next one)
    let j = w.settle(json!({"url": ""}), "zh");
    assert!(
        saved(&j).contains("原来的令牌是给旧地址的，已经删掉"),
        "{j}"
    );
    assert!(!has());
    // (https: the scheme's own port written out is the same place)
    let j = w.settle(
        json!({"url": "https://ntfy.example.invalid/deck", "token": TOKEN}),
        "en",
    );
    assert_eq!(j["ok"], json!(true));
    let j = w.settle(
        json!({"url": "https://NTFY.example.invalid:443/deck2"}),
        "en",
    );
    assert_eq!(saved(&j), "Push settings saved");
    assert!(has());
    // (the same host and port by plain http: another scheme)
    let j = w.settle(
        json!({"url": "https://box.example-tail.ts.net/deck", "token": TOKEN}),
        "en",
    );
    assert_eq!(saved(&j), "Push settings saved");
    let j = w.settle(
        json!({"url": "http://box.example-tail.ts.net:443/deck"}),
        "en",
    );
    assert!(saved(&j).contains("removed"), "{j}");
    assert!(!has());
    assert!(!w::log().contains(TOKEN));
}

/// Settings written by hand are read as the page writes them: a switch is on only when it is `true` (a string
/// "false" is not on, nor is "true"), for the name, the link and the plugin's own switch.
#[test]
fn settings_by_hand_take_switches_only_as_booleans() {
    let w = W::new();
    let s = Stand::new(Mode::Status(200));
    let set = |push: Value| {
        std::fs::write(
            w.dir.join("conf/config.json"),
            json!({"push": push, "plugins": {"push": {"on": "false"}}}).to_string(),
        )
        .unwrap();
        sturnus_deck::config::Config::load_at(&w.dir.join("conf/config.json"))
    };
    let cfg = set(
        json!({"url": s.url("/deck"), "names": "false", "links": "true",
                         "link": "http://deck.example.invalid:7788", "lang": "en"}),
    );
    assert!(!builtins::is_on(&cfg, "push", true));
    let read = push::Settings::of(&cfg.get("push"));
    assert_eq!((read.names, read.links), (false, false));
    let mut p = w.push();
    p.cfg = Arc::new(cfg);
    w.rows
        .set(vec![waiting("claude:a1", "one", w.now())], vec![]);
    w.later(WAIT);
    pass(&p);
    let got = s.got();
    assert_eq!(got[0].body, b"A session is waiting for your answer");
    assert_eq!(got[0].head("click"), None);
    for (names, links, on) in [
        (json!(1), json!(1), json!(1)),
        (json!("yes"), json!("on"), json!("true")),
        (json!(null), json!(null), json!(null)),
    ] {
        let cfg = set(json!({"url": s.url("/deck"), "names": names, "links": links}));
        let mut c: serde_json::Map<String, Value> = serde_json::Map::new();
        c.insert("plugins".into(), json!({"push": {"on": on}}));
        cfg.set_saved(c).unwrap();
        let read = push::Settings::of(&cfg.get("push"));
        assert_eq!((read.names, read.links), (false, false), "{names} {links}");
        assert!(!builtins::is_on(&cfg, "push", true), "{on}");
    }
    // (nothing written: the name on, the link off, the plugin on)
    let cfg = set(json!({"url": s.url("/deck")}));
    cfg.set_saved(json!({"plugins": {}}).as_object().unwrap().clone())
        .unwrap();
    let read = push::Settings::of(&cfg.get("push"));
    assert_eq!((read.names, read.links), (true, false));
    assert!(builtins::is_on(&cfg, "push", true));
}
