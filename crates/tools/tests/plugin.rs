//! The plugin through the deck's own tables: on without a word in the settings, its address answered to who the deck
//! lets in and to nobody else, whose a tool is set through it; switched off, nothing of it is there.

use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Value, json};
use sturnus_deck::access::Access;
use sturnus_deck::api;
use sturnus_deck::builtins::{self, Builtin};
use sturnus_deck::config::Config;
use sturnus_deck::web::{Req, Web};
use sturnus_kernel::{Inject, plugin_fn};
use sturnus_store::Book;
use sturnus_tools::list::Places;
use sturnus_tools::routes::{Parts, builtin, plugin};

#[test]
fn it_answers_while_it_is_on_to_who_is_let_in() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = std::fs::canonicalize(tmp.path()).unwrap();
    for d in ["web", "state", ".claude/skills/hand"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join(".claude/skills/hand/SKILL.md"),
        "---\ndescription: By hand.\n---\n",
    )
    .unwrap();
    std::fs::write(dir.join("config.json"), "{}").unwrap();
    std::fs::write(dir.join("web/index.html"), "<title>Sturnus</title>").unwrap();
    std::fs::write(dir.join("web/login.html"), "<title>sign in</title>").unwrap();
    let web = Arc::new(Web::new(
        Arc::new(Access::open(&dir.join("state/access.json")).unwrap()),
        Arc::new(sturnus_deck::tailnet::NoTailnet),
        dir.join("web"),
    ));
    let config = Arc::new(Config::load_at(&dir.join("config.json")));
    let book = Arc::new(Book::new(Some(&dir.join("sessions.db"))).unwrap());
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
    let post = |path: &str, body: Value| ask("POST", path, body, true);
    let places = Places {
        home: dir.to_path_buf(),
        claude: dir.join(".claude"),
        notes: dir.join(".claude.json"),
        codex: dir.join(".codex"),
        agents: dir.join(".agents"),
    };
    let b = Builtin {
        plugin: Box::new(move || {
            plugin(Parts {
                clock: Arc::new(|| 1000.0),
                places: places.clone(),
            })
        }),
        ..builtin()
    };
    assert!(b.dos.is_empty() && b.usual_on);
    let below = {
        let (web, config, book) = (web.clone(), config.clone(), book.clone());
        plugin_fn("below", Inject::default(), move |ctx, _| {
            ctx.provide(api::WEB, web.clone())?;
            ctx.provide(api::CONFIG, config.clone())?;
            ctx.provide(api::STORE, book.clone())?;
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
                if get("/api/tools").0 == code {
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            panic!("not {code} in time");
        };
        until(200).await;
        for f in ["tools.js", "tools.css"] {
            assert_eq!(get(&format!("/plug/tools/{f}")).0, 200, "{f}");
        }
        let (_, j) = get("/api/tools");
        assert_eq!(
            (&j["tools"][0]["id"], &j["tools"][0]["own"]),
            (&json!("skill:hand"), &json!(true))
        );
        assert_eq!(
            get("/api/tools?id=skill%3Ahand").1["tool"]["text"],
            json!("By hand.")
        );
        // (one that is not there: answered, and with a word on it, so that the page lets go of what it has)
        let (st, j) = get("/api/tools?id=skill%3A..%2F..");
        assert_eq!(
            (st, &j["ok"], j.get("tool")),
            (200, &json!(true), Some(&Value::Null)),
            "{j}"
        );
        let (st, j) = post("/api/tools", json!({"id": "skill:hand", "own": false}));
        assert_eq!((st, &j["ok"]), (200, &json!(true)), "{j}");
        assert_eq!(get("/api/tools").1["tools"][0]["own"], json!(false));
        for wrong in [
            json!({"id": "skill:none", "own": true}),
            json!({"id": "skill:hand"}),
            json!({"own": 1}),
        ] {
            assert_eq!(post("/api/tools", wrong).1["ok"], json!(false));
        }
        // (not to one the deck does not let in)
        for (method, path) in [
            ("GET", "/api/tools"),
            ("GET", "/api/tools?id=skill%3Ahand"),
            ("POST", "/api/tools"),
        ] {
            let (st, j) = ask(
                method,
                path,
                json!({"id": "skill:hand", "own": true}),
                false,
            );
            assert_eq!(
                (st, j.get("tools").is_none()),
                (401, true),
                "{method} {path}"
            );
        }
        assert_eq!(get("/api/tools").1["tools"][0]["own"], json!(false));
        assert_eq!(
            post("/api/plugin", json!({"id": "tools", "on": false})).0,
            200
        );
        until(404).await;
        assert_eq!(get("/plug/tools/tools.js").0, 404);
        fiber.dispose().await;
    }));
}
