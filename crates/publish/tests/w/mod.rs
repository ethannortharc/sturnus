//! The world of one test of publish (`W`), shared by the test files of this crate: publish over a record, a mail home,
//! settings and a home of the test's own, with a stand-in for what it needs of the deck (`Stand`: the matters, a
//! package, files, the sessions it starts) and a stand-in model. Nothing real is reached: every folder publish would
//! use is the test's, and that is checked before anything is done; no agent is started, no model asked, no platform
//! reached (the fetchers are given a server of the test's own on 127.0.0.1).
#![allow(dead_code)]

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Map, Value, json};
use sturnus_deck::api::{Ask, Model};
use sturnus_deck::web::{Asked, Came, Reply, Req};
use sturnus_publish::{Around, FileOf, Matter, Publish, store};
use sturnus_store::Book;

pub const NOW: f64 = 1_765_000_000.0;
/// A mark put into every text that comes from outside: it must reach the page as text.
pub const MARK: &str = "<xss a=\"1\">&";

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

/// A session started: (agent, folder, prompt, title, how).
pub type Started = (String, String, String, String, Map<String, Value>);

/// What publish needs of the deck, as the test says it.
#[derive(Default)]
pub struct Stand {
    pub matters: Mutex<Vec<Matter>>,
    /// (a folder, the matter of the repository it is in)
    pub folders: Mutex<Vec<(String, String)>>,
    pub packages: Mutex<Vec<(String, Value)>>,
    pub files: Mutex<Vec<(String, FileOf)>>,
    /// The sessions started: (agent, folder, prompt, title, how).
    pub started: Mutex<Vec<Started>>,
    pub start_fails: AtomicBool,
    /// While this is set, a session asked for is not there yet (`starting`: one is being waited for).
    pub start_waits: AtomicBool,
    pub starting: AtomicBool,
    pub settings: Mutex<Value>,
    pub notes: Mutex<Vec<(String, bool)>>,
    pub reads: AtomicBool,
}

impl Around for Stand {
    fn matters(&self) -> Vec<Matter> {
        self.matters.lock().unwrap().clone()
    }
    fn matter(&self, id: &str) -> Option<Matter> {
        self.matters
            .lock()
            .unwrap()
            .iter()
            .find(|m| m.id == id)
            .cloned()
    }
    fn matter_of_folder(&self, folder: &str) -> Option<Matter> {
        let mid = self
            .folders
            .lock()
            .unwrap()
            .iter()
            .find(|(f, _)| folder == f || folder.starts_with(&format!("{f}/")))
            .map(|(_, m)| m.clone())?;
        self.matter(&mid)
    }
    fn package(&self, mid: &str) -> Option<Value> {
        self.packages
            .lock()
            .unwrap()
            .iter()
            .find(|(m, _)| m == mid)
            .map(|(_, v)| v.clone())
    }
    fn files(&self, mid: &str) -> Vec<FileOf> {
        self.files
            .lock()
            .unwrap()
            .iter()
            .filter(|(m, _)| m == mid)
            .map(|(_, f)| f.clone())
            .collect()
    }
    fn start(
        &self,
        agent: &str,
        cwd: &str,
        prompt: &str,
        title: &str,
        how: &Map<String, Value>,
    ) -> anyhow::Result<Option<String>> {
        while self.start_waits.load(Ordering::SeqCst) {
            self.starting.store(true, Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        if self.start_fails.load(Ordering::SeqCst) {
            anyhow::bail!("no terminal here <b>");
        }
        let mut s = self.started.lock().unwrap();
        s.push((
            agent.into(),
            cwd.into(),
            prompt.into(),
            title.into(),
            how.clone(),
        ));
        Ok(Some(format!("s-{:08x}", s.len())))
    }
    fn settings(&self) -> Value {
        self.settings.lock().unwrap().clone()
    }
    fn settings_change(
        &self,
        change: &mut dyn FnMut(&mut Map<String, Value>),
    ) -> anyhow::Result<()> {
        // (as the deck's: given as they stand, under the lock they are written under)
        let mut s = self.settings.lock().unwrap();
        if !s.is_object() {
            *s = json!({});
        }
        change(s.as_object_mut().unwrap());
        Ok(())
    }
    fn note(&self, text: &str, ok: bool) {
        self.notes.lock().unwrap().push((text.into(), ok));
    }
    fn model_reads(&self) -> bool {
        self.reads.load(Ordering::SeqCst)
    }
}

/// A model that answers as the test says, and keeps what it was asked.
#[derive(Default)]
pub struct Said {
    pub answers: Mutex<VecDeque<Result<String, String>>>,
    pub asked: Mutex<Vec<(String, String)>>,
}

impl Model for Said {
    fn ask(&self, prompt: &str, role: &str, _how: &Ask) -> anyhow::Result<String> {
        self.asked
            .lock()
            .unwrap()
            .push((prompt.into(), role.into()));
        match self.answers.lock().unwrap().pop_front() {
            Some(Ok(a)) => Ok(a),
            Some(Err(e)) => anyhow::bail!("{e}"),
            None => anyhow::bail!("the test gave no answer"),
        }
    }
    fn can_search(&self, _role: &str) -> bool {
        false
    }
}

/// The world of one test.
pub struct W {
    pub p: Publish,
    pub stand: Arc<Stand>,
    pub model: Arc<Said>,
    pub clock: Arc<Mutex<f64>>,
    pub dir: tempfile::TempDir,
    pub _env: Env,
    pub _one: MutexGuard<'static, ()>,
}

/// The matter every test has, and the folder of its repository.
pub const MID: &str = "repo:/x/demo";

impl W {
    pub fn new() -> W {
        let one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        sturnus_base::lang::set_work_lang(sturnus_base::Lang::En);
        let dir = tempfile::Builder::new()
            .prefix("publish-test")
            .tempdir()
            .unwrap();
        let mut env = Env(vec![]);
        for d in ["mail", "home", "conf", "state", "work/demo"] {
            std::fs::create_dir_all(dir.path().join(d)).unwrap();
        }
        env.set("AMAIL_HOME", &dir.path().join("mail"));
        env.set("HOME", &dir.path().join("home"));
        env.set("STURNUS_CONF", &dir.path().join("conf/config.json"));
        env.set("STURNUS_CACHE", &dir.path().join("cache"));
        env.set("STURNUS_TASKS", &dir.path().join("state/tasks.db"));
        // (every place publish would read or write is the test's own: checked before anything is made)
        let top = dir.path().canonicalize().unwrap();
        for (what, at) in [
            ("settings", sturnus_base::paths::conf()),
            ("mail home", sturnus_base::paths::mail_home()),
            ("home", sturnus_base::paths::home()),
            ("secrets", sturnus_publish::secrets::folder()),
            ("own platforms", sturnus_publish::platforms::own_folder()),
            ("record", sturnus_base::paths::sessions_db()),
        ] {
            let real = real_or_parent(&at);
            assert!(
                real.starts_with(&top),
                "{what} is not the test's own: {}",
                at.display()
            );
        }
        let stand = Arc::new(Stand::default());
        stand.reads.store(true, Ordering::SeqCst);
        let work = dir.path().join("work/demo").to_string_lossy().into_owned();
        stand.matters.lock().unwrap().push(Matter {
            id: MID.into(),
            title: "Demo".into(),
            folder: work.clone(),
        });
        stand.folders.lock().unwrap().push((work, MID.into()));
        let model = Arc::new(Said::default());
        let clock = Arc::new(Mutex::new(NOW));
        let c = clock.clone();
        let book = Arc::new(Book::new(Some(&dir.path().join("state/sessions.db"))).unwrap());
        let mut p = Publish::new(
            book,
            Arc::new(move || *c.lock().unwrap()),
            stand.clone(),
            model.clone(),
        )
        .unwrap();
        p.model_wait = 5.0;
        // (no platform is reached: a base nothing listens on, unless a test gives its own server)
        p.bases = sturnus_publish::look::Bases::all_at("http://127.0.0.1:9");
        W {
            p,
            stand,
            model,
            clock,
            dir,
            _env: env,
            _one: one,
        }
    }

    pub fn later(&self, s: f64) {
        *self.clock.lock().unwrap() += s;
    }

    /// The folder of the matter's repository.
    pub fn work(&self) -> String {
        self.dir
            .path()
            .join("work/demo")
            .to_string_lossy()
            .into_owned()
    }

    pub fn own(&self) -> PathBuf {
        self.p.own.clone()
    }

    /// A file of the matter's 「页面和文件」, made on disk.
    pub fn file(&self, id: &str, name: &str) -> FileOf {
        let path = self.dir.path().join("work/demo").join(name);
        std::fs::write(&path, b"x").unwrap();
        let f = FileOf {
            id: id.into(),
            name: name.into(),
            kind: sturnus_publish::routes::kind_of(name).into(),
            path: path.to_string_lossy().into_owned(),
            size: 1,
            version: format!("{id}-1"),
        };
        self.stand
            .files
            .lock()
            .unwrap()
            .push((MID.into(), f.clone()));
        f
    }

    pub fn act(&self, b: Value) -> (bool, Value) {
        let req = Req::new("POST", "/api/publish", "127.0.0.1", &[]);
        let came = Came {
            via: "本机".into(),
            https: false,
        };
        let asked = Asked {
            req: &req,
            came: &came,
            body: &b,
        };
        match self.p.act(&asked).unwrap() {
            (ok, Reply::Data(d)) => (ok, Value::Object(d)),
            (ok, Reply::Msg(m)) => (ok, json!({"msg": m})),
        }
    }

    /// The person's action, which must go.
    pub fn ok(&self, b: Value) -> Value {
        let (ok, v) = self.act(b.clone());
        assert!(ok, "{b}: {v}");
        v
    }

    /// The person's action, which must be refused: what was said.
    pub fn refused(&self, b: Value) -> String {
        let (ok, v) = self.act(b.clone());
        assert!(!ok, "{b} went: {v}");
        v["msg"].as_str().unwrap_or("").to_string()
    }

    /// `GET /api/publish` as the page asks it, and the bytes it answered with.
    pub fn get_raw(&self, query: &str) -> (u16, Vec<u8>) {
        let req = Req::new("GET", &format!("/api/publish{query}"), "127.0.0.1", &[]);
        let came = Came {
            via: "本机".into(),
            https: false,
        };
        let asked = Asked {
            req: &req,
            came: &came,
            body: &Value::Null,
        };
        let a = self.p.answer(&asked);
        (a.status, a.body)
    }

    pub fn get(&self) -> Value {
        let (status, body) = self.get_raw("");
        assert_eq!(status, 200);
        serde_json::from_slice(&body).unwrap()
    }

    /// A piece of the person's on the test's matter.
    pub fn piece(&self, title: &str, say: &str, link: &str) -> String {
        self.ok(json!({"do": "piece_add", "matter": MID, "title": title, "say": say, "link": link}))
            ["id"]
            .as_str()
            .unwrap()
            .to_string()
    }

    /// An empty version of PIECE for PLATFORM, added by the person.
    pub fn version(&self, piece: &str, platform: &str) -> String {
        self.ok(json!({"do": "version_add", "id": piece, "platform": platform}))["id"]
            .as_str()
            .unwrap()
            .to_string()
    }

    pub fn v(&self, id: &str) -> store::Version {
        self.p
            .book
            .read(|c| store::version_get(c, id))
            .unwrap()
            .unwrap()
    }

    /// What the page says back of what it showed beside the button that hands the version ID to a session (`seen`), made
    /// of the deck's own answer as web/publish.js makes it (`pbGoesWith`).
    pub fn seen(&self, id: &str) -> Value {
        let all = self.get();
        let list = |k: &str| all[k].as_array().cloned().unwrap_or_default();
        let of = |pc: &Value| {
            let vs = pc["versions"].as_array().cloned().unwrap_or_default();
            vs.into_iter().find(|v| v["id"] == id)
        };
        let (pc, v) = list("pieces")
            .into_iter()
            .find_map(|pc| of(&pc).map(|v| (pc, v)))
            .unwrap();
        let p = list("platforms")
            .into_iter()
            .find(|p| p["id"] == v["platform"])
            .unwrap();
        let mut seen = all["fill"].clone();
        seen["link"] = match p["takes"]["link"].is_null() {
            true => json!(""),
            false => pc["link"].clone(),
        };
        seen["platform"] = p["rev"].clone();
        seen["account"] = p["account"]["account"].clone();
        for f in ["files", "files_out"]
            .iter()
            .flat_map(|k| pc[*k].as_array().into_iter().chain(v[*k].as_array()))
            .flatten()
            .filter(|f| f["id"].is_string())
        {
            seen["files"][f["id"].as_str().unwrap()] = f["v"].clone();
        }
        seen
    }

    /// The person's act ACT on the version ID as their page shows it now: with when it last changed there and, where it
    /// is made final or handed to a session, what was shown with it (`seen`).
    pub fn press(&self, act: &str, id: &str) -> Value {
        let mut b = json!({"do": act, "id": id, "at": self.v(id).at});
        if act == "version_fill" || act == "version_ready" {
            b["seen"] = self.seen(id);
        }
        b
    }

    /// A deck runs here, as `amail` sees it.
    pub fn deck_runs(&self) {
        std::fs::write(
            self.dir.path().join("mail/deck.json"),
            json!({"at": sturnus_base::now(), "sessions": {}}).to_string(),
        )
        .unwrap();
    }

    /// A question of a session's, answered as the deck's loop answers it (without the mail home in between).
    pub fn session(&self, who: &str, kind: &str, body: Value) -> (i64, String) {
        let q = sturnus_mail::answered::Asked {
            id: "0".repeat(32),
            kind: format!("publish-{kind}"),
            from: who.into(),
            cwd: self.work(),
            body,
        };
        let v = self.p.asked_answer(&q);
        (
            v["code"].as_i64().unwrap_or(-1),
            v["text"].as_str().unwrap_or("").to_string(),
        )
    }

    /// The second review's case of pieces left out for size: an older piece on another project ("repo:/x/old"),
    /// posted, with a number; then six long pieces on the demo project, which fill the page's answer. (the old piece's
    /// id, its version's id)
    pub fn six_long_pieces(&self) -> (String, String) {
        self.stand.matters.lock().unwrap().push(Matter {
            id: "repo:/x/old".into(),
            title: "Old project".into(),
            folder: String::new(),
        });
        let old = self.ok(
            json!({"do": "piece_add", "matter": "repo:/x/old", "title": "Old news", "say": "s",
                                 "link": "https://example.invalid/o"}),
        )["id"]
            .as_str()
            .unwrap()
            .to_string();
        let ov = self.version(&old, "hn");
        self.ok(json!({"do": "version_set", "id": ov, "title": "Show HN: old"}));
        self.ok(self.press("version_ready", &ov));
        self.ok(json!({"do": "posted", "id": ov, "url": "https://news.ycombinator.com/item?id=4242", "at": self.v(&ov).at}));
        self.ok(json!({"do": "stat_hand", "id": ov, "name": "points", "value": 120}));
        let text: String = "长".repeat(40_000);
        for i in 0..6 {
            self.later(10.0);
            let p = self.piece(&format!("New {i}"), "s", "https://example.invalid/n");
            for plat in ["hn", "reddit", "x", "youtube", "xiaohongshu", "wechat-mp"] {
                let v = self.version(&p, plat);
                self.ok(json!({"do": "version_set", "id": v, "text": text}));
            }
        }
        (old, ov)
    }

    /// The bytes of the record's files (the database and what lies beside it).
    pub fn record_bytes(&self) -> Vec<u8> {
        let mut all = vec![];
        for e in std::fs::read_dir(self.dir.path().join("state"))
            .unwrap()
            .flatten()
        {
            if e.path().is_file() {
                all.extend(std::fs::read(e.path()).unwrap_or_default());
            }
        }
        all
    }
}

/// A path as it really is, or its nearest folder that is there, as it really is, with the rest after it.
pub fn real_or_parent(p: &Path) -> PathBuf {
    let mut rest = vec![];
    let mut at = p.to_path_buf();
    loop {
        if let Ok(r) = at.canonicalize() {
            let mut r = r;
            for part in rest.iter().rev() {
                r = r.join(part);
            }
            return r;
        }
        match (at.file_name().map(|n| n.to_os_string()), at.parent()) {
            (Some(n), Some(parent)) => {
                rest.push(n);
                at = parent.to_path_buf();
            }
            _ => return p.to_path_buf(),
        }
    }
}

pub fn contains(hay: &[u8], needle: &str) -> bool {
    let n = needle.as_bytes();
    hay.windows(n.len()).any(|w| w == n)
}
