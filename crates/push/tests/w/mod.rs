//! The world of one test of the push plugin (`W`): a record, settings, secrets, a home and the web's tables of the
//! test's own, sessions the test sets, a clock it moves, and a stand-in destination on 127.0.0.1 that keeps what it was
//! sent (`Stand`). Before anything runs, every place the program would read or write is looked up as the program looks
//! it up and must lie in the test's folder; and no push may go anywhere but the stand-in (every destination a test
//! sets is on 127.0.0.1). What the program says to its log is caught (`log`), to be searched.
#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use serde_json::{Map, Value, json};
use sturnus_deck::access::Access;
use sturnus_deck::api;
use sturnus_deck::config::Config;
use sturnus_deck::tailnet::Tailnet;
use sturnus_deck::web::{Answer, Asked, Came, Req, Web};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_push::Push;
use sturnus_store::Book;

pub type Obj = Map<String, Value>;

pub static SERIAL: Mutex<()> = Mutex::new(());

/// A token of the test's own making, written in parts.
pub const TOKEN: &str = concat!("tk_", "zq", "madeup", "7Hc2", "9xQe", "Lm4v");

/// Environment variables set for a test and put back as they were when it ends.
pub struct Env(pub Vec<(&'static str, Option<std::ffi::OsString>)>);

impl Env {
    pub fn set(&mut self, k: &'static str, v: &Path) {
        self.0.push((k, std::env::var_os(k)));
        // SAFETY: every test of this binary holds `SERIAL` while it runs.
        unsafe { std::env::set_var(k, v) };
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        for (k, v) in self.0.drain(..).rev() {
            // SAFETY: as in `set`.
            unsafe {
                match v {
                    Some(v) => std::env::set_var(k, v),
                    None => std::env::remove_var(k),
                }
            }
        }
    }
}

// ---------- what the program says to its log ----------

static LOG: Mutex<String> = Mutex::new(String::new());

struct Catch;

struct Fields(String);

impl tracing::field::Visit for Fields {
    fn record_debug(&mut self, f: &tracing::field::Field, v: &dyn std::fmt::Debug) {
        self.0.push_str(&format!("{}={v:?} ", f.name()));
    }
}

impl tracing::Subscriber for Catch {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, e: &tracing::Event<'_>) {
        let mut f = Fields(String::new());
        e.record(&mut f);
        let mut log = LOG.lock().unwrap_or_else(|e| e.into_inner());
        log.push_str(&f.0);
        log.push('\n');
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

/// What was said to the log since the test began.
pub fn log() -> String {
    LOG.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

// ---------- a stand-in destination ----------

/// What the stand-in was sent: the method, the path, the headers (as they came) and the body.
#[derive(Clone, Debug)]
pub struct Got {
    pub method: String,
    pub path: String,
    pub heads: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// Every byte of it, as it came.
    pub raw: Vec<u8>,
}

impl Got {
    /// The header NAME (any case), when it came.
    pub fn head(&self, name: &str) -> Option<&str> {
        self.heads
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// How the stand-in answers: with a status, not at all (it holds the connection open until it is let go), or by
/// closing the connection once it has the request (a network that fails under the client).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Status(u16),
    Silent,
    Hangup,
}

/// A destination on 127.0.0.1, of a port of its own, that keeps every request: ended when it is dropped.
pub struct Stand {
    pub port: u16,
    pub got: Arc<Mutex<Vec<Got>>>,
    pub mode: Arc<Mutex<Mode>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

fn take(mut c: TcpStream, got: Arc<Mutex<Vec<Got>>>, mode: Mode, stop: Arc<AtomicBool>) {
    let _ = c.set_read_timeout(Some(Duration::from_secs(5)));
    let mut raw: Vec<u8> = Vec::new();
    let mut buf = [0u8; 4096];
    let end = loop {
        if let Some(i) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        match c.read(&mut buf) {
            Ok(0) | Err(_) => return,
            Ok(n) => raw.extend_from_slice(&buf[..n]),
        }
    };
    let head = String::from_utf8_lossy(&raw[..end]).into_owned();
    let mut lines = head.split("\r\n");
    let first: Vec<&str> = lines.next().unwrap_or("").split(' ').collect();
    let heads: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect();
    let len: usize = heads
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(0);
    while raw.len() < end + len {
        match c.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => raw.extend_from_slice(&buf[..n]),
        }
    }
    got.lock().unwrap().push(Got {
        method: first.first().unwrap_or(&"").to_string(),
        path: first.get(1).unwrap_or(&"").to_string(),
        heads,
        body: raw[end..].to_vec(),
        raw: raw.clone(),
    });
    match mode {
        Mode::Status(s) => {
            let _ = c.write_all(
                format!("HTTP/1.1 {s} X\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
                    .as_bytes(),
            );
        }
        Mode::Silent => {
            for _ in 0..600 {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        Mode::Hangup => {
            let _ = c.shutdown(std::net::Shutdown::Both);
        }
    }
}

impl Stand {
    pub fn new(mode: Mode) -> Stand {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let got: Arc<Mutex<Vec<Got>>> = Arc::default();
        let mode = Arc::new(Mutex::new(mode));
        let stop = Arc::new(AtomicBool::new(false));
        let (g, m, s) = (got.clone(), mode.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            for c in l.incoming() {
                if s.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(c) = c else { continue };
                let (g, md, s) = (g.clone(), *m.lock().unwrap(), s.clone());
                std::thread::spawn(move || take(c, g, md, s));
            }
        });
        Stand {
            port,
            got,
            mode,
            stop,
            thread: Some(thread),
        }
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    pub fn got(&self) -> Vec<Got> {
        self.got.lock().unwrap().clone()
    }

    pub fn set(&self, mode: Mode) {
        *self.mode.lock().unwrap() = mode;
    }
}

impl Drop for Stand {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

// ---------- the sessions ----------

/// The sessions as the test sets them: all of the last collect, and the state's `kept`.
#[derive(Default)]
pub struct Rows {
    pub everyone: Mutex<Arc<Vec<Obj>>>,
    pub state: Mutex<Arc<Obj>>,
}

impl Rows {
    pub fn set(&self, rows: Vec<Value>, kept: Vec<Value>) {
        *self.everyone.lock().unwrap() = Arc::new(
            rows.into_iter()
                .map(|v| v.as_object().unwrap().clone())
                .collect(),
        );
        let mut st = Obj::new();
        st.insert("kept".into(), Value::Array(kept));
        *self.state.lock().unwrap() = Arc::new(st);
    }
}

impl api::Sessions for Rows {
    fn find(&self, sid: &str) -> Option<Obj> {
        self.everyone
            .lock()
            .unwrap()
            .iter()
            .find(|s| s.get("id").and_then(Value::as_str) == Some(sid))
            .cloned()
    }
    fn find_name(&self, _name: &str) -> Option<Obj> {
        None
    }
    fn note(&self, _text: &str, _ok: bool) {}
    fn say(&self, _b: &Obj) -> anyhow::Result<api::Done> {
        unimplemented!("the push plugin says nothing to a session")
    }
    fn everyone(&self) -> Arc<Vec<Obj>> {
        self.everyone.lock().unwrap().clone()
    }
    fn all(&self) -> Arc<Vec<Obj>> {
        self.everyone()
    }
    fn everyone_update(&self, _sid: &str, _fields: Obj) {}
    fn state(&self) -> Arc<Obj> {
        self.state.lock().unwrap().clone()
    }
    fn state_put(&self, _keys: Obj) {}
    fn changed_notify(&self) {}
    fn changed_wait(&self, _secs: f64) {}
    fn launched_put(&self, _marker: &str, _l: Obj) {}
    fn launched_kept(&self, _kid: &str) -> bool {
        false
    }
    fn pending_put(&self, _marker: &str, _name: &str) {}
    fn linking_put(&self, _marker: &str, _l: Obj) {}
    fn projects(&self) -> Arc<dyn api::Projects> {
        unimplemented!("the push plugin asks nothing of the projects")
    }
    fn talk_all(&self) -> Vec<Obj> {
        vec![]
    }
}

/// A machine on a tailnet of the test's own making: nothing is asked of Tailscale.
pub struct Net;

impl Tailnet for Net {
    fn this(&self) -> (Option<String>, Option<String>) {
        (
            Some("deck-box.example-tail.ts.net".into()),
            Some("someone@example.invalid".into()),
        )
    }
    fn ips(&self) -> Vec<String> {
        vec!["100.64.0.9".into()]
    }
    fn login(&self, _ip: &str) -> Option<(Option<String>, Option<String>)> {
        None
    }
}

/// The machine on the tailnet of `Net`, that counts how often it is asked who it is (`phone_url` asks it, and only
/// it, for the deck's address from the phone).
#[derive(Default)]
pub struct Counted(pub std::sync::atomic::AtomicUsize);

impl Counted {
    pub fn asked(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}

impl Tailnet for Counted {
    fn this(&self) -> (Option<String>, Option<String>) {
        self.0.fetch_add(1, Ordering::SeqCst);
        Net.this()
    }
    fn ips(&self) -> Vec<String> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Net.ips()
    }
    fn login(&self, ip: &str) -> Option<(Option<String>, Option<String>)> {
        Net.login(ip)
    }
}

/// A tailnet whose look-up fails as a fault of the program would: asked from the sending thread (for a push that
/// carries a link), it ends that thread in the middle.
pub struct Broken;

impl Tailnet for Broken {
    fn this(&self) -> (Option<String>, Option<String>) {
        panic!("a fault of the test's own making, in the middle of a send");
    }
    fn ips(&self) -> Vec<String> {
        vec![]
    }
    fn login(&self, _ip: &str) -> Option<(Option<String>, Option<String>)> {
        None
    }
}

/// A session that waits on the person since SINCE: stopped at a permission prompt, with what it asks in it.
pub fn waiting(id: &str, name: &str, since: f64) -> Value {
    json!({
        "id": id, "name": name, "kind": "claude", "state": "waiting", "since": since, "at": since,
        "prompting": true, "tool": "Bash", "tool_at": since - 1.0, "tool_end": since - 0.5,
        "waiting_for": "Bash: zebra-command --wipe /srv/quokka-file.db",
        "asking": {"tool": "Bash", "input": {"command": "zebra-command --wipe /srv/quokka-file.db"}, "at": since},
        "cwd": "/home/someone/yakfolder-project", "home": "/home/someone/yakfolder-project",
        "summary": "Wants to run the wombat-step", "title": "",
    })
}

pub struct W {
    pub dir: PathBuf,
    pub book: Arc<Book>,
    pub web: Arc<Web>,
    pub config: Arc<Config>,
    pub cookie: String,
    pub clock: Arc<Mutex<f64>>,
    pub rows: Arc<Rows>,
    pub notes: Arc<Mutex<Vec<String>>>,
    pub _tmp: tempfile::TempDir,
    pub _env: Env,
    pub _one: MutexGuard<'static, ()>,
}

/// A moment at noon.
pub fn noon(y: i32, m: i32, d: i32) -> f64 {
    sturnus_base::py::mktime(y, m, d, 12, 0, 0).unwrap()
}

impl W {
    pub fn new() -> W {
        W::on(Arc::new(sturnus_deck::tailnet::NoTailnet))
    }

    /// The world, with TAILNET.
    pub fn on(tailnet: Arc<dyn Tailnet>) -> W {
        let one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        static CAUGHT: OnceLock<()> = OnceLock::new();
        CAUGHT.get_or_init(|| {
            let _ = tracing::subscriber::set_global_default(Catch);
        });
        LOG.lock().unwrap_or_else(|e| e.into_inner()).clear();
        sturnus_base::lang::set_work_lang(sturnus_base::Lang::Zh);
        let tmp = tempfile::tempdir().unwrap();
        let dir = std::fs::canonicalize(tmp.path()).unwrap();
        let mut env = Env(vec![]);
        for d in ["mail", "home", "state", "cache", "conf", "web", "tmp"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        env.set("HOME", &dir.join("home"));
        env.set("AMAIL_HOME", &dir.join("mail"));
        env.set("STURNUS_CONF", &dir.join("conf/config.json"));
        env.set("STURNUS_CACHE", &dir.join("cache"));
        env.set("STURNUS_TASKS", &dir.join("state/tasks.db"));
        env.set("STURNUS_SESSIONS", &dir.join("state/sessions.db"));
        env.set("TMPDIR", &dir.join("tmp"));
        // (the harness's own check: every place the program goes to is the test's)
        for (what, p) in [
            ("mail home", sturnus_base::paths::mail_home()),
            ("settings", sturnus_base::paths::conf()),
            ("secrets", sturnus_publish::secrets::folder()),
            ("cache", sturnus_base::paths::cache()),
            ("record", sturnus_base::paths::sessions_db()),
            ("home", sturnus_base::paths::home()),
        ] {
            assert!(
                p.starts_with(&dir),
                "the {what} is not the test's own: {}",
                p.display()
            );
        }
        std::fs::write(dir.join("conf/config.json"), "{}").unwrap();
        std::fs::write(dir.join("web/index.html"), "<title>Sturnus</title>").unwrap();
        std::fs::write(dir.join("web/login.html"), "<title>sign in</title>").unwrap();
        let web = Arc::new(Web::new(
            Arc::new(Access::open(&dir.join("state/access.json")).unwrap()),
            tailnet,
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
            book: Arc::new(Book::new(Some(&dir.join("state/sessions.db"))).unwrap()),
            config: Arc::new(Config::load_at(&dir.join("conf/config.json"))),
            web,
            cookie,
            clock: Arc::new(Mutex::new(noon(2026, 3, 10))),
            rows: Arc::default(),
            notes,
            dir,
            _tmp: tmp,
            _env: env,
            _one: one,
        }
    }

    pub fn now(&self) -> f64 {
        *self.clock.lock().unwrap()
    }

    pub fn set_now(&self, t: f64) {
        *self.clock.lock().unwrap() = t;
    }

    pub fn later(&self, s: f64) {
        *self.clock.lock().unwrap() += s;
    }

    pub fn clock_fn(&self) -> Arc<dyn Fn() -> f64 + Send + Sync> {
        let c = self.clock.clone();
        Arc::new(move || *c.lock().unwrap())
    }

    /// The plugin over the test's record, settings, sessions and clock, not loaded on a kernel; a try given 400 ms
    /// and the pause before the second 50 ms.
    pub fn push(&self) -> Push {
        let rows = self.rows.clone();
        let mut p = Push::new(
            self.book.clone(),
            self.clock_fn(),
            self.config.clone(),
            Arc::new(move || {
                use sturnus_deck::api::Sessions;
                (rows.everyone(), rows.state())
            }),
            self.web.tailnet.clone(),
            sturnus_publish::secrets::Secrets::files(sturnus_publish::secrets::folder()),
        )
        .unwrap();
        p.try_for = Duration::from_millis(400);
        p.again_after = Duration::from_millis(50);
        p
    }

    /// The plugin's own parts for a kernel: the test's clock, and the short tries.
    pub fn parts(&self) -> sturnus_push::Parts {
        sturnus_push::Parts {
            clock: self.clock_fn(),
            secrets: None,
            try_for: Some(Duration::from_millis(400)),
            again_after: Some(Duration::from_millis(50)),
        }
    }

    /// What the plugin stands on, as a plugin: the record, the web's tables, the settings, the sessions.
    pub fn below(&self) -> Rc<dyn Plugin> {
        let (book, web, config) = (self.book.clone(), self.web.clone(), self.config.clone());
        let rows: Arc<dyn api::Sessions> = self.rows.clone();
        plugin_fn("below", Inject::default(), move |ctx, _| {
            ctx.provide(api::STORE, book.clone())?;
            ctx.provide(api::WEB, web.clone())?;
            ctx.provide(api::CONFIG, config.clone())?;
            ctx.provide(api::SESSIONS, Arc::new(rows.clone()))?;
            Ok(())
        })
    }

    /// The settings saved as the person's page saves them (signed in), in the page's language LANG, by a part made
    /// for it (the settings and the secrets are the world's, whichever part saves them).
    pub fn settle(&self, body: Value, lang: &str) -> Value {
        let mut body = body;
        body["do"] = json!("set");
        let cookie = self.cookie.clone();
        self.act(&self.push(), body, &[("Cookie", cookie.as_str())], lang)
    }

    /// `GET /api/push` of the part P, as the signed-in browser asks for it, in LANG.
    pub fn get_answer_in(&self, p: &Push, lang: &str) -> (u16, Value) {
        let cookie = self.cookie.clone();
        let req = Req::new(
            "GET",
            "/api/push",
            "127.0.0.1",
            &[("Host", "127.0.0.1:7788"), ("Cookie", cookie.as_str())],
        );
        let came = Came {
            via: "本机".into(),
            https: false,
        };
        let body = Value::Null;
        let asked = Asked {
            req: &req,
            came: &came,
            body: &body,
        };
        let lang = if lang == "en" {
            sturnus_base::Lang::En
        } else {
            sturnus_base::Lang::Zh
        };
        let a = sturnus_base::with_lang(Some(lang), || p.answer(&self.web, &asked));
        (
            a.status,
            serde_json::from_slice(&a.body).unwrap_or(Value::Null),
        )
    }

    pub fn get_answer(&self, p: &Push) -> (u16, Value) {
        self.get_answer_in(p, "en")
    }

    /// What became of the last push, as the settings show it.
    pub fn get_last(&self, p: &Push) -> Value {
        self.get_answer(p).1["last"].clone()
    }

    /// What became of the last push, as the record keeps it (asked of no part: no look-up of the deck's address).
    pub fn store_last(&self) -> Value {
        sturnus_push::store::meta(&self.book, "last")
            .unwrap()
            .unwrap_or(Value::Null)
    }

    /// The plugin's action called as the web's tables call it, with HEADS (a sign-in, a phone's key), in LANG.
    pub fn act(&self, p: &Push, body: Value, heads: &[(&str, &str)], lang: &str) -> Value {
        let mut h = vec![("Host", "127.0.0.1:7788")];
        h.extend_from_slice(heads);
        let req = Req::new("POST", "/api/push", "127.0.0.1", &h);
        let came = Came {
            via: "本机".into(),
            https: false,
        };
        let asked = Asked {
            req: &req,
            came: &came,
            body: &body,
        };
        let lang = if lang == "en" {
            sturnus_base::Lang::En
        } else {
            sturnus_base::Lang::Zh
        };
        match sturnus_base::with_lang(Some(lang), || p.act(&self.web, &asked)).unwrap() {
            (ok, sturnus_deck::web::Reply::Data(d)) => {
                let mut d = Value::Object(d);
                d["ok"] = json!(ok);
                d
            }
            (ok, sturnus_deck::web::Reply::Msg(m)) => json!({"ok": ok, "msg": m}),
        }
    }

    /// A request as a browser or a phone sends it, with HEADS beside the deck's own.
    pub fn ask(
        &self,
        method: &str,
        path: &str,
        body: &Value,
        heads: &[(&str, &str)],
        lang: &str,
    ) -> Answer {
        let mut h = vec![
            ("Host", "127.0.0.1:7788"),
            ("X-Deck", "1"),
            ("X-Lang", lang),
        ];
        h.extend_from_slice(heads);
        let mut req = Req::new(method, path, "127.0.0.1", &h);
        if method == "POST" {
            req.body = body.to_string().into_bytes();
        }
        self.web.handle(&req)
    }

    pub fn get_as(&self, path: &str, heads: &[(&str, &str)]) -> (u16, Value) {
        let a = self.ask("GET", path, &Value::Null, heads, "zh");
        (
            a.status,
            serde_json::from_slice(&a.body).unwrap_or(Value::Null),
        )
    }

    pub fn post_as(
        &self,
        path: &str,
        body: Value,
        heads: &[(&str, &str)],
        lang: &str,
    ) -> (u16, Value) {
        let a = self.ask("POST", path, &body, heads, lang);
        (
            a.status,
            serde_json::from_slice(&a.body).unwrap_or(Value::Null),
        )
    }

    /// GET PATH as the signed-in browser.
    pub fn get(&self, path: &str) -> (u16, Value) {
        self.get_as(path, &[("Cookie", self.cookie.as_str())])
    }

    /// A phone paired, and its key.
    pub fn phone_key(&self) -> String {
        let code = self.web.access.pair_code().unwrap();
        self.web.access.pair(&code, "test phone", "本机").0.unwrap()
    }

    /// Every byte of the record as it lies on the disk, its journal with it.
    pub fn record_bytes(&self) -> Vec<u8> {
        let mut all = Vec::new();
        for x in ["", "-wal", "-journal"] {
            if let Ok(b) = std::fs::read(self.dir.join(format!("state/sessions.db{x}"))) {
                all.extend(b);
            }
        }
        all
    }

    /// Every file under the test's folder but the secrets', each with its bytes.
    pub fn files_but_secrets(&self) -> Vec<(PathBuf, Vec<u8>)> {
        fn walk(d: &Path, skip: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.starts_with(skip) {
                    continue;
                }
                if p.is_dir() {
                    walk(&p, skip, out);
                } else if let Ok(b) = std::fs::read(&p) {
                    out.push((p, b));
                }
            }
        }
        let mut out = vec![];
        walk(&self.dir, &sturnus_publish::secrets::folder(), &mut out);
        out
    }
}

/// Whether HAYSTACK holds NEEDLE.
pub fn holds(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|w| w == needle.as_bytes())
}

/// Waits until COND holds, for as long as five seconds.
pub fn until(what: &str, cond: impl Fn() -> bool) {
    for _ in 0..500 {
        if cond() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("it did not come about: {what}");
}

/// Waits (letting the kernel's thread work) until COND holds, for as long as five seconds.
pub async fn until_async(what: &str, cond: impl Fn() -> bool) {
    for _ in 0..250 {
        if cond() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("it did not come about: {what}");
}

pub fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .unwrap()
}

/// A pass, and the send it began waited for.
pub fn pass(p: &Push) {
    p.pass_once().unwrap();
    until("the push sent", || {
        !p.sending.load(std::sync::atomic::Ordering::SeqCst)
    });
}
