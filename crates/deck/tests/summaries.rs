//! The summaries' part. The Python's tests of it, ported under their own names (`tests/test_app.py`: the class
//! `Voice`, and of `OverHttp` the reports of spans read by their address), and the part as a plugin: its routes and
//! actions on the web side, its loop, amail's own store of tasks. (How each class compares with the Python's on the
//! same input is `summaries_cross.rs`.)
//!
//! Every test runs in folders of its own, named by the environment: no test reads the person's settings, mailbox or
//! conversations, asks a model or reaches an address outside the process (voice input asks a stand-in; the one test
//! of the real way of asking talks to a listener of its own on 127.0.0.1).

mod p17;

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, LazyLock, Mutex};

use regex::Regex;
use serde_json::{Value, json};
use sturnus_base::py;
use sturnus_deck::api::{self, Obj};
use sturnus_deck::config::Config;
use sturnus_deck::summaries::voice::{self, Call, Fetched, Voice};
use sturnus_deck::summaries::{Hub, Reports, TaskStore, With, World};
use sturnus_deck::web::Reply;
use sturnus_store::Book;

use p17::stand::{Canned, Desk, Net, Store, counted, env_of, fresh, obj};

const T0: f64 = 1_764_800_000.0;

/// A test's world: its folders under one lock, the environment pointed into them.
struct Here {
    root: PathBuf,
    _dir: tempfile::TempDir,
    _env: p17::EnvGuard,
    _one: std::sync::MutexGuard<'static, ()>,
}

fn here(tag: &str) -> Here {
    let one = p17::serial();
    let (dir, base) = p17::root(tag);
    let root = base.join("w");
    fresh(&root);
    let mut env = p17::EnvGuard::new();
    for (k, v) in env_of(&root) {
        env.set(k, v);
    }
    for k in ["CLAUDE_CONFIG_DIR", "ZELLIJ", "TMUX", "AMAIL_NAME"] {
        env.unset(k);
    }
    Here {
        root,
        _dir: dir,
        _env: env,
        _one: one,
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------- voice input (the class `Voice`) ----------

static MODEL_FIELD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("name=\"model\"\r\n\r\n([^\r]*)").unwrap());
static FILE_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new("filename=\"([^\"]*)\"").unwrap());

/// "Speech to text by an OpenAI-compatible service of one's own. The stand-in answers as omlx 0.4.5 was measured to:
/// its API under /v1, a plain 404 anywhere else, a key wanted, a 404 that names the models when the model is not one
/// of its." (Here it answers in the process, at "http://127.0.0.1:9": nothing is asked of the network.)
fn serve(root: &'static str) -> (String, Arc<Mutex<Vec<String>>>, Arc<voice::Fetch>) {
    let at = "http://127.0.0.1:9".to_string();
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let s = seen.clone();
    let base = at.clone();
    let fetch: Arc<voice::Fetch> = Arc::new(move |c: &Call| {
        let say = |code: u16, v: Value| {
            let b = py::dumps(&v, true).into_bytes();
            Ok(if code >= 400 {
                Fetched::Status(code, b)
            } else {
                Fetched::Body(b)
            })
        };
        let path = c.url.strip_prefix(&base).unwrap_or(c.url).to_string();
        let body = String::from_utf8_lossy(c.data.unwrap_or_default()).into_owned();
        lock(&s).push(path.clone());
        let ok_paths = [
            format!("{root}/models"),
            format!("{root}/audio/transcriptions"),
        ];
        if !path.starts_with(&format!("{root}/")) || !ok_paths.contains(&path) {
            return say(404, json!({"detail": "Not Found"}));
        }
        let auth = c
            .headers
            .iter()
            .find(|(k, _)| k == "Authorization")
            .map(|(_, v)| v.as_str());
        if auth != Some("Bearer good") {
            return say(
                401,
                json!({"error": {"message": "API key required", "type": "authentication_error"}}),
            );
        }
        if path.ends_with("/models") {
            return say(
                200,
                json!({"data": [{"id": "Kokoro-82M-bf16"}, {"id": "Qwen3-ASR-1.7B-bf16"}, {"id": "whisper-large-v3-turbo"}]}),
            );
        }
        let model = MODEL_FIELD
            .captures(&body)
            .map(|c| c[1].to_string())
            .unwrap_or_default();
        if model != "Qwen3-ASR-1.7B-bf16" {
            return say(
                404,
                json!({"error": {"message": format!("Model '{model}' not found. Available: Qwen3-ASR-1.7B-bf16")}}),
            );
        }
        let file = FILE_NAME
            .captures(&body)
            .map(|c| c[1].to_string())
            .unwrap_or_default();
        say(
            200,
            json!({"text": format!("heard {file}"), "language": null}),
        )
    });
    (at, seen, fetch)
}

fn voice_world(root: &Path, fetch: Arc<voice::Fetch>) -> World {
    World {
        fetch,
        ..p17::stand::world(
            root,
            Arc::new(Mutex::new(T0)),
            Arc::new(Store::default()),
            Arc::new(Net::default()),
        )
    }
}

fn v(url: &str, model: &str) -> Obj {
    obj(json!({"provider": "openai", "model": model, "url": url, "lang": ""}))
}

fn said(e: anyhow::Error) -> String {
    py::str_of(&e)
}

#[test]
fn test_the_server_s_own_address_works_as_well_as_the_api_s() {
    let h = here("voice-own");
    let (at, seen, fetch) = serve("/v1");
    let vc = Voice::new(voice_world(&h.root, fetch));
    let q = "Qwen3-ASR-1.7B-bf16";
    let seen_from = |n: usize| lock(&seen)[n..].to_vec();
    // (the address as omlx shows it, with no /v1: found there, and the next call goes straight to it)
    assert_eq!(
        (
            vc.transcribe(b"RIFF....", "audio/wav", &v(&at, q), "good")
                .unwrap(),
            seen_from(0)
        ),
        (
            json!("heard voice.wav"),
            vec![
                "/audio/transcriptions".to_string(),
                "/v1/audio/transcriptions".into()
            ]
        )
    );
    assert_eq!(
        (
            vc.transcribe(b"x", "audio/webm;codecs=opus", &v(&at, q), "good")
                .unwrap(),
            seen_from(2)
        ),
        (
            json!("heard voice.webm"),
            vec!["/v1/audio/transcriptions".to_string()]
        )
    );
    assert_eq!(
        (vc.voice_models(&v(&at, q), "good").unwrap(), seen_from(3)),
        (
            vec![
                "Qwen3-ASR-1.7B-bf16".to_string(),
                "whisper-large-v3-turbo".into()
            ],
            vec!["/v1/models".to_string()]
        )
    );
    lock(&seen).clear();
    // (the API's own address, with or without a slash at its end: asked once, as before)
    let both: Vec<Value> = [format!("{at}/v1"), format!("{at}/v1/")]
        .iter()
        .map(|u| vc.transcribe(b"x", "audio/mp4", &v(u, q), "good").unwrap())
        .collect();
    assert_eq!(
        (both, seen_from(0)),
        (
            vec![json!("heard voice.mp4"); 2],
            vec!["/v1/audio/transcriptions".to_string(); 2]
        )
    );
    // (what the service says is said as it said it: a model it has not, a key it wants)
    for (model, key, want) in [
        ("whisper-1", "good", r"^404: .*Model 'whisper-1' not found"),
        ("Qwen3-ASR-1.7B-bf16", "wrong", "^401: .*API key required"),
    ] {
        vc.base_clear();
        let e = vc
            .transcribe(b"x", "audio/wav", &v(&at, model), key)
            .unwrap_err();
        assert_eq!(sturnus_store::py::name_of(&e), "RuntimeError");
        assert!(Regex::new(want).unwrap().is_match(&said(e)), "{want}");
    }
    // (an address with nothing at it: both places that were asked are named, not a bare "Not Found")
    vc.base_clear();
    let e = said(
        vc.transcribe(b"x", "audio/wav", &v(&format!("{at}/nowhere"), ""), "good")
            .unwrap_err(),
    );
    assert_eq!(
        (
            e.contains(&format!("{at}/nowhere/audio/transcriptions")),
            e.contains(&format!("{at}/nowhere/v1/audio/transcriptions")),
            vc.base_all()
        ),
        (true, true, Obj::new())
    );
    // (an address that names its version is asked there only)
    let e = said(
        vc.transcribe(b"x", "audio/wav", &v(&format!("{at}/v2"), ""), "good")
            .unwrap_err(),
    );
    assert!(Regex::new("^404: .*Not Found").unwrap().is_match(&e), "{e}");
}

#[test]
fn test_a_service_at_the_address_itself_is_not_asked_elsewhere_and_one_that_moved_is_found_again() {
    let h = here("voice-moved");
    let (at, seen, fetch) = serve("");
    let vc = Voice::new(voice_world(&h.root, fetch));
    let v =
        obj(json!({"provider": "openai", "model": "Qwen3-ASR-1.7B-bf16", "url": at, "lang": "zh"}));
    assert_eq!(
        (
            vc.transcribe(b"x", "audio/ogg", &v, "good").unwrap(),
            lock(&seen).clone()
        ),
        (
            json!("heard voice.ogg"),
            vec!["/audio/transcriptions".to_string()]
        )
    );
    vc.base_set(&at, Some(&format!("{at}/v1"))); // (remembered from before, and no longer so)
    assert_eq!(
        (
            vc.transcribe(b"x", "audio/ogg", &v, "good").unwrap(),
            lock(&seen)[1..].to_vec(),
            vc.base_of(&at)
        ),
        (
            json!("heard voice.ogg"),
            vec![
                "/v1/audio/transcriptions".to_string(),
                "/audio/transcriptions".into()
            ],
            Some(at.clone())
        )
    );
}

/// A hub in a world of the test's: the settings in its folder, a model handed its answers, the sessions' part.
fn hub(root: &Path, world: World, model: &Arc<Canned>, desk: &Arc<Desk>) -> Arc<Hub> {
    let cfg = Arc::new(Config::load_at(&root.join("conf/config.json")));
    *lock(&model.cfg) = Some(cfg.clone());
    Arc::new(
        Hub::new(With {
            cfg,
            model: model.clone(),
            book: Arc::new(Book::new(Some(&root.join("rec.db"))).unwrap()),
            sessions: desk.clone(),
            world,
        })
        .unwrap(),
    )
}

fn line(d: api::Done) -> (bool, Value) {
    match d.1 {
        Reply::Msg(m) => (d.0, json!(m)),
        Reply::Data(o) => (d.0, Value::Object(o)),
    }
}

#[test]
fn test_the_test_in_settings_says_where_the_api_was_found() {
    let h = here("voice-test");
    let (at, _seen, fetch) = serve("/v1");
    std::fs::write(
        h.root.join("conf/config.json"),
        json!({"voice": {"on": true, "provider": "openai", "model": "Qwen3-ASR-1.7B-bf16", "url": at, "lang": ""}}).to_string(),
    )
    .unwrap();
    let d = hub(
        &h.root,
        voice_world(&h.root, fetch),
        &Canned::new(),
        &Desk::new(),
    );
    let body = |more: Value| {
        let mut b = obj(
            json!({"provider": "openai", "model": "Qwen3-ASR-1.7B-bf16", "url": at, "on": true, "key": "good"}),
        );
        b.extend(obj(more));
        b
    };
    let (ok, msg) = line(d.act("voice_test", &body(json!({}))).unwrap());
    let msg = py::py_str(&msg);
    assert_eq!(
        (
            ok,
            msg.contains(&format!("接口在 {at}/v1")),
            msg.contains("调通了")
        ),
        (true, true, true),
        "{msg}"
    );
    let (ok, msg) = line(
        d.act("voice_test", &body(json!({"url": format!("{at}/v1")})))
            .unwrap(),
    );
    assert_eq!(
        (ok, py::py_str(&msg).contains("接口在")),
        (true, false),
        "{msg}"
    );
    // (a model it has not: the ones it has, though the address had no /v1)
    let (ok, msg) = line(
        d.act("voice_test", &body(json!({"model": "whisper-1"})))
            .unwrap(),
    );
    assert_eq!(
        (ok, &msg["models"]),
        (
            false,
            &json!(["Qwen3-ASR-1.7B-bf16", "whisper-large-v3-turbo"])
        )
    );
    // (a test keeps nothing: the address stays as the person typed it)
    assert_eq!(py::get(&d.cfg.get("voice"), "url"), &json!(at));
}

// ---------- the real way of asking an address ----------

/// A listener of the test's own on 127.0.0.1 that answers each connection with the next of ANSWERS; what it was asked,
/// kept.
fn listener(
    answers: Vec<String>,
) -> (String, Arc<Mutex<Vec<String>>>, std::thread::JoinHandle<()>) {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    let asked: Arc<Mutex<Vec<String>>> = Arc::default();
    let a = asked.clone();
    let t = std::thread::spawn(move || {
        for answer in answers {
            let (mut c, _) = l.accept().unwrap();
            c.set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let mut got = Vec::new();
            let mut buf = [0u8; 4096];
            // (the head, then as much body as it says)
            loop {
                let n = c.read(&mut buf).unwrap_or(0);
                got.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&got).into_owned();
                if let Some(i) = text.find("\r\n\r\n") {
                    let len = text[..i]
                        .lines()
                        .find_map(|l| {
                            l.to_lowercase()
                                .strip_prefix("content-length:")
                                .map(|x| x.trim().parse::<usize>().unwrap_or(0))
                        })
                        .unwrap_or(0);
                    if got.len() >= i + 4 + len || n == 0 {
                        break;
                    }
                } else if n == 0 {
                    break;
                }
            }
            lock(&a).push(String::from_utf8_lossy(&got).into_owned());
            c.write_all(answer.as_bytes()).unwrap();
        }
    });
    (at, asked, t)
}

fn http(code: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {code}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

#[test]
fn a_service_is_asked_by_its_address_and_an_answer_of_400_and_above_is_its_code_and_words() {
    let (at, asked, t) = listener(vec![
        http("200 OK", r#"{"text": "hi"}"#),
        http("404 Not Found", "no such model"),
        http("204 No Content", ""),
    ]);
    let headers = vec![("Authorization".to_string(), "Bearer k".to_string())];
    let call = |path: &str, data: Option<&[u8]>, method: Option<&str>| {
        voice::fetch(&Call {
            url: &format!("{at}{path}"),
            data,
            headers: &headers,
            method,
            timeout: 5.0,
        })
    };
    let Fetched::Body(b) = call("/v1/audio/transcriptions", Some(b"form"), None).unwrap() else {
        panic!("an answer of 200 is a body")
    };
    assert_eq!(b, br#"{"text": "hi"}"#);
    let Fetched::Status(code, b) = call("/v1/models", None, None).unwrap() else {
        panic!("an answer of 404 is its code")
    };
    assert_eq!((code, b.as_slice()), (404, &b"no such model"[..]));
    let Fetched::Body(b) = call("/v1/files/f1", None, Some("DELETE")).unwrap() else {
        panic!()
    };
    assert!(b.is_empty());
    t.join().unwrap();
    let asked = lock(&asked).clone();
    assert!(
        asked[0].starts_with("POST /v1/audio/transcriptions HTTP/1.1\r\n"),
        "{}",
        asked[0]
    );
    assert!(
        asked[0].to_lowercase().contains("authorization: bearer k")
            && asked[0].ends_with("\r\n\r\nform")
    );
    assert!(asked[1].starts_with("GET /v1/models "));
    assert!(asked[2].starts_with("DELETE /v1/files/f1 "));
    // (nothing listens there any more: urllib's URLError, as the Python words it)
    let Err(e) = call("/v1/models", None, None) else {
        panic!("nothing listens there")
    };
    assert_eq!(sturnus_store::py::name_of(&e), "URLError");
    assert!(
        py::str_of(&e).starts_with("<urlopen error "),
        "{}",
        py::str_of(&e)
    );
    // (and what http_json makes of them: the body read as JSON, an empty one as {}, an error said with its code)
    let (at, _, t) = listener(vec![
        http("200 OK", ""),
        http("401 Unauthorized", &"x".repeat(300)),
    ]);
    let mut w = voice_world(Path::new("/nonexistent"), Arc::new(voice::fetch));
    w.secrets = PathBuf::from("/nonexistent/secrets.json");
    let vc = Voice::new(w);
    assert_eq!(
        vc.http_json(&format!("{at}/a"), None, &[], None, 5.0)
            .unwrap(),
        json!({})
    );
    let e = vc
        .http_json(&format!("{at}/b"), None, &[], None, 5.0)
        .unwrap_err();
    assert_eq!(
        (sturnus_store::py::name_of(&e), py::str_of(&e)),
        ("RuntimeError".into(), format!("401: {}", "x".repeat(240)))
    );
    t.join().unwrap();
}

// ---------- amail's own store of tasks ----------

#[test]
fn a_report_tells_amail_s_tasks_what_it_found() {
    let h = here("tasks");
    let tasks = sturnus_deck::summaries::AmailTasks;
    let made = sturnus_mail::tasks::task_do(json!({"do": "add", "who": "person", "scope": "p-1", "scope_name": "app", "title": "Ship 0.45"}))
        .unwrap()
        .unwrap();
    let world = World {
        tasks: Arc::new(tasks),
        ..p17::stand::world(
            &h.root,
            Arc::new(Mutex::new(T0)),
            Arc::new(Store::default()),
            Arc::new(Net::default()),
        )
    };
    let reports = Reports::new(world, Canned::new());
    let s = obj(json!({"id": "claude:one", "kind": "claude", "name": "work-1"}));
    let offered: Vec<Value> = reports
        .offered(&s, "p-1")
        .unwrap()
        .iter()
        .map(|t| t["id"].clone())
        .collect();
    assert_eq!(offered, vec![json!(made)]);
    let items = json!([{"id": made, "status": "doing", "now": "tested", "next": "tag it"}, {"title": "Write the notes", "status": "todo"}]);
    reports
        .absorb(&s, "p-1", &json!("app"), &items, &json!(T0))
        .unwrap();
    let open = sturnus_mail::tasks::tasks_query(
        Some("p-1"),
        sturnus_mail::tasks::Closed::No,
        None,
        500,
        5.0,
        Some(false),
    )
    .unwrap();
    let mut got: Vec<(Value, Value, Value, Vec<Value>)> = open
        .iter()
        .map(|t| {
            let names = py::items(&t["sessions"])
                .iter()
                .map(|x| x["name"].clone())
                .collect();
            (
                t["title"].clone(),
                t["status"].clone(),
                t["now"].clone(),
                names,
            )
        })
        .collect();
    got.sort_by_key(|x| py::py_str(&x.0));
    assert_eq!(
        got,
        vec![
            (
                json!("Ship 0.45"),
                json!("doing"),
                json!("tested"),
                vec![json!("work-1")]
            ),
            (
                json!("Write the notes"),
                json!("todo"),
                json!(""),
                vec![json!("work-1")]
            ),
        ]
    );
    // (a scope's ended and deleted tasks: what a report must not make again)
    sturnus_mail::tasks::task_do(
        json!({"do": "set", "who": "person", "id": made, "status": "done"}),
    )
    .unwrap();
    assert_eq!(
        TaskStore::gone(&sturnus_deck::summaries::AmailTasks, "p-1").unwrap(),
        vec!["Ship 0.45".to_string()]
    );
}

#[test]
fn the_tasks_of_a_span_are_those_ended_or_touched_in_it() {
    let store = Store::default();
    *lock(&store.open) = vec![
        obj(json!({"id": "a", "at": 50.0})),
        obj(json!({"id": "b", "at": 150.0, "closed": 120.0})),
        obj(json!({"id": "c", "at": 300.0, "closed": 250.0})),
        obj(json!({"id": "d", "at": 120.0, "closed": 50.0})),
        obj(json!({"id": "e"})),
    ];
    let ids = |since: f64, until: f64| -> Vec<String> {
        sturnus_deck::summaries::tasks_between(&store, since, until)
            .unwrap()
            .iter()
            .map(|t| py::py_str(&t["id"]))
            .collect()
    };
    assert_eq!(ids(100.0, 200.0), ["b", "d"]);
    assert_eq!(ids(0.0, 100.0), ["a", "d", "e"]);
    // (`closed=since`: those ended since then too; fixed in 0.45.1: 0 is a time like any other, where the Python asked
    // for the open ones alone)
    assert_eq!(
        lock(&store.ops).clone(),
        vec![
            json!(["query", 100.0, null, 3000]),
            json!(["query", 0.0, null, 3000])
        ]
    );
}

// ---------- the part as a plugin ----------

fn cc(who: &str, text: &str) -> String {
    let v = if who == "user" {
        json!({"type": "user", "message": {"role": "user", "content": text}, "timestamp": "2025-12-01T10:00:00.000Z"})
    } else {
        json!({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "text", "text": text}]}, "timestamp": "2025-12-01T10:00:05.000Z"})
    };
    format!("{v}\n")
}

use sturnus_deck::web::{Answer, Req, Web};

/// The page, as a signed-in browser asks it.
struct Page {
    web: Arc<Web>,
    cookie: String,
}

impl Page {
    fn ask(
        &self,
        method: &str,
        path: &str,
        more: &[(&str, &str)],
        body: Option<Vec<u8>>,
    ) -> Answer {
        let mut hs = vec![
            ("Host", "127.0.0.1:7788"),
            ("Cookie", self.cookie.as_str()),
            ("X-Deck", "1"),
        ];
        hs.extend_from_slice(more);
        let mut req = Req::new(method, path, "127.0.0.1", &hs);
        req.body = body.unwrap_or_default();
        self.web.handle(&req)
    }

    fn get(&self, path: &str) -> Answer {
        self.ask("GET", path, &[], None)
    }

    fn post(&self, path: &str, b: Value) -> Answer {
        self.ask("POST", path, &[], Some(b.to_string().into_bytes()))
    }
}

fn json_of(a: &Answer) -> Value {
    serde_json::from_slice(&a.body).unwrap_or(Value::Null)
}

/// The part loaded as a plugin of the real kernel over stand-ins of the parts below it, in the folder R of a test's
/// world; THEN is given the page and the part, and the part is unloaded after it (THEN gets the fiber to do so itself
/// and look at what is left).
fn on_the_page(
    r: &Path,
    model: &Arc<Canned>,
    desk: &Arc<Desk>,
    net: &Arc<Net>,
    then: impl AsyncFnOnce(&Page, &sturnus_kernel::Context, sturnus_kernel::Fiber),
) {
    use sturnus_deck::access::Access;
    use sturnus_deck::summaries::plugin_in;
    use sturnus_deck::tailnet::NoTailnet;
    use sturnus_kernel::{Inject, plugin_fn};

    let page = r.join("web");
    std::fs::create_dir_all(&page).unwrap();
    std::fs::write(page.join("index.html"), "<title>Sturnus</title>").unwrap();
    std::fs::write(page.join("login.html"), "<title>sign in</title>").unwrap();
    let web = Arc::new(Web::new(
        Arc::new(Access::open(&r.join("access.json")).unwrap()),
        Arc::new(NoTailnet),
        page,
    ));
    let cookie = format!(
        "deck={}",
        web.access.login(&web.access.token(), "browser").0.unwrap()
    );
    let book = Arc::new(Book::new(Some(&r.join("rec.db"))).unwrap());
    let cfg = Arc::new(Config::load_at(&r.join("conf/config.json")));
    *lock(&model.cfg) = Some(cfg.clone());
    let world = p17::stand::world(
        r,
        Arc::new(Mutex::new(T0)),
        Arc::new(Store::default()),
        net.clone(),
    );
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .unwrap();
    let (model, desk) = (model.clone(), desk.clone());
    rt.block_on(sturnus_kernel::run(|root| async move {
        let web_ = web.clone();
        let below = plugin_fn("below", Inject::default(), move |ctx, _| {
            ctx.provide(api::CONFIG, cfg.clone())?;
            ctx.provide(api::MODELS, Arc::new(model.clone() as Arc<dyn api::Model>))?;
            ctx.provide(api::STORE, book.clone())?;
            ctx.provide(api::WEB, web_.clone())?;
            ctx.provide(
                api::SESSIONS,
                Arc::new(desk.clone() as Arc<dyn api::Sessions>),
            )?;
            Ok(())
        });
        root.plugin(&below, Value::Null)
            .unwrap()
            .settled()
            .await
            .unwrap();
        let fiber = root
            .plugin(&plugin_in(Rc::new(move || world.clone())), Value::Null)
            .unwrap();
        fiber.settled().await.unwrap();
        then(&Page { web, cookie }, &root, fiber).await;
    }));
}

#[test]
fn the_plugin_answers_the_page_writes_what_is_due_and_goes_with_its_routes() {
    let h = here("plugin");
    let r = h.root.clone();
    let t1 = r.join("t/one.jsonl");
    std::fs::create_dir_all(t1.parent().unwrap()).unwrap();
    std::fs::write(
        &t1,
        cc("user", "ship it") + &cc("assistant", "Shipped v0.45.0. Tag it now?"),
    )
    .unwrap();
    std::fs::write(
        r.join("conf/config.json"),
        json!({"review": {"on": false}}).to_string(),
    )
    .unwrap();
    let model = Canned::new();
    model.say(r#"{"title": "Ship 0.45", "summary": "shipped, tag next", "status": "waiting_user", "needs_you": "Say whether to tag it", "ask_quote": "Tag it now?"}"#);
    let desk = Desk::new();
    let s1 = json!({"id": "claude:one", "kind": "claude", "name": "work-1", "state": "idle", "at": T0, "transcript": t1});
    *lock(&desk.state) =
        obj(json!({"sessions": [s1], "groups": {}, "workspaces": [{"key": "w1", "groups": []}]}));
    let net = Arc::new(Net::default());
    let (m, d, n) = (model.clone(), desk.clone(), net.clone());
    on_the_page(&r, &model, &desk, &net, async |page, root, fiber| {
        let (model, desk, net) = (m, d, n);
        let part = (*root.get::<Arc<dyn api::Summaries>>(api::SUMMARIES).unwrap()).clone();

        // the loop: the session's summary, written by itself, with what it asks of the person
        let mut row = None;
        for _ in 0..100 {
            row = part.sums().get("claude:one");
            if row.is_some() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        let row = row.expect("the loop wrote the summary");
        assert_eq!(
            (&row["title"], &row["needs_you"]),
            (&json!("Ship 0.45"), &json!("Say whether to tag it"))
        );
        assert_eq!(
            part.sums().open_asks("claude:one")[0]["quote"],
            json!("Tag it now?")
        );
        assert!(
            model.taken()[0][1]
                .as_str()
                .unwrap()
                .contains("Shipped v0.45.0. Tag it now?")
        );
        let kept: Value =
            serde_json::from_str(&std::fs::read_to_string(r.join("cache/summaries.json")).unwrap())
                .unwrap();
        assert_eq!(kept["claude:one"]["title"], json!("Ship 0.45"));

        // a story asked for by its page, for a session there is
        let a = page.get("/api/story?id=claude:one");
        assert_eq!(
            (a.status, &json_of(&a)["asked"], &json_of(&a)["turns"]),
            (200, &json!(true), &json!([]))
        );
        assert_eq!(
            json_of(&page.get("/api/story?id=nobody"))["asked"],
            json!(false)
        );
        // a workspace's dashboard open
        assert_eq!(json_of(&page.get("/api/digest?ws=w1")), json!({"ok": true}));
        assert_eq!(
            json_of(&page.get("/api/digest?ws=none")),
            json!({"ok": true})
        );

        // a recording to text: refused while voice input is off, then through the service
        let off = page.ask(
            "POST",
            "/api/stt",
            &[("Content-Length", "4")],
            Some(b"wav!".to_vec()),
        );
        assert_eq!(
            json_of(&off),
            json!({"ok": false, "msg": "语音输入没开：设置 → 语音输入"})
        );
        assert_eq!(
            json_of(&page.post("/api/voice", json!({"only_on": true})))["ok"],
            json!(true)
        );
        assert_eq!(
            api::Sessions::state(desk.as_ref())["voice"]["on"],
            json!(true)
        ); // (the page reads it back at once)
        let none = page.ask("POST", "/api/stt", &[("Content-Length", "0")], None);
        assert_eq!(json_of(&none)["msg"], json!("没录到声音"));
        let big = page.ask(
            "POST",
            "/api/stt?x",
            &[("Content-Length", &(26 * 1024 * 1024).to_string())],
            None,
        );
        assert_eq!(json_of(&big)["msg"], json!("录音太长了（最多 25 MB）"));
        *lock(&net.answers) = [json!({"json": {"text": "  heard it \n"}})]
            .into_iter()
            .collect();
        let stt = || {
            page.ask(
                "POST",
                "/api/stt",
                &[("Content-Length", "4"), ("Content-Type", "audio/ogg")],
                Some(b"wav!".to_vec()),
            )
        };
        assert_eq!(
            json_of(&stt()),
            json!({"ok": false, "msg": "没转成文字：还没填 API key"})
        );
        let ok = page.post(
            "/api/voice",
            json!({"provider": "openai", "on": true, "key": "sk-voice-0123456789"}),
        );
        assert_eq!(
            json_of(&ok)["msg"],
            json!("已保存：OpenAI 兼容接口 · gpt-4o-mini-transcribe")
        );
        assert_eq!(
            json_of(&stt()),
            json!({"ok": true, "via": "OpenAI 兼容接口 · gpt-4o-mini-transcribe", "text": "heard it"})
        );
        // (fixed in 0.45.1: a service that heard nothing, `"text": null`, is an empty text, which the page says as
        // 没听清; the Python answered "没转成文字：'NoneType' object has no attribute 'strip'")
        *lock(&net.answers) = [json!({"json": {"text": null}})].into_iter().collect();
        assert_eq!(
            json_of(&stt()),
            json!({"ok": true, "via": "OpenAI 兼容接口 · gpt-4o-mini-transcribe", "text": ""})
        );
        let call = lock(&net.calls)[0].clone();
        assert_eq!(
            call[0],
            json!("https://api.openai.com/v1/audio/transcriptions")
        );
        assert!(
            py::py_str(&call[1])
                .contains("filename=\"voice.ogg\"\r\nContent-Type: audio/ogg\r\n\r\nwav!\r\n")
        );
        // (the key is kept beside the settings of the test's own)
        assert!(
            std::fs::read_to_string(r.join("conf/secrets.json"))
                .unwrap()
                .contains("sk-voice-0123456789")
        );

        // the other actions are this part's, and the models' settings with them
        assert_eq!(
            json_of(&page.post("/api/summarize", json!({"id": "claude:one"})))["msg"],
            json!("马上重新总结")
        );
        // (a pass of the loop may come between: it finds the summary due again, and the model has no more answers)
        assert!(
            part.sums()
                .get("claude:one")
                .is_none_or(|r| !r.contains_key("title"))
        );
        let m = page.post(
            "/api/models",
            json!({"role": "summary", "source": "codex", "model": "gpt-x"}),
        );
        assert_eq!(json_of(&m)["msg"], json!("总结模型已换成 gpt-x · Codex"));
        assert_eq!(
            part.models_view()["summary"]["label"],
            json!("gpt-x · Codex")
        );
        assert_eq!(
            json_of(&page.post("/api/ask_done", json!({"ask": "nope"})))["msg"],
            json!("这件已经处理过了")
        );

        // the part goes: its routes and actions with it
        drop(part);
        fiber.dispose().await;
        assert!(!root.has(api::SUMMARIES));
        assert_eq!(page.get("/api/story?id=claude:one").status, 404);
        assert_eq!(
            json_of(&page.post("/api/summarize", json!({"id": "claude:one"})))["msg"],
            json!("不认识的操作 summarize")
        );
        let stt = page.ask(
            "POST",
            "/api/stt",
            &[("Content-Length", "4")],
            Some(b"wav!".to_vec()),
        );
        assert_eq!(json_of(&stt)["msg"], json!("不认识的操作 stt"));
    });
}

/// (`OverHttp`, which asks it with a paired phone's key; here a signed-in browser asks it, the gate being the web's)
#[test]
fn test_a_report_of_a_span_is_read_by_its_address_and_how_they_are_made_is_kept() {
    let h = here("spans-http");
    let r = h.root.clone();
    // (the models at an address, as the Python's test deck has them: no look outside can be made)
    let at = |role: &str| {
        (
            role.to_string(),
            json!({"source": "api", "url": "http://127.0.0.1:9/v1", "model": "none"}),
        )
    };
    let models: Obj = ["summary", "assist", "report"]
        .iter()
        .map(|x| at(x))
        .collect();
    std::fs::write(
        r.join("conf/config.json"),
        json!({"models": models, "review": {"on": false}}).to_string(),
    )
    .unwrap();
    let conf = r.join("conf/config.json");
    on_the_page(
        &r,
        &Canned::new(),
        &Desk::new(),
        &Arc::new(Net::default()),
        async |page, _, _| {
            let v = json_of(&page.get("/api/review?span=day&key=2025-11-18"));
            assert_eq!(
                (&v["span"], &v["key"], &v["has"], &v["body"], &v["asked"]),
                (
                    &json!("day"),
                    &json!("2025-11-18"),
                    &json!(false),
                    &Value::Null,
                    &json!(false)
                )
            );
            let v = json_of(&page.get("/api/review?span=week&key=nonsense")); // (a key that names no week: the one that runs now)
            assert_eq!(
                (&v["running"], &v["can_look"]),
                (&json!(true), &json!(false))
            );
            assert_eq!(page.get("/api/review?span=hour").status, 400);
            let anon = Req::new(
                "GET",
                "/api/review?span=day&key=2025-11-18",
                "127.0.0.1",
                &[("Host", "127.0.0.1:7788")],
            );
            assert_eq!(page.web.handle(&anon).status, 401);
            assert_eq!(
                json_of(&page.post("/api/review", json!({"span": "day", "key": "2025-11-18"})))["ok"],
                json!(false)
            ); // (nothing was said that day)
            assert_eq!(
                json_of(&page.post("/api/review", json!({"span": "day", "key": "2999-01-01"})))["ok"],
                json!(false)
            );
            let look = json!({"span": "week", "key": "2025-W47", "how": "look"});
            assert_eq!(json_of(&page.post("/api/review", look))["ok"], json!(false)); // (this deck's model cannot search)
            let set = page.post("/api/review", json!({"set": {"look": false, "flows": [{"name": "n", "ask": "what to find", "on": false}, {"name": "no ask"}, 7]}}));
            assert_eq!((set.status, &json_of(&set)["ok"]), (200, &json!(true)));
            let review = || {
                serde_json::from_str::<Value>(&std::fs::read_to_string(&conf).unwrap()).unwrap()["review"].clone()
            };
            let rv = review();
            let flows: Vec<(Value, Value, Value)> = py::items(&rv["flows"])
                .iter()
                .map(|x| (x["name"].clone(), x["ask"].clone(), x["on"].clone()))
                .collect();
            assert_eq!(
                (&rv["on"], &rv["look"], flows),
                (
                    &json!(false),
                    &json!(false),
                    vec![(json!("n"), json!("what to find"), json!(false))]
                )
            );
            assert_eq!(py::py_str(&rv["flows"][0]["id"]).len(), 7); // (an id made for it: f and three bytes of hex)
            assert_eq!(
                json_of(&page.post("/api/review", json!({"set": {"flows": null}})))["ok"],
                json!(true)
            );
            assert!(review().get("flows").is_none());
        },
    );
}

// ---------- the summaries' loop, a pass at a time ----------

#[test]
fn the_loop_takes_what_the_person_asked_for_first_and_rests_only_after_the_rest() {
    let h = here("loop");
    let r = h.root.clone();
    let t1 = r.join("t/one.jsonl");
    std::fs::create_dir_all(t1.parent().unwrap()).unwrap();
    std::fs::write(&t1, cc("user", "ship it") + &cc("assistant", "done")).unwrap();
    std::fs::write(
        r.join("conf/config.json"),
        json!({"review": {"on": false}}).to_string(),
    )
    .unwrap();
    let (model, desk) = (Canned::new(), Desk::new());
    let clock = Arc::new(Mutex::new(T0));
    let world = World {
        token: counted(),
        ..p17::stand::world(
            &r,
            clock.clone(),
            Arc::new(Store::default()),
            Arc::new(Net::default()),
        )
    };
    let d = hub(&r, world, &model, &desk);
    let tasks = Arc::new(p17::stand::Tasks {
        scopes: Mutex::default(),
        tidied: Mutex::default(),
    });
    d.tasks.set(Some(tasks.clone()));
    let s1 = json!({"id": "claude:one", "kind": "claude", "name": "work-1", "state": "idle", "at": T0, "transcript": t1});
    *lock(&desk.state) = obj(json!({"sessions": [s1], "groups": {}}));
    *lock(&desk.everyone) = Arc::new(vec![obj(s1.clone())]);
    // (asked for: a report, at once, and no rest after it)
    d.act("report", &obj(json!({"id": "claude:one"}))).unwrap();
    let report = r#"{"goal": "ship", "done": ["shipped"], "now": "done", "next": [], "refs": [], "decisions": []}"#;
    model.hand(&[json!({"say": report})]);
    assert_eq!(d.step(), 0.0);
    assert_eq!(model.taken()[0][0], json!("summary"));
    assert_eq!(
        api::Reports::get(d.reports.as_ref(), "claude:one").unwrap()["r"]["goal"],
        json!("ship")
    );
    // (then its story, asked for with it)
    model.hand(&[json!({"say": r#"{"turns": [{"n": 1, "ask": "ship it"}]}"#})]);
    assert_eq!(d.step(), 0.0);
    assert_eq!(
        api::Stories::view(d.stories.as_ref(), "claude:one")["turns"][0]["ask"],
        json!("ship it")
    );
    // (then the summary that is due, and four seconds of rest)
    model.hand(&[json!({"say": r#"{"title": "Ship", "summary": "done", "status": "done"}"#})]);
    assert_eq!(d.step(), 4.0);
    assert_eq!(
        api::Sums::get(d.sums.as_ref(), "claude:one").unwrap()["title"],
        json!("Ship")
    );
    // (nothing due at all: the task lists are looked over)
    assert_eq!(d.step(), 4.0);
    assert_eq!(*lock(&tasks.tidied), 1);
    assert!(model.taken().len() == 2);
    // (what a pass raises is the summaries' error, by its repr)
    d.tasks.set(Some(Arc::new(Failing)));
    assert_eq!(d.step(), 4.0);
    assert_eq!(
        api::Sums::error(d.sums.as_ref()),
        "OperationalError('database is locked')"
    );
}

struct Failing;

impl api::Tasks for Failing {
    fn scope_at(&self, _: &str) -> Option<(String, String)> {
        None
    }
    fn scope_of(&self, _: &Obj) -> Option<(String, String)> {
        None
    }
    fn task_brief(&self, _: &Obj) -> String {
        String::new()
    }
    fn tasks_tick(&self, _: &[Obj]) -> Vec<Obj> {
        vec![]
    }
    fn tidy_tasks(&self) -> anyhow::Result<()> {
        Err(py::raise("OperationalError", "database is locked"))
    }
    fn tasks_current(&self) -> Obj {
        Obj::new()
    }
}

#[test]
fn the_reports_of_spans_are_given_the_model_for_reports_and_the_search_only_where_it_can_have_it() {
    let h = here("spans");
    let r = h.root.clone();
    // (the briefing model at an address: no search)
    std::fs::write(
        r.join("conf/config.json"),
        json!({"models": {"report": {"source": "api", "url": "http://127.0.0.1:9/v1", "model": "m"}}}).to_string(),
    )
    .unwrap();
    let (model, desk) = (Canned::new(), Desk::new());
    let world = p17::stand::world(
        &r,
        Arc::new(Mutex::new(T0)),
        Arc::new(Store::default()),
        Arc::new(Net::default()),
    );
    let d = hub(&r, world, &model, &desk);
    assert!(lock(&d.reviews.search).is_some()); // (given at the start, as the Python's deck gives it)
    assert!(!d.review_step()); // (nothing said: nothing written)
    assert!(lock(&d.reviews.search).is_none());
    assert_eq!(d.review_cfg()["look"], json!(false));
    // (Claude Code's own: the search with it, fifteen minutes; the report itself, seven)
    d.cfg
        .set(obj(
            json!({"models": {"report": {"source": "claude", "model": "sonnet"}}}),
        ))
        .unwrap();
    d.review_step();
    let search = lock(&d.reviews.search)
        .clone()
        .expect("Claude Code can search");
    let _ = search("look for this");
    let _ = (d.reviews.ask)("write this");
    assert_eq!(
        lock(&model.hows).clone(),
        vec![
            json!(["report", 900.0, true]),
            json!(["report", 420.0, false])
        ]
    );
    assert_eq!(d.review_cfg()["look"], json!(true));
}

// ---------- the faults the Python had here, put right in 0.45.1 ----------

/// porting.md, "The summaries (brief 17)": what was kept as the Python had it, and is put right.
mod fixed_in_0451 {
    use super::*;
    use sturnus_base::{Lang, with_lang};
    use sturnus_deck::api::{Digests as _, Sums as _};
    use sturnus_deck::summaries::Digests;

    /// A part in a world of the test's own: its clock, its model, its sessions, its store of tasks and its service.
    pub(super) struct Part {
        pub h: Here,
        pub clock: Arc<Mutex<f64>>,
        pub model: Arc<Canned>,
        pub store: Arc<Store>,
        pub net: Arc<Net>,
        pub hub: Arc<Hub>,
        pub desk: Arc<Desk>,
    }

    pub(super) fn part(tag: &str, cfg: Value) -> Part {
        part_then(tag, cfg, |_| {})
    }

    /// The same, with BEFORE given the world's folder before the part is made.
    pub(super) fn part_then(tag: &str, cfg: Value, before: impl FnOnce(&Path)) -> Part {
        let h = here(tag);
        std::fs::write(h.root.join("conf/config.json"), cfg.to_string()).unwrap();
        before(&h.root);
        let clock = Arc::new(Mutex::new(T0));
        let (model, desk) = (Canned::new(), Desk::new());
        let (store, net) = (Arc::new(Store::default()), Arc::new(Net::default()));
        let world = p17::stand::world(&h.root, clock.clone(), store.clone(), net.clone());
        let hub = hub(&h.root, world, &model, &desk);
        Part {
            h,
            clock,
            model,
            store,
            net,
            hub,
            desk,
        }
    }

    /// A session at work on a conversation of two lines.
    pub(super) fn session(p: &Part) -> Obj {
        let t = p.h.root.join("t/one.jsonl");
        std::fs::write(
            &t,
            cc("user", "pick a colour") + &cc("assistant", "Red or blue?"),
        )
        .unwrap();
        obj(
            json!({"id": "claude:one", "kind": "claude", "name": "work-1", "cwd": "/r/app", "state": "idle", "at": T0, "transcript": t}),
        )
    }

    #[test]
    fn a_resolved_index_int_cannot_read_is_passed_over_and_the_summary_kept() {
        let p = part("fixed-resolved", json!({}));
        let s = session(&p);
        p.model.say(r#"{"title": "颜色", "summary": "问颜色", "status": "waiting_user", "needs_you": "选一个颜色", "ask_quote": "Red or blue?"}"#);
        p.hub.sums.make(&s, "b1");
        assert_eq!(p.hub.sums.open_asks("claude:one").len(), 1);
        // ('²'.isdigit() is True and int('²') raises: the Python lost this whole summary)
        p.model.say(r#"{"title": "选好了", "summary": "蓝色", "status": "working", "needs_you": "", "resolved": ["²", "①", "1"]}"#);
        p.hub.sums.make(&s, "b2");
        assert_eq!(p.hub.sums.error(), "");
        let row = p.hub.sums.data()["claude:one"].clone();
        assert_eq!(
            (&row["title"], &row["basis"]),
            (&json!("选好了"), &json!("b2"))
        );
        assert_eq!(p.hub.sums.open_asks("claude:one"), Vec::<Obj>::new()); // (the index that is one: resolved)
        assert_eq!(p.hub.sums.asks()[0]["by"], json!("seen"));
    }

    #[test]
    fn an_answer_followed_by_more_words_holding_a_brace_is_read() {
        // (good JSON, then words that hold a '}': the Python's greedy `\{.*\}` took both for one text, and refused
        // it with "Extra data")
        let p = part("fixed-first-value", json!({}));
        let s = session(&p);
        p.model.say(
            r#"好的：{"title": "颜色", "summary": "问颜色", "status": "working", "needs_you": ""} 以上（格式 {title, summary}）"#,
        );
        p.hub.sums.make(&s, "b1");
        assert_eq!(p.hub.sums.error(), "");
        assert_eq!(p.hub.sums.data()["claude:one"]["title"], json!("颜色"));
        // (… and so a report's: the same reader, `answer_of`)
        p.model.say(
            r#"{"goal": "选颜色", "done": [], "now": "", "next": [], "refs": [], "decisions": [], "tasks": []} (as {goal, done})"#,
        );
        p.hub.reports.make(&s, &[], None, None).unwrap();
    }

    #[test]
    fn an_answer_with_a_braced_word_before_it_is_read() {
        // (words before the JSON that hold a brace: read from the first `{`, the answer was refused, here and in the
        // Python)
        let p = part("fixed-braced-word", json!({}));
        let s = session(&p);
        p.model.say(
            r#"Use {branch} for the label. {"title": "颜色", "summary": "问颜色", "status": "working", "needs_you": ""}"#,
        );
        p.hub.sums.make(&s, "b1");
        assert_eq!(p.hub.sums.error(), "");
        assert_eq!(p.hub.sums.data()["claude:one"]["title"], json!("颜色"));
    }

    #[test]
    fn an_answer_with_empty_braces_before_it_is_read_and_not_the_braces() {
        // (`{}` in the words before the JSON: read from the first `{`, the answer was the empty object, and a summary
        // with empty fields was kept where the Python refused the answer)
        let p = part("fixed-empty-braces", json!({}));
        let s = session(&p);
        p.model.say(
            r#"Here {} is it: {"title": "颜色", "summary": "问颜色", "status": "working", "needs_you": ""}"#,
        );
        p.hub.sums.make(&s, "b1");
        assert_eq!(p.hub.sums.error(), "");
        let row = p.hub.sums.data()["claude:one"].clone();
        assert_eq!(
            (&row["title"], &row["summary"]),
            (&json!("颜色"), &json!("问颜色"))
        );
    }

    #[test]
    fn a_report_asks_amail_for_a_scope_s_gone_tasks_once() {
        let p = part("fixed-gone", json!({}));
        let s = session(&p);
        *lock(&p.store.gone) = obj(json!({"p-1": ["旧任务", "删掉的"]}));
        p.model.say(
            r#"{"goal": "选颜色", "done": [], "now": "", "next": [], "refs": [], "decisions": [], "tasks": []}"#,
        );
        p.hub
            .reports
            .make(&s, &[], None, Some(("p-1".into(), "app".into())))
            .unwrap();
        let gone: Vec<Value> = lock(&p.store.ops)
            .iter()
            .filter(|op| op[0] == "gone")
            .cloned()
            .collect();
        assert_eq!(gone, [json!(["gone", "p-1", 20])]);
        let asked = p.model.taken();
        assert!(
            py::py_str(&asked[0][1]).contains("- 旧任务\n- 删掉的"),
            "{asked:?}"
        );
    }

    #[test]
    fn a_service_that_heard_no_text_gives_an_empty_one() {
        // (the Python gave back None for {"text": null}, and /api/stt said "'NoneType' object has no attribute 'strip'")
        let p = part("fixed-stt", json!({}));
        let wav = b"RIFF\0\0\0\0";
        let v = |prov: &str| obj(json!({"provider": prov, "model": "", "url": "", "lang": ""}));
        *lock(&p.net.answers) = [
            json!({"json": {"text": null}}),
            json!({"json": {"text": null}}),
            json!({"json": {"id": "file-1"}}),
            json!({"json": {"id": "tx-1"}}),
            json!({"json": {"status": "completed"}}),
            json!({"json": {"text": null}}),
            json!({"json": {}}),
            json!({"json": {}}),
        ]
        .into_iter()
        .collect();
        for prov in ["openai", "elevenlabs", "soniox"] {
            assert_eq!(
                p.hub
                    .voice
                    .transcribe(wav, "audio/wav", &v(prov), "k")
                    .unwrap(),
                json!(""),
                "{prov}"
            );
        }
        // (a text that is there is given as it is)
        *lock(&p.net.answers) = [json!({"json": {"text": " heard "}})].into_iter().collect();
        assert_eq!(
            p.hub
                .voice
                .transcribe(wav, "audio/wav", &v("openai"), "k")
                .unwrap(),
            json!(" heard ")
        );
    }

    #[test]
    fn an_overview_whose_file_could_not_be_written_is_not_made_and_is_tried_again() {
        let p = part("fixed-digest", json!({}));
        // (where the file goes there is a folder: writing it fails, all else works)
        std::fs::create_dir_all(p.h.root.join("cache/digests.json")).unwrap();
        let ss: Vec<Obj> = ["a", "b"]
            .iter()
            .map(|n| obj(json!({"id": format!("claude:{n}"), "name": format!("work-{n}"), "workspace": "w1", "state": "idle", "at": T0, "title": n})))
            .collect();
        let w = obj(json!({"key": "w1", "name": "garden"}));
        let pname = |_: &Obj| Value::Null;
        let answer = r#"{"headline": "两件事", "items": [{"thing": "前台", "now": "在做", "sessions": ["work-a", "work-b"]}]}"#;
        p.hub.digests.want("w1");
        assert!(p.hub.digests.due("w1", &ss));
        p.model.say(answer);
        p.hub.digests.make(&w, &ss, &pname);
        // (the Python counted it made: the next in two minutes, and never again while the sessions stay as they are)
        assert_eq!(p.hub.digests.next_of("w1"), Some(T0 + 600.0));
        assert!(!p.hub.digests.data().contains_key("w1"));
        assert!(p.hub.digests.view().is_empty());
        let e = py::py_str(&p.hub.digests.errors()["w1"]);
        assert!(e.contains("Error"), "{e}");
        *lock(&p.clock) = T0 + 300.0;
        p.hub.digests.want("w1");
        assert!(!p.hub.digests.due("w1", &ss)); // (not hammered)
        *lock(&p.clock) = T0 + 601.0;
        p.hub.digests.want("w1");
        assert!(p.hub.digests.due("w1", &ss)); // (tried again, as after any failure)
        // once the file can be written, it is made, and kept
        std::fs::remove_dir(p.h.root.join("cache/digests.json")).unwrap();
        p.model.say(answer);
        p.hub.digests.make(&w, &ss, &pname);
        assert_eq!(p.hub.digests.next_of("w1"), Some(T0 + 601.0 + 120.0));
        assert_eq!(p.hub.digests.data()["w1"]["headline"], json!("两件事"));
        assert!(!p.hub.digests.errors().contains_key("w1"));
        assert!(!p.hub.digests.due("w1", &ss));
        let again = Digests::new(
            p17::stand::world(&p.h.root, p.clock.clone(), p.store.clone(), p.net.clone()),
            p.model.clone(),
        );
        assert_eq!(again.data()["w1"]["headline"], json!("两件事"));
    }

    #[test]
    fn a_suggestion_with_an_empty_new_session_offers_none() {
        let p = part("fixed-recommend", json!({}));
        p.model
            .say(r#"{"to": null, "why": "没有合适的", "new": {}}"#);
        let (ok, got) = line(p.hub.recommend("看看测试", "", "").unwrap());
        assert!(ok);
        assert_eq!(got, json!({"to": null, "why": "没有合适的", "new": null}));
    }

    #[test]
    fn a_new_session_s_folder_beside_the_project_s_and_named_alike_is_not_in_it() {
        // (in the project by the path's parts. Fixed in 0.45.1: it was by its text, `/x/game-other` passed for a
        // folder in `/x/game`, and the new session was offered there, outside the project asked about)
        let p = part("fixed-new-folder", json!({}));
        for d in ["game/web", "game-other"] {
            std::fs::create_dir_all(p.h.root.join(d)).unwrap();
        }
        let path = py::realpath(&p.h.root.join("game").to_string_lossy());
        *lock(&p.desk.known.0) = obj(json!({"p1": {"path": path, "name": "game"}}));
        for (cwd, want) in [
            (format!("{path}-other"), path.clone()),
            (format!("{path}/web"), format!("{path}/web")),
            (path.clone(), path.clone()),
            (format!("{path}/"), format!("{path}/")),
        ] {
            let said = json!({"to": null, "why": "新开", "new": {"kind": "claude", "cwd": cwd, "name": "fix-1"}});
            p.model.say(&said.to_string());
            let (ok, got) = line(p.hub.recommend("修 bug", "", "p1").unwrap());
            assert!(ok, "{got}");
            assert_eq!(got["new"]["cwd"], json!(want), "{cwd}");
        }
    }

    #[test]
    fn review_settings_that_are_no_object_are_refused_and_nothing_is_saved() {
        let p = part("fixed-review-set", json!({"theme": "dark"}));
        let file = p.h.root.join("conf/config.json");
        let before = std::fs::read_to_string(&file).unwrap();
        let review = p.hub.cfg.get("review");
        for set in [json!("x"), json!(null), json!([1]), json!(5)] {
            assert_eq!(
                line(p.hub.act("review", &obj(json!({"set": set}))).unwrap()),
                (false, json!("没有这样的设置")),
                "{set}"
            );
        }
        assert_eq!(
            with_lang(Some(Lang::En), || line(
                p.hub.act("review", &obj(json!({"set": "x"}))).unwrap()
            )),
            (false, json!("No such settings"))
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
        assert_eq!(p.hub.cfg.get("review"), review);
        // (settings that are an object are saved as ever)
        assert_eq!(
            line(
                p.hub
                    .act("review", &obj(json!({"set": {"on": false}})))
                    .unwrap()
            ),
            (true, json!("已保存"))
        );
        assert_eq!(p.hub.cfg.get("review")["on"], json!(false));
        assert!(
            std::fs::read_to_string(&file)
                .unwrap()
                .contains("\"review\"")
        );
    }
}

/// porting.md, "The summaries (brief 17)": "Raises in the Python that stop a pass, a page or the collect, where the Rust
/// carries on". Three of its cases, each checked.
mod carries_on {
    use super::fixed_in_0451::{part, part_then, session};
    use super::*;
    use sturnus_deck::api::Sums as _;

    #[test]
    fn settings_whose_voice_is_null_are_read_as_the_usual() {
        // (the Python: `….get('voice', {}).get('provider')` of None in `voice_key`, AttributeError at every
        // `voice_view`, so at every collect)
        // (one world at a time: the settings with no voice at all first, then with a voice that is null)
        let p = part_then("carries-voice", json!({}), |r| {
            std::fs::write(
                r.join("conf/secrets.json"),
                json!({"voice": "sk-old-0123456789"}).to_string(),
            )
            .unwrap()
        });
        let usual = p.hub.voice_view();
        std::fs::write(
            p.h.root.join("conf/config.json"),
            json!({"voice": null}).to_string(),
        )
        .unwrap();
        let world = p17::stand::world(&p.h.root, p.clock.clone(), p.store.clone(), p.net.clone());
        let null = hub(&p.h.root, world, &p.model, &Desk::new());
        assert_eq!(null.cfg.all()["voice"], Value::Null);
        assert_eq!(null.voice.voice_key("openai"), "");
        assert_eq!(null.voice_view(), usual);
    }

    #[test]
    fn summary_and_report_files_that_are_no_object_are_read_as_nothing_kept() {
        // (the Python: `A.get(file, {}) or {}` keeps a list or a text as it is, and the first `.get` of it fails, at
        // every collect)
        let p = part_then("carries-files", json!({}), |r| {
            std::fs::write(r.join("cache/summaries.json"), "[1, 2]").unwrap();
            std::fs::write(r.join("cache/reports.json"), "\"x\"").unwrap();
        });
        assert!(p.hub.sums.data().is_empty());
        assert_eq!(p.hub.sums.get("claude:one"), None);
        assert_eq!(
            api::Reports::get(p.hub.reports.as_ref(), "claude:one"),
            None
        );
        // (and what is made next is kept as it should be)
        let s = session(&p);
        p.model
            .say(r#"{"title": "t", "summary": "s", "status": "working", "needs_you": ""}"#);
        p.hub.sums.make(&s, "b1");
        let kept: Value = serde_json::from_str(
            &std::fs::read_to_string(p.h.root.join("cache/summaries.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(kept["claude:one"]["title"], json!("t"));
    }

    #[test]
    fn a_model_s_role_source_or_key_that_is_no_text_is_refused_or_left_out_in_words() {
        // (the Python: `role not in ROLES` of a list, `'…' not in key` of a number: TypeError, which the action's
        // `except ValueError` lets through)
        let p = part("carries-models", json!({}));
        let act = |b: Value| line(p.hub.act("models", &obj(b)).unwrap());
        assert_eq!(
            act(json!({"role": ["summary"], "source": "codex"})),
            (false, json!("不认识的模型用途"))
        );
        assert_eq!(
            act(json!({"role": "summary", "source": {"codex": 1}})),
            (false, json!("选一个来源"))
        );
        let (ok, said) =
            act(json!({"role": "summary", "source": "codex", "model": "gpt-x", "key": 5}));
        assert!(ok, "{said}");
        assert_eq!(
            p.hub.models_view()["summary"]["label"],
            json!("gpt-x · Codex")
        );
        let secrets =
            std::fs::read_to_string(p.h.root.join("conf/secrets.json")).unwrap_or_default();
        assert!(!secrets.contains("summary"), "{secrets}"); // (no key taken from a number)
    }
}
