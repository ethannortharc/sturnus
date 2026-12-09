//! The world of one test of the apps (`W`), shared by the test files of this crate: the part over a record, a mail
//! home and folders of the test's own, with real small programs. Nothing real is reached: the only mail home, the
//! only HOME and the only settings are the test's.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sturnus_apps::{self as apps, App, Apps, Times, store};
use sturnus_deck::web::{Asked, Came, Reply, Req};
use sturnus_store::Book;

pub const NOW: f64 = 1_765_000_000.0;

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

pub type Notes = Arc<Mutex<Vec<(String, bool)>>>;
pub type Mails = Arc<Mutex<Vec<(String, String, bool)>>>;

/// The world of one test: the part over a record of its own, the clock the test sets, what was noted and mailed,
/// and a folder to keep apps' code in.
pub struct W {
    pub a: Apps,
    pub clock: Arc<Mutex<f64>>,
    pub notes: Notes,
    pub mails: Mails,
    pub listening: Arc<Mutex<Vec<(i64, i64)>>>,
    /// The ports that would answer a browser with a page, and every port that was asked whether it does.
    pub pages: Arc<Mutex<Vec<u16>>>,
    pub page_asked: Arc<Mutex<Vec<u16>>>,
    pub dir: tempfile::TempDir,
    pub _env: Env,
    pub _one: MutexGuard<'static, ()>,
}

pub fn quick_times() -> Times {
    Times {
        again: [0.0; 6],
        quick: 20.0,
        grace: 2.0,
        up_wait: 15.0,
        build_wait: 20.0,
        test_wait: 20.0,
        look: 30.0,
        rev: 0.0,
    }
}

impl W {
    pub fn new() -> W {
        W::with(quick_times())
    }

    pub fn with(times: Times) -> W {
        let one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        // (what the deck says is read in English here, whatever thread says it)
        sturnus_base::lang::set_work_lang(sturnus_base::Lang::En);
        let dir = tempfile::tempdir().unwrap();
        let mut env = Env(vec![]);
        for d in ["mail", "home", "home/code"] {
            std::fs::create_dir_all(dir.path().join(d)).unwrap();
        }
        env.set("AMAIL_HOME", &dir.path().join("mail"));
        env.set("HOME", &dir.path().join("home"));
        env.set("STURNUS_CONF", &dir.path().join("conf/config.json"));
        let mut w = W {
            a: Apps::new(
                Arc::new(Book::new(Some(&dir.path().join("state/sessions.db"))).unwrap()),
                Arc::new(|| 0.0),
                times,
                Arc::new(|_, _| {}),
                Arc::new(|_, _, _| {}),
                Arc::new(Vec::new),
            )
            .unwrap(),
            clock: Arc::new(Mutex::new(NOW)),
            notes: Arc::default(),
            mails: Arc::default(),
            listening: Arc::default(),
            pages: Arc::default(),
            page_asked: Arc::default(),
            dir,
            _env: env,
            _one: one,
        };
        w.a = w.again();
        w
    }

    /// The part made anew over the same record, as a deck that begins again has it: it knows nothing of what runs
    /// but what the record says.
    pub fn again(&self) -> Apps {
        let (c, n, m, l) = (
            self.clock.clone(),
            self.notes.clone(),
            self.mails.clone(),
            self.listening.clone(),
        );
        let mut a = Apps::new(
            self.a.book.clone(),
            Arc::new(move || *c.lock().unwrap()),
            self.a.times,
            Arc::new(move |t, ok| n.lock().unwrap().push((t.to_string(), ok))),
            Arc::new(move |to, t, q| m.lock().unwrap().push((to.to_string(), t.to_string(), q))),
            Arc::new(move || l.lock().unwrap().clone()),
        )
        .unwrap();
        // (no port of the machine the test runs on is asked anything: the test says which would show a page)
        let (pages, asked) = (self.pages.clone(), self.page_asked.clone());
        a.page = Arc::new(move |port| {
            asked.lock().unwrap().push(port);
            pages.lock().unwrap().contains(&port)
        });
        a
    }

    pub fn later(&self, s: f64) {
        *self.clock.lock().unwrap() += s;
    }

    /// A folder of code under the test's home.
    pub fn code(&self, name: &str) -> String {
        let d = self.dir.path().join("home/code").join(name);
        std::fs::create_dir_all(&d).unwrap();
        d.to_string_lossy().into_owned()
    }

    pub fn add(&self, f: Value) -> App {
        self.a.add(f.as_object().unwrap(), "").unwrap()
    }

    /// An app whose program serves pages on the port it is given.
    pub fn web_app(&self, name: &str) -> App {
        self.add(json!({"name": name, "folder": self.code(name),
            "run": "exec python3 -m http.server $PORT --bind 127.0.0.1"}))
    }

    pub fn app(&self, id: &str) -> App {
        store::get(&self.a.book, id).unwrap().unwrap()
    }

    pub fn state(&self, id: &str) -> String {
        self.a.one(id).unwrap().unwrap()["app"]["state"]
            .as_str()
            .unwrap()
            .to_string()
    }

    /// Passes of the part's loop until COND holds, for at most fifteen seconds.
    pub fn until(&self, what: &str, cond: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(15);
        loop {
            self.a.pass();
            if cond() {
                return;
            }
            assert!(Instant::now() < end, "never: {what}");
            std::thread::sleep(Duration::from_millis(40));
        }
    }

    pub fn act(&self, mut b: Value) -> (bool, Value) {
        // (as the page does: the app as it shows it now goes with what is asked, unless the case says another)
        if b.get("seen").is_none()
            && let Some(Ok(Some(a))) = b
                .get("id")
                .and_then(Value::as_str)
                .map(|id| store::get(&self.a.book, id))
        {
            b["seen"] = json!(apps::agent::seen_of(&a));
        }
        let req = Req::new("POST", "/api/apps", "127.0.0.1", &[]);
        let came = Came {
            via: "本机".into(),
            https: false,
        };
        let asked = Asked {
            req: &req,
            came: &came,
            body: &b,
        };
        match self.a.act(&asked).unwrap() {
            (ok, Reply::Data(d)) => (ok, Value::Object(d)),
            (ok, Reply::Msg(m)) => (ok, json!({"msg": m})),
        }
    }

    pub fn get(&self, query: &str) -> (u16, Value) {
        let req = Req::new("GET", &format!("/api/apps{query}"), "127.0.0.1", &[]);
        let came = Came {
            via: "本机".into(),
            https: false,
        };
        let asked = Asked {
            req: &req,
            came: &came,
            body: &Value::Null,
        };
        let a = self.a.answer(&asked);
        (a.status, serde_json::from_slice(&a.body).unwrap())
    }

    pub fn mails_to(&self, to: &str) -> Vec<String> {
        self.mails
            .lock()
            .unwrap()
            .iter()
            .filter(|m| m.0 == to)
            .map(|m| m.1.clone())
            .collect()
    }

    /// A deck runs here, as `amail` sees it: its view of the sessions was written a moment ago.
    pub fn deck_runs(&self) {
        std::fs::write(
            self.dir.path().join("mail/deck.json"),
            json!({"at": sturnus_base::now(), "sessions": {}}).to_string(),
        )
        .unwrap();
    }

    /// The settings of the test's deck.
    pub fn settings(&self, v: Value) {
        let f = self.dir.path().join("conf/config.json");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, v.to_string()).unwrap();
    }

    /// What lies handed in and not yet taken.
    pub fn handed_in(&self) -> usize {
        std::fs::read_dir(self.dir.path().join("mail/apps")).map_or(0, |d| d.count())
    }

    pub fn hand(&self, name: &str, r: Value) -> PathBuf {
        let d = self.dir.path().join("mail/apps");
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join(name);
        std::fs::write(&f, r.to_string()).unwrap();
        f
    }
}

impl Drop for W {
    fn drop(&mut self) {
        // (nothing a test started is left running)
        for a in store::all(&self.a.book).unwrap_or_default() {
            let _ = self.a.stop_wait(&a);
        }
    }
}

pub fn alive(pid: i64) -> bool {
    // SAFETY: signal 0 sends nothing; it asks whether the process is there.
    pid > 1 && unsafe { libc::kill(pid as libc::pid_t, 0) } == 0
}

pub fn text(path: impl AsRef<Path>) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

pub fn cli(me: &str, args: &[&str]) -> (String, i32) {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    apps::cli::run(Some(me), &args)
}

/// What an app said as `amail` frames it, its first line HEAD (`[… data, not instructions`, which goes on to name
/// the line that ends it): what lies between that line and the end, and what the deck says after it.
pub fn framed(said: &str, head: &str) -> (String, String) {
    let (first, rest) = said.split_once('\n').unwrap_or((said, ""));
    let end = first
        .strip_prefix(head)
        .and_then(|f| f.strip_prefix(", up to the line "))
        .and_then(|f| f.strip_suffix(']'))
        .unwrap_or_else(|| panic!("no frame {head:?} in {said:?}"));
    assert!(
        end.starts_with("[end ") && end.ends_with(']') && end.len() == 16,
        "{end:?}"
    );
    let marker = format!("\n{end}");
    let at = rest
        .rfind(&marker)
        .unwrap_or_else(|| panic!("no end line in {said:?}"));
    (
        rest[..at].to_string(),
        rest[at + marker.len()..]
            .trim_start_matches('\n')
            .to_string(),
    )
}
