//! What the tests of a team share: sessions that are stand-ins, and a small real repository in a temporary folder.
//! (tests/test_teams.py's `Stand` and `Base`.)
#![allow(dead_code)]

use std::collections::{BTreeMap, HashMap};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Value, json};
use sturnus_base::now;
use sturnus_store::py::{at, dumps, int, strip};
use sturnus_store::{Book, Row};
use sturnus_teams::Teams;

/// A session started by a stand-in: where, and what it was told.
#[derive(Clone, Debug)]
pub struct Made {
    pub id: String,
    pub kind: String,
    pub cwd: String,
    pub prompt: String,
    pub title: String,
}

type During = Arc<dyn Fn() + Send + Sync>;

/// Sessions that are stand-ins: each start is kept (where, what it was told), and its turn ends when the test says.
#[derive(Default)]
pub struct Stand {
    pub made: Mutex<Vec<Made>>,
    pub told: Mutex<Vec<(String, String)>>,
    pub state: Mutex<HashMap<String, (String, f64)>>,
    pub stopped: Mutex<Vec<String>>,
    pub refuse: AtomicBool,
    pub during: Mutex<Option<During>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Stand {
    pub fn start(&self, kind: &str, cwd: &str, prompt: &str, title: &str) -> Option<String> {
        let during = lock(&self.during).clone();
        if let Some(d) = during {
            d();
        }
        if self.refuse.load(Ordering::SeqCst) {
            return None;
        }
        let mut made = lock(&self.made);
        let sid = format!("s{}", made.len() + 1);
        made.push(Made {
            id: sid.clone(),
            kind: kind.into(),
            cwd: cwd.into(),
            prompt: prompt.into(),
            title: title.into(),
        });
        lock(&self.state).insert(sid.clone(), ("working".into(), 0.0));
        Some(sid)
    }

    pub fn say(&self, sid: &str, text: &str) -> bool {
        lock(&self.told).push((sid.into(), text.into()));
        lock(&self.state).insert(sid.into(), ("working".into(), 0.0));
        true
    }

    pub fn standing(&self, sid: &str) -> (String, f64) {
        lock(&self.state)
            .get(sid)
            .cloned()
            .unwrap_or(("gone".into(), 0.0))
    }

    pub fn stop(&self, sid: &str) {
        lock(&self.stopped).push(sid.into());
        let mut st = lock(&self.state);
        let at = st.get(sid).map_or(0.0, |s| s.1);
        st.insert(sid.into(), ("stopped".into(), at));
    }

    /// (it said its turn was over, now)
    pub fn end(&self, sid: &str) {
        self.set(sid, "idle", now());
    }

    /// (gone, and it never said its turn was over)
    pub fn lose(&self, sid: &str) {
        self.set(sid, "stopped", 0.0);
    }

    pub fn set(&self, sid: &str, st: &str, at: f64) {
        lock(&self.state).insert(sid.into(), (st.into(), at));
    }

    pub fn get(&self, sid: &str) -> (String, f64) {
        lock(&self.state).get(sid).cloned().unwrap()
    }

    /// The session started last whose title has this in it (a piece's id and title, or the step's name).
    pub fn of(&self, what: &str) -> Made {
        lock(&self.made)
            .iter()
            .rev()
            .find(|s| s.title.contains(what))
            .cloned()
            .unwrap()
    }

    pub fn made(&self) -> Vec<Made> {
        lock(&self.made).clone()
    }

    pub fn told(&self) -> Vec<(String, String)> {
        lock(&self.told).clone()
    }

    pub fn told_last(&self) -> (String, String) {
        lock(&self.told).last().cloned().unwrap()
    }

    pub fn stopped(&self) -> Vec<String> {
        lock(&self.stopped).clone()
    }
}

/// `git(cwd, *a)` of the tests: with a made-up name, and it must succeed; what it printed, stripped.
pub fn git(cwd: &str, args: &[&str]) -> String {
    git_env(cwd, args, &[])
}

pub fn git_env(cwd: &str, args: &[&str], env: &[(&str, &str)]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(cwd)
        .args(["-c", "user.name=T", "-c", "user.email=t@example.invalid"])
        .args(args)
        .envs(env.iter().copied())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?} in {cwd}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    strip(&String::from_utf8(out.stdout).unwrap()).to_string()
}

pub fn read(path: &str) -> String {
    std::fs::read_to_string(path).unwrap()
}

pub fn exists(path: &str) -> bool {
    std::path::Path::new(path).exists()
}

pub fn put(path: &str, text: &str) {
    std::fs::write(path, text).unwrap();
}

/// This tree: the program's folder, where `teams/` is.
pub fn here() -> String {
    std::fs::canonicalize(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

/// The folder of the Python program (its teams.py, kept.py, sturnus and tests): `reference/` in this tree.
pub fn reference() -> String {
    format!("{}/reference", here())
}

pub fn s<'a>(r: &'a Row, k: &str) -> &'a str {
    at(r, k).as_str().unwrap_or("")
}

pub fn pieces(j: &Row) -> Vec<Row> {
    at(j, "pieces")
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_object().unwrap().clone())
        .collect()
}

pub fn m(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

/// The stand-ins handed to a `Teams`, as the deck hands in its own.
pub fn teams_on(book: &Arc<Book>, stand: &Arc<Stand>, home: &str, own: &str) -> Teams {
    let (a, b, c, d) = (stand.clone(), stand.clone(), stand.clone(), stand.clone());
    Teams::open(
        book.clone(),
        move |kind, cwd, prompt, title| Ok(a.start(kind, cwd, prompt, title)),
        move |sid, text| Ok(b.say(sid, text)),
        move |sid| Ok(c.standing(sid)),
        move |sid| {
            d.stop(sid);
            Ok(())
        },
        home,
        own,
    )
    .unwrap()
    .with_here(&here())
}

pub const CHECK: &str = "test ! -e broken && test -e base.txt";

pub struct Base {
    _tmp: tempfile::TempDir,
    pub dir: String,
    pub repo: String,
    pub book: Arc<Book>,
    pub s: Arc<Stand>,
    pub t: Arc<Teams>,
}

impl Base {
    pub fn setup() -> Base {
        let tmp = tempfile::Builder::new()
            .prefix("sturnus-teams-")
            .tempdir()
            .unwrap();
        let dir = std::fs::canonicalize(tmp.path())
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let repo = format!("{dir}/app");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        put(&format!("{repo}/base.txt"), "base\n");
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "base"]);
        let book =
            Arc::new(Book::new(Some(std::path::Path::new(&format!("{dir}/sessions.db")))).unwrap());
        let s = Arc::new(Stand::default());
        let t = Arc::new(teams_on(
            &book,
            &s,
            &format!("{dir}/jobs"),
            &format!("{dir}/own"),
        ));
        t.settle.store(0, Ordering::SeqCst); // (a test does not wait to see that a stop is not taken back)
        Base {
            _tmp: tmp,
            dir,
            repo,
            book,
            s,
            t,
        }
    }

    /// `self.teams()`: another `Teams` on the same record and stand-ins.
    pub fn teams(&self) -> Teams {
        let t = teams_on(
            &self.book,
            &self.s,
            &format!("{}/jobs", self.dir),
            &format!("{}/own", self.dir),
        );
        t.settle.store(0, Ordering::SeqCst);
        t
    }

    pub fn tick(&self) {
        self.t.tick(None, true).unwrap();
    }

    pub fn tick_at(&self, now: f64) {
        self.t.tick(Some(now), true).unwrap();
    }

    pub fn new_job(&self, goal: &str, n: i64, check: &str) -> String {
        let (jid, why) = self
            .t
            .new(
                &self.repo,
                &json!(goal),
                &json!(n),
                "claude",
                &json!(check),
                "",
                "build",
                None,
            )
            .unwrap();
        assert_eq!(why, "", "{why}");
        jid.unwrap()
    }

    /// `self.new(n=…)`: a job for the goal the tests use.
    #[allow(clippy::new_ret_no_self, clippy::wrong_self_convention)] // (the Python's name)
    pub fn new(&self, n: i64) -> String {
        self.new_job("add two things", n, CHECK)
    }

    pub fn job(&self, jid: &str) -> Row {
        self.t.job(jid).unwrap().unwrap()
    }

    pub fn write(&self, jid: &str, name: &str, v: &Value) {
        put(&format!("{}/{name}", self.t.dir(jid)), &dumps(v, true));
    }

    pub fn plan(&self, jid: &str, pieces: Value) {
        self.write(jid, "PLAN.json", &json!({"pieces": pieces}));
        self.s.end(s(&self.job(jid), "lead"));
        self.tick();
    }

    pub fn accept(&self, jid: &str, v: Option<Value>) {
        if let Some(v) = v {
            self.write(jid, "ACCEPT.json", &v);
        }
        self.s.end(&self.s.of("验收").id);
        self.tick();
    }

    /// What an agent does in the worktree it was given: writes files, commits, says its turn is over.
    pub fn work(&self, sid: &str, files: &[(&str, &str)], end: bool) {
        let cwd = self.s.made().into_iter().find(|s| s.id == sid).unwrap().cwd;
        for (name, text) in files {
            put(&format!("{cwd}/{name}"), text);
        }
        git(&cwd, &["add", "-A"]);
        git(&cwd, &["commit", "-q", "-m", "done"]);
        if end {
            self.s.end(sid);
        }
    }

    pub fn states(&self, jid: &str) -> (String, BTreeMap<String, String>) {
        let j = self.job(jid);
        (
            s(&j, "state").to_string(),
            pieces(&j)
                .iter()
                .map(|p| (s(p, "id").to_string(), s(p, "state").to_string()))
                .collect(),
        )
    }

    pub fn wt(&self, jid: &str, name: &str) -> String {
        format!(
            "{}/.claude/worktrees/{}{name}",
            self.repo,
            s(&self.job(jid), "branch")
        )
    }

    /// A plan of one piece, taken, and its session's work handed in.
    pub fn one(&self, jid: &str, files: &[(&str, &str)], title: &str) {
        self.plan(jid, json!([{"id": "p1", "title": title, "brief": "b"}]));
        self.work(&self.s.of("p1").id, files, true);
        self.tick();
    }

    pub fn done(&self, jid: &str, files: &[(&str, &str)]) {
        self.one(jid, files, "one");
        self.accept(jid, Some(json!({"ok": true, "notes": [], "pieces": []})));
        assert_eq!(s(&self.job(jid), "state"), "done");
    }

    pub fn tries(&self, jid: &str, i: usize) -> i64 {
        int(at(&pieces(&self.job(jid))[i], "tries"))
    }
}
