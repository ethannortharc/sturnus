//! The world of one test of the usage plugin (`W`): a record, a mail home, settings, a home and the web's tables of the
//! test's own, and the plugin over them. Before anything runs, every place the program would read or write is looked
//! up as the program looks it up and must lie in the test's folder: nothing real is reached.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::{Value, json};
use sturnus_deck::access::Access;
use sturnus_deck::api;
use sturnus_deck::config::Config;
use sturnus_deck::tailnet::NoTailnet;
use sturnus_deck::web::{Answer, Asked, Came, Req, Web};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_store::Book;
use sturnus_usage::Usage;

pub static SERIAL: Mutex<()> = Mutex::new(());

/// Environment variables set for a test and put back as they were when it ends.
pub struct Env(pub Vec<(&'static str, Option<std::ffi::OsString>)>);

impl Env {
    pub fn set(&mut self, k: &'static str, v: &Path) {
        self.0.push((k, std::env::var_os(k)));
        // SAFETY: every test of this binary holds `SERIAL` while it runs.
        unsafe { std::env::set_var(k, v) };
    }

    pub fn unset(&mut self, k: &'static str) {
        self.0.push((k, std::env::var_os(k)));
        // SAFETY: as in `set`.
        unsafe { std::env::remove_var(k) };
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

pub struct W {
    pub dir: PathBuf,
    pub mail: PathBuf,
    pub book: Arc<Book>,
    pub web: Arc<Web>,
    pub config: Arc<Config>,
    pub cookie: String,
    pub clock: Arc<Mutex<f64>>,
    pub _tmp: tempfile::TempDir,
    pub _env: Env,
    pub _one: MutexGuard<'static, ()>,
}

/// A moment at noon, the day it falls in is the person's day by any clock.
pub fn noon(y: i32, m: i32, d: i32) -> f64 {
    sturnus_base::py::mktime(y, m, d, 12, 0, 0).unwrap()
}

impl W {
    pub fn new() -> W {
        let one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        sturnus_base::lang::set_work_lang(sturnus_base::Lang::En);
        let tmp = tempfile::tempdir().unwrap();
        let dir = std::fs::canonicalize(tmp.path()).unwrap();
        let mut env = Env(vec![]);
        for d in ["mail", "home", "state", "cache", "conf", "web"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        env.set("HOME", &dir.join("home"));
        env.set("AMAIL_HOME", &dir.join("mail"));
        env.set("STURNUS_CONF", &dir.join("conf/config.json"));
        env.set("STURNUS_CACHE", &dir.join("cache"));
        env.set("STURNUS_TASKS", &dir.join("state/tasks.db"));
        env.set("STURNUS_SESSIONS", &dir.join("state/sessions.db"));
        // (the agents' own folders: the home's, never another the runner's environment names)
        env.unset("CLAUDE_CONFIG_DIR");
        env.unset("CODEX_HOME");
        env.set("TMPDIR", &dir.join("tmp"));
        std::fs::create_dir_all(dir.join("tmp")).unwrap();
        // (the harness's own check: every place the program goes to is the test's)
        for (what, p) in [
            ("claude's files", sturnus_base::paths::user(".claude")),
            ("codex's files", sturnus_base::paths::user(".codex")),
            ("the person's prices", sturnus_usage::prices::own_path()),
            ("mail home", sturnus_base::paths::mail_home()),
            ("settings", sturnus_base::paths::conf()),
            ("cache", sturnus_base::paths::cache()),
            ("record", sturnus_base::paths::sessions_db()),
            ("tasks", sturnus_base::paths::tasks_db()),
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
            Arc::new(NoTailnet),
            dir.join("web"),
        ));
        let cookie = format!(
            "deck={}",
            web.access.login(&web.access.token(), "browser").0.unwrap()
        );
        W {
            mail: dir.join("mail"),
            book: Arc::new(Book::new(Some(&dir.join("state/sessions.db"))).unwrap()),
            config: Arc::new(Config::load_at(&dir.join("conf/config.json"))),
            web,
            cookie,
            clock: Arc::new(Mutex::new(noon(2026, 3, 10))),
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

    /// The plugin over the test's record and mail home, with the test's clock, not loaded on a kernel; the actions
    /// the deck answers are ACTIONS; the agents' files are the test's (`sources`).
    pub fn usage(&self, actions: &[&str]) -> Usage {
        let actions: Vec<String> = actions.iter().map(|a| a.to_string()).collect();
        let mut u = Usage::new(
            self.book.clone(),
            self.clock_fn(),
            self.mail.clone(),
            Arc::new(move || actions.clone()),
        )
        .unwrap();
        u.sources = Some(Arc::new(self.sources()));
        u
    }

    /// Where the test's agents keep their conversations: Claude Code's and Codex's folders in its home.
    pub fn sources(&self) -> sturnus_usage::spend::read::Sources {
        sturnus_usage::spend::read::Sources {
            claude: vec![self.dir.join("home/.claude")],
            codex: vec![self.dir.join("home/.codex")],
        }
    }

    /// The plugin's own parts for a kernel: the test's clock and mail home.
    pub fn parts(&self) -> sturnus_usage::Parts {
        sturnus_usage::Parts {
            clock: self.clock_fn(),
            home: Some(self.mail.clone()),
            sources: Some(self.sources()),
        }
    }

    /// What the plugin stands on, as a plugin: the record, the web's tables, the settings.
    pub fn below(&self) -> Rc<dyn Plugin> {
        let (book, web, config) = (self.book.clone(), self.web.clone(), self.config.clone());
        plugin_fn("below", Inject::default(), move |ctx, _| {
            ctx.provide(api::STORE, book.clone())?;
            ctx.provide(api::WEB, web.clone())?;
            ctx.provide(api::CONFIG, config.clone())?;
            Ok(())
        })
    }

    pub fn ask(&self, method: &str, path: &str, body: &Value) -> Answer {
        let h = [
            ("Host", "127.0.0.1:7788"),
            ("Cookie", self.cookie.as_str()),
            ("X-Deck", "1"),
        ];
        let mut req = Req::new(method, path, "127.0.0.1", &h);
        if method == "POST" {
            req.body = body.to_string().into_bytes();
        }
        self.web.handle(&req)
    }

    pub fn get(&self, path: &str) -> (u16, Value) {
        let a = self.ask("GET", path, &Value::Null);
        (
            a.status,
            serde_json::from_slice(&a.body).unwrap_or(Value::Null),
        )
    }

    pub fn post(&self, path: &str, body: Value) -> (u16, Value) {
        let a = self.ask("POST", path, &body);
        (
            a.status,
            serde_json::from_slice(&a.body).unwrap_or(Value::Null),
        )
    }

    /// The plugin's action called as the web's tables call it, from the browser BY.
    pub fn act(&self, u: &Usage, body: Value, by: &str) -> Value {
        let req = Req::new("POST", "/api/usage", "127.0.0.1", &[]);
        let came = Came {
            via: "本机".into(),
            https: false,
        };
        let asked = Asked {
            req: &req,
            came: &came,
            body: &body,
        };
        match u.act(&asked, by).unwrap() {
            (ok, sturnus_deck::web::Reply::Data(d)) => {
                let mut d = Value::Object(d);
                d["ok"] = json!(ok);
                d
            }
            (ok, sturnus_deck::web::Reply::Msg(m)) => json!({"ok": ok, "msg": m}),
        }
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

    pub fn deck_runs(&self) {
        std::fs::write(
            self.mail.join("deck.json"),
            json!({"at": sturnus_base::now(), "sessions": {}}).to_string(),
        )
        .unwrap();
    }
}

/// The days from 1970-01-01 to a date, the other way (`civil_from_days`).
fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        if m <= 2 {
            yoe + era * 400 + 1
        } else {
            yoe + era * 400
        },
        m,
        d,
    )
}

/// A moment as the agents write it (UTC).
pub fn iso(t: f64) -> String {
    let secs = t.floor() as i64;
    let ms = ((t - t.floor()) * 1000.0).round() as i64;
    let (y, m, d) = civil(secs.div_euclid(86_400));
    let r = secs.rem_euclid(86_400);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{ms:03}Z",
        r / 3600,
        r % 3600 / 60,
        r % 60
    )
}

/// A file of LINES.
pub fn put(path: &Path, lines: &[String]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut text = lines.join("\n");
    text.push('\n');
    std::fs::write(path, text).unwrap();
}

/// TEXT put at the end of a file.
pub fn add(path: &Path, text: &str) {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().append(true).open(path).unwrap();
    f.write_all(text.as_bytes()).unwrap();
}

/// A file last written at T.
pub fn aged(path: &Path, t: f64) {
    let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    f.set_modified(std::time::UNIX_EPOCH + Duration::from_secs_f64(t))
        .unwrap();
}

/// A Claude Code conversation's file in the test's home.
pub fn claude_file(w: &W, folder: &str, session: &str) -> PathBuf {
    w.dir
        .join(format!("home/.claude/projects/{folder}/{session}.jsonl"))
}

/// A Codex thread's file in the test's home.
pub fn codex_file(w: &W, id: &str) -> PathBuf {
    w.dir.join(format!(
        "home/.codex/sessions/2026/03/10/rollout-2026-03-10T10-00-00-{id}.jsonl"
    ))
}

/// Whether HAYSTACK holds NEEDLE.
pub fn holds(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|w| w == needle.as_bytes())
}

pub fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .unwrap()
}

/// Waits (letting the kernel's thread work) until COND holds, for as long as five seconds.
pub async fn until(what: &str, cond: impl Fn() -> bool) {
    for _ in 0..250 {
        if cond() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("it did not come about: {what}");
}

/// A test script of this folder (`tests/NAME`) run in node on INPUT, and what it printed; None where there is no node.
pub fn node(name: &str, input: &Value) -> Option<Value> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("no node here: the page is not run");
        return None;
    }
    let mut p = Command::new("node")
        .arg(format!("{}/tests/{name}", env!("CARGO_MANIFEST_DIR")))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("node");
    let mut to = p.stdin.take().unwrap();
    to.write_all(input.to_string().as_bytes()).unwrap();
    drop(to);
    let out = p.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    Some(serde_json::from_slice(&out.stdout).unwrap())
}
