//! The part as a plugin on the real kernel: loaded after the settings and the sign-in, it provides `pages`, passes on
//! the pages kept from the start (listening for them), and stops listening when it goes.
//!
//! Its own test binary: the settings, the sign-in and the note of the pages passed on are found by the environment
//! (`STURNUS_CONF`), which is pointed into a temporary folder before anything reads it. The tailnet is off in those
//! settings, so `tailscale` is never asked.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use sturnus_deck::api::{self, Pages};
use sturnus_deck::{pages, plugins};
use sturnus_kernel::{Inject, plugin_fn};

#[test]
fn the_part_loads_passes_on_what_was_kept_and_stops_when_it_goes() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = std::fs::canonicalize(tmp.path()).unwrap();
    let conf = dir.join("conf/config.json");
    std::fs::create_dir_all(conf.parent().unwrap()).unwrap();
    std::fs::write(&conf, json!({"port": 7788, "tailnet": false}).to_string()).unwrap();
    // (a page kept from before: passed on again from the start, by the same port)
    let q = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    std::fs::write(
        dir.join("conf/relays.json"),
        json!({"http://127.0.0.1:8790": {"q": q, "front": 0, "made": 5.0}}).to_string(),
    )
    .unwrap();
    // SAFETY: set before any thread of this test binary reads the environment; this binary has this one test.
    unsafe {
        std::env::set_var("HOME", dir.join("home"));
        std::env::set_var("STURNUS_CONF", &conf);
        std::env::set_var("STURNUS_CACHE", dir.join("cache"));
    }
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(sturnus_kernel::run(|root| async move {
        let mut fibers = Vec::new();
        // (the web side as far as this part needs it: what it knows of the tailnet, here that there is none)
        let web = plugin_fn("web", Inject::new([api::ACCESS]), |ctx, _| {
            let access = ctx.get::<sturnus_deck::access::Access>(api::ACCESS)?;
            let none: Arc<dyn sturnus_deck::tailnet::Tailnet> =
                Arc::new(sturnus_deck::tailnet::NoTailnet);
            ctx.provide(
                api::WEB,
                Arc::new(sturnus_deck::web::Web::new(
                    access,
                    none,
                    std::env::temp_dir(),
                )),
            )?;
            Ok(())
        });
        for p in [plugins::config(), plugins::access(), web, pages::plugin()] {
            let fiber = root.plugin(&p, Value::Null).unwrap();
            fiber.settled().await.unwrap();
            fibers.push(fiber);
        }
        let part = root.get::<Arc<dyn Pages>>(api::PAGES).unwrap();
        assert!(part.is_deck("http://localhost:7788/"));
        assert!(part.is_near("http://192.168.1.5/") && !part.is_near("http://192.0.2.8/"));
        // (the loop's first pass listens for what was kept)
        let mut listening = false;
        for _ in 0..100 {
            if std::net::TcpStream::connect(("127.0.0.1", q)).is_ok() {
                listening = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(listening, "the page kept was not passed on again");
        assert_eq!(
            Value::Object(
                part.web_way("http://127.0.0.1:8790/x", "http://127.0.0.1:7788")
                    .unwrap()
            ),
            json!({"through": format!("http://127.0.0.1:{q}/x"), "mine": true})
        );
        drop(part);
        // (it goes: nothing listens for the page any more, and the note of it stays)
        while let Some(fiber) = fibers.pop() {
            fiber.dispose().await;
        }
    }));
    let mut gone = false;
    for _ in 0..40 {
        if std::net::TcpStream::connect(("127.0.0.1", q)).is_err() {
            gone = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(gone, "it still listens after the part went");
    assert_eq!(pages::relays_read(&dir.join("conf/relays.json")).len(), 1);
}
