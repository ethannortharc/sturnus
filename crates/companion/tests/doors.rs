//! Who may read and set the companion's window, through the deck's own tables: only a browser signed in (a phone's key
//! is let in by the gate and not here; this machine with no sign-in is not let in at all). What is pasted is judged
//! before anything is kept, an address at the deck's own name is refused, a key never stands beside an address it was
//! not given for, and neither is in the settings, in an answer but the page's own, or in a line the person is shown. It
//! begins off; switched off it has no route, no action and no page.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Value, json};
use sturnus_companion::{self as companion, WINDOW, routes::DOS};
use sturnus_deck::access::Access;
use sturnus_deck::api;
use sturnus_deck::builtins;
use sturnus_deck::config::Config;
use sturnus_deck::web::{Answer, Req, Web};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_publish::secrets::Secrets;

/// A key of the test's own making, written in parts.
const MADE_UP: &str = concat!("reg_", "zq", "madeup", "7Hc2", "9xQe");
const OTHER: &str = concat!("reg_", "zq", "madeup", "other", "4mTw");
const HOME: &str = "https://pet.example.com";

fn line(home: &str, key: &str) -> String {
    format!("<script src=\"{home}/s/embed.js\" data-key=\"{key}\" defer></script>")
}

static SERIAL: Mutex<()> = Mutex::new(());

/// The world of one test: settings, secrets and the web's tables of its own.
struct W {
    dir: PathBuf,
    web: Arc<Web>,
    config: Arc<Config>,
    cookie: String,
    notes: Arc<Mutex<Vec<String>>>,
    was: Option<std::ffi::OsString>,
    _tmp: tempfile::TempDir,
    _one: MutexGuard<'static, ()>,
}

impl Drop for W {
    fn drop(&mut self) {
        // SAFETY: every test of this binary holds `SERIAL` while it runs.
        unsafe {
            match self.was.take() {
                Some(v) => std::env::set_var("STURNUS_CONF", v),
                None => std::env::remove_var("STURNUS_CONF"),
            }
        }
    }
}

impl W {
    fn new() -> W {
        let one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let dir = std::fs::canonicalize(tmp.path()).unwrap();
        for d in ["conf", "web", "state"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        let conf = dir.join("conf/config.json");
        let was = std::env::var_os("STURNUS_CONF");
        // SAFETY: as in `drop`.
        unsafe { std::env::set_var("STURNUS_CONF", &conf) };
        assert!(sturnus_publish::secrets::folder().starts_with(&dir));
        std::fs::write(&conf, "{\"plugins\": {\"news\": {\"on\": false}}}").unwrap();
        std::fs::write(dir.join("web/index.html"), "<title>Sturnus</title>").unwrap();
        std::fs::write(dir.join("web/login.html"), "<title>sign in</title>").unwrap();
        let web = Arc::new(Web::new(
            Arc::new(Access::open(&dir.join("state/access.json")).unwrap()),
            Arc::new(sturnus_deck::tailnet::NoTailnet),
            dir.join("web"),
        ));
        let notes: Arc<Mutex<Vec<String>>> = Arc::default();
        let n = notes.clone();
        web.set_note(Arc::new(move |t, _| n.lock().unwrap().push(t.to_string())));
        let cookie = format!(
            "deck={}",
            web.access.login(&web.access.token(), "browser").0.unwrap()
        );
        W {
            config: Arc::new(Config::load_at(&conf)),
            dir,
            web,
            cookie,
            notes,
            was,
            _tmp: tmp,
            _one: one,
        }
    }

    /// What the plugin stands on, as a plugin.
    fn below(&self) -> Rc<dyn Plugin> {
        let (web, config) = (self.web.clone(), self.config.clone());
        plugin_fn("below", Inject::default(), move |ctx, _| {
            ctx.provide(api::WEB, web.clone())?;
            ctx.provide(api::CONFIG, config.clone())?;
            Ok(())
        })
    }

    fn ask(&self, method: &str, path: &str, body: &Value, heads: &[(&str, &str)]) -> Answer {
        let mut h = vec![("X-Deck", "1"), ("X-Lang", "en")];
        if !heads.iter().any(|(k, _)| *k == "Host") {
            h.push(("Host", "127.0.0.1:7788"));
        }
        h.extend_from_slice(heads);
        let mut req = Req::new(method, path, "127.0.0.1", &h);
        if method == "POST" {
            req.body = body.to_string().into_bytes();
        }
        self.web.handle(&req)
    }

    fn get(&self, path: &str, heads: &[(&str, &str)]) -> (u16, Value) {
        let a = self.ask("GET", path, &Value::Null, heads);
        (
            a.status,
            serde_json::from_slice(&a.body).unwrap_or(Value::Null),
        )
    }

    fn post(&self, body: Value, heads: &[(&str, &str)]) -> (u16, Value) {
        let a = self.ask("POST", "/api/companion", &body, heads);
        (
            a.status,
            serde_json::from_slice(&a.body).unwrap_or(Value::Null),
        )
    }

    fn conf(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.dir.join("conf/config.json")).unwrap()).unwrap()
    }

    fn secret(&self) -> Option<String> {
        Secrets::files(sturnus_publish::secrets::folder()).peek(WINDOW)
    }
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}

/// `test`, given W with the plugin loaded over it.
fn loaded(w: &W, test: impl FnOnce(&W)) {
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&w.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        let fiber = root
            .plugin(&companion::plugin(companion::Parts::real()), Value::Null)
            .unwrap();
        fiber.settled().await.unwrap();
        test(w);
        fiber.dispose().await;
        below.dispose().await;
    }));
}

#[test]
fn only_a_signed_in_browser_reads_or_sets_it() {
    let w = W::new();
    let code = w.web.access.pair_code().unwrap();
    let phone = w.web.access.pair(&code, "test phone", "本机").0.unwrap();
    loaded(&w, |w| {
        let signed = [("Cookie", w.cookie.as_str())];
        let none = json!({"ok": true, "home": "", "key": ""});
        assert_eq!(w.get("/api/companion", &signed), (200, none.clone()));
        let (st, j) = w.post(json!({"do": "set", "line": line(HOME, MADE_UP)}), &signed);
        assert_eq!((st, &j["ok"]), (200, &json!(true)), "{j}");
        let set = json!({"ok": true, "home": HOME, "key": MADE_UP});
        assert_eq!(w.get("/api/companion", &signed), (200, set.clone()));
        // (what was done is answered with what stands, so that the page need not ask again)
        assert_eq!((&j["home"], &j["key"]), (&set["home"], &set["key"]));
        // (never kept by a cache on the way)
        let a = w.ask("GET", "/api/companion", &Value::Null, &signed);
        assert_eq!(a.header("Cache-Control"), Some("no-store"));
        // (a phone's key, let in by the gate; this machine with no sign-in)
        let bearer = format!("Bearer {phone}");
        let key = [("Authorization", bearer.as_str())];
        let (st, j) = w.get("/api/companion", &key);
        assert_eq!((st, j), (403, json!({"ok": false, "msg": "forbidden"})));
        assert_eq!(w.get("/api/companion", &[]).0, 401);
        let before = w.conf();
        for body in [
            json!({"do": "set", "line": line("https://elsewhere.example.com", OTHER)}),
            json!({"do": "drop"}),
        ] {
            let (st, j) = w.post(body.clone(), &key);
            assert_eq!((st, &j["ok"]), (200, &json!(false)), "{body}: {j}");
            assert_eq!(w.post(body, &[]).0, 401);
        }
        assert_eq!(w.conf(), before);
        assert_eq!(w.get("/api/companion", &signed), (200, set));
        // (neither is in the settings; both are one secret)
        assert_eq!(before, json!({"plugins": {"news": {"on": false}}}));
        assert_eq!(w.secret(), Some(format!("{HOME}/s/window#key={MADE_UP}")));
        // (taken away)
        let (_, j) = w.post(json!({"do": "drop"}), &signed);
        assert_eq!(j["ok"], json!(true), "{j}");
        assert_eq!((&j["home"], &j["key"]), (&json!(""), &json!("")));
        assert_eq!(w.get("/api/companion", &signed), (200, none));
        assert_eq!((w.conf(), w.secret()), (before, None));
        let notes = w.notes.lock().unwrap().join("\n");
        assert!(
            !notes.contains(MADE_UP) && !notes.contains(OTHER),
            "{notes}"
        );
    });
}

#[test]
fn what_is_pasted_is_judged_before_anything_is_kept() {
    let w = W::new();
    loaded(&w, |w| {
        let signed = [("Cookie", w.cookie.as_str())];
        let set = |line: String, heads: &[(&str, &str)]| {
            let (_, j) = w.post(json!({"do": "set", "line": line}), heads);
            (
                j["ok"] == json!(true),
                j["msg"].as_str().unwrap_or("").to_string(),
            )
        };
        assert!(set(line(HOME, MADE_UP), &signed).0);
        let kept = (w.conf(), w.secret());
        for (bad, why) in [
            (String::new(), "Not recognised"),
            (line("http://pet.example.com", OTHER), "by https"),
            (line("https://127.0.0.1:7788", OTHER), "by https"),
            (line(HOME, "no key at all"), "Not recognised"),
        ] {
            let (ok, msg) = set(bad.clone(), &signed);
            assert!(!ok && msg.contains(why), "{bad}: {msg}");
        }
        let (_, j) = w.post(json!({"do": "set", "line": 7}), &signed);
        assert_eq!(j["ok"], json!(false));
        let (_, j) = w.post(json!({"do": "turn"}), &signed);
        assert_eq!(
            j,
            json!({"ok": false, "msg": "Unknown action"}),
            "a word the action does not take"
        );
        // (at the deck's own name, whatever the port: the ports of one host share their cookies)
        for host in [
            "deck.example.com:7443",
            "deck.example.com",
            "DECK.example.com.:443",
        ] {
            let at = [("Cookie", w.cookie.as_str()), ("Host", host)];
            for home in ["https://deck.example.com", "https://deck.example.com:8443"] {
                let a = w.ask(
                    "POST",
                    "/api/companion",
                    &json!({"do": "set", "line": line(home, OTHER)}),
                    &at,
                );
                let said = String::from_utf8_lossy(&a.body).into_owned();
                assert!(
                    !said.contains("\"ok\": true") && !said.contains("\"ok\":true"),
                    "{host} {home}: {said}"
                );
            }
        }
        assert_eq!((w.conf(), w.secret()), kept);
    });
}

/// Another address comes with its own key, written as one: at no moment is a key beside an address it was not given for,
/// and where the new one cannot be written the old one stands, whole.
#[test]
fn another_takes_its_place_whole_or_not_at_all() {
    let w = W::new();
    loaded(&w, |w| {
        let signed = [("Cookie", w.cookie.as_str())];
        let set = |home: &str, key: &str| {
            w.post(json!({"do": "set", "line": line(home, key)}), &signed)
                .1
        };
        let first = json!({"ok": true, "home": HOME, "key": MADE_UP});
        assert_eq!(set(HOME, MADE_UP)["ok"], json!(true));
        // (nothing can be written beside it: the name the new one is written under first is taken by a folder)
        let part = w.dir.join(format!("conf/secrets/.{WINDOW}.part"));
        std::fs::create_dir(&part).unwrap();
        let said = set("https://other.example.com:8443", OTHER);
        assert_eq!(said["ok"], json!(false), "{said}");
        assert!(said["msg"].as_str().unwrap().contains("could not be kept"));
        assert!(!said.to_string().contains(OTHER));
        assert_eq!(w.get("/api/companion", &signed).1, first);
        std::fs::remove_dir(&part).unwrap();
        // (it can again; what was done is answered with what stands)
        let said = set("https://other.example.com:8443", OTHER);
        let second = json!({"ok": true, "home": "https://other.example.com:8443", "key": OTHER});
        assert_eq!(w.get("/api/companion", &signed).1, second);
        assert_eq!(
            (&said["home"], &said["key"]),
            (&second["home"], &second["key"])
        );
        // (what is kept is read as what was pasted is: a file written by hand is one only where that would be)
        let file = w.dir.join("conf/secrets").join(WINDOW);
        for kept in [
            format!("http://pet.example.com/s/window#key={MADE_UP}"),
            format!("https://localhost/s/window#key={MADE_UP}"),
            HOME.to_string(),
        ] {
            std::fs::write(&file, &kept).unwrap();
            assert_eq!(
                w.get("/api/companion", &signed).1,
                json!({"ok": true, "home": "", "key": ""}),
                "{kept}"
            );
        }
        // (what cannot be read is said to be so, and not that there is none)
        std::fs::remove_file(&file).unwrap();
        std::os::unix::fs::symlink(w.dir.join("elsewhere"), &file).unwrap();
        let (st, j) = w.get("/api/companion", &signed);
        assert_eq!((st, &j["ok"]), (500, &json!(false)), "{j}");
        std::fs::remove_file(&file).unwrap();
    });
}

/// While one takes the other's place over and over, whoever asks is given the one or the other, each with its own key.
#[test]
fn whoever_asks_meanwhile_is_given_one_or_the_other() {
    let w = W::new();
    loaded(&w, |w| {
        let secrets = || Secrets::files(sturnus_publish::secrets::folder());
        let one = |home: &str, key: &str| {
            let p = companion::pasted(&line(home, key)).ok().unwrap();
            (p.window(), json!({"ok": true, "home": home, "key": key}))
        };
        let (a, b) = (
            one(HOME, MADE_UP),
            one("https://other.example.com:8443", OTHER),
        );
        secrets().set(WINDOW, &a.0, 1.0).unwrap();
        std::thread::scope(|s| {
            // (two windows' at one time)
            let writes = |v: String| {
                move || {
                    for _ in 0..40 {
                        Secrets::files(sturnus_publish::secrets::folder())
                            .set(WINDOW, &v, 1.0)
                            .unwrap();
                    }
                }
            };
            let (one, two) = (s.spawn(writes(a.0.clone())), s.spawn(writes(b.0.clone())));
            let signed = [("Cookie", w.cookie.as_str())];
            let mut asked = 0;
            while !(one.is_finished() && two.is_finished()) {
                let j = w.get("/api/companion", &signed).1;
                assert!(j == a.1 || j == b.1, "{j}");
                asked += 1;
            }
            assert!(asked > 3, "asked {asked} times");
        });
    });
}

#[test]
fn it_begins_off_and_off_there_is_nothing_of_it() {
    let w = W::new();
    let b = companion::builtin();
    assert_eq!((b.id, b.usual_on), ("companion", false));
    assert!(!b.on_in(&w.config));
    // (the words it says it takes: written here once more, for the constant is what it is made from)
    assert_eq!((b.dos, DOS), (&["set", "drop"][..], &["set", "drop"][..]));
    assert!(b.blurb.is_empty() && b.help.is_empty());
    let w = &w;
    rt().block_on(sturnus_kernel::run(|root| async move {
        let below = root.plugin(&w.below(), Value::Null).unwrap();
        below.settled().await.unwrap();
        let fiber = root
            .plugin(&builtins::plugin(vec![companion::builtin()]), Value::Null)
            .unwrap();
        fiber.settled().await.unwrap();
        let signed = [("Cookie", w.cookie.as_str())];
        let turn = |on: bool| {
            let a = w.ask(
                "POST",
                "/api/plugin",
                &json!({"id": "companion", "on": on}),
                &signed,
            );
            assert_eq!(a.status, 200);
        };
        let until = async |code: u16| {
            for _ in 0..200 {
                if w.get("/api/companion", &signed).0 == code {
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            panic!("not {code} in time");
        };
        let js = "/plug/companion/companion.js";
        until(404).await;
        assert_eq!(w.ask("GET", js, &Value::Null, &signed).status, 404);
        turn(true);
        until(200).await;
        assert_eq!(w.ask("GET", js, &Value::Null, &signed).status, 200);
        w.post(json!({"do": "set", "line": line(HOME, MADE_UP)}), &signed);
        turn(false);
        until(404).await;
        assert_eq!(w.ask("GET", js, &Value::Null, &signed).status, 404);
        // (nor does it do anything: what was set stands)
        let kept = w.secret();
        for body in [
            json!({"do": "drop"}),
            json!({"do": "set", "line": line("https://other.example.com", OTHER)}),
        ] {
            let (_, j) = w.post(body, &signed);
            assert_eq!(j, json!({"ok": false, "msg": "Unknown action companion"}));
        }
        assert!(kept.is_some() && w.secret() == kept);
        // (on again: whose window it was is still known)
        turn(true);
        until(200).await;
        assert_eq!(w.get("/api/companion", &signed).1["home"], json!(HOME));
        fiber.dispose().await;
        below.dispose().await;
    }));
}

/// No key and no address of the test's stands anywhere under DIR but in the secrets' own folder.
#[test]
fn the_key_is_kept_among_the_secrets_alone() {
    fn files(at: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(at).unwrap().flatten() {
            if e.path().is_dir() {
                files(&e.path(), out);
            } else {
                out.push(e.path());
            }
        }
    }
    let w = W::new();
    loaded(&w, |w| {
        let signed = [("Cookie", w.cookie.as_str())];
        w.post(json!({"do": "set", "line": line(HOME, MADE_UP)}), &signed);
        let (mut all, mut with) = (Vec::new(), Vec::new());
        files(&w.dir, &mut all);
        for f in all {
            if String::from_utf8_lossy(&std::fs::read(&f).unwrap()).contains(MADE_UP) {
                with.push(f);
            }
        }
        assert_eq!(with, [w.dir.join("conf/secrets").join(WINDOW)]);
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&with[0]).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    });
}
