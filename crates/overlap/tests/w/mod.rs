//! The world of one test of the overlap plugin (`W`): a home, a mail home, settings, a record, a temporary folder and
//! the web's tables of the test's own, real git repositories made in it, the sessions the plugin is shown (`Shown`),
//! and the plugin over them. Before anything runs, every place the program would read or write is looked up as the
//! program looks it up and must lie in the test's folder; git reads no configuration of the person's or the machine's.
#![allow(dead_code)]

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Value, json};
use sturnus_deck::access::Access;
use sturnus_deck::api::{self, Obj};
use sturnus_deck::config::Config;
use sturnus_deck::tailnet::NoTailnet;
use sturnus_deck::web::{Answer, Req, Web};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_overlap::{Look, Overlap};
use sturnus_store::Book;

pub static SERIAL: Mutex<()> = Mutex::new(());

/// Environment variables set for a test and put back as they were when it ends.
pub struct Env(pub Vec<(&'static str, Option<std::ffi::OsString>)>);

impl Env {
    pub fn set(&mut self, k: &'static str, v: impl AsRef<std::ffi::OsStr>) {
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

/// The sessions and projects the plugin is shown, as the deck's sessions' part would show them.
#[derive(Default)]
pub struct Shown {
    pub sessions: Mutex<Vec<Obj>>,
    pub projects: Mutex<HashMap<String, (String, String)>>,
    /// The projects the person holds, by their keys.
    pub held: Mutex<HashSet<String>>,
}

impl Look for Shown {
    fn sessions(&self) -> Arc<Vec<Obj>> {
        Arc::new(self.sessions.lock().unwrap().clone())
    }

    fn project(&self, key: &str) -> Option<(String, String)> {
        self.projects.lock().unwrap().get(key).cloned()
    }

    fn held(&self, key: &str) -> bool {
        self.held.lock().unwrap().contains(key)
    }
}

pub struct W {
    pub dir: PathBuf,
    pub mail: PathBuf,
    pub tmp: PathBuf,
    pub book: Arc<Book>,
    pub web: Arc<Web>,
    pub config: Arc<Config>,
    pub cookie: String,
    pub clock: Arc<Mutex<f64>>,
    pub shown: Arc<Shown>,
    pub _tmp: tempfile::TempDir,
    pub _env: Env,
    pub _one: MutexGuard<'static, ()>,
}

/// The project key every test's repository is known by.
pub const KEY: &str = "p-demo";

impl W {
    pub fn new() -> W {
        let one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let dir = std::fs::canonicalize(tmp.path()).unwrap();
        let mut env = Env(vec![]);
        for d in [
            "mail", "home", "state", "cache", "conf", "web", "tmp", "repos",
        ] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        env.set("HOME", dir.join("home"));
        env.set("AMAIL_HOME", dir.join("mail"));
        env.set("STURNUS_CONF", dir.join("conf/config.json"));
        env.set("STURNUS_CACHE", dir.join("cache"));
        env.set("STURNUS_TASKS", dir.join("state/tasks.db"));
        env.set("STURNUS_SESSIONS", dir.join("state/sessions.db"));
        env.set("TMPDIR", dir.join("tmp"));
        // (git: no configuration of the person's or the machine's, no prompt, and nothing that sends it elsewhere)
        env.set("GIT_CONFIG_GLOBAL", "/dev/null");
        env.set("GIT_CONFIG_NOSYSTEM", "1");
        env.set("GIT_TERMINAL_PROMPT", "0");
        for k in [
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
            "GIT_OBJECT_DIRECTORY",
            "GIT_ALTERNATE_OBJECT_DIRECTORIES",
            "GIT_COMMON_DIR",
            "GIT_CONFIG",
            "GIT_CONFIG_PARAMETERS",
            "GIT_CONFIG_COUNT",
        ] {
            env.unset(k);
        }
        for (what, p) in [
            ("mail home", sturnus_base::paths::mail_home()),
            ("settings", sturnus_base::paths::conf()),
            ("cache", sturnus_base::paths::cache()),
            ("record", sturnus_base::paths::sessions_db()),
            ("home", sturnus_base::paths::home()),
            ("temporary folder", std::env::temp_dir()),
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
            tmp: dir.join("tmp"),
            book: Arc::new(Book::new(Some(&dir.join("state/sessions.db"))).unwrap()),
            config: Arc::new(Config::load_at(&dir.join("conf/config.json"))),
            web,
            cookie,
            clock: Arc::new(Mutex::new(1_800_000_000.0)),
            shown: Arc::default(),
            dir,
            _tmp: tmp,
            _env: env,
            _one: one,
        }
    }

    pub fn now(&self) -> f64 {
        *self.clock.lock().unwrap()
    }

    pub fn later(&self, s: f64) {
        *self.clock.lock().unwrap() += s;
    }

    pub fn clock_fn(&self) -> Arc<dyn Fn() -> f64 + Send + Sync> {
        let c = self.clock.clone();
        Arc::new(move || *c.lock().unwrap())
    }

    /// The plugin over the test's record, clock and sessions, not loaded on a kernel.
    pub fn overlap(&self) -> Overlap {
        Overlap::new(self.book.clone(), self.clock_fn(), self.shown.clone()).unwrap()
    }

    // ---------- git ----------

    /// git in DIR, as the test's own hand: what it printed, and it must go well.
    pub fn git(&self, dir: &Path, args: &[&str]) -> String {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?} in {}: {}",
            dir.display(),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// A repository NAME on its main branch with FILES committed (a path, what it holds), known to the sessions'
    /// part as the project `KEY`.
    pub fn repo(&self, name: &str, files: &[(&str, &str)]) -> PathBuf {
        let r = self.dir.join("repos").join(name);
        std::fs::create_dir_all(&r).unwrap();
        self.git(&r, &["init", "-q", "-b", "main"]);
        for (p, text) in files {
            write(&r, p, text);
        }
        self.git(&r, &["add", "-A"]);
        self.git(&r, &["commit", "-q", "-m", "the start"]);
        self.shown.projects.lock().unwrap().insert(
            KEY.into(),
            (r.to_string_lossy().into_owned(), name.to_string()),
        );
        r
    }

    /// A worktree of REPO on a new branch BRANCH, off the main branch.
    pub fn worktree(&self, repo: &Path, name: &str, branch: &str) -> PathBuf {
        let w = self.dir.join("repos").join(format!("w-{name}"));
        self.git(
            repo,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                branch,
                w.to_str().unwrap(),
                "main",
            ],
        );
        w
    }

    /// FILES written in the checkout AT and committed.
    pub fn commit(&self, at: &Path, files: &[(&str, &str)]) {
        for (p, text) in files {
            write(at, p, text);
        }
        self.git(at, &["add", "-A"]);
        self.git(at, &["commit", "-q", "-m", "work"]);
    }

    // ---------- sessions ----------

    /// A session the deck shows: ID, amail's NAME, in the checkout WORK of the project `KEY`, idle.
    pub fn session(&self, id: &str, name: &str, work: &Path) {
        let s = json!({"id": id, "name": name, "kind": "claude", "state": "idle", "project": KEY,
                       "work": work.to_string_lossy(), "branch": ""});
        self.shown
            .sessions
            .lock()
            .unwrap()
            .push(s.as_object().unwrap().clone());
    }

    /// The session ID now in STATE.
    pub fn set_state(&self, id: &str, state: &str) {
        for s in self.shown.sessions.lock().unwrap().iter_mut() {
            if s["id"] == json!(id) {
                s.insert("state".into(), json!(state));
            }
        }
    }

    /// The mail NAME has, unread, as amail would hand it over (nothing is taken).
    pub fn mails(&self, name: &str) -> Vec<Obj> {
        sturnus_mail::take(name, true, false, None, sturnus_mail::Held::Hand).unwrap_or_default()
    }

    /// Every file under FOLDER with its size and when it last changed, in order: what a repository's `.git` holds.
    pub fn listing(&self, folder: &Path) -> Vec<(String, u64, std::time::SystemTime)> {
        fn walk(d: &Path, out: &mut Vec<(String, u64, std::time::SystemTime)>) {
            let Ok(rd) = std::fs::read_dir(d) else { return };
            for e in rd.flatten() {
                let p = e.path();
                let m = std::fs::symlink_metadata(&p).unwrap();
                if m.is_dir() {
                    out.push((format!("{}/", p.display()), 0, m.modified().unwrap()));
                    walk(&p, out);
                } else {
                    out.push((p.display().to_string(), m.len(), m.modified().unwrap()));
                }
            }
        }
        let mut out = vec![];
        walk(folder, &mut out);
        out.sort();
        out
    }

    // ---------- the web ----------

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
}

/// TEXT written at PATH of the checkout AT (its folders made).
pub fn write(at: &Path, path: &str, text: &str) {
    let f = at.join(path);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(f, text).unwrap();
}

/// Lines `1`..`N`, one a line, with line I (from 1) replaced by WITH where it is given.
pub fn lines(n: usize, changed: &[(usize, &str)]) -> String {
    (1..=n)
        .map(|i| {
            changed
                .iter()
                .find(|(at, _)| *at == i)
                .map(|(_, w)| w.to_string())
                .unwrap_or_else(|| i.to_string())
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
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
