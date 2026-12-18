//! The built-in plugins (`sturnus_deck::builtins`) on the real kernel, with a plugin of the test's own: loaded when
//! the settings do not say otherwise, its files given to the page, its routes and actions known to `sturnus check`
//! for what they are, and unloaded and loaded again on the person's switch with the deck running.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use sturnus_deck::access::Access;
use sturnus_deck::builtins::{self, Builtin};
use sturnus_deck::config::Config;
use sturnus_deck::tailnet::NoTailnet;
use sturnus_deck::web::{Answer, Reply, Req, Web};
use sturnus_deck::{api, check, part};
use sturnus_kernel::{Inject, plugin_fn};

/// A script long enough to go packed.
const SCRIPT: &str = concat!(
    "// the toy's page\n",
    "window.toy = function () { return 'toy'; };\n",
    "//                                                                                                          \n",
    "//                                                                                                          \n",
    "//                                                                                                          \n",
    "//                                                                                                          \n",
    "//                                                                                                          \n",
    "//                                                                                                          \n",
    "//                                                                                                          \n",
    "//                                                                                                          \n",
    "//                                                                                                          \n",
    "//                                                                                                          \n",
);

/// The toy: one route, one action, two files; OFFS counts the times it was told of a switch-off.
fn toy(offs: Rc<Cell<u32>>) -> Builtin {
    Builtin {
        id: "toy",
        name: ("玩具", "Toy"),
        about: ("测试用的内置插件", "A built-in plugin of the test's"),
        routes: &[("GET", "/api/toy")],
        actions: &["toy"],
        views: &["detail"],
        dos: &["play"],
        files: &[("toy.css", ".toy { color: grey }\n"), ("toy.js", SCRIPT)],
        blurb: "the toy is on",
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
                    Arc::new(|a| Answer::json(a.req, &json!({"ok": true, "toy": 1}), 200)),
                )?;
                part::action(
                    ctx,
                    &web,
                    "toy",
                    Arc::new(|_| Ok((true, Reply::Msg("played".into())))),
                )?;
                Ok(())
            })
        }),
        off: Some(Box::new(move || offs.set(offs.get() + 1))),
    }
}

struct World {
    _tmp: tempfile::TempDir,
    web: Arc<Web>,
    config: Arc<Config>,
    conf: std::path::PathBuf,
    cookie: String,
}

fn world(settings: Value) -> World {
    let tmp = tempfile::tempdir().unwrap();
    let dir = std::fs::canonicalize(tmp.path()).unwrap();
    let page = dir.join("web");
    std::fs::create_dir_all(&page).unwrap();
    std::fs::write(page.join("index.html"), "<title>Sturnus</title>").unwrap();
    std::fs::write(page.join("login.html"), "<title>sign in</title>").unwrap();
    let conf = dir.join("config.json");
    std::fs::write(&conf, settings.to_string()).unwrap();
    let web = Arc::new(Web::new(
        Arc::new(Access::open(&dir.join("access.json")).unwrap()),
        Arc::new(NoTailnet),
        page,
    ));
    let cookie = format!(
        "deck={}",
        web.access.login(&web.access.token(), "browser").0.unwrap()
    );
    World {
        _tmp: tmp,
        config: Arc::new(Config::load_at(&conf)),
        conf,
        web,
        cookie,
    }
}

impl World {
    fn ask(&self, method: &str, path: &str, body: &Value, more: &[(&str, &str)]) -> Answer {
        let mut h = vec![
            ("Host", "127.0.0.1:7788"),
            ("Cookie", self.cookie.as_str()),
            ("X-Deck", "1"),
        ];
        h.extend_from_slice(more);
        let mut req = Req::new(method, path, "127.0.0.1", &h);
        if method == "POST" {
            req.body = body.to_string().into_bytes();
        }
        self.web.handle(&req)
    }

    fn get(&self, path: &str) -> (u16, Value) {
        let a = self.ask("GET", path, &Value::Null, &[]);
        (
            a.status,
            serde_json::from_slice(&a.body).unwrap_or(Value::Null),
        )
    }

    fn post(&self, path: &str, body: Value) -> (u16, Value) {
        let a = self.ask("POST", path, &body, &[]);
        (
            a.status,
            serde_json::from_slice(&a.body).unwrap_or(Value::Null),
        )
    }

    /// The parts the built-in plugins stand on, as a plugin: the settings and the web's tables.
    fn below(&self) -> Rc<dyn sturnus_kernel::Plugin> {
        let (config, web) = (self.config.clone(), self.web.clone());
        plugin_fn("below", Inject::default(), move |ctx, _| {
            ctx.provide(api::CONFIG, config.clone())?;
            ctx.provide(api::WEB, web.clone())?;
            Ok(())
        })
    }
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .unwrap()
}

/// Waits (letting the kernel's thread work) until COND holds, for as long as five seconds.
async fn until(what: &str, cond: impl Fn() -> bool) {
    for _ in 0..250 {
        if cond() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("it did not come about: {what}");
}

#[test]
fn a_built_in_plugin_is_on_by_itself_and_goes_and_comes_on_the_switch() {
    let w = world(json!({"port": 7788}));
    let offs = Rc::new(Cell::new(0));
    let o = offs.clone();
    let w = &w;
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&w.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        let fiber = root
            .plugin(&builtins::plugin(vec![toy(o.clone())]), Value::Null)
            .unwrap();
        fiber.settled().await.unwrap();

        // ---------- on by itself: listed with its files, which the page is given ----------
        let (st, j) = w.get("/api/plugins");
        assert_eq!(st, 200);
        assert_eq!(
            j["plugins"],
            json!([{"id": "toy", "name": "玩具", "about": "测试用的内置插件", "on": true,
                    "styles": ["/plug/toy/toy.css"], "scripts": ["/plug/toy/toy.js"]}])
        );
        let en = w.ask("GET", "/api/plugins", &Value::Null, &[("X-Lang", "en")]);
        let en: Value = serde_json::from_slice(&en.body).unwrap();
        assert!(
            ["Toy", "玩具"].contains(&en["plugins"][0]["name"].as_str().unwrap()),
            "{en}"
        );
        let js = w.ask("GET", "/plug/toy/toy.js", &Value::Null, &[]);
        assert_eq!(js.status, 200);
        assert_eq!(
            js.header("Content-Type"),
            Some("text/javascript; charset=utf-8")
        );
        assert_eq!(js.header("Cache-Control"), Some("no-cache"));
        assert_eq!(js.body, SCRIPT.as_bytes());
        // (not sent again when the browser has it; packed for a browser that takes that)
        let mark = js.header("ETag").unwrap().to_string();
        let again = w.ask(
            "GET",
            "/plug/toy/toy.js",
            &Value::Null,
            &[("If-None-Match", &mark)],
        );
        assert_eq!((again.status, again.body.len()), (304, 0));
        let packed = w.ask(
            "GET",
            "/plug/toy/toy.js",
            &Value::Null,
            &[("Accept-Encoding", "gzip")],
        );
        assert_eq!(packed.header("Content-Encoding"), Some("gzip"));
        assert!(packed.body.len() < SCRIPT.len());
        let css = w.ask("GET", "/plug/toy/toy.css", &Value::Null, &[]);
        assert_eq!(
            (css.status, css.header("Content-Type")),
            (200, Some("text/css; charset=utf-8"))
        );
        // (only its own files, by their names)
        for none in [
            "/plug/toy/none.js",
            "/plug/toy/",
            "/plug/toy",
            "/plug/none/toy.js",
            "/plug/toy/../toy/toy.js",
            "/plug/toy/toy.js/x",
        ] {
            assert_eq!(w.ask("GET", none, &Value::Null, &[]).status, 404, "{none}");
        }
        // (nothing of it without the sign-in)
        let bare = Req::new(
            "GET",
            "/plug/toy/toy.js",
            "127.0.0.1",
            &[("Host", "127.0.0.1:7788")],
        );
        assert_ne!(w.web.handle(&bare).status, 200);

        // ---------- what it answers is its own, and known for that ----------
        assert_eq!(w.get("/api/toy"), (200, json!({"ok": true, "toy": 1})));
        assert_eq!(
            w.post("/api/toy", json!({})),
            (200, json!({"ok": true, "msg": "played"}))
        );
        assert_eq!(w.web.besides().len(), 1);
        let short = check::whole(&w.web);
        assert!(
            !short.iter().any(|s| s.contains("toy")),
            "the toy's own are held against the deck's lists: {short:?}"
        );
        // (this part's own routes and action are on the deck's lists)
        assert!(
            !short.iter().any(|s| s.contains("/api/plugins")
                || s.contains("/plug/")
                || s.contains("action plugin")),
            "{short:?}"
        );

        // ---------- switched off with the deck running ----------
        assert_eq!(
            w.post("/api/plugin", json!({"id": "toy", "on": false})),
            (200, json!({"ok": true, "msg": "「玩具」已关闭"}))
        );
        until("the toy unloaded", || w.get("/api/toy").0 == 404).await;
        assert_eq!(o.get(), 1, "it is told of the switch-off once");
        // (its action is answered as one nobody has is)
        assert_eq!(
            w.post("/api/toy", json!({})),
            (200, json!({"ok": false, "msg": "不认识的操作 toy"}))
        );
        assert_eq!(
            w.ask("GET", "/plug/toy/toy.js", &Value::Null, &[]).status,
            404
        );
        let (_, j) = w.get("/api/plugins");
        assert_eq!(
            j["plugins"][0],
            json!({"id": "toy", "name": "玩具", "about": "测试用的内置插件", "on": false,
                   "styles": [], "scripts": []})
        );
        assert!(w.web.besides().is_empty());
        assert!(!check::whole(&w.web).iter().any(|s| s.contains("toy")));
        // (the switch is kept: in the settings' file, beside what was there)
        let kept: Value = serde_json::from_slice(&std::fs::read(&w.conf).unwrap()).unwrap();
        assert_eq!(
            kept,
            json!({"port": 7788, "plugins": {"toy": {"on": false}}})
        );
        assert!(!builtins::is_on(&w.config, "toy", true));
        // (off twice is off)
        assert_eq!(
            w.post("/api/plugin", json!({"id": "toy", "on": false})).1["ok"],
            json!(true)
        );
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert_eq!(o.get(), 1);

        // ---------- and on again ----------
        assert_eq!(
            w.post("/api/plugin", json!({"id": "toy", "on": true})),
            (200, json!({"ok": true, "msg": "「玩具」已打开"}))
        );
        until("the toy loaded again", || w.get("/api/toy").0 == 200).await;
        assert_eq!(
            w.ask("GET", "/plug/toy/toy.css", &Value::Null, &[]).status,
            200
        );
        assert_eq!(w.web.besides().len(), 1);
        assert!(builtins::is_on(&w.config, "toy", true));
        assert_eq!(o.get(), 1);

        // ---------- no such plugin ----------
        let (_, j) = w.post("/api/plugin", json!({"id": "none", "on": true}));
        assert_eq!(j, json!({"ok": false, "msg": "没有这个内置插件"}));

        // ---------- the part goes: its plugins go with it, and are not told of a switch-off ----------
        fiber.dispose().await;
        assert_eq!(w.get("/api/toy").0, 404);
        assert_eq!(w.get("/api/plugins").0, 404);
        assert!(w.web.besides().is_empty());
        assert_eq!(o.get(), 1);
        below.dispose().await;
    }));
    assert_eq!(offs.get(), 1);
}

/// A plugin that begins off (`usual_on: false`) is not loaded where the settings say nothing of it, nor where they
/// say anything but `true`; listed as off, its files not given; on at the person's switch, off again at it, as any.
#[test]
fn a_plugin_that_begins_off_waits_for_the_switch() {
    let w = world(json!({"port": 7788}));
    let offs = Rc::new(Cell::new(0));
    let o = offs.clone();
    let w = &w;
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&w.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        let shy = Builtin {
            usual_on: false,
            ..toy(o.clone())
        };
        assert!(!shy.on_in(&w.config));
        let fiber = root
            .plugin(&builtins::plugin(vec![shy]), Value::Null)
            .unwrap();
        fiber.settled().await.unwrap();
        assert_eq!(w.get("/api/toy").0, 404);
        assert_eq!(
            w.post("/api/toy", json!({})).1,
            json!({"ok": false, "msg": "不认识的操作 toy"})
        );
        assert_eq!(
            w.ask("GET", "/plug/toy/toy.js", &Value::Null, &[]).status,
            404
        );
        assert_eq!(
            w.get("/api/plugins").1["plugins"][0],
            json!({"id": "toy", "name": "玩具", "about": "测试用的内置插件", "on": false,
                   "styles": [], "scripts": []})
        );
        assert!(w.web.besides().is_empty());
        // (on at the switch, with the deck running)
        assert_eq!(
            w.post("/api/plugin", json!({"id": "toy", "on": true})).1["ok"],
            json!(true)
        );
        until("the toy loaded", || w.get("/api/toy").0 == 200).await;
        assert!(builtins::is_on(&w.config, "toy", false));
        assert_eq!(w.get("/api/plugins").1["plugins"][0]["on"], json!(true));
        // (and off again)
        assert_eq!(
            w.post("/api/plugin", json!({"id": "toy", "on": false})).1["ok"],
            json!(true)
        );
        until("the toy unloaded", || w.get("/api/toy").0 == 404).await;
        assert_eq!(o.get(), 1);
        assert!(!builtins::is_on(&w.config, "toy", false));
        fiber.dispose().await;
        below.dispose().await;
    }));
    // (what stands in the settings, read as the switch writes it: only `true` is on)
    for (on, is) in [
        (json!(true), true),
        (json!(false), false),
        (json!("true"), false),
        (json!(1), false),
        (Value::Null, false),
    ] {
        let w = world(json!({"plugins": {"toy": {"on": on}}}));
        assert_eq!(builtins::is_on(&w.config, "toy", false), is, "{on}");
    }
    let w = world(json!({"plugins": {"toy": {"more": 1}}}));
    assert!(!builtins::is_on(&w.config, "toy", false));
    assert!(builtins::is_on(&w.config, "toy", true));
}

#[test]
fn a_plugin_the_settings_have_off_is_not_loaded() {
    let w = world(json!({"plugins": {"toy": {"on": false, "more": 1}}}));
    let offs = Rc::new(Cell::new(0));
    let o = offs.clone();
    let w = &w;
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&w.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        let fiber = root
            .plugin(&builtins::plugin(vec![toy(o.clone())]), Value::Null)
            .unwrap();
        fiber.settled().await.unwrap();
        assert_eq!(w.get("/api/toy").0, 404);
        assert_eq!(
            w.ask("GET", "/plug/toy/toy.js", &Value::Null, &[]).status,
            404
        );
        assert_eq!(w.get("/api/plugins").1["plugins"][0]["on"], json!(false));
        assert!(w.web.besides().is_empty());
        // (switched on: loaded, and what else its settings held is kept)
        assert_eq!(
            w.post("/api/plugin", json!({"id": "toy", "on": true})).1["ok"],
            json!(true)
        );
        until("the toy loaded", || w.get("/api/toy").0 == 200).await;
        let kept: Value = serde_json::from_slice(&std::fs::read(&w.conf).unwrap()).unwrap();
        assert_eq!(kept, json!({"plugins": {"toy": {"on": true, "more": 1}}}));
        fiber.dispose().await;
        below.dispose().await;
    }));
    assert_eq!(offs.get(), 0);
}

#[test]
fn a_plugin_is_held_to_what_it_said_of_itself() {
    let w = world(json!({}));
    // (a plugin that says it answers a route and an action, and answers neither)
    w.web.beside("gap", &[("GET", "/api/gap")], &["gap"]);
    let short = check::whole(&w.web);
    assert!(
        short.contains(&"nothing answers GET /api/gap (the built-in plugin `gap`)".to_string()),
        "{short:?}"
    );
    assert!(
        short.contains(&"nothing answers the action gap (the built-in plugin `gap`)".to_string()),
        "{short:?}"
    );
    // (and a route nobody said is still on no list)
    w.web.route_exact(
        400,
        "GET",
        "/api/stray",
        Arc::new(|a| Answer::json(a.req, &json!({}), 200)),
    );
    assert!(
        check::whole(&w.web).contains(&"GET /api/stray is answered and is on no list".to_string())
    );
    // (an id is one word)
    let bad = Builtin {
        id: "No Good",
        ..toy(Rc::default())
    };
    let w = &w;
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&w.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        let fiber = root
            .plugin(&builtins::plugin(vec![bad]), Value::Null)
            .unwrap();
        assert!(fiber.settled().await.is_err());
        fiber.dispose().await;
        below.dispose().await;
    }));
}

/// The program loads the deck's parts held (`begin::held`): no loop starts before the deck is whole. A plugin that
/// is switched on later, with the deck long begun, has no beginning left to wait for: its loops start at once. (Seen
/// for real: apps switched off and on again were listed and never looked after.)
#[test]
fn a_plugin_switched_on_after_the_decks_beginning_starts_its_loops() {
    use std::sync::atomic::{AtomicU32, Ordering};
    use sturnus_deck::begin;

    let w = world(json!({"port": 7788}));
    let passes = Arc::new(AtomicU32::new(0));
    let p = passes.clone();
    let looping = Builtin {
        plugin: Box::new(move || {
            let p = p.clone();
            plugin_fn("toy", Inject::new([api::WEB]), move |ctx, _| {
                let web = ctx.get::<Web>(api::WEB)?;
                part::route_exact(
                    ctx,
                    &web,
                    300,
                    "GET",
                    "/api/toy",
                    Arc::new(|a| Answer::json(a.req, &json!({"ok": true}), 200)),
                )?;
                part::action(
                    ctx,
                    &web,
                    "toy",
                    Arc::new(|_| Ok((true, Reply::Msg("played".into())))),
                )?;
                let p = p.clone();
                part::looping(ctx, "toy", move || {
                    p.fetch_add(1, Ordering::SeqCst);
                    0.02
                })?;
                Ok(())
            })
        }),
        off: None,
        ..toy(Rc::default())
    };
    let (w, passes) = (&w, &passes);
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&w.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        let fiber = root
            .plugin(&builtins::plugin(vec![looping]), begin::held())
            .unwrap();
        fiber.settled().await.unwrap();
        // (held: loaded and answering, and no pass before the deck begins)
        assert_eq!(w.get("/api/toy").0, 200);
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert_eq!(passes.load(Ordering::SeqCst), 0);
        root.emit(&begin::Begin).unwrap();
        until("the loop begins with the deck", || {
            passes.load(Ordering::SeqCst) > 0
        })
        .await;
        // (off: its loop ends with it)
        assert_eq!(
            w.post("/api/plugin", json!({"id": "toy", "on": false})).1["ok"],
            json!(true)
        );
        until("the toy is gone", || w.get("/api/toy").0 == 404).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        let rested = passes.load(Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert_eq!(passes.load(Ordering::SeqCst), rested);
        // (on again, the deck long begun: the loop goes at once)
        assert_eq!(
            w.post("/api/plugin", json!({"id": "toy", "on": true})).1["ok"],
            json!(true)
        );
        until("the toy is back", || w.get("/api/toy").0 == 200).await;
        until("its loop goes again", || {
            passes.load(Ordering::SeqCst) > rested
        })
        .await;
        fiber.dispose().await;
        below.dispose().await;
    }));
}

/// Each plugin this part loads is told which built-in plugins are registered, each with the views of its page, its
/// actions and the `do` words they take (in its config: `builtins::registered`), so that one of them (the usage plugin)
/// may know the others' names without naming any. A view or a `do` that is not one word keeps the part from loading.
#[test]
fn each_plugin_loaded_is_told_the_built_ins_registered() {
    let w = world(json!({"port": 7788}));
    type Registered = Vec<builtins::Registered>;
    let told: Rc<RefCell<Option<Registered>>> = Rc::default();
    let t = told.clone();
    let teller = Builtin {
        id: "teller",
        routes: &[],
        actions: &[],
        files: &[],
        views: &[],
        dos: &[],
        plugin: Box::new(move || {
            let t = t.clone();
            plugin_fn("teller", Inject::default(), move |_, config| {
                *t.borrow_mut() = Some(builtins::registered(&config));
                Ok(())
            })
        }),
        off: None,
        ..toy(Rc::default())
    };
    let w = &w;
    let told = &told;
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&w.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        let fiber = root
            .plugin(
                &builtins::plugin(vec![toy(Rc::default()), teller]),
                Value::Null,
            )
            .unwrap();
        fiber.settled().await.unwrap();
        let r = |id: &str, views: &[&str], actions: &[&str], dos: &[&str]| builtins::Registered {
            id: id.into(),
            views: views.iter().map(|v| v.to_string()).collect(),
            actions: actions.iter().map(|v| v.to_string()).collect(),
            dos: dos.iter().map(|v| v.to_string()).collect(),
        };
        assert_eq!(
            told.borrow().clone(),
            Some(vec![
                r("toy", &["detail"], &["toy"], &["play"]),
                r("teller", &[], &[], &[]),
            ])
        );
        fiber.dispose().await;
        // (a view that is not one word)
        let bad = Builtin {
            views: &["a b"],
            ..toy(Rc::default())
        };
        let fiber = root
            .plugin(&builtins::plugin(vec![bad]), Value::Null)
            .unwrap();
        assert!(fiber.settled().await.is_err());
        fiber.dispose().await;
        // (a `do` that is not one word)
        let bad = Builtin {
            dos: &["play", "Play-It"],
            ..toy(Rc::default())
        };
        let fiber = root
            .plugin(&builtins::plugin(vec![bad]), Value::Null)
            .unwrap();
        assert!(fiber.settled().await.is_err());
        fiber.dispose().await;
        below.dispose().await;
    }));
    // (what a config holds that is no such list is passed over)
    assert!(builtins::registered(&Value::Null).is_empty());
    assert_eq!(
        builtins::registered(&json!({"builtins": [
            {"id": "ok", "views": ["v", "<b>", 7, "two words"], "actions": ["ok", "Ok"], "dos": ["go", "<b>", "a/b"]},
            {"id": "No Good", "views": []},
            {"id": "noviews"},
            "x",
        ]})),
        vec![builtins::Registered {
            id: "ok".into(),
            views: vec!["v".into()],
            actions: vec!["ok".into()],
            dos: vec!["go".into()],
        }]
    );
}
