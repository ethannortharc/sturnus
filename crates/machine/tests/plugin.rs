//! The plugin through the deck's own tables: on without a word in the settings, its one address answered to who the
//! deck lets in, a session's processes told by what the deck's sessions say; switched off, nothing of it is there and
//! nothing is read any more.

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};
use sturnus_deck::access::Access;
use sturnus_deck::api;
use sturnus_deck::builtins::{self, Builtin};
use sturnus_deck::config::Config;
use sturnus_deck::web::{Req, Web};
use sturnus_kernel::{Inject, plugin_fn};
use sturnus_machine::sys::{Mem, Proc, Reading};
use sturnus_machine::{Machine, Parts, builtin, plugin};

#[test]
fn it_answers_while_it_is_on_and_reads_nothing_once_it_is_off() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = std::fs::canonicalize(tmp.path()).unwrap();
    for d in ["web", "state"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(dir.join("config.json"), "{}").unwrap();
    std::fs::write(dir.join("web/index.html"), "<title>Sturnus</title>").unwrap();
    std::fs::write(dir.join("web/login.html"), "<title>sign in</title>").unwrap();
    let web = Arc::new(Web::new(
        Arc::new(Access::open(&dir.join("state/access.json")).unwrap()),
        Arc::new(sturnus_deck::tailnet::NoTailnet),
        dir.join("web"),
    ));
    let config = Arc::new(Config::load_at(&dir.join("config.json")));
    let cookie = format!(
        "deck={}",
        web.access.login(&web.access.token(), "browser").0.unwrap()
    );
    let ask = |method: &str, path: &str, body: Value, signed: bool| -> (u16, Value) {
        let mut h = vec![
            ("X-Deck", "1"),
            ("X-Lang", "en"),
            ("Host", "127.0.0.1:7788"),
        ];
        if signed {
            h.push(("Cookie", cookie.as_str()));
        }
        let mut req = Req::new(method, path, "127.0.0.1", &h);
        if method == "POST" {
            req.body = body.to_string().into_bytes();
        }
        let a = web.handle(&req);
        (
            a.status,
            serde_json::from_slice(&a.body).unwrap_or(Value::Null),
        )
    };
    let get = |path: &str| ask("GET", path, Value::Null, true);
    // (a machine of the test's own, whose clock runs a thousand times as fast)
    let reads = Arc::new(AtomicUsize::new(0));
    let began = std::time::Instant::now();
    let machine = {
        let reads = reads.clone();
        Machine::new(
            Arc::new(move || began.elapsed().as_secs_f64() * 1000.0),
            Arc::new(move || {
                reads.fetch_add(1, Ordering::SeqCst);
                Reading {
                    mem: Mem {
                        total: 100,
                        used: 95,
                        ..Mem::default()
                    },
                    ..Reading::default()
                }
            }),
            Arc::new(|| {
                vec![Proc {
                    pid: 10,
                    parent: 1,
                    name: "claude".into(),
                    began: 1.0,
                    mem: 7,
                    cpu: 0,
                }]
            }),
            Arc::new(|| vec![("claude:a".into(), 10)]),
            2,
        )
    };
    let b: Builtin = {
        let machine = machine.clone();
        Builtin {
            plugin: Box::new(move || {
                plugin(Parts {
                    machine: Some(machine.clone()),
                    ..Parts::real()
                })
            }),
            ..builtin()
        }
    };
    assert!(b.actions.is_empty() && b.dos.is_empty() && b.usual_on);
    let below = {
        let (web, config) = (web.clone(), config.clone());
        plugin_fn("below", Inject::default(), move |ctx, _| {
            ctx.provide(api::WEB, web.clone())?;
            ctx.provide(api::CONFIG, config.clone())?;
            Ok(())
        }) as Rc<dyn sturnus_kernel::Plugin>
    };
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&below, Value::Null).unwrap();
        below.settled().await.unwrap();
        let fiber = root
            .plugin(&builtins::plugin(vec![b]), Value::Null)
            .unwrap();
        fiber.settled().await.unwrap();
        let until = async |code: u16| {
            for _ in 0..200 {
                if get("/api/machine").0 == code {
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            panic!("not {code} in time");
        };
        until(200).await;
        let (_, j) = get("/api/plugins");
        assert_eq!(
            (&j["plugins"][0]["id"], &j["plugins"][0]["on"]),
            (&json!("machine"), &json!(true))
        );
        for f in ["machine.js", "machine.css"] {
            assert_eq!(get(&format!("/plug/machine/{f}")).0, 200, "{f}");
        }
        let (_, j) = get("/api/machine");
        assert_eq!(
            (&j["mem"]["used"], &j["mem"]["level"]),
            (&json!(95), &json!(1))
        );
        assert!(j.get("who").is_none() && j.get("line").is_none());
        let (_, j) = get("/api/machine?who=1&line=1");
        assert_eq!(j["who"]["sessions"][0]["id"], json!("claude:a"));
        assert!(!j["line"]["points"].as_array().unwrap().is_empty());
        assert!(get("/api/machine?who=0").1.get("who").is_none());
        // (not to one the deck does not let in)
        assert_eq!(ask("GET", "/api/machine", Value::Null, false).0, 401);
        let (st, _) = ask(
            "POST",
            "/api/plugin",
            json!({"id": "machine", "on": false}),
            true,
        );
        assert_eq!(st, 200);
        until(404).await;
        assert_eq!(get("/plug/machine/machine.js").0, 404);
        let n = reads.load(Ordering::SeqCst);
        tokio::time::sleep(std::time::Duration::from_millis(120)).await;
        assert_eq!(reads.load(Ordering::SeqCst), n);
        fiber.dispose().await;
    }));
}

/// The deck's own sessions, as the plugin takes them: by their process, those with none left out.
#[test]
fn this_machine_s_home_is_read_where_no_machine_is_given() {
    let m = Machine::real(
        std::env::temp_dir(),
        Arc::new(|| 5.0),
        Arc::new(|| vec![("claude:me".into(), i64::from(std::process::id()))]),
    );
    let v = m.view(true, false);
    assert!(v["mem"]["used"].as_u64().unwrap() > 0 && v["disk"]["total"].as_u64().unwrap() > 0);
    assert_eq!(v["who"]["sessions"][0]["id"], json!("claude:me"));
    assert!(v["who"]["sessions"][0]["mem"].as_u64().unwrap() > 0);
}
