//! The plugin as the deck loads it (`sturnus_deck::builtins`): on unless the settings say otherwise, its route and its
//! page's files while it is on, its loop reading and telling; switched off, no loop, no route, no file; on again, as
//! it was, with what was told remembered.

mod w;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use sturnus_deck::builtins;
use sturnus_overlap::{Parts, builtin_with, store};
use w::{KEY, W, rt, until, write};

#[test]
fn off_is_no_loop_no_route_and_no_file_and_on_again_tells_nobody_twice() {
    let w = W::new();
    let r = w.repo("demo", &[("f", "f\n")]);
    let (a, b) = (w.worktree(&r, "a", "feat-a"), w.worktree(&r, "b", "feat-b"));
    w.commit(&a, &[("f", "a\n")]);
    write(&b, "f", "b\n");
    w.session("claude:a", "sa", &a);
    w.session("claude:b", "sb", &b);
    let passes = Arc::new(AtomicUsize::new(0));
    let parts = {
        let (clock, look, passes) = (w.clock_fn(), w.shown.clone(), passes.clone());
        move || Parts {
            clock: clock.clone(),
            rest: 0.05,
            every: 0.0,
            git: "git".into(),
            look: Some(look.clone()),
            passes: passes.clone(),
        }
    };
    let w = &w;
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&w.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        // (the deck's part for built-in plugins, with this one alone: on, as the settings say nothing)
        let fiber = root
            .plugin(&builtins::plugin(vec![builtin_with(parts)]), Value::Null)
            .unwrap();
        fiber.settled().await.unwrap();
        let (code, j) = w.get("/api/plugins");
        assert_eq!(code, 200);
        let me = &j["plugins"][0];
        assert_eq!(me["id"], json!("overlap"));
        assert_eq!(me["on"], json!(true));
        assert_eq!(me["scripts"], json!(["/plug/overlap/overlap.js"]));
        assert_eq!(me["styles"], json!(["/plug/overlap/overlap.css"]));
        assert_eq!(w.get("/plug/overlap/overlap.js").0, 200);
        // (the loop reads and tells: one note each, and the page is given the pair)
        until("the two told", || {
            w.mails("sa").len() == 1 && w.mails("sb").len() == 1
        })
        .await;
        until("the pair on the page", || {
            w.get("/api/overlap").1["repos"][KEY][0]["files"] == json!(["f"])
        })
        .await;
        // (passes go on, reading again each time, and tell nobody twice)
        let n = passes.load(Ordering::SeqCst);
        until("more passes", || passes.load(Ordering::SeqCst) > n + 3).await;
        assert_eq!((w.mails("sa").len(), w.mails("sb").len()), (1, 1));
        // ---------- off ----------
        let (code, j) = w.post("/api/plugin", json!({"id": "overlap", "on": false}));
        assert_eq!((code, &j["ok"]), (200, &json!(true)));
        until("unloaded", || w.get("/api/overlap").0 == 404).await;
        assert_eq!(w.get("/plug/overlap/overlap.js").0, 404);
        assert_eq!(w.get("/plug/overlap/overlap.css").0, 404);
        let (_, j) = w.get("/api/plugins");
        assert_eq!(j["plugins"][0]["on"], json!(false));
        assert_eq!(j["plugins"][0]["scripts"], json!([]));
        assert_eq!(j["plugins"][0]["styles"], json!([]));
        assert!(w.web.besides().iter().all(|b| b.id != "overlap"));
        // (no loop: a pass under way may finish, none begins after it)
        tokio::time::sleep(Duration::from_millis(200)).await;
        let stopped = passes.load(Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert_eq!(passes.load(Ordering::SeqCst), stopped, "passes went on");
        // (the settings keep the switch)
        let saved: Value =
            serde_json::from_str(&std::fs::read_to_string(w.dir.join("conf/config.json")).unwrap())
                .unwrap();
        assert_eq!(saved["plugins"]["overlap"]["on"], json!(false));
        // ---------- on again ----------
        w.post("/api/plugin", json!({"id": "overlap", "on": true}));
        until("loaded again", || w.get("/api/overlap").0 == 200).await;
        until("the pair on the page again", || {
            w.get("/api/overlap").1["repos"][KEY][0]["files"] == json!(["f"])
        })
        .await;
        assert_eq!((w.mails("sa").len(), w.mails("sb").len()), (1, 1));
        assert_eq!(store::all(&w.book).unwrap().len(), 1);
        fiber.dispose().await;
        below.dispose().await;
    }));
}

#[test]
fn off_in_the_settings_is_never_loaded() {
    let w = W::new();
    std::fs::write(
        w.dir.join("conf/config.json"),
        json!({"plugins": {"overlap": {"on": false}}}).to_string(),
    )
    .unwrap();
    let w = W {
        config: Arc::new(sturnus_deck::config::Config::load_at(
            &w.dir.join("conf/config.json"),
        )),
        ..w
    };
    let passes = Arc::new(AtomicUsize::new(0));
    let parts = {
        let (clock, look, passes) = (w.clock_fn(), w.shown.clone(), passes.clone());
        move || Parts {
            clock: clock.clone(),
            rest: 0.05,
            every: 0.0,
            git: "git".into(),
            look: Some(look.clone()),
            passes: passes.clone(),
        }
    };
    let w = &w;
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&w.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        let fiber = root
            .plugin(&builtins::plugin(vec![builtin_with(parts)]), Value::Null)
            .unwrap();
        fiber.settled().await.unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(passes.load(Ordering::SeqCst), 0);
        assert_eq!(w.get("/api/overlap").0, 404);
        assert_eq!(w.get("/plug/overlap/overlap.js").0, 404);
        let (_, j) = w.get("/api/plugins");
        assert_eq!(j["plugins"][0]["on"], json!(false));
        fiber.dispose().await;
        below.dispose().await;
    }));
}
