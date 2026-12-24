//! The bot's part (brief 22): the Python's `BotLooksFirst` (tests/test_app.py 1211) that are about the look-ups and
//! the bot's reading, ported and run with this part real (its look-ups, its jobs, its shelf) inside the real matters'
//! part; the shelf by itself; and the part as a plugin on the real kernel, its two routes asked through the web side
//! by a job's token alone. (`test_a_reading_names_a_matter_only_by_its_id_and_keeps_a_note` is about the record's
//! `judge_read` alone: it is in `tests/matters.rs`.)
//!
//! The agent is a script the test gives (the Python's `Scripted` runner, given the deck's tools as functions): no
//! agent is started, no model asked, no address reached but the shelf's own servers on 127.0.0.1.

mod p22;

use std::sync::{Arc, Mutex};

use regex::Regex;
use serde_json::{Value, json};
use sturnus_base::py;
use sturnus_matters::Matters;

use p22::serial;
use p22::stand::{Deck, get, lock, obj, r};

/// The Python's `BotLooksFirst.setUp`: a game and a workbench, each a repository with a README and a package.json, a
/// page built in the game's `dist`, a file outside both, and a link to it in the game's `dist`; the bot set to an
/// agent that plays its part by a script; the summary model one that may read (and judges once: an idea).
struct Looks {
    d: Deck,
    game: String,
    bench: String,
    gid: String,
    bid: String,
}

fn looks(tag: &str) -> Looks {
    let d = Deck::new(
        tag,
        json!({"models": {"bot": {"source": "scripted"}, "summary": {"source": "claude"}, "assist": {"source": "pi"}}}),
    );
    let (game, bench) = (d.at("touhu"), d.at("game-workbench"));
    for (repo, readme) in [
        (
            &game,
            "# 一壶千年（工作标题）\n\n![shot](a.png)\n\n投壶：把箭投进壶里。HTML + Three.js 的网页游戏。\n\n## 怎么玩\n",
        ),
        (
            &bench,
            "# Game workbench\n\nA place to try games and publish them. Runs at http://localhost:5180 when started.\n",
        ),
    ] {
        std::fs::create_dir_all(format!("{repo}/dist")).unwrap();
        std::fs::write(format!("{repo}/README.md"), readme).unwrap();
        std::fs::write(format!("{repo}/package.json"), r#"{"name": "x"}"#).unwrap();
    }
    std::fs::write(
        format!("{game}/dist/index.html"),
        "<!doctype html><title>一壶千年</title><canvas></canvas>",
    )
    .unwrap();
    std::fs::write(d.at("secret.txt"), "not to be served").unwrap();
    std::os::unix::fs::symlink(d.at("secret.txt"), format!("{game}/dist/leak.txt")).unwrap();
    let gid = d.repo_matter(&game, "touhu", 1);
    let bid = d.repo_matter(&bench, "game-workbench", 2);
    d.model.set(|_, _| Ok(r#"{"kind": "idea"}"#.into()));
    Looks {
        d,
        game,
        bench,
        gid,
        bid,
    }
}

#[test]
fn test_the_game_is_found_by_its_working_title_and_its_built_page_opens_in_a_card() {
    let _one = serial();
    let t = looks("bot1");
    let seen: Arc<Mutex<Vec<Value>>> = Arc::default();
    let (s, gid) = (seen.clone(), t.gid.clone());
    t.d.machine.script(move |job, call| {
        let mut s = lock(&s);
        s.push(json!(job.tools.iter().map(|x| x.name.clone()).collect::<Vec<_>>()));
        s.push(json!(call("matters", json!({}))));
        s.push(json!(call("pages", json!({"id": gid}))));
        Ok(format!(
            "Looked.\n{}",
            json!({"kind": "show", "card": "product", "matter": gid, "url": "file:dist/index.html", "why": "一壶千年就是 touhu",
                   "note": "touhu 打包好的页面，在桌面的卡片里打开了"})
        ))
    });
    let got =
        t.d.act(json!({"do": "tell", "text": "在控制台打开新做的一壶千年的游戏"}));
    let v = r(&got);
    assert!(got.0, "{v}");
    let seen = lock(&seen).clone();
    assert_eq!(
        seen[0],
        json!([
            "matters",
            "matter",
            "pages",
            "sessions",
            "search",
            "remembered"
        ])
    );
    let matters = seen[1].as_str().unwrap();
    let line = matters
        .lines()
        .find(|l| l.starts_with(&t.gid))
        .unwrap()
        .to_string();
    // (what it is, from its README: the name the person used)
    assert!(
        line.contains("一壶千年（工作标题）: 投壶：把箭投进壶里。"),
        "{line}"
    );
    // (a matter not at work is there too)
    assert!(line.contains("quiet"), "{line}");
    assert!(seen[2].as_str().unwrap().contains("- file:dist/index.html"));
    assert_eq!(
        (&v["kind"], &v["card"], &v["matter"], &v["note"]),
        (
            &json!("show"),
            &json!("product"),
            &json!(t.gid),
            &json!("touhu 打包好的页面，在桌面的卡片里打开了")
        )
    );
    let product = t.d.m.product(&t.gid).unwrap().unwrap();
    let page = product["pages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == v["page"])
        .unwrap()
        .clone();
    assert_eq!(page["by"], "bot");
    let url = page["url"].as_str().unwrap();
    assert!(
        Regex::new(r"^http://127\.0\.0\.1:\d+/index\.html$")
            .unwrap()
            .is_match(url),
        "{url}"
    );
    let port: i64 = url
        .split(':')
        .nth(2)
        .unwrap()
        .split('/')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let (code, body) = get(port, "/index.html", None);
    assert_eq!(code, 200);
    assert!(String::from_utf8_lossy(&body).contains("一壶千年"));
    // (what it looked at, kept with the words it read)
    let a = t.d.m.asks(0.0, Some("show"), 100).unwrap()[0].clone();
    assert_eq!(
        a["looked"],
        json!({"steps": [{"tool": "matters", "arg": ""}, {"tool": "pages", "arg": "touhu"}], "note": "touhu 打包好的页面，在桌面的卡片里打开了"})
    );
    // (no judging once: the bot read it)
    assert!(t.d.model.roles().is_empty());
    // (the page served: by this machine's own name for it, nothing out of its folder, no list of its files)
    assert_eq!(get(port, "/index.html", None).0, 200);
    assert_eq!(get(port, "/index.html", Some("rebound.example:80")).0, 403);
    assert_eq!(get(port, "/leak.txt", None).0, 404);
    assert_eq!(get(port, "/../secret.txt", None).0, 404);
    assert_eq!(get(port, "/%2e%2e/secret.txt", None).0, 404);
    std::fs::create_dir_all(format!("{}/dist/assets", t.game)).unwrap();
    assert_eq!(get(port, "/assets/", None).0, 404);
    // (served on the same port again after a restart)
    t.d.bot.shelf.stop();
    let again = sturnus_deck::bot::Shelf::new(t.d.book.clone());
    again.restore().unwrap();
    let dist = py::realpath(&format!("{}/dist", t.game));
    assert_eq!(
        again.on().iter().find(|(r, _)| *r == dist).map(|(_, p)| *p),
        Some(port)
    );
    again.close();
}

#[test]
fn test_an_address_it_was_not_given_is_not_taken() {
    let _one = serial();
    let t = looks("bot2");
    for url in [
        "http://evil.example/",
        "file:../secret.txt",
        "file:dist/leak.txt",
    ] {
        let gid = t.gid.clone();
        t.d.machine.script(move |_, call| {
            call("pages", json!({"id": gid}));
            Ok(json!({"kind": "show", "card": "product", "matter": gid, "url": url}).to_string())
        });
        let got = t.d.act(json!({"do": "tell", "text": "打开一壶千年"}));
        let v = r(&got);
        assert!(got.0, "{url}");
        assert_eq!(
            (&v["card"], &v["matter"], &v["page"]),
            (&json!("product"), &json!(t.gid), &json!("")),
            "{url}"
        );
        assert_eq!(
            t.d.m.product(&t.gid).unwrap().unwrap()["pages"],
            json!([]),
            "{url}"
        );
    }
}

#[test]
fn test_when_the_agent_fails_it_is_judged_once_as_before() {
    let _one = serial();
    let t = looks("bot3");
    t.d.machine
        .script(|_, _| Err(py::raise("RuntimeError", "Not logged in")));
    let got = t.d.act(json!({"do": "tell", "text": "maybe a dark mode"}));
    assert!(got.0);
    assert_eq!(t.d.model.roles(), ["summary"]);
    let notes = lock(&t.d.sessions.notes).clone();
    assert!(notes[0].0.contains("Not logged in"), "{notes:?}");
    assert!(!notes[0].1);
}

#[test]
fn test_where_a_product_can_be_seen_is_found_with_no_model() {
    let _one = serial();
    let t = looks("bot4");
    let m = &t.d.machine;
    *lock(&m.listening) = vec![(5180, 4242), (5999, 4343)];
    *lock(&m.cwd) = [(4242, t.bench.clone()), (4343, t.d.at(""))].into();
    *lock(&m.args) = [4242, 4343]
        .map(|pid| (pid, vec!["node".to_string(), "server/index.ts".to_string()]))
        .into();
    let set = |answer: Option<Value>| {
        let mut p = lock(&m.probe);
        p.clear();
        if let Some(a) = answer {
            p.insert("http://127.0.0.1:5180/".into(), obj(a));
        }
    };
    let found = |mid: &str| {
        Value::from(
            t.d.bot
                .found_pages(mid)
                .unwrap()
                .into_iter()
                .map(Value::Object)
                .collect::<Vec<_>>(),
        )
    };
    // (a server of the folder that will not be shown inside a card is said to be so; one with nothing at its top, or
    // down, is not listed)
    set(Some(json!({"ok": false, "why": "framing", "status": 200})));
    assert_eq!(
        found(&t.bid),
        json!([{"url": "http://127.0.0.1:5180/", "what": "node server/index.ts", "kind": "running", "bar": "framing"}])
    );
    set(Some(json!({"ok": true, "why": "", "status": 404})));
    assert_eq!(found(&t.bid), json!([]));
    set(Some(json!({"ok": false, "why": "down"})));
    assert_eq!(found(&t.bid), json!([]));
    set(None);
    assert_eq!(
        found(&t.gid),
        json!([{"url": "file:dist/index.html", "what": "1 KB", "kind": "built"}])
    );
    // (a game built into one file named after itself, with no index beside it: that page)
    let dist = format!("{}/dist", t.game);
    std::fs::rename(
        format!("{dist}/index.html"),
        format!("{dist}/一壶千年.html"),
    )
    .unwrap();
    std::fs::remove_file(format!("{dist}/leak.txt")).unwrap();
    assert_eq!(
        found(&t.gid),
        json!([{"url": "file:dist/一壶千年.html", "what": "1 KB", "kind": "built"}])
    );
    let got =
        t.d.act(json!({"do": "product_take", "id": t.gid, "url": "file:dist/一壶千年.html"}));
    assert!(got.0, "{}", r(&got));
    let named = t.d.m.product(&t.gid).unwrap().unwrap()["pages"][0].clone();
    let url = named["url"].as_str().unwrap();
    let port: i64 = url
        .split(':')
        .nth(2)
        .unwrap()
        .split('/')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let path = &url[url.find(&format!(":{port}")).unwrap() + format!(":{port}").len()..];
    let (code, body) = get(port, path, None);
    assert_eq!(code, 200, "{url}");
    assert!(String::from_utf8_lossy(&body).contains("一壶千年"));
    // (taken away again: the rest of the test starts with none)
    assert!(
        t.d.m
            .product_set(&t.gid, &json!(""), &named["name"], None, "", None, false)
            .unwrap()
    );
    std::fs::rename(
        format!("{dist}/一壶千年.html"),
        format!("{dist}/index.html"),
    )
    .unwrap();
    let got =
        t.d.act(json!({"do": "product_take", "id": t.gid, "url": "file:dist/leak.txt"}));
    assert!(!got.0);
    let got =
        t.d.act(json!({"do": "product_take", "id": t.gid, "url": "file:dist/index.html"}));
    assert!(got.0, "{}", r(&got));
    let by: Vec<Value> = t.d.m.product(&t.gid).unwrap().unwrap()["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["by"].clone())
        .collect();
    assert_eq!(by, [json!("bot")]);
    let text = t.d.bot.look_pages(&obj(json!({"id": t.bid}))).unwrap();
    assert!(
        text.contains("- http://127.0.0.1:5180/ · node server/index.ts · answers"),
        "{text}"
    );
    assert!(
        text.contains("- http://localhost:5180 · in README.md · something listens there now"),
        "{text}"
    );
}

// ---------- what the Python's tests do not hold ----------

/// WORDS with the seconds they say something took as none: how many there are is the machine's (a busy one takes more).
fn no_time(words: &str) -> String {
    let secs = regex::Regex::new(r"\d+\.\d (秒|s)").unwrap();
    secs.replace(words, "0.0 $1").into_owned()
}

/// The tools a job is given are the deck's own, each answered here, and nothing more: a job for `models_test` has
/// `matters` alone; a tool of another name is refused, and a call past the job's most.
#[test]
fn a_job_has_the_tools_it_was_given_and_no_more_calls_than_it_may_make() {
    let _one = serial();
    let t = looks("bot5");
    let said: Arc<Mutex<Vec<String>>> = Arc::default();
    let s = said.clone();
    t.d.machine.script(move |_, call| {
        let mut s = lock(&s);
        s.push(call("pages", json!({"id": "x"})));
        s.push(call("matters", json!({})));
        s.push(call("matters", json!({})));
        s.push(call("matters", json!({})));
        Ok("2".into())
    });
    let got =
        t.d.bot
            .models_test(&obj(
                json!({"role": "bot", "source": "claude", "model": "haiku"}),
            ))
            .unwrap();
    let said = lock(&said).clone();
    assert_eq!(said[0], "no tool 'pages' here");
    assert!(said[1].starts_with("id | name | folder | how it stands"));
    assert_eq!(said[3], "no more calls: answer with what you have");
    let told = p22::stand::said(&got);
    assert_eq!(
        (&told[0], no_time(told[1].as_str().unwrap()).as_str()),
        (&json!(true), "调通了（0.0 秒，用了 2 次工具）：2")
    );
    let job = lock(&t.d.machine.jobs)[0].clone();
    assert_eq!(
        (
            &job["source"],
            &job["model"],
            &job["steps"],
            &job["timeout"],
            &job["here"]
        ),
        (
            &json!("claude"),
            &json!("haiku"),
            &json!(2),
            &json!(90.0),
            &json!(["/made/up/sturnus", "agent-mcp"])
        )
    );
    assert_eq!(job["tools"].as_array().unwrap().len(), 1);
    assert_eq!(job["tools"][0]["name"], "matters");
}

/// What a matter's look-up says when it has no folder, and a matter that is none: as the Python writes them.
#[test]
fn a_matter_with_no_folder_and_one_that_is_none_are_said_so() {
    let _one = serial();
    let t = looks("bot6");
    let hand = t.d.m.add("Moving house", None).unwrap().unwrap();
    let b = &t.d.bot;
    assert_eq!(
        b.look_pages(&obj(json!({"id": hand}))).unwrap(),
        "Pages kept for it: (none)\n(it has no folder: nothing else to look in)"
    );
    assert_eq!(
        b.look_pages(&obj(json!({"id": "m-none"}))).unwrap(),
        "no matter 'm-none': take an id from `matters`"
    );
    assert_eq!(
        b.look_matter(&obj(json!({}))).unwrap(),
        "no matter None: take an id from `matters`"
    );
    assert_eq!(
        b.look_search(&obj(json!({"terms": ["x", " y "]}))).unwrap(),
        "give one to four phrases"
    );
    assert_eq!(
        b.look_sessions(&obj(json!({}))),
        "name | agent | state | folder | what it is doing\n(none)"
    );
    let _ = Matters::mid("repo", "/x");
}

// ---------- the shelf by itself ----------

/// The first port of a folder's own run of them: `SHELF_BASE + int(sha1(root)[:6], 16) % SHELF_SPAN`.
fn first_port(root: &str) -> i64 {
    use sha1::{Digest, Sha1};
    let hex: String = Sha1::digest(root.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    sturnus_deck::bot::SHELF_BASE
        + i64::from_str_radix(&hex[..6], 16).unwrap() % sturnus_deck::bot::SHELF_SPAN
}

fn listened(port: i64) -> bool {
    std::net::TcpStream::connect(("127.0.0.1", port as u16)).is_ok()
}

#[test]
fn the_shelf_serves_a_folder_on_a_port_of_its_own_and_the_same_one_after_a_restart() {
    use sturnus_deck::bot::Shelf;
    let _one = serial();
    let (_tmp, dir) = p22::root("shelf");
    let at = |p: &str| dir.join(p).to_string_lossy().into_owned();
    for (f, text) in [
        ("a/dist/index.html", "<title>a</title>"),
        ("a/dist/sub/index.html", "<title>sub</title>"),
        ("a/dist/app.js", "let x = 1;"),
        ("b/dist/page.html", "<title>b</title>"),
        ("secret.txt", "not to be served"),
    ] {
        std::fs::create_dir_all(dir.join(f).parent().unwrap()).unwrap();
        std::fs::write(dir.join(f), text).unwrap();
    }
    std::os::unix::fs::symlink(at("secret.txt"), at("a/dist/leak.txt")).unwrap();
    let book = Arc::new(sturnus_store::Book::new(Some(&dir.join("sessions.db"))).unwrap());
    let shelf = Shelf::new(book.clone());
    let (a, b) = (py::realpath(&at("a/dist")), py::realpath(&at("b/dist")));
    let pa = shelf.serve(&at("a/dist")).unwrap().unwrap();
    let pb = shelf.serve(&at("b/dist")).unwrap().unwrap();
    // (two folders, two ports, each of its own run; one folder asked again: the same)
    assert_ne!(pa, pb);
    for (root, p) in [(&a, pa), (&b, pb)] {
        let span = sturnus_deck::bot::SHELF_SPAN;
        let off = (p - first_port(root)).rem_euclid(span);
        assert!(off < 8, "{root}: {p} is far into its run ({off})");
    }
    assert_eq!(
        shelf.serve(&format!("{}/", at("a/dist"))).unwrap(),
        Some(pa)
    );
    assert_eq!(shelf.serve(&at("nothing")).unwrap(), None);
    // (what it serves, and what it does not)
    let (code, body) = get(pa, "/index.html", None);
    assert_eq!((code, body), (200, b"<title>a</title>".to_vec()));
    assert_eq!(get(pa, "/", None).0, 200);
    assert_eq!(get(pa, "/app.js?v=1#x", None).0, 200);
    assert_eq!(
        get(pa, "/index.html", Some(&format!("localhost:{pa}"))).0,
        200
    );
    assert_eq!(get(pa, "/index.html", Some("evil.example")).0, 403);
    assert_eq!(get(pa, "/leak.txt", None).0, 404);
    assert_eq!(get(pa, "/../secret.txt", None).0, 404);
    assert_eq!(get(pa, "/nothing.html", None).0, 404);
    let raw = String::from_utf8(p22::stand::ask_raw(
        pa,
        &format!("GET /sub HTTP/1.1\r\nHost: 127.0.0.1:{pa}\r\n\r\n"),
    ))
    .unwrap();
    assert!(
        raw.starts_with("HTTP/1.0 301 Moved Permanently\r\n"),
        "{raw}"
    );
    assert!(raw.contains("\r\nLocation: /sub/\r\n"), "{raw}");
    let raw = String::from_utf8(p22::stand::ask_raw(
        pa,
        &format!("POST /index.html HTTP/1.1\r\nHost: 127.0.0.1:{pa}\r\n\r\n"),
    ))
    .unwrap();
    assert!(
        raw.starts_with("HTTP/1.0 501 Unsupported method ('POST')\r\n"),
        "{raw}"
    );
    // (kept in the record)
    let kept: Value = serde_json::from_str(&book.meta("shelf", None).unwrap().unwrap()).unwrap();
    assert_eq!(kept, json!({a.clone(): pa, b.clone(): pb}));
    // (stopped: nothing listens; made anew on the same record: the same ports again)
    shelf.stop();
    assert!(!listened(pa) && !listened(pb));
    let again = Shelf::new(book.clone());
    again.restore().unwrap();
    assert_eq!(again.on(), vec![(a.clone(), pa), (b.clone(), pb)]);
    assert_eq!(get(pb, "/page.html", None).0, 200);
    // (closed with its part: nothing served, and nothing served again)
    again.close();
    assert!(!listened(pa) && !listened(pb));
    assert_eq!(again.serve(&a).unwrap(), None);
    // (its port taken by another process: the next of its run; another folder's kept port is not taken)
    let held = std::net::TcpListener::bind(("127.0.0.1", pa as u16)).unwrap();
    let third = Shelf::new(book.clone());
    let pa2 = third.serve(&a).unwrap().unwrap();
    assert_ne!(pa2, pa);
    assert_eq!(get(pa2, "/index.html", None).0, 200);
    let kept: Value = serde_json::from_str(&book.meta("shelf", None).unwrap().unwrap()).unwrap();
    assert_eq!(kept, json!({a.clone(): pa2, b.clone(): pb}));
    third.close();
    drop(held);
    let fresh = Arc::new(sturnus_store::Book::new(Some(&dir.join("other.db"))).unwrap());
    let theirs = first_port(&b);
    fresh
        .meta("shelf", Some(&json!({"/made/up/gone": theirs}).to_string()))
        .unwrap();
    let fourth = Shelf::new(fresh.clone());
    let pb2 = fourth.serve(&b).unwrap().unwrap();
    assert_ne!(pb2, theirs);
    let kept: Value = serde_json::from_str(&fresh.meta("shelf", None).unwrap().unwrap()).unwrap();
    assert_eq!(kept, json!({"/made/up/gone": theirs, b.clone(): pb2}));
    fourth.close();
}

// ---------- the part as a plugin ----------

#[test]
fn the_plugin_lets_a_job_s_agent_reach_its_tools_and_goes_with_its_routes_and_its_shelf() {
    use sturnus_deck::access::Access;
    use sturnus_deck::api;
    use sturnus_deck::bot::{Parts, plugin};
    use sturnus_deck::config::Config;
    use sturnus_deck::tailnet::NoTailnet;
    use sturnus_deck::web::{Answer, Req, Web};
    use sturnus_kernel::{Inject, plugin_fn};

    let _one = serial();
    let t = looks("plugin");
    let mut env = p22::EnvGuard::new();
    env.set("STURNUS_CONF", t.d.at("conf/config.json"));
    let page = t.d.dir.join("web");
    std::fs::create_dir_all(&page).unwrap();
    std::fs::write(page.join("login.html"), "<title>sign in</title>").unwrap();
    let web = Arc::new(Web::new(
        Arc::new(Access::open(&t.d.dir.join("access.json")).unwrap()),
        Arc::new(NoTailnet),
        page,
    ));
    let cookie = format!(
        "deck={}",
        web.access.login(&web.access.token(), "browser").0.unwrap()
    );
    // (a folder served before the part loads: served again as it loads)
    let dist = py::realpath(&format!("{}/dist", t.game));
    let before = first_port(&dist);
    t.d.book
        .meta("shelf", Some(&json!({dist.clone(): before}).to_string()))
        .unwrap();
    // (the agent: a job held open while the test asks with its token, then its answer)
    let (tok_tx, tok_rx) = std::sync::mpsc::channel::<String>();
    let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
    let (tok_tx, go_rx) = (Mutex::new(tok_tx), Mutex::new(go_rx));
    let mut world = t.d.machine.world();
    world.run = Arc::new(move |_source, job, runs, _deck, _here, _cwd, _env| {
        let tok = runs.open(job)?;
        lock(&tok_tx).send(tok.clone()).unwrap();
        lock(&go_rx).recv().unwrap();
        Ok(("2".into(), runs.close(&tok)))
    });
    let looked = Arc::new(p22::stand::Looked {
        record: t.d.m.clone(),
        live: Mutex::default(),
        tasks: Mutex::default(),
        remembered: sturnus_matters::Remembered::new(Some(&t.d.at("none")), Some(&t.d.at("none"))),
        clock: Arc::default(),
    });
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .unwrap();
    rt.block_on(sturnus_kernel::run(|root| async move {
        let ask = |path: &str, body: Value, h: &[(&str, &str)], peer: &str| -> Answer {
            let mut hs = vec![("Host", "127.0.0.1:7788"), ("X-Deck", "1")];
            hs.extend_from_slice(h);
            let mut req = Req::new("POST", path, peer, &hs);
            req.body = body.to_string().into_bytes();
            web.handle(&req)
        };
        let json_of = |a: &Answer| serde_json::from_slice::<Value>(&a.body).unwrap_or(Value::Null);
        let (cfg, book, model, sessions, web_) = (
            t.d.cfg.clone(),
            t.d.book.clone(),
            t.d.model.clone(),
            t.d.sessions.clone(),
            web.clone(),
        );
        let looked_ = looked.clone();
        let below = plugin_fn("below", Inject::default(), move |ctx, _| {
            ctx.provide(api::CONFIG, cfg.clone() as Arc<Config>)?;
            ctx.provide(api::STORE, book.clone())?;
            ctx.provide(api::WEB, web_.clone())?;
            ctx.provide(api::MODELS, Arc::new(model.clone() as Arc<dyn api::Model>))?;
            ctx.provide(api::SESSIONS, Arc::new(sessions.clone() as Arc<dyn api::Sessions>))?;
            ctx.provide(
                api::SUMMARIES,
                Arc::new(Arc::new(p22::stand::Summaries) as Arc<dyn api::Summaries>),
            )?;
            ctx.provide(api::MATTERS, Arc::new(looked_.clone() as Arc<dyn api::Matters>))?;
            Ok(())
        });
        root.plugin(&below, Value::Null).unwrap().settled().await.unwrap();
        let part = plugin(Parts {
            world,
            here: vec!["/made/up/sturnus".into(), "agent-mcp".into()],
        });
        let fiber = root.plugin(&part, Value::Null).unwrap();
        fiber.settled().await.unwrap();
        let bot = root.get::<Arc<dyn api::Bot>>(api::BOT).unwrap();
        // (the shelf restored as the part loads)
        let mut up = false;
        for _ in 0..100 {
            if listened(before) {
                up = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
        }
        assert!(up, "the shelf was not restored as the part loaded");

        // (no job, or a token that is none: refused, as by a phone's key or the page's sign-in)
        for path in ["/api/agent/tools", "/api/agent/call"] {
            assert_eq!(ask(path, json!({}), &[], "127.0.0.1").status, 403);
            assert_eq!(ask(path, json!({}), &[("X-Sturnus-Agent", "not-a-job")], "127.0.0.1").status, 403);
            assert_eq!(ask(path, json!({}), &[("Cookie", &cookie)], "127.0.0.1").status, 403);
        }
        // (a job under way: the action asked on a thread of its own, held open by the agent while the test asks)
        let w = web.clone();
        let c = cookie.clone();
        let job = std::thread::spawn(move || {
            let mut req = Req::new(
                "POST",
                "/api/models_test",
                "127.0.0.1",
                &[("Host", "127.0.0.1:7788"), ("X-Deck", "1"), ("Cookie", &c), ("X-Lang", "en")],
            );
            req.body = json!({"role": "bot", "source": "claude", "model": "haiku"}).to_string().into_bytes();
            serde_json::from_slice::<Value>(&w.handle(&req).body).unwrap()
        });
        let tok = tok_rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap();
        let by_tok = [("X-Sturnus-Agent", tok.as_str())];
        let a = ask("/api/agent/tools", json!({}), &by_tok, "127.0.0.1");
        assert_eq!(a.status, 200);
        let tools = json_of(&a);
        assert_eq!(tools["ok"], true);
        assert_eq!(tools["tools"].as_array().unwrap().len(), 1);
        assert_eq!(tools["tools"][0]["name"], "matters");
        assert_eq!(tools["tools"][0]["inputSchema"], json!({"type": "object", "properties": {}, "additionalProperties": false}));
        let a = ask("/api/agent/call", json!({"name": "matters", "args": {}}), &by_tok, "127.0.0.1");
        let said = json_of(&a);
        assert_eq!(said["ok"], true);
        assert!(said["text"].as_str().unwrap().starts_with("id | name | folder | how it stands | last moved | what it is | web pages kept\n"));
        assert!(said["text"].as_str().unwrap().contains(&t.gid));
        assert_eq!(
            json_of(&ask("/api/agent/call", json!({"name": "pages", "args": {"id": t.gid}}), &by_tok, "127.0.0.1")),
            json!({"ok": false, "text": "no tool 'pages' here"})
        );
        // (the job's token from another machine, or for another path: refused)
        assert_eq!(ask("/api/agent/tools", json!({}), &by_tok, "192.0.2.7").status, 403);
        assert_eq!(ask("/api/matter", json!({"do": "add", "title": "x"}), &by_tok, "127.0.0.1").status, 401);
        go_tx.send(()).unwrap();
        let answer = job.join().unwrap();
        let words = no_time(answer["msg"].as_str().unwrap());
        assert_eq!((&answer["ok"], words.as_str()), (&json!(true), "Works (0.0 s, 1 tool call(s)): 2"));
        // (the job over: its token is none)
        assert_eq!(ask("/api/agent/tools", json!({}), &by_tok, "127.0.0.1").status, 403);
        // (the action for a role done without tools: the model asked once)
        t.d.model.set(|_, _| Ok(" 好的 ".into()));
        let a = ask(
            "/api/models_test",
            json!({"role": "summary", "source": "api", "url": "http://127.0.0.1:9/v1", "model": "m", "key": "k-1"}),
            &[("Cookie", &cookie)],
            "127.0.0.1",
        );
        let answer = json_of(&a);
        let words = no_time(answer["msg"].as_str().unwrap());
        assert_eq!((&answer["ok"], words.as_str()), (&json!(true), "调通了（0.0 秒）：好的"));
        let asked = lock(&t.d.model.asked).last().cloned().unwrap();
        assert_eq!((asked.0.as_str(), asked.1.as_str(), asked.3.as_deref()), ("summary", "只回复两个字：好的", Some("k-1")));
        assert_eq!(asked.2, Some(obj(json!({"source": "api", "model": "m", "url": "http://127.0.0.1:9/v1"}))));
        let a = ask("/api/models_test", json!({"role": "nonsense"}), &[("Cookie", &cookie)], "127.0.0.1");
        assert_eq!(json_of(&a), json!({"ok": false, "msg": "不认识的模型用途"}));
        // (a page built in a folder, served for a card through the part)
        let other = py::realpath(&format!("{}/dist", t.bench));
        std::fs::write(format!("{other}/index.html"), "<title>bench</title>").unwrap();
        let name = bot.product_found(&t.bid, "file:dist/index.html").unwrap().unwrap();
        assert_eq!(name, "打包的页面（dist/index.html）");
        let url = t.d.m.product(&t.bid).unwrap().unwrap()["pages"][0]["url"].as_str().unwrap().to_string();
        let port: i64 = url.split(':').nth(2).unwrap().split('/').next().unwrap().parse().unwrap();
        assert!(listened(port));

        // (the part goes: its routes, its action and every folder it served with it)
        fiber.dispose().await;
        assert!(!root.has(api::BOT));
        assert_eq!(ask("/api/agent/tools", json!({}), &[("Cookie", &cookie)], "127.0.0.1").status, 403);
        assert_eq!(
            json_of(&ask("/api/models_test", json!({}), &[("Cookie", &cookie)], "127.0.0.1")),
            json!({"ok": false, "msg": "不认识的操作 models_test"})
        );
        assert!(!listened(port) && !listened(before));
    }));
}

/// Loaded quietly (`sturnus check`): the part is there to be asked, and no folder is served (no port is bound).
#[test]
fn a_part_loaded_quietly_serves_no_folder() {
    use sturnus_deck::access::Access;
    use sturnus_deck::api;
    use sturnus_deck::bot::{Parts, plugin};
    use sturnus_deck::config::Config;
    use sturnus_deck::tailnet::NoTailnet;
    use sturnus_deck::web::Web;
    use sturnus_kernel::{Inject, plugin_fn};

    let _one = serial();
    let t = looks("quiet");
    let dist = py::realpath(&format!("{}/dist", t.game));
    let before = first_port(&dist);
    t.d.book
        .meta("shelf", Some(&json!({dist.clone(): before}).to_string()))
        .unwrap();
    let web = Arc::new(Web::new(
        Arc::new(Access::open(&t.d.dir.join("access.json")).unwrap()),
        Arc::new(NoTailnet),
        t.d.dir.join("web"),
    ));
    let looked = Arc::new(p22::stand::Looked {
        record: t.d.m.clone(),
        live: Mutex::default(),
        tasks: Mutex::default(),
        remembered: sturnus_matters::Remembered::new(Some(&t.d.at("none")), Some(&t.d.at("none"))),
        clock: Arc::default(),
    });
    let world = t.d.machine.world();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .unwrap();
    rt.block_on(sturnus_kernel::run(|root| async move {
        let (cfg, book, model, sessions) = (
            t.d.cfg.clone(),
            t.d.book.clone(),
            t.d.model.clone(),
            t.d.sessions.clone(),
        );
        let below = plugin_fn("below", Inject::default(), move |ctx, _| {
            ctx.provide(api::CONFIG, cfg.clone() as Arc<Config>)?;
            ctx.provide(api::STORE, book.clone())?;
            ctx.provide(api::WEB, web.clone())?;
            ctx.provide(api::MODELS, Arc::new(model.clone() as Arc<dyn api::Model>))?;
            ctx.provide(
                api::SESSIONS,
                Arc::new(sessions.clone() as Arc<dyn api::Sessions>),
            )?;
            ctx.provide(
                api::SUMMARIES,
                Arc::new(Arc::new(p22::stand::Summaries) as Arc<dyn api::Summaries>),
            )?;
            ctx.provide(
                api::MATTERS,
                Arc::new(looked.clone() as Arc<dyn api::Matters>),
            )?;
            Ok(())
        });
        root.plugin(&below, Value::Null)
            .unwrap()
            .settled()
            .await
            .unwrap();
        let part = plugin(Parts {
            world,
            here: vec![],
        });
        let fiber = root.plugin(&part, sturnus_deck::part::quietly()).unwrap();
        fiber.settled().await.unwrap();
        assert!(root.has(api::BOT));
        tokio::time::sleep(std::time::Duration::from_millis(600)).await;
        assert!(!listened(before), "a part loaded quietly served a folder");
        fiber.dispose().await;
    }));
}

// ---------- fixed in 0.45.1 (faults the port had kept from the Python) ----------

/// A number among the terms the bot searched for made `steps_said` raise TypeError: the bot's whole reading was lost,
/// and the words were judged once instead. Each term is read as its text.
#[test]
fn fixed_a_number_among_the_terms_searched_for_is_read_as_its_text() {
    let _one = serial();
    let t = looks("fix-terms");
    let said =
        t.d.bot
            .steps_said(&[
                json!({"tool": "search", "args": {"terms": ["page load", 7, 2.5]}}),
                json!({"tool": "search", "args": {"terms": [1, 2]}}),
                json!({"tool": "search", "args": {"terms": 7}}),
            ])
            .unwrap();
    assert_eq!(
        Value::from(said.into_iter().map(Value::Object).collect::<Vec<_>>()),
        json!([
            {"tool": "search", "arg": "page load · 7 · 2.5"},
            {"tool": "search", "arg": "1 · 2"},
            {"tool": "search", "arg": "7"}
        ])
    );
    // (and the reading the agent gave stands: it is not judged once instead)
    let gid = t.gid.clone();
    t.d.machine.script(move |_, call| {
        call("search", json!({"terms": ["touhu", 2026]}));
        Ok(json!({"kind": "show", "card": "board", "matter": gid, "why": "its board"}).to_string())
    });
    let got =
        t.d.act(json!({"do": "tell", "text": "how does touhu stand"}));
    let v = r(&got);
    assert!(got.0, "{v}");
    assert_eq!((&v["kind"], &v["card"]), (&json!("show"), &json!("board")));
    assert!(t.d.model.roles().is_empty(), "{:?}", t.d.model.roles());
    assert!(lock(&t.d.sessions.notes).is_empty());
    let a = t.d.m.asks(0.0, Some("show"), 100).unwrap()[0].clone();
    assert_eq!(
        a["looked"]["steps"],
        json!([{"tool": "search", "arg": "touhu · 2026"}])
    );
}

/// A page was held to its project's folder by the text of the path: `/x/game` took a page that resolves under
/// `/x/game-other` (a build folder that is a link to the other's), and `found_pages` listed it, though it is not
/// served. It is held by the path's parts.
#[test]
fn fixed_a_page_built_in_a_folder_whose_name_begins_alike_is_not_the_project_s() {
    let _one = serial();
    let (_tmp, dir) = p22::root("fix-built");
    let at = |p: &str| dir.join(p).to_string_lossy().into_owned();
    for f in ["game-other/dist/index.html", "game/public/index.html"] {
        std::fs::create_dir_all(dir.join(f).parent().unwrap()).unwrap();
        std::fs::write(dir.join(f), "<title>x</title>").unwrap();
    }
    std::fs::create_dir_all(at("game")).unwrap();
    std::os::unix::fs::symlink(at("game-other/dist"), at("game/dist")).unwrap();
    assert_eq!(
        sturnus_deck::bot::built_pages(&at("game")),
        vec![("public/index.html".to_string(), 16)]
    );
    // (a page in the folder itself, and one in a folder of its own that is a link inside it, are still its own)
    std::fs::create_dir_all(at("game/web")).unwrap();
    std::fs::write(at("game/web/index.html"), "<title>w</title>").unwrap();
    std::os::unix::fs::symlink(at("game/web"), at("game/site")).unwrap();
    std::fs::write(at("game/index.html"), "<title>i</title>").unwrap();
    assert_eq!(
        sturnus_deck::bot::built_pages(&at("game")),
        vec![
            ("site/index.html".to_string(), 16),
            ("public/index.html".to_string(), 16),
            ("index.html".to_string(), 16)
        ]
    );
}

/// `found_pages` asked which servers run from the folder twice, so what listens on this machine was read twice (and
/// once more for each address the files name). It is read once.
#[test]
fn fixed_what_listens_is_read_once_when_the_pages_of_a_product_are_found() {
    let _one = serial();
    let t = looks("fix-listen");
    let m = &t.d.machine;
    *lock(&m.listening) = vec![(5180, 4242), (6001, 4343)];
    *lock(&m.cwd) = [(4242, t.bench.clone()), (4343, t.d.at(""))].into();
    *lock(&m.args) = [4242, 4343]
        .map(|pid| (pid, vec!["node".to_string(), "server.js".to_string()]))
        .into();
    std::fs::write(
        format!("{}/README.md", t.bench),
        "# Game workbench\n\nRuns at http://localhost:5180 and its API at http://127.0.0.1:6001/x.\n",
    )
    .unwrap();
    *lock(&m.listened) = 0;
    let found: Vec<Value> =
        t.d.bot
            .found_pages(&t.bid)
            .unwrap()
            .into_iter()
            .map(Value::Object)
            .collect();
    assert_eq!(
        Value::from(found),
        json!([
            {"url": "http://127.0.0.1:5180/", "what": "node server.js", "kind": "running"},
            {"url": "http://127.0.0.1:6001/x", "what": "README.md", "kind": "named"}
        ])
    );
    assert_eq!(*lock(&m.listened), 1);
}

/// The shelf had no time limit: a connection that never sent its request held a thread until the deck ended. One
/// that says nothing for as long as the deck's own listener lets a connection wait for a request is closed, with
/// nothing said (as a Python handler with a time limit closes it).
#[test]
fn fixed_a_connection_to_the_shelf_that_says_nothing_is_closed_in_the_deck_s_time() {
    use std::io::{Read, Write};
    use std::time::{Duration, Instant};
    use sturnus_deck::bot::Shelf;
    let _one = serial();
    let (_tmp, dir) = p22::root("fix-wait");
    std::fs::create_dir_all(dir.join("site")).unwrap();
    std::fs::write(dir.join("site/index.html"), "<title>a</title>").unwrap();
    let book = Arc::new(sturnus_store::Book::new(Some(&dir.join("sessions.db"))).unwrap());
    // (the deck's own limits, by default)
    let deck = sturnus_deck::web::listen::Waits::default();
    let shelf = Shelf::new(book.clone());
    assert_eq!(
        (shelf.waits.next, shelf.waits.answer),
        (deck.next, deck.answer)
    );
    // (here a short one, to be seen)
    let mut shelf = shelf;
    shelf.waits.next = 0.5;
    let port = shelf
        .serve(&dir.join("site").to_string_lossy())
        .unwrap()
        .unwrap();
    let closed_in = |said: &[u8]| -> (Vec<u8>, Duration) {
        let mut c = std::net::TcpStream::connect(("127.0.0.1", port as u16)).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        c.write_all(said).unwrap();
        let began = Instant::now();
        let mut out = Vec::new();
        c.read_to_end(&mut out)
            .expect("closed by the shelf, not left open");
        (out, began.elapsed())
    };
    // (nothing at all; half a request line; a head not ended)
    for said in [
        &b""[..],
        b"GET /index",
        format!("GET /index.html HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n").as_bytes(),
    ] {
        let (out, took) = closed_in(said);
        assert_eq!(out, b"", "{:?}", String::from_utf8_lossy(said));
        assert!(
            took >= Duration::from_millis(400) && took < Duration::from_secs(3),
            "{took:?}"
        );
    }
    // (the limit is for saying nothing: a request said in pieces, each within it, is answered)
    let mut c = std::net::TcpStream::connect(("127.0.0.1", port as u16)).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    for piece in [
        "GET /index.html HTTP/1.1\r\n".to_string(),
        format!("Host: 127.0.0.1:{port}\r\n"),
        "\r\n".to_string(),
    ] {
        std::thread::sleep(Duration::from_millis(300));
        c.write_all(piece.as_bytes()).unwrap();
    }
    let mut out = Vec::new();
    c.read_to_end(&mut out).unwrap();
    let out = String::from_utf8_lossy(&out);
    assert!(out.starts_with("HTTP/1.0 200 OK\r\n"), "{out}");
    assert!(out.ends_with("<title>a</title>"), "{out}");
    shelf.close();
}

/// Fixed in 0.45.1, as the pages' proxy: the shelf takes a request of HTTP/1 only, its version written as HTTP writes
/// one, and every refusal has a status line. (The Python's library took a line of two words for HTTP/0.9, and a
/// version `int()` reads, `HTTP/0.9` or `HTTP/+1.1` among them; what it took for HTTP/0.9 it answered with a page and
/// no status line or headers, a file's bytes bare.)
#[test]
fn fixed_the_shelf_takes_only_http_1_and_every_refusal_has_a_status_line() {
    use sturnus_deck::bot::Shelf;
    let _one = serial();
    let (_tmp, dir) = p22::root("fix-http1");
    std::fs::create_dir_all(dir.join("site")).unwrap();
    std::fs::write(dir.join("site/index.html"), "<title>a</title>").unwrap();
    let book = Arc::new(sturnus_store::Book::new(Some(&dir.join("sessions.db"))).unwrap());
    let shelf = Shelf::new(book);
    let port = shelf
        .serve(&dir.join("site").to_string_lossy())
        .unwrap()
        .unwrap();
    let ask = |head: String| String::from_utf8(p22::stand::ask_raw(port, &head)).unwrap();
    let me = format!("Host: 127.0.0.1:{port}\r\n");
    for (head, status) in [
        // (two words: HTTP/0.9, with headers after it or none)
        (
            "GET /index.html\r\n".to_string(),
            "HTTP/1.0 400 Bad request syntax ('GET /index.html')\r\n",
        ),
        (
            format!("GET /index.html\r\n{me}\r\n"),
            "HTTP/1.0 400 Bad request syntax ('GET /index.html')\r\n",
        ),
        (
            "POST /index.html\r\n".to_string(),
            "HTTP/1.0 400 Bad request syntax ('POST /index.html')\r\n",
        ),
        // (a version below 1.0, or not written in plain digits)
        (
            format!("GET /index.html HTTP/0.9\r\n{me}\r\n"),
            "HTTP/1.0 400 Bad request version ('HTTP/0.9')\r\n",
        ),
        (
            format!("GET /index.html HTTP/+1.1\r\n{me}\r\n"),
            "HTTP/1.0 400 Bad request version ('HTTP/+1.1')\r\n",
        ),
        (
            format!("GET /index.html HTTP/1_0.1\r\n{me}\r\n"),
            "HTTP/1.0 400 Bad request version ('HTTP/1_0.1')\r\n",
        ),
        // (… and as before: HTTP/1 is answered, HTTP/2 is not this server's)
        (
            format!("GET /index.html HTTP/1.0\r\n{me}\r\n"),
            "HTTP/1.0 200 OK\r\n",
        ),
        (
            format!("GET /index.html HTTP/2.0\r\n{me}\r\n"),
            "HTTP/1.0 505 Invalid HTTP version (2.0)\r\n",
        ),
    ] {
        let got = ask(head.clone());
        assert!(got.starts_with(status), "{head:?}: {got:?}");
        assert!(got.contains("\r\nServer: Sturnus/"), "{head:?}: {got:?}");
    }
    shelf.close();
}

/// The shelf named itself as the Python's library does, `SimpleHTTP/0.6 Python/3.9.6`, on every machine, and its
/// error pages named a code by Python 3.9's enum (`HTTPStatus.NOT_FOUND`). It names this program by the version the
/// deck's state says, and a code by its words, as the pages' proxy does.
#[test]
fn fixed_the_shelf_names_itself_and_its_codes_as_the_proxy_does() {
    use sturnus_deck::bot::Shelf;
    let _one = serial();
    let (_tmp, dir) = p22::root("fix-server");
    std::fs::create_dir_all(dir.join("site")).unwrap();
    std::fs::write(dir.join("site/index.html"), "<title>a</title>").unwrap();
    let book = Arc::new(sturnus_store::Book::new(Some(&dir.join("sessions.db"))).unwrap());
    let shelf = Shelf::new(book);
    let port = shelf
        .serve(&dir.join("site").to_string_lossy())
        .unwrap()
        .unwrap();
    let ask = |head: String| String::from_utf8(p22::stand::ask_raw(port, &head)).unwrap();
    let me = format!("Host: 127.0.0.1:{port}\r\n");
    let server = format!("\r\nServer: Sturnus/{}\r\n", sturnus_deck::VERSION);
    assert_eq!(
        sturnus_deck::bot::shelf::SERVER,
        sturnus_deck::pages::through::SERVER
    );
    for (head, status, said) in [
        (
            format!("GET /index.html HTTP/1.1\r\n{me}\r\n"),
            "HTTP/1.0 200 OK\r\n",
            "<title>a</title>",
        ),
        (
            format!("GET /nothing.html HTTP/1.1\r\n{me}\r\n"),
            "HTTP/1.0 404 Not Found\r\n",
            "<p>Error code explanation: 404 - Nothing matches the given URI.</p>",
        ),
        (
            format!("GET /index.html/ HTTP/1.1\r\n{me}\r\n"),
            "HTTP/1.0 404 File not found\r\n",
            "<p>Error code explanation: Not Found - Nothing matches the given URI.</p>",
        ),
        (
            format!("POST /index.html HTTP/1.1\r\n{me}\r\n"),
            "HTTP/1.0 501 Unsupported method ('POST')\r\n",
            "<p>Error code explanation: Not Implemented - Server does not support this operation.</p>",
        ),
        (
            format!("GET a b c HTTP/1.1\r\n{me}\r\n"),
            "HTTP/1.0 400 Bad request syntax ('GET a b c HTTP/1.1')\r\n",
            "<p>Error code explanation: Bad Request - Bad request syntax or unsupported method.</p>",
        ),
        (
            "GET /index.html HTTP/1.1\r\nHost: evil.example\r\n\r\n".to_string(),
            "HTTP/1.0 403 Forbidden\r\n",
            "<p>Error code explanation: 403 - Request forbidden -- authorization will not help.</p>",
        ),
    ] {
        let got = ask(head.clone());
        assert!(got.starts_with(status), "{head:?}: {got}");
        assert!(got.contains(&server), "{head:?}: {got}");
        assert!(got.contains(said), "{head:?}: {got}");
        assert!(
            !got.contains("Python") && !got.contains("HTTPStatus"),
            "{got}"
        );
        // (the length the head says is the page's)
        if let Some((h, body)) = got.split_once("\r\n\r\n")
            && let Some(n) = h.lines().find_map(|l| l.strip_prefix("Content-Length: "))
        {
            assert_eq!(n.parse::<usize>().unwrap(), body.len(), "{got}");
        }
    }
    shelf.close();
}
