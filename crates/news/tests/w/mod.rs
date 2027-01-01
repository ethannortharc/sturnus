//! The world of one test of the news plugin (`W`): a record, settings, secrets, a home, a state folder and the web's
//! tables of the test's own, a clock it moves, and a model that is a stand-in (`Said`): it answers what the test gives
//! it and keeps every prompt. Before anything runs, every place the program would read or write is looked up as the
//! program looks it up and must lie in the test's folder. No test asks a model, a search service or any outside
//! address: what is called is a stand-in on 127.0.0.1 of the test's own (`Stand`), reached only through the test's own
//! way in (the resolver and the door of `fetch::Pages`, the sending of `search`). A message to a send service goes to
//! the test's own sending (`posted`, which answers 200 unless the test gives another), never to the service. What the
//! program says to its log is caught (`log`), to be searched. Whether Codex is on this machine is the test's word
//! (`codex`), never looked for: no test finds or starts the real `codex`.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use serde_json::{Map, Value, json};
use sturnus_deck::access::Access;
use sturnus_deck::api::{Ask, Model};
use sturnus_deck::config::Config;
use sturnus_deck::web::Web;
use sturnus_news::News;
use sturnus_store::Book;

pub type Obj = Map<String, Value>;

pub static SERIAL: Mutex<()> = Mutex::new(());

/// A key of the test's own making, written in parts.
pub const KEY: &str = concat!("sk-", "zq", "made", "up", "Q7w2", "Rt9v", "Xk4m");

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

// ---------- the model, a stand-in ----------

/// One question put to the model: the prompt, the role, whether with the web search, and the model named in place of
/// the role's.
#[derive(Clone, Debug)]
pub struct Asked {
    pub prompt: String,
    pub role: String,
    pub search: bool,
    /// Asked as a prompt with text from outside is (`Ask::bare`).
    pub bare: bool,
    pub m: Option<Obj>,
    /// The key given beside the model named (`Ask::key`).
    pub key: Option<String>,
    pub timeout: Option<f64>,
}

/// How the stand-in answers: from a list the test gives, in order, or by a function of the question.
type By = Box<dyn Fn(&Asked) -> Result<String, String> + Send + Sync>;

#[derive(Default)]
pub struct Said {
    pub asked: Mutex<Vec<Asked>>,
    pub answers: Mutex<VecDeque<Result<String, String>>>,
    pub by: Mutex<Option<By>>,
    /// Held while a question is answered (a test that wants a run to stay in the middle holds it).
    pub gate: Mutex<()>,
    /// The role's model keeps tools, as Codex's command line does: it cannot be asked bare.
    pub tools: std::sync::atomic::AtomicBool,
}

impl Said {
    pub fn give(&self, a: &str) {
        self.answers.lock().unwrap().push_back(Ok(a.to_string()));
    }
    pub fn fail(&self, why: &str) {
        self.answers.lock().unwrap().push_back(Err(why.to_string()));
    }
    pub fn answer_by(&self, f: impl Fn(&Asked) -> Result<String, String> + Send + Sync + 'static) {
        *self.by.lock().unwrap() = Some(Box::new(f));
    }
    pub fn asked(&self) -> Vec<Asked> {
        self.asked.lock().unwrap().clone()
    }
}

impl Model for Said {
    fn ask(&self, prompt: &str, role: &str, how: &Ask) -> anyhow::Result<String> {
        let q = Asked {
            prompt: prompt.to_string(),
            role: role.to_string(),
            search: how.search,
            bare: how.bare,
            m: how.m.clone(),
            key: how.key.clone(),
            timeout: how.timeout,
        };
        self.asked.lock().unwrap().push(q.clone());
        let _held = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        let got = match &*self.by.lock().unwrap() {
            Some(f) => f(&q),
            None => self
                .answers
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| Err("the test gave no answer".into())),
        };
        got.map_err(|e| anyhow::anyhow!(e))
    }

    fn can_search(&self, _role: &str) -> bool {
        true
    }

    fn can_bare(&self, _role: &str) -> bool {
        !self.tools.load(std::sync::atomic::Ordering::Relaxed)
    }
}

// ---------- a stand-in server ----------

/// What the stand-in was sent: the method, the path, the headers (as they came) and the body, every byte of it.
#[derive(Clone, Debug)]
pub struct Got {
    pub method: String,
    pub path: String,
    pub heads: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub raw: Vec<u8>,
}

impl Got {
    pub fn head(&self, name: &str) -> Option<&str> {
        self.heads
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// What the stand-in answers a path with: a status, headers and a body.
#[derive(Clone, Debug)]
pub struct Reply {
    pub status: u16,
    pub heads: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn ok(kind: &str, body: impl Into<Vec<u8>>) -> Reply {
        Reply {
            status: 200,
            heads: vec![("Content-Type".into(), kind.into())],
            body: body.into(),
        }
    }
    pub fn status(s: u16) -> Reply {
        Reply {
            status: s,
            heads: vec![],
            body: b"no".to_vec(),
        }
    }
    pub fn to(s: u16, location: &str) -> Reply {
        Reply {
            status: s,
            heads: vec![("Location".into(), location.into())],
            body: vec![],
        }
    }
}

/// A server on 127.0.0.1, of a port of its own, that answers each path as the test set it (404 for any other) and
/// keeps every request: ended when it is dropped.
pub struct Stand {
    pub port: u16,
    pub got: Arc<Mutex<Vec<Got>>>,
    pub paths: Arc<Mutex<Vec<(String, Reply)>>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

fn take(mut c: TcpStream, got: Arc<Mutex<Vec<Got>>>, paths: Arc<Mutex<Vec<(String, Reply)>>>) {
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
    let path = first.get(1).unwrap_or(&"").to_string();
    got.lock().unwrap().push(Got {
        method: first.first().unwrap_or(&"").to_string(),
        path: path.clone(),
        heads,
        body: raw[end..].to_vec(),
        raw: raw.clone(),
    });
    let bare = path.split('?').next().unwrap_or("").to_string();
    let reply = paths
        .lock()
        .unwrap()
        .iter()
        .find(|(p, _)| *p == bare || *p == path)
        .map(|(_, r)| r.clone())
        .unwrap_or_else(|| Reply::status(404));
    let mut out = format!("HTTP/1.1 {} X\r\n", reply.status);
    for (k, v) in &reply.heads {
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    out.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n",
        reply.body.len()
    ));
    let mut bytes = out.into_bytes();
    bytes.extend_from_slice(&reply.body);
    let _ = c.write_all(&bytes);
}

impl Stand {
    pub fn new() -> Stand {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let got: Arc<Mutex<Vec<Got>>> = Arc::default();
        let paths: Arc<Mutex<Vec<(String, Reply)>>> = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let (g, p, s) = (got.clone(), paths.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            for c in l.incoming() {
                if s.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(c) = c else { continue };
                let (g, p) = (g.clone(), p.clone());
                std::thread::spawn(move || take(c, g, p));
            }
        });
        Stand {
            port,
            got,
            paths,
            stop,
            thread: Some(thread),
        }
    }

    /// PATH answered with R from now on.
    pub fn on(&self, path: &str, r: Reply) {
        let mut p = self.paths.lock().unwrap();
        p.retain(|(x, _)| x != path);
        p.push((path.to_string(), r));
    }

    pub fn got(&self) -> Vec<Got> {
        self.got.lock().unwrap().clone()
    }

    /// Where it is: 127.0.0.1 and its port.
    pub fn addr(&self) -> std::net::SocketAddr {
        std::net::SocketAddr::from(([127, 0, 0, 1], self.port))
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

// ---------- the world ----------

pub struct W {
    pub dir: PathBuf,
    /// Every message's request the plugin sent (to the test's own sending, which answers 200).
    pub posted: Arc<Mutex<Vec<sturnus_news::files::Built>>>,
    pub book: Arc<Book>,
    pub web: Arc<Web>,
    pub config: Arc<Config>,
    pub cookie: String,
    pub clock: Arc<Mutex<f64>>,
    pub said: Arc<Said>,
    /// Whether Codex is on this machine, as the plugin is told (false to begin with).
    pub codex: Arc<AtomicBool>,
    pub _tmp: tempfile::TempDir,
    pub _env: Env,
    pub _one: MutexGuard<'static, ()>,
}

/// A moment by this machine's clock.
pub fn at(y: i32, m: i32, d: i32, h: i32, mi: i32) -> f64 {
    sturnus_base::py::mktime(y, m, d, h, mi, 0).unwrap()
}

impl W {
    pub fn new() -> W {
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
            Arc::new(sturnus_deck::tailnet::NoTailnet),
            dir.join("web"),
        ));
        let cookie = format!(
            "deck={}",
            web.access.login(&web.access.token(), "browser").0.unwrap()
        );
        W {
            book: Arc::new(Book::new(Some(&dir.join("state/sessions.db"))).unwrap()),
            config: Arc::new(Config::load_at(&dir.join("conf/config.json"))),
            web,
            cookie,
            clock: Arc::new(Mutex::new(at(2026, 3, 10, 12, 0))),
            said: Arc::default(),
            codex: Arc::default(),
            posted: Arc::default(),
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

    /// Whether Codex is found, as the test says it (`codex`).
    pub fn codex_fn(&self) -> sturnus_news::Found {
        let c = self.codex.clone();
        Arc::new(move || c.load(Ordering::SeqCst))
    }

    /// The test's own sending of a message: kept in `posted`, answered 200; nothing leaves this process.
    pub fn posting(&self) -> sturnus_news::send::Post {
        let p = self.posted.clone();
        Arc::new(move |b, _| {
            p.lock().unwrap().push(b.clone());
            Ok((200, br#"{"id": "made-up"}"#.to_vec()))
        })
    }

    /// The plugin over the test's record, settings, model and clock, not loaded on a kernel; its messages sent to the
    /// test's own sending, its one more try after 30 ms.
    pub fn news(&self) -> News {
        let mut n = News::new(
            self.book.clone(),
            self.clock_fn(),
            self.config.clone(),
            self.said.clone(),
        )
        .unwrap();
        n.post = self.posting();
        n.post_again = Duration::from_millis(30);
        n.codex = self.codex_fn();
        n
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
}

/// A newsletter as the page sends it: NAME, the topics (name, what is wanted), and the rest as given in MORE.
pub fn letter_body(name: &str, topics: &[(&str, &str)], more: Value) -> Obj {
    let mut b = json!({
        "name": name,
        "topics": topics.iter().map(|(n, w)| json!({"name": n, "want": w})).collect::<Vec<_>>(),
        "when": {"kind": "day", "at": "07:30"},
    });
    if let (Some(o), Value::Object(m)) = (b.as_object_mut(), more) {
        o.extend(m);
    }
    b.as_object().unwrap().clone()
}

/// Whether the bytes B hold the text T.
pub fn holds(b: &[u8], t: &str) -> bool {
    b.windows(t.len()).any(|w| w == t.as_bytes())
}

// ---------- on a kernel, through the deck's own tables ----------

impl W {
    /// What the plugin stands on, as a plugin: the record, the web's tables, the settings, the model.
    pub fn below(&self) -> std::rc::Rc<dyn sturnus_kernel::Plugin> {
        let (book, web, config) = (self.book.clone(), self.web.clone(), self.config.clone());
        let model: Arc<dyn Model> = self.said.clone();
        sturnus_kernel::plugin_fn("below", sturnus_kernel::Inject::default(), move |ctx, _| {
            ctx.provide(sturnus_deck::api::STORE, book.clone())?;
            ctx.provide(sturnus_deck::api::WEB, web.clone())?;
            ctx.provide(sturnus_deck::api::CONFIG, config.clone())?;
            ctx.provide(sturnus_deck::api::MODELS, Arc::new(model.clone()))?;
            Ok(())
        })
    }

    /// The plugin's own parts for a kernel: the test's clock, and the test's own sending of a message.
    pub fn parts(&self) -> sturnus_news::Parts {
        sturnus_news::Parts {
            clock: self.clock_fn(),
            post: Some(self.posting()),
            codex: Some(self.codex_fn()),
            ..sturnus_news::Parts::real()
        }
    }

    /// A request as a browser or a phone sends it, with HEADS beside the deck's own, through the deck's tables.
    pub fn ask(
        &self,
        method: &str,
        path: &str,
        body: &Value,
        heads: &[(&str, &str)],
        lang: &str,
    ) -> sturnus_deck::web::Answer {
        let mut h = vec![
            ("Host", "127.0.0.1:7788"),
            ("X-Deck", "1"),
            ("X-Lang", lang),
        ];
        h.extend_from_slice(heads);
        let mut req = sturnus_deck::web::Req::new(method, path, "127.0.0.1", &h);
        if method == "POST" {
            req.body = body.to_string().into_bytes();
        }
        self.web.handle(&req)
    }

    pub fn get_as(&self, path: &str, heads: &[(&str, &str)]) -> (u16, Value) {
        let a = self.ask("GET", path, &Value::Null, heads, "en");
        (
            a.status,
            serde_json::from_slice(&a.body).unwrap_or(Value::Null),
        )
    }

    pub fn post_as(&self, path: &str, body: Value, heads: &[(&str, &str)]) -> (u16, Value) {
        let a = self.ask("POST", path, &body, heads, "en");
        (
            a.status,
            serde_json::from_slice(&a.body).unwrap_or(Value::Null),
        )
    }

    /// GET PATH as the signed-in browser.
    pub fn get(&self, path: &str) -> (u16, Value) {
        self.get_as(path, &[("Cookie", self.cookie.as_str())])
    }

    pub fn post(&self, path: &str, body: Value) -> (u16, Value) {
        self.post_as(path, body, &[("Cookie", self.cookie.as_str())])
    }

    /// A phone paired, and its key.
    pub fn phone_key(&self) -> String {
        let code = self.web.access.pair_code().unwrap();
        self.web.access.pair(&code, "test phone", "本机").0.unwrap()
    }
}

pub fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .unwrap()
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

/// A tailnet on which this machine has the made-up name NAME (the link back an issue carries leads there).
pub struct Named(pub String);

impl sturnus_deck::tailnet::Tailnet for Named {
    fn this(&self) -> (Option<String>, Option<String>) {
        (Some(self.0.clone()), None)
    }
    fn ips(&self) -> Vec<String> {
        vec![]
    }
    fn login(&self, _ip: &str) -> Option<(Option<String>, Option<String>)> {
        None
    }
}
