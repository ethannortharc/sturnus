//! The part as a plugin on the real kernel: loaded after the settings and the sign-in, it provides `pages`, passes on
//! the pages kept from the start (listening for them), and stops listening when it goes.
//!
//! Its own test binary: the settings, the sign-in and the note of the pages passed on are found by the environment
//! (`STURNUS_CONF`), which is pointed into a temporary folder before anything reads it. The tailnet is off in those
//! settings; where the web side is the real one, on top of it, `tailscale` is a stand-in of the test's own
//! (`STURNUS_TAILSCALE`), and the machine's own is never asked.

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
    // (a stand-in for `tailscale`: this machine on a tailnet of the test's own, by a name and an address of the
    // documentation's that are never dialled; every time it is run is written down)
    let asked = dir.join("tailscale-asked");
    let ts = dir.join("tailscale");
    std::fs::write(
        &ts,
        format!(
            "#!/bin/sh\necho \"$*\" >> '{}'\necho '{}'\n",
            asked.display(),
            json!({"Self": {"DNSName": "box.example-net.ts.net.", "UserID": 1, "TailscaleIPs": ["192.0.2.9"]},
                   "User": {"1": {"LoginName": "me@example.invalid"}}})
        ),
    )
    .unwrap();
    std::fs::set_permissions(&ts, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    // SAFETY: set before any thread of this test binary reads the environment; this binary has this one test.
    unsafe {
        std::env::set_var("HOME", dir.join("home"));
        std::env::set_var("STURNUS_CONF", &conf);
        std::env::set_var("STURNUS_CACHE", dir.join("cache"));
        std::env::set_var("STURNUS_TAILSCALE", &ts);
        // (not a deck to try things on, whatever the one who runs the tests has set: each case below says)
        std::env::remove_var("STURNUS_DRY");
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
    // the tailnet as the web side has it: the part reads the tailnet it is given, and the web side gives it none when
    // the setting is off and `https` too, though a Tailscale is there to ask (`is_deck`, `is_near` and the proxy's
    // `deck_origins` read it; the Python's read the tailnet whatever the setting said); with the setting off and
    // `https` on, this machine's name, and no address of the tailnet; the same in a deck to try things on, nothing.
    // Asked of the real web side, with the setting off, off with `https`, the same in a deck to try things on, and on:
    // what a tailnet name is to the part, the tailnet's addresses, and whether the stand-in was asked at all
    std::fs::remove_file(dir.join("conf/relays.json")).unwrap(); // (nothing kept: no address of the tailnet is dialled)
    let mut seen = Vec::new();
    for (on, https, dry) in [
        (false, false, false),
        (false, true, false),
        (false, true, true),
        (true, false, false),
    ] {
        let _ = std::fs::remove_file(&asked);
        // SAFETY: the runtime of the case before has been shut down, and nothing of this test runs beside it
        unsafe {
            if dry {
                std::env::set_var("STURNUS_DRY", "1");
            } else {
                std::env::remove_var("STURNUS_DRY");
            }
        }
        let port = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        std::fs::write(
            &conf,
            json!({"host": "127.0.0.1", "port": port, "tailnet": on, "https": https}).to_string(),
        )
        .unwrap();
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let got = rt.block_on(sturnus_kernel::run(|root| async move {
            let mut fibers = Vec::new();
            for p in [
                plugins::config(),
                plugins::access(),
                plugins::web(),
                pages::plugin(),
            ] {
                let fiber = root.plugin(&p, Value::Null).unwrap();
                fiber.settled().await.unwrap();
                fibers.push(fiber);
            }
            let web = root.get::<sturnus_deck::web::Web>(api::WEB).unwrap();
            let part = root.get::<Arc<dyn Pages>>(api::PAGES).unwrap();
            let got = (
                web.tailnet.this().0,
                web.tailnet.ips(),
                part.is_deck(&format!("http://box.example-net.ts.net:{port}/")),
                part.is_deck(&format!("http://box:{port}/")),
                part.is_near("http://box.example-net.ts.net/"),
            );
            drop((web, part));
            while let Some(fiber) = fibers.pop() {
                fiber.dispose().await;
            }
            got
        }));
        rt.shutdown_timeout(Duration::from_secs(2));
        seen.push((
            (on, https, dry),
            got,
            std::fs::read_to_string(&asked).unwrap_or_default(),
        ));
    }
    let named = Some("box.example-net.ts.net".to_string());
    let none: Vec<String> = Vec::new();
    assert_eq!(
        seen[0],
        (
            (false, false, false),
            (None, none.clone(), false, false, false),
            String::new()
        )
    );
    assert_eq!(
        seen[2],
        (
            (false, true, true),
            (None, none.clone(), false, false, false),
            String::new()
        )
    );
    let asked_of = |i: usize| {
        let s: &(_, _, String) = &seen[i];
        (s.0, s.1.clone(), s.2.starts_with("status --json"))
    };
    assert_eq!(
        asked_of(1),
        (
            (false, true, false),
            (named.clone(), none, true, true, true),
            true
        )
    );
    assert_eq!(
        asked_of(3),
        (
            (true, false, false),
            (named, vec!["192.0.2.9".to_string()], true, true, true),
            true
        )
    );
}
