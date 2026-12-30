//! The deck around the plugin, for the tests of it as the deck loads it (`Deck`): a home, a mail home, settings, a
//! record and the web's tables of the test's own; the matters' real record over it; and the sessions as the test says
//! them (`Rows`), which keep what is said to them. Before anything runs, every place the program would read or write is
//! looked up as the program looks it up and must lie in the test's folder: nothing real is reached.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Value, json};
use sturnus_deck::access::Access;
use sturnus_deck::api::{self, Done, Obj};
use sturnus_deck::config::Config;
use sturnus_deck::tailnet::NoTailnet;
use sturnus_deck::web::{Reply, Req, Web};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_matters::{Matters, Roots};
use sturnus_store::Book;

pub static SERIAL: Mutex<()> = Mutex::new(());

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

/// The sessions as the test sets them, and what was said to them.
#[derive(Default)]
pub struct Rows {
    pub rows: Mutex<Vec<Obj>>,
    pub said: Mutex<Vec<Obj>>,
    /// While this is set, no words get to a session, and this is why.
    pub deaf: Mutex<Option<String>>,
}

impl Rows {
    pub fn set(&self, rows: Value) {
        let rows = rows.as_array().unwrap().iter();
        *self.rows.lock().unwrap() = rows.map(|r| r.as_object().unwrap().clone()).collect();
    }
}

impl api::Sessions for Rows {
    fn find(&self, sid: &str) -> Option<Obj> {
        let all = self.rows.lock().unwrap();
        all.iter().find(|s| s["id"] == json!(sid)).cloned()
    }
    fn find_name(&self, name: &str) -> Option<Obj> {
        let all = self.rows.lock().unwrap();
        all.iter().find(|s| s["name"] == json!(name)).cloned()
    }
    fn note(&self, _text: &str, _ok: bool) {}
    fn say(&self, b: &Obj) -> anyhow::Result<Done> {
        if let Some(why) = self.deaf.lock().unwrap().clone() {
            return Ok((false, Reply::Msg(why)));
        }
        self.said.lock().unwrap().push(b.clone());
        Ok((true, Reply::Msg("sent".into())))
    }
    fn everyone(&self) -> Arc<Vec<Obj>> {
        Arc::new(self.rows.lock().unwrap().clone())
    }
    fn all(&self) -> Arc<Vec<Obj>> {
        self.everyone()
    }
    fn everyone_update(&self, _sid: &str, _fields: Obj) {}
    fn state(&self) -> Arc<Obj> {
        Arc::default()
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
        unimplemented!("the list asks nothing of the projects as the sessions have them")
    }
    fn talk_all(&self) -> Vec<Obj> {
        vec![]
    }
}

/// The deck's matters, as a test has them: only their record.
pub struct Record(pub Arc<Matters>);

impl api::Matters for Record {
    fn matters_live(&self) -> Obj {
        unimplemented!()
    }
    fn matters_tasks(&self) -> Arc<Vec<Value>> {
        unimplemented!()
    }
    fn show_page(&self, _: &Obj, _: Option<&Obj>, _: Option<f64>) -> anyhow::Result<Option<Obj>> {
        unimplemented!()
    }
    fn record(&self) -> Arc<Matters> {
        self.0.clone()
    }
    fn remembered_view(&self) -> anyhow::Result<Value> {
        unimplemented!()
    }
    fn teams_tick(&self) -> anyhow::Result<()> {
        unimplemented!()
    }
    fn matters_tasks_anew(&self) {
        unimplemented!()
    }
}

pub struct Deck {
    pub dir: PathBuf,
    pub book: Arc<Book>,
    pub web: Arc<Web>,
    pub config: Arc<Config>,
    pub cookie: String,
    pub clock: Arc<Mutex<f64>>,
    pub rows: Arc<Rows>,
    pub matters: Arc<Matters>,
    pub _tmp: tempfile::TempDir,
    pub _env: Env,
    pub _one: MutexGuard<'static, ()>,
}

impl Deck {
    pub fn new() -> Deck {
        let one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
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
        for (what, p) in [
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
        let book = Arc::new(Book::new(Some(&dir.join("state/sessions.db"))).unwrap());
        // (a test's folder is a temporary one, where no project would be looked for)
        sturnus_matters::set_temp(&[]);
        let home = dir.join("home").to_string_lossy().into_owned();
        let roots = Some(Arc::new(Roots::new(Some(&home), &[])));
        let matters = Arc::new(Matters::new(book.clone(), roots, None, None).unwrap());
        Deck {
            config: Arc::new(Config::load_at(&dir.join("conf/config.json"))),
            web,
            cookie,
            clock: Arc::new(Mutex::new(super::at(2026, 12, 23, 12, 0))),
            rows: Arc::default(),
            matters,
            book,
            dir,
            _tmp: tmp,
            _env: env,
            _one: one,
        }
    }

    /// A repository NAME in the test's home, and the matter it has on the desk: its folder and the matter's id.
    pub fn project(&self, name: &str, title: &str, pos: i64) -> (String, String) {
        let at = self.dir.join("home").join(name);
        std::fs::create_dir_all(at.join(".git")).unwrap();
        let folder = at.to_string_lossy().into_owned();
        let id = Matters::mid("repo", &folder);
        self.book
            .tx(|c| {
                c.execute(
                    &format!("INSERT INTO matters (id, kind, key, title, titled, pos, made) VALUES (?, 'repo', ?, ?, 1, {pos}, 0)"),
                    [&id, &folder, title],
                )?;
                Ok(())
            })
            .unwrap();
        (folder, id)
    }

    /// What the plugin stands on, as a plugin.
    pub fn below(&self) -> Rc<dyn Plugin> {
        let (book, web, config) = (self.book.clone(), self.web.clone(), self.config.clone());
        let sessions: Arc<dyn api::Sessions> = self.rows.clone();
        let matters: Arc<dyn api::Matters> = Arc::new(Record(self.matters.clone()));
        plugin_fn("below", Inject::default(), move |ctx, _| {
            ctx.provide(api::STORE, book.clone())?;
            ctx.provide(api::WEB, web.clone())?;
            ctx.provide(api::CONFIG, config.clone())?;
            ctx.provide(api::SESSIONS, Arc::new(sessions.clone()))?;
            ctx.provide(api::MATTERS, Arc::new(matters.clone()))?;
            Ok(())
        })
    }

    /// The plugin as the program has it, but for the test's clock.
    pub fn builtin(&self) -> sturnus_deck::builtins::Builtin {
        let c = self.clock.clone();
        sturnus_deck::builtins::Builtin {
            plugin: Box::new(move || {
                let c = c.clone();
                sturnus_todo::plugin(sturnus_todo::Parts {
                    clock: Arc::new(move || *c.lock().unwrap()),
                })
            }),
            ..sturnus_todo::builtin()
        }
    }

    pub fn ask(&self, method: &str, path: &str, body: &Value, signed: bool) -> (u16, Value) {
        let mut h = vec![
            ("X-Deck", "1"),
            ("X-Lang", "en"),
            ("Host", "127.0.0.1:7788"),
        ];
        if signed {
            h.push(("Cookie", self.cookie.as_str()));
        }
        let mut req = Req::new(method, path, "127.0.0.1", &h);
        if method == "POST" {
            req.body = body.to_string().into_bytes();
        }
        let a = self.web.handle(&req);
        (
            a.status,
            serde_json::from_slice(&a.body).unwrap_or(Value::Null),
        )
    }

    pub fn get(&self, path: &str) -> (u16, Value) {
        self.ask("GET", path, &Value::Null, true)
    }

    pub fn post(&self, body: Value) -> Value {
        self.ask("POST", "/api/todo", &body, true).1
    }
}

pub fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .unwrap()
}

/// Waits (letting the kernel's thread work) until COND holds, for as long as ten seconds.
pub async fn until(what: &str, cond: impl Fn() -> bool) {
    for _ in 0..500 {
        if cond() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("it did not come about: {what}");
}
