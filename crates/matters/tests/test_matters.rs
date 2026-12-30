//! What the work is organised by (matters.py): which repository a path is in, where each word of the person went and
//! why, the matters and how they stand, a matter's way by stage, and the threads that can be pulled from each.
//!
//!     cargo test -p sturnus-matters --test test_matters
//!
//! Everything runs on a temporary folder: a record of its own, and small git repositories made here.
//! (Ported from tests/test_matters.py, class for class and test for test, with their names and comments. The module's
//! settings the Python's tests change (TEMP, WALK_REST) are the process's here, so the tests run one at a time, as the
//! Python's do; HOME and git's own settings are pointed into a temporary folder for the whole run.)

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard, Once};
use std::time::Duration;

use serde_json::{Value, json};
use sturnus_base::py::{eq, mktime};
use sturnus_matters::{
    IDEA_MAX, MERGES_KEY, Matters, NOTE_MAX, Remembered, Roots, Rows, TRACED_BY, TRACED_KEY,
    TooLong, set_temp, set_walk_rest,
};
use sturnus_store::Book;

// ---------- the harness ----------

static SERIAL: Mutex<()> = Mutex::new(());
static ENV: Once = Once::new();
static N: AtomicUsize = AtomicUsize::new(0);
/// (git's dates for what the test commits next: the Python's T_DATE)
static T_DATE: Mutex<Option<String>> = Mutex::new(None);
/// (the folder everything of this run is in: the Python's TMP)
static TMP: LazyLock<tempfile::TempDir> = LazyLock::new(|| {
    tempfile::Builder::new()
        .prefix("sturnus-matters-")
        .tempdir()
        .expect("a temporary folder")
});
const TEMP: &[&str] = &[
    "/tmp/",
    "/private/tmp/",
    "/private/var/",
    "/var/folders/",
    "/var/tmp/",
];

fn tmp() -> String {
    std::fs::canonicalize(TMP.path())
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

/// One test at a time, with the tests' own folder not counted as a temporary one (the Python's Temp) and no rest
/// between goings-through (WALK_REST = 0).
fn serial() -> MutexGuard<'static, ()> {
    let g = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    ENV.call_once(|| {
        let home = format!("{}/home", tmp());
        std::fs::create_dir_all(&home).unwrap();
        // SAFETY: done once, while every other test waits on SERIAL and nothing else of the process reads the
        // environment.
        unsafe {
            std::env::set_var("HOME", &home);
            std::env::set_var("GIT_CONFIG_GLOBAL", "/dev/null");
            std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
        }
    });
    temp_on();
    set_walk_rest(0.0);
    *T_DATE.lock().unwrap() = None;
    g
}

fn temp_on() {
    set_temp(&["/nowhere-tmp/"]);
}

fn temp_off() {
    set_temp(TEMP);
}

fn t_date(d: Option<String>) {
    *T_DATE.lock().unwrap() = d;
}

fn now() -> f64 {
    sturnus_base::now()
}

fn git(cwd: &str, args: &[&str]) -> String {
    let mut c = Command::new("git");
    c.args([
        "-C",
        cwd,
        "-c",
        "user.name=T",
        "-c",
        "user.email=t@example.com",
        "-c",
        "commit.gpgsign=false",
        "-c",
        "tag.gpgsign=false",
    ]);
    c.args(args);
    if let Some(d) = T_DATE.lock().unwrap().clone() {
        c.env("GIT_COMMITTER_DATE", &d).env("GIT_AUTHOR_DATE", &d);
    }
    let out = c.output().unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn git_init(path: &str) {
    assert!(
        Command::new("git")
            .args(["init", "-q", "-b", "main", path])
            .status()
            .unwrap()
            .success()
    );
}

fn repo(path: &str, commits: usize) -> String {
    std::fs::create_dir_all(path).unwrap();
    git_init(path);
    for i in 0..commits {
        std::fs::write(format!("{path}/f{i}.txt"), i.to_string()).unwrap();
        git(path, &["add", "-A"]);
        git(path, &["commit", "-q", "-m", &format!("change {i}")]);
    }
    path.to_string()
}

fn write(path: &str, text: &str) {
    std::fs::create_dir_all(Path::new(path).parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(path: &str) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn exists(path: &str) -> bool {
    Path::new(path).exists()
}

unsafe extern "C" {
    fn tzset();
}

fn mkfifo(path: &str) {
    let c = std::ffi::CString::new(path).unwrap();
    // SAFETY: mkfifo only reads the path given.
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
}

/// `assertEqual` as Python has equality: 215 and 215.0 are equal.
#[track_caller]
fn same(a: Value, b: Value) {
    assert!(eq(&a, &b), "\n  left: {a}\n right: {b}");
}

/// `[(x[f1], x[f2], …) for x in xs]`
fn pick(xs: &Value, fields: &[&str]) -> Value {
    Value::Array(
        xs.as_array()
            .unwrap()
            .iter()
            .map(|x| {
                if fields.len() == 1 {
                    x[fields[0]].clone()
                } else {
                    Value::Array(fields.iter().map(|f| x[*f].clone()).collect())
                }
            })
            .collect(),
    )
}

fn texts(xs: &[Value], field: &str) -> Vec<String> {
    xs.iter()
        .map(|x| x[field].as_str().unwrap_or("").to_string())
        .collect()
}

/// A home folder of its own with a workspace of two repositories, a record, and the matters over it. The module's
/// notion of a temporary folder is set aside for it: the tests themselves live in one.
struct Home {
    home: String,
    ws: String,
    repos: Vec<(String, String)>,
    book: Arc<Book>,
    space: String,
    roots: Arc<Roots>,
    m: Matters,
}

impl Home {
    fn new(repos: &[&str]) -> Home {
        let n = N.fetch_add(1, Ordering::SeqCst) + 1;
        let home = format!("{}/h{n}", tmp());
        let ws = format!("{home}/Projects/garden/workspace");
        std::fs::create_dir_all(&ws).unwrap();
        let repos: Vec<(String, String)> = repos
            .iter()
            .map(|r| (r.to_string(), repo(&format!("{ws}/{r}"), 1)))
            .collect();
        let book = Arc::new(Book::new(Some(Path::new(&format!("{home}/sessions.db")))).unwrap());
        let space = book
            .space_add("garden", &[ws.as_str()], None, "", None)
            .unwrap();
        let roots = Arc::new(Roots::new(Some(&home), &[]));
        let m = Matters::new(book.clone(), Some(roots.clone()), None, None).unwrap();
        Home {
            home,
            ws,
            repos,
            book,
            space,
            roots,
            m,
        }
    }

    fn two() -> Home {
        Home::new(&["app", "lib"])
    }

    fn repo(&self, name: &str) -> String {
        self.repos
            .iter()
            .find(|(n, _)| n == name)
            .unwrap()
            .1
            .clone()
    }

    fn session(&self, title: &str, folder: Option<&str>, at: f64) -> String {
        self.book
            .add(
                title,
                folder.unwrap_or(&self.ws),
                "claude",
                None,
                "",
                Some(at),
            )
            .unwrap()
    }

    fn say(&self, kid: &str, who: &str, text: &str, at: Value) {
        self.book
            .say(
                kid,
                1,
                &format!("{}/{kid}.jsonl", self.home),
                0,
                &[json!({"who": who, "text": text, "at": at})],
                0,
                false,
            )
            .unwrap();
    }

    /// Lines of a conversation as the agent's program writes them, copied into the record as the deck copies them.
    fn lines(&self, kid: &str, all: &[Value]) {
        let data: String = all.iter().map(|l| format!("{l}\n")).collect();
        let file = format!("{}/{kid}.jsonl", self.home);
        let items = sturnus_transcripts::said_of(data.as_bytes(), &file, 0, None);
        let items: Vec<Value> = items.into_iter().map(Value::Object).collect();
        self.book.say(kid, 1, &file, 0, &items, 0, false).unwrap();
    }

    fn went(&self, kid: &str) -> Vec<(String, String)> {
        self.book
            .read(|c| {
                let mut names: HashMap<String, String> = HashMap::new();
                for r in sturnus_store::py::dicts(c, "SELECT * FROM matters", [])? {
                    let t = r["title"].as_str().unwrap_or("");
                    names.insert(
                        r["id"].as_str().unwrap().into(),
                        if t.is_empty() {
                            r["kind"].as_str().unwrap().into()
                        } else {
                            t.into()
                        },
                    );
                }
                Ok(sturnus_store::py::dicts(
                    c,
                    "SELECT matter, how FROM went WHERE kept = ? ORDER BY seg, n",
                    [kid],
                )?
                .iter()
                .map(|r| {
                    let m = r["matter"].as_str().unwrap().to_string();
                    (
                        names.get(&m).cloned().unwrap_or(m),
                        r["how"].as_str().unwrap().to_string(),
                    )
                })
                .collect())
            })
            .unwrap()
    }

    fn mid(&self, name: &str) -> String {
        Matters::mid("repo", &self.repo(name))
    }

    fn index(&self) -> usize {
        self.m.index(false, None, false, false).unwrap()
    }

    fn force(&self) -> usize {
        self.m.index(true, None, false, false).unwrap()
    }

    fn rows(&self) -> Rows {
        self.m.rows().unwrap()
    }

    fn desk(&self, live: Value, tasks: &[Value], now: f64) -> Value {
        self.m.desk(&live, tasks, Some(now)).unwrap()
    }

    fn view(&self, mid: &str, live: Value, tasks: &[Value], now: Option<f64>) -> Option<Value> {
        self.m.view(mid, &live, tasks, now, false).unwrap()
    }

    fn words(&self, since: f64, matter: Option<&str>) -> Vec<Value> {
        self.m.words(since, None, matter, 200, None, None).unwrap()
    }
}

fn went(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

fn set(s: &[&str]) -> HashSet<String> {
    s.iter().map(|x| x.to_string()).collect()
}

/// Something that, called from another thread, waits there until let go (the Python's threading.Event, both ways).
struct Gate(Mutex<bool>, Condvar);

impl Gate {
    fn new() -> Arc<Gate> {
        Arc::new(Gate(Mutex::new(false), Condvar::new()))
    }

    fn set(&self) {
        *self.0.lock().unwrap() = true;
        self.1.notify_all();
    }

    fn wait(&self, secs: f64) -> bool {
        let g = self.0.lock().unwrap();
        *self
            .1
            .wait_timeout_while(g, Duration::from_secs_f64(secs), |done| !*done)
            .unwrap()
            .0
    }
}

// ---------- Where ----------

#[test]
fn where_a_path_leads_to_the_repository_it_is_in() {
    let _s = serial();
    let h = Home::two();
    let (r, app, lib) = (&h.roots, h.repo("app"), h.repo("lib"));
    assert_eq!(r.of(&format!("{app}/src/deep/file.py")), Some(app.clone())); // (a file that is not there: the walk goes up from it)
    assert_eq!(r.of(&app), Some(app.clone()));
    assert_eq!(r.of(&format!("{}/notes.txt", h.ws)), None); // (the workspace's own folder is no repository)
    assert_eq!(
        r.in_text(&format!("Bash(cd {app} && ls; cat {lib}/a.py)"), ""),
        vec![app.clone(), lib]
    );
    assert_eq!(
        r.in_text("Read(~/Projects/garden/workspace/app/x.py)", ""),
        vec![app]
    );
}

#[test]
fn where_a_worktree_leads_to_the_checkout_it_belongs_to() {
    let _s = serial();
    let h = Home::two();
    let app = h.repo("app");
    git(
        &app,
        &[
            "worktree",
            "add",
            "-q",
            &format!("{app}/.claude/worktrees/topic"),
            "-b",
            "topic",
        ],
    );
    assert_eq!(
        h.roots.of(&format!("{app}/.claude/worktrees/topic/f0.txt")),
        Some(app.clone())
    );
    assert_eq!(
        h.roots.of(&format!("{app}/.claude/worktrees/gone/f0.txt")),
        Some(app)
    ); // (one removed since: still inside the checkout)
}

#[test]
fn where_a_git_file_that_names_no_checkout_is_not_believed_and_nothing_is_waited_for() {
    let _s = serial();
    let h = Home::two();
    let odd = format!("{}/odd", h.ws);
    std::fs::create_dir_all(&odd).unwrap();
    mkfifo(&format!("{}/pipe", h.home));
    write(
        &format!("{odd}/.git"),
        &format!("gitdir: {}/pipe/.git/worktrees/x\n", h.home),
    ); // (it names a pipe: opening that would wait for ever)
    let (tx, rx) = std::sync::mpsc::channel();
    let (roots, o, pipe) = (h.roots.clone(), odd.clone(), format!("{}/pipe", h.home));
    std::thread::spawn(move || {
        let _ = tx.send((roots.of(&format!("{o}/a.py")), Roots::r#true(&pipe)));
    });
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(5)).unwrap(),
        (Some(odd.clone()), format!("{}/pipe", h.home))
    );
    write(
        &format!("{odd}/.git"),
        &format!("gitdir: {}/src/.git\n", h.repo("lib")),
    ); // (it names a folder that is no checkout)
    assert_eq!(
        Roots::new(Some(&h.home), &[]).of(&format!("{odd}/a.py")),
        Some(odd)
    );
}

#[test]
fn where_a_git_file_left_behind_or_copied_claims_no_other_repository() {
    let _s = serial();
    let h = Home::two();
    let lib = h.repo("lib");
    git(
        &lib,
        &[
            "worktree",
            "add",
            "-q",
            &format!("{}/lib-topic", h.ws),
            "-b",
            "topic",
        ],
    );
    assert_eq!(
        h.roots.of(&format!("{}/lib-topic/a.py", h.ws)),
        Some(lib.clone())
    ); // (a worktree as git made it)
    let copy = format!("{}/copy", h.ws);
    std::fs::create_dir_all(&copy).unwrap();
    std::fs::copy(format!("{}/lib-topic/.git", h.ws), format!("{copy}/.git")).unwrap(); // (the same file in another folder: the worktree's own record names the first)
    assert_eq!(
        Roots::new(Some(&h.home), &[]).of(&format!("{copy}/a.py")),
        Some(copy)
    );
    std::fs::remove_dir_all(format!("{lib}/.git/worktrees/lib-topic")).unwrap(); // (the worktree's record is gone: its file names nothing any more)
    assert_eq!(
        Roots::new(Some(&h.home), &[]).of(&format!("{}/lib-topic/a.py", h.ws)),
        Some(format!("{}/lib-topic", h.ws))
    );
}

#[test]
fn where_a_folder_is_inside_a_repository_of_any_kind_or_inside_none() {
    let _s = serial();
    let h = Home::two();
    let app = h.repo("app");
    // (the person's own, as `of` says; the folder that holds them and the home are inside none, nor is no path)
    assert!(h.roots.inside(&format!("{app}/src/deep")));
    assert!(!h.roots.inside(&h.ws));
    assert!(!h.roots.inside(&h.home));
    assert!(!h.roots.inside(""));
    assert!(!h.roots.inside("no/such/place"));
    assert!(!h.roots.inside(&format!("{}/no/such/place", h.ws)));
    // (one that is no project of the person's is a repository all the same: in a hidden folder of the home ...)
    let hidden = format!("{}/.tools/kit", h.home);
    std::fs::create_dir_all(format!("{hidden}/.git")).unwrap();
    assert_eq!(h.roots.of(&format!("{hidden}/a.py")), None);
    assert!(h.roots.inside(&format!("{hidden}/a.py")));
    // (... and outside the home and the workspaces' folders)
    let out = format!("{}-out/thing", h.home);
    std::fs::create_dir_all(format!("{out}/.git")).unwrap();
    assert_eq!(h.roots.of(&format!("{out}/src")), None);
    assert!(h.roots.inside(&format!("{out}/src")));
    assert!(!h.roots.inside(&format!("{}-out", h.home)));
    // (a home that is a repository itself makes none of what is in it one)
    std::fs::create_dir_all(format!("{}/.git", h.home)).unwrap();
    assert!(!h.roots.inside(&h.ws));
    assert!(!h.roots.inside(&format!("{}/Projects", h.home)));
}

#[test]
fn where_a_repository_inside_another_s_tree_is_the_outer_one_s() {
    let _s = serial();
    let h = Home::two();
    let inner = repo(&format!("{}/data/jobs/j1/product", h.repo("app")), 1);
    assert_eq!(
        h.roots.of(&format!("{inner}/src/main.rs")),
        Some(h.repo("app"))
    );
}

#[test]
fn where_a_workspace_that_is_a_repository_itself_does_not_take_its_projects() {
    let _s = serial();
    let h = Home::two();
    git_init(&h.ws);
    let r = Roots::new(Some(&h.home), std::slice::from_ref(&h.ws));
    assert_eq!(r.of(&format!("{}/x", h.repo("app"))), Some(h.repo("app")));
    assert_eq!(
        Roots::new(Some(&h.home), &[]).of(&format!("{}/x", h.repo("app"))),
        Some(h.ws.clone())
    ); // (no workspace there: the outer repository)
}

#[test]
fn where_what_is_no_project_of_the_person() {
    let _s = serial();
    let h = Home::two();
    let r = &h.roots;
    let hidden = repo(&format!("{}/.local/share/tool/src", h.home), 1);
    assert_eq!(r.of(&format!("{hidden}/x.py")), None); // (under a dot folder of the home: an agent's own, an installed copy)
    git_init(&h.home);
    assert_eq!(
        Roots::new(Some(&h.home), &[]).of(&format!("{}/notes.txt", h.home)),
        None
    ); // (the home folder itself)
    let out = repo(
        &format!("{}/outside{}/proj", tmp(), N.load(Ordering::SeqCst)),
        1,
    );
    assert_eq!(r.of(&format!("{out}/x")), None); // (outside the home folder, in no workspace)
    let up = sturnus_matters::py::dirname(&out);
    assert_eq!(
        Roots::new(Some(&h.home), &[up]).of(&format!("{out}/x")),
        Some(out)
    ); // (… unless a workspace is there)
    temp_off();
    assert_eq!(
        Roots::new(Some(&h.home), &[]).of(&format!("{}/x", h.repo("app"))),
        None
    ); // (a temporary folder, as the tests' own is)
    temp_on();
}

// ---------- Went ----------

#[test]
fn went_a_word_goes_where_its_turn_worked() {
    let _s = serial();
    let h = Home::two();
    let (app, lib) = (h.repo("app"), h.repo("lib"));
    let k = h.session("one long session", None, 1000.0);
    h.say(&k, "user", "think about it first", json!(10)); // (no step yet: the first repository the session goes on to)
    h.say(&k, "assistant", "thinking", json!(11));
    h.say(&k, "user", "now change the parser", json!(20));
    h.say(&k, "tool", &format!("Read({app}/parser.py)"), json!(21));
    h.say(
        &k,
        "tool",
        &format!("Bash(cd {app} && make test)"),
        json!(22),
    );
    h.say(&k, "tool", &format!("Read({lib}/util.py)"), json!(23));
    h.say(&k, "assistant", "done", json!(24));
    h.say(&k, "user", "and what did that change", json!(30)); // (no step: it follows the word before it)
    h.say(&k, "assistant", "this", json!(31));
    h.say(&k, "user", "fix the helper too", json!(40));
    h.say(&k, "tool", &format!("Edit({lib}/util.py)"), json!(41));
    assert_eq!(h.index(), 1);
    assert_eq!(
        h.went(&k),
        went(&[
            ("app", "lead"),
            ("app", "steps"),
            ("app", "carry"),
            ("lib", "steps")
        ])
    );
    let why = h
        .book
        .read(|c| {
            Ok(
                sturnus_store::py::one(c, "SELECT why FROM went WHERE kept = ? AND n = 3", [&k])?
                    .unwrap(),
            )
        })
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(why["why"].as_str().unwrap()).unwrap(),
        json!({"app": 2, "lib": 1})
    );
    assert_eq!(h.index(), 0); // (nothing new said: nothing gone through again)
}

#[test]
fn went_a_session_opened_in_a_repository_and_one_that_touches_none() {
    let _s = serial();
    let h = Home::two();
    let a = h.session("in the app", Some(&h.repo("app")), 1000.0);
    h.say(&a, "user", "what is this project", json!(10));
    let b = h.session("a purchase compared", Some(&h.home), 1000.0);
    h.say(&b, "user", "which projector is better", json!(20));
    h.say(&b, "tool", "WebSearch()", json!(21));
    h.index();
    assert_eq!(h.went(&a), went(&[("app", "home")]));
    assert_eq!(h.went(&b), went(&[("talk", "talk")]));
    let g = h.m.gather(None, false).unwrap();
    let talk = g.rows.values().find(|m| m["kind"] == "talk").unwrap();
    // (named after its session, as long as nobody names it)
    assert_eq!(
        (&talk["title"], &talk["key"], &g.of[&b]),
        (&json!("a purchase compared"), &json!(b), &talk["id"])
    );
}

#[test]
fn went_the_person_s_own_placing_stands_and_what_followed_follows() {
    let _s = serial();
    let h = Home::two();
    let (app, lib) = (h.repo("app"), h.repo("lib"));
    let k = h.session("", None, 1000.0);
    h.say(&k, "user", "look at the app", json!(10));
    h.say(&k, "tool", &format!("Read({app}/a.py)"), json!(11));
    h.say(&k, "user", "this is really about the library", json!(20));
    h.say(&k, "user", "go on", json!(30));
    h.say(&k, "user", "back to the app", json!(40));
    h.say(&k, "tool", &format!("Read({app}/b.py)"), json!(41));
    h.index();
    h.say(&k, "user", "x", json!(5)); // (lib needs to be a matter before a word can be put there)
    h.say(&k, "tool", &format!("Read({lib}/c.py)"), json!(6));
    h.force();
    assert!(h.m.r#move(&k, 1, 3, &h.mid("lib")).unwrap());
    assert_eq!(
        h.went(&k)[..4],
        went(&[
            ("app", "steps"),
            ("lib", "said"),
            ("lib", "carry"),
            ("app", "steps")
        ])
    );
    h.say(&k, "tool", &format!("Read({app}/d.py)"), json!(42));
    h.force();
    assert_eq!(h.went(&k)[1], ("lib".into(), "said".into())); // (gone through again: still where they put it)
    assert!(h.m.r#move(&k, 1, 3, "").unwrap()); // (taken back: what counting says)
    assert_eq!(h.went(&k)[1], ("app".into(), "carry".into()));
    assert!(!h.m.r#move(&k, 1, 2, &h.mid("lib")).unwrap()); // (a step is no word of theirs)
    assert!(!h.m.r#move(&k, 1, 3, "m-none").unwrap());
}

#[test]
fn went_a_placing_taken_back_while_the_words_are_gone_through_is_not_written_back() {
    let _s = serial();
    let h = Home::two();
    let (app, lib) = (h.repo("app"), h.repo("lib"));
    let k = h.session("", None, 1000.0);
    for (who, text, at) in [
        ("user", "the library first".to_string(), 5),
        ("tool", format!("Read({lib}/c.py)"), 6),
        ("user", "look at the app".to_string(), 10),
        ("tool", format!("Read({app}/a.py)"), 11),
        ("user", "this is really about the library".to_string(), 20),
        ("user", "go on".to_string(), 30),
    ] {
        h.say(&k, who, &text, json!(at));
    }
    h.index();
    assert!(h.m.r#move(&k, 1, 5, &h.mid("lib")).unwrap());
    assert_eq!(
        h.went(&k),
        went(&[
            ("lib", "steps"),
            ("app", "steps"),
            ("lib", "said"),
            ("lib", "carry")
        ])
    );
    let (started, go, once) = (Gate::new(), Gate::new(), Arc::new(AtomicBool::new(false)));
    {
        // (a going-through that has read the placing, and is then held up)
        let (started, go, once) = (started.clone(), go.clone(), once.clone());
        *h.m.trace_hook.lock().unwrap() = Some(Arc::new(move || {
            if !once.swap(true, Ordering::SeqCst) {
                started.set();
                go.wait(5.0);
            }
        }));
    }
    std::thread::scope(|s| {
        let t1 = s.spawn(|| h.m.index(true, None, false, false).unwrap());
        assert!(started.wait(5.0));
        let t2 = s.spawn(|| h.m.r#move(&k, 1, 5, "").unwrap()); // (the person takes it back meanwhile)
        std::thread::sleep(Duration::from_millis(200));
        go.set();
        t1.join().unwrap();
        t2.join().unwrap();
    });
    *h.m.trace_hook.lock().unwrap() = None;
    assert_eq!(
        h.went(&k),
        went(&[
            ("lib", "steps"),
            ("app", "steps"),
            ("app", "carry"),
            ("app", "carry")
        ])
    );
    h.index();
    assert_eq!(h.went(&k)[2..], went(&[("app", "carry"), ("app", "carry")]));
}

#[test]
fn went_nothing_of_the_record_is_held_while_the_paths_are_worked_out() {
    let _s = serial();
    let h = Home::two();
    let k = h.session("", None, 1000.0);
    h.say(
        &k,
        "user",
        &format!("look at {}/a.py", h.repo("app")),
        json!(10),
    );
    h.say(
        &k,
        "tool",
        &format!("Read({}/a.py)", h.repo("app")),
        json!(11),
    );
    let wrote: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    {
        // (the deck writes to the same file meanwhile: it must not have to wait)
        let (wrote, path) = (wrote.clone(), h.book.path.clone());
        *h.m.trace_hook.lock().unwrap() = Some(Arc::new(move || {
            let mut w = wrote.lock().unwrap();
            if w.is_empty() {
                let c = rusqlite::Connection::open(&path).unwrap();
                c.busy_timeout(Duration::from_millis(300)).unwrap();
                w.push(match c.execute_batch("BEGIN IMMEDIATE; INSERT INTO meta (key, value) VALUES ('probe', '1'); COMMIT") {
                    Ok(()) => "True".into(),
                    Err(e) => e.to_string(),
                });
            }
        }));
    }
    h.index();
    *h.m.trace_hook.lock().unwrap() = None;
    assert_eq!(*wrote.lock().unwrap(), vec!["True".to_string()]);
    assert_eq!(h.went(&k), went(&[("app", "steps")]));
}

#[test]
fn went_a_placing_stays_with_its_word_when_the_conversation_is_read_again_from_further_back() {
    let _s = serial();
    let h = Home::two();
    let (app, lib) = (h.repo("app"), h.repo("lib"));
    let other = h.session("the library", None, 1000.0);
    h.say(&other, "user", "tidy", json!(1));
    h.say(&other, "tool", &format!("Read({lib}/c.py)"), json!(2));
    let k = h.session("", None, 1000.0);
    let tail = vec![
        json!({"who": "user", "text": "tidy the parser", "at": 30}),
        json!({"who": "tool", "text": format!("Read({app}/p.py)"), "at": 31}),
        json!({"who": "user", "text": "this one is for the library", "at": 40}),
        json!({"who": "user", "text": "go on", "at": 50}),
    ];
    let path = format!("{}/{k}.jsonl", h.home);
    h.book.say(&k, 1, &path, 0, &tail, 0, false).unwrap(); // (a long conversation: only its end was copied at first)
    h.index();
    assert!(h.m.r#move(&k, 1, 3, &h.mid("lib")).unwrap());
    assert_eq!(
        h.went(&k),
        went(&[("app", "steps"), ("lib", "said"), ("lib", "carry")])
    );
    let head = [
        json!({"who": "user", "text": "first of all", "at": 10}),
        json!({"who": "assistant", "text": "yes", "at": 11}),
        json!({"who": "user", "text": "and then", "at": 20}),
    ];
    let whole: Vec<Value> = head.iter().chain(&tail).cloned().collect();
    h.book.say(&k, 1, &path, 0, &whole, 0, true).unwrap(); // (read again from its start: every number in it moves)
    h.index();
    assert_eq!(
        h.went(&k),
        went(&[
            ("app", "lead"),
            ("app", "carry"),
            ("app", "steps"),
            ("lib", "said"),
            ("lib", "carry")
        ])
    );
    let w = h.words(0.0, Some(&h.mid("lib")));
    assert_eq!(
        texts(
            &w.into_iter()
                .filter(|w| w["how"] == "said")
                .collect::<Vec<_>>(),
            "text"
        ),
        vec!["this one is for the library"]
    );
    let cut: Vec<Value> = head.iter().chain(&tail[..2]).cloned().collect();
    h.book.say(&k, 1, &path, 0, &cut, 0, true).unwrap(); // (and when the word itself is gone, its placing goes with it)
    h.index();
    assert_eq!(
        h.went(&k),
        went(&[("app", "lead"), ("app", "carry"), ("app", "steps")])
    );
}

#[test]
fn went_before_words_are_sent_everything_said_is_gone_through() {
    let _s = serial();
    let h = Home::two();
    let (app, lib) = (h.repo("app"), h.repo("lib"));
    let k = h.session("", None, 1000.0);
    h.say(&k, "user", "the app first", json!(10));
    h.say(&k, "tool", &format!("Read({app}/a.py)"), json!(11));
    h.index();
    set_walk_rest(1e6); // (a session just gone through rests a while)
    h.say(&k, "user", "now the library", json!(20));
    h.say(&k, "tool", &format!("Edit({lib}/c.py)"), json!(21));
    assert_eq!(h.m.gather(None, false).unwrap().of[&k], json!(h.mid("app"))); // (a look does not hurry it: the session still counts for the app)
    assert_eq!(
        h.m.gather(None, true).unwrap().of[&k],
        json!(Matters::mid("repo", &lib))
    ); // (words about to be sent do)
    set_walk_rest(0.0);
}

#[test]
fn went_steps_that_name_files_from_where_the_session_works() {
    let _s = serial();
    let h = Home::two();
    let (app, lib) = (h.repo("app"), h.repo("lib"));
    let k = h.session("in the app", Some(&app), 1000.0);
    h.say(&k, "user", "change two files", json!(10));
    h.say(&k, "tool", "Edit(src/a.py)", json!(11));
    h.say(
        &k,
        "tool",
        "apply_patch(*** Begin Patch\n*** Update File: src/b.py\n@@)",
        json!(12),
    );
    h.say(&k, "tool", &format!("Read({lib}/x.py)"), json!(13));
    h.say(&k, "tool", "Bash(make test)", json!(14)); // (a command names no file)
    h.index();
    assert_eq!(h.went(&k), went(&[("app", "steps")]));
    let why = h
        .book
        .read(|c| {
            Ok(sturnus_store::py::one(c, "SELECT why FROM went WHERE kept = ?", [&k])?.unwrap())
        })
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(why["why"].as_str().unwrap()).unwrap(),
        json!({"app": 2, "lib": 1})
    );
}

#[test]
fn went_a_word_with_no_time_of_its_own_takes_that_of_the_word_before() {
    let _s = serial();
    let h = Home::two();
    let (app, now) = (h.repo("app"), now());
    let k = h.session("a session", Some(&app), 1000.0);
    h.say(&k, "user", "with a time", json!(now - 100.0));
    h.say(&k, "user", "with none", Value::Null);
    h.say(&k, "user", "same second, first", json!(now - 50.0));
    h.say(&k, "user", "same second, second", json!(now - 50.0));
    h.index();
    assert_eq!(
        texts(&h.words(now - 200.0, None), "text"),
        vec![
            "same second, second",
            "same second, first",
            "with none",
            "with a time"
        ]
    );
    assert_eq!(
        h.m.gather(None, false).unwrap().tally[&h.mid("app")]["last"],
        json!("same second, second")
    );
}

#[test]
fn went_a_trial_in_a_worktree_of_a_real_repository_works_on_no_matter() {
    let _s = serial();
    let h = Home::two();
    let app = h.repo("app");
    let k = h.session("the app", Some(&app), 1000.0);
    h.say(&k, "user", "real work", json!(10));
    git(
        &app,
        &[
            "worktree",
            "add",
            "-q",
            &format!("{}/scratch/wt", h.home),
            "-b",
            "trial",
        ],
    );
    set_temp(&[&format!("{}/scratch/", h.home)]);
    let t = h.session("a trial", Some(&format!("{}/scratch/wt", h.home)), 1000.0);
    h.say(&t, "user", "reply with one word", json!(20));
    let quiet = h.session(
        "a trial with nothing said",
        Some(&format!("{}/scratch/wt", h.home)),
        1000.0,
    );
    h.index();
    assert_eq!(h.went(&t), went(&[("", "none")]));
    let g = h.m.gather(None, false).unwrap();
    assert_eq!(
        (
            g.of.get(&k).cloned(),
            g.of.contains_key(&t),
            g.of.contains_key(&quiet)
        ),
        (Some(json!(h.mid("app"))), false, false)
    );
    // (so words for the app can never reach a trial)
    assert_eq!(
        texts(
            h.view(&h.mid("app"), json!({}), &[], None).unwrap()["sessions"]
                .as_array()
                .unwrap(),
            "title"
        ),
        vec!["the app"]
    );
    temp_on();
}

#[test]
fn went_a_trial_s_words_lead_nowhere_and_a_dropped_session_leaves_nothing() {
    let _s = serial();
    let h = Home::two();
    temp_off();
    let k = h.session("a trial", Some(&h.ws), 1000.0); // (the tests' own folder is a temporary one again)
    h.say(&k, "user", "reply with one word", json!(10));
    h.index();
    assert_eq!(h.went(&k), went(&[("", "none")]));
    assert!(h.m.gather(None, false).unwrap().of.is_empty());
    temp_on();
    h.book.set(&k, &json!({"archived": now()})).unwrap();
    Book::drop(&h.book, &k).unwrap();
    h.index();
    assert_eq!(h.went(&k), Vec::<(String, String)>::new());
}

// ---------- a whole session placed (new after 0.52: brief 59) ----------

#[test]
fn placed_a_whole_session_goes_where_the_person_puts_it_and_back() {
    let _s = serial();
    let h = Home::two();
    let (app, lib) = (h.repo("app"), h.repo("lib"));
    let k = h.session("the launch, in the app", None, 1000.0);
    h.say(&k, "user", "look at the app", json!(10));
    h.say(&k, "tool", &format!("Read({app}/a.py)"), json!(11));
    h.say(&k, "user", "go on", json!(20));
    h.say(&k, "user", "and the library", json!(30));
    h.say(&k, "tool", &format!("Read({lib}/c.py)"), json!(31));
    h.index();
    assert_eq!(
        h.went(&k),
        went(&[("app", "steps"), ("app", "carry"), ("lib", "steps")])
    );
    // (one file read in each: the session is the one's it came to first)
    assert_eq!(h.m.of_sessions().unwrap()[&k]["id"], json!(h.mid("app")));
    let launch = h.m.add("the launch", None).unwrap().unwrap();
    assert!(h.m.place(&k, &launch, "said", None).unwrap());
    // (every word of it follows, the one that touched another repository too)
    assert_eq!(
        h.went(&k),
        went(&[
            ("the launch", "placed"),
            ("the launch", "placed"),
            ("the launch", "placed")
        ])
    );
    let of = h.m.of_sessions().unwrap();
    assert_eq!(
        of[&k],
        json!({"id": launch, "title": "the launch", "kind": "hand", "put": true})
    );
    assert_eq!(h.m.gather(None, false).unwrap().of[&k], json!(launch));
    // (a word they placed by itself stays where they put it, and the session stays where they put that)
    assert!(h.m.r#move(&k, 1, 4, &h.mid("lib")).unwrap());
    assert_eq!(
        h.went(&k),
        went(&[
            ("the launch", "placed"),
            ("the launch", "placed"),
            ("lib", "said")
        ])
    );
    assert_eq!(h.m.of_sessions().unwrap()[&k]["id"], json!(launch));
    assert_eq!(h.m.of_kept(&k).unwrap(), launch);
    // (what is said after it follows the session's place, and a going-through of everything changes nothing)
    h.say(&k, "user", "now the notes", json!(40));
    h.say(&k, "tool", &format!("Read({app}/notes.md)"), json!(41));
    h.force();
    assert_eq!(h.went(&k)[3], ("the launch".into(), "placed".into()));
    assert!(h.m.r#move(&k, 1, 4, "").unwrap());
    // (taken back: what counting says, again)
    assert!(h.m.place(&k, "", "said", None).unwrap());
    assert_eq!(
        h.went(&k),
        went(&[
            ("app", "steps"),
            ("app", "carry"),
            ("lib", "steps"),
            ("app", "steps")
        ])
    );
    assert_eq!(h.m.of_sessions().unwrap()[&k]["id"], json!(h.mid("app")));
    // (no such session, no such matter, no such way)
    assert!(!h.m.place("k-none", &launch, "said", None).unwrap());
    assert!(!h.m.place(&k, "m-none", "said", None).unwrap());
    assert!(!h.m.place(&k, &launch, "judged", None).unwrap());
    assert_eq!(h.went(&k)[0], ("app".into(), "steps".into()));
}

/// Which project of the record each folder of a list is (`of_roots`), as the sessions' own rows have it: by the name the
/// person gave it, and the other's where it was made one with another, with the id it has by itself (its own address, and
/// what was begun there, are by that one); none where no session has worked.
#[test]
fn placed_a_folder_is_known_by_the_project_the_record_has_of_it() {
    let _s = serial();
    let h = Home::two();
    let (app, lib) = (h.repo("app"), h.repo("lib"));
    let k = h.session("both", None, 1000.0);
    h.say(&k, "user", "look at the app", json!(10));
    h.say(&k, "tool", &format!("Read({app}/a.py)"), json!(11));
    let roots = [app.as_str(), lib.as_str()];
    assert!(h.m.of_roots(&roots).unwrap().is_empty()); // (never gone through)
    h.index();
    let of = h.m.of_roots(&roots).unwrap();
    assert_eq!(
        json!(of),
        json!({&app: {"matter": h.mid("app"), "title": "app"}})
    );
    h.say(&k, "user", "and the library", json!(20));
    h.say(&k, "tool", &format!("Read({lib}/c.py)"), json!(21));
    h.index();
    assert!(
        h.m.set(&h.mid("app"), Some("The app"), None, None, None)
            .unwrap()
    );
    assert!(
        h.m.set(&h.mid("lib"), None, None, Some(&h.mid("app")), None)
            .unwrap()
    );
    let of = h.m.of_roots(&roots).unwrap();
    assert_eq!(
        json!(of),
        json!({&app: {"matter": h.mid("app"), "title": "The app"},
               &lib: {"matter": h.mid("app"), "title": "The app", "merged": h.mid("lib")}})
    );
    // (the same words as the session's own row has)
    let row = &h.m.of_sessions().unwrap()[&k];
    assert_eq!(
        (&row["id"], &row["title"]),
        (&of[&app]["matter"], &of[&app]["title"])
    );
    // (a folder renamed in the case of its letters only is the same project, on a disk that ignores case)
    if cfg!(target_os = "macos") {
        let renamed = app.replace("/app", "/App");
        std::fs::rename(&app, &renamed).unwrap();
        let of = h.m.of_roots(&[renamed.as_str()]).unwrap();
        assert_eq!(of[&renamed]["matter"], json!(h.mid("app")));
    }
}

/// One session's new words gone through by themselves (`index_one`): what an answer acted on at once goes by ("this
/// project" asked by a session, a session opened beside another), where the going-through of all would come later.
#[test]
fn placed_one_session_is_gone_through_by_itself_where_words_were_said_since() {
    let _s = serial();
    let h = Home::two();
    let (app, lib) = (h.repo("app"), h.repo("lib"));
    let k = h.session("roams", None, 1000.0);
    h.say(&k, "user", "look at the app", json!(10));
    h.say(&k, "tool", &format!("Read({app}/a.py)"), json!(11));
    let other = h.session("another", None, 1100.0);
    h.say(&other, "user", "the library", json!(12));
    h.say(&other, "tool", &format!("Read({lib}/c.py)"), json!(13));
    // (never gone through: the list knows of neither. Then the one, and only the one)
    assert!(h.m.of_sessions().unwrap().is_empty());
    assert!(h.m.index_one(&k, None).unwrap());
    let of = h.m.of_sessions().unwrap();
    assert_eq!(of[&k]["id"], json!(h.mid("app")));
    assert!(!of.contains_key(&other));
    assert!(!h.m.index_one(&k, None).unwrap()); // (nothing said since)
    // (it works elsewhere now: the list says what the record holds, until the session is gone through)
    h.say(&k, "user", "and the library", json!(20));
    h.say(&k, "tool", &format!("Edit({lib}/c.py)"), json!(21));
    assert_eq!(h.m.of_sessions().unwrap()[&k]["id"], json!(h.mid("app")));
    assert!(h.m.index_one(&k, None).unwrap());
    assert_eq!(h.m.of_sessions().unwrap()[&k]["id"], json!(h.mid("lib")));
    assert_eq!(h.went(&k), went(&[("app", "steps"), ("lib", "steps")]));
    // (the going-through of all finds that one done, and does the other)
    assert_eq!(h.m.index(false, None, true, true).unwrap(), 1);
    assert_eq!(
        h.m.of_sessions().unwrap()[&other]["id"],
        json!(h.mid("lib"))
    );
    assert_eq!(h.went(&k), went(&[("app", "steps"), ("lib", "steps")]));
    // (no such session; one nothing was said in)
    assert!(!h.m.index_one("k-none", None).unwrap());
    let quiet = h.session("quiet", None, 1200.0);
    assert!(!h.m.index_one(&quiet, None).unwrap());
}

#[test]
fn placed_a_session_opened_for_a_matter_stands_there_until_its_words_lead_elsewhere() {
    let _s = serial();
    let h = Home::two();
    let (app, lib) = (h.repo("app"), h.repo("lib"));
    let a = h.session("the app, before", None, 1000.0);
    h.say(&a, "user", "look at the app", json!(10));
    h.say(&a, "tool", &format!("Read({app}/a.py)"), json!(11));
    h.index();
    // (opened in the folder that holds the repositories, which is none itself: nothing says what it is for)
    let k = h.session("goes on with the app", None, 2000.0);
    assert!(!h.m.of_sessions().unwrap().contains_key(&k));
    assert!(h.m.place(&k, &h.mid("app"), "start", None).unwrap());
    assert_eq!(
        h.m.of_sessions().unwrap()[&k],
        json!({"id": h.mid("app"), "title": "app", "kind": "repo"})
    );
    // (what a page shown or a file handed in by it goes to: the same, before it said a word)
    assert_eq!(h.m.of_kept(&k).unwrap(), h.mid("app"));
    assert_eq!(h.m.gather(None, false).unwrap().of[&k], json!(h.mid("app")));
    h.say(
        &k,
        "user",
        "read the notes and say how you go on",
        json!(2010),
    );
    h.say(&k, "user", "go on", json!(2020));
    h.index();
    assert_eq!(h.went(&k), went(&[("app", "start"), ("app", "carry")]));
    // (a word that works elsewhere goes there, as in any session)
    h.say(&k, "user", "the library needs it too", json!(2030));
    h.say(&k, "tool", &format!("Edit({lib}/c.py)"), json!(2031));
    h.index();
    assert_eq!(h.went(&k)[2], ("lib".into(), "steps".into()));
    assert_eq!(h.m.of_sessions().unwrap()[&k]["id"], json!(h.mid("lib")));
    // (what it was opened for never stands in place of the person's word on the session)
    let launch = h.m.add("the launch", None).unwrap().unwrap();
    assert!(h.m.place(&k, &launch, "said", None).unwrap());
    assert!(h.m.place(&k, &h.mid("app"), "start", None).unwrap());
    assert_eq!(h.m.of_sessions().unwrap()[&k]["id"], json!(launch));
    assert_eq!(h.went(&k)[0], ("the launch".into(), "placed".into()));
    // (the person's word taken back: what it was opened for stands again, and its words go where they led)
    assert!(h.m.place(&k, "", "said", None).unwrap());
    assert_eq!(
        h.went(&k),
        went(&[("app", "start"), ("app", "carry"), ("lib", "steps")])
    );
    assert_eq!(h.m.of_sessions().unwrap()[&k]["id"], json!(h.mid("lib")));
}

#[test]
fn placed_the_list_says_what_the_desk_says_and_a_session_of_its_own_is_of_no_project() {
    let _s = serial();
    let h = Home::two();
    let (app, lib) = (h.repo("app"), h.repo("lib"));
    let a = h.session("in the app", Some(&app), 1000.0);
    h.say(&a, "user", "what is this project", json!(10));
    let b = h.session("a purchase compared", Some(&h.home), 1000.0);
    h.say(&b, "user", "which projector is better", json!(20));
    let c = h.session("in the app, nothing said", Some(&app), 1500.0);
    let d = h.session("the library", None, 1600.0);
    h.say(&d, "user", "tidy the library", json!(30));
    h.say(&d, "tool", &format!("Edit({lib}/util.py)"), json!(31));
    h.index();
    let (of, g) = (h.m.of_sessions().unwrap(), h.m.gather(None, false).unwrap());
    // (every session of a project: the desk's own answer; the one that is its own matter: on the desk only)
    for k in [&a, &c, &d] {
        assert_eq!(of[k]["id"], g.of[k], "{k}");
    }
    assert_eq!(of[&a]["title"], "app");
    assert_eq!(of[&d]["id"], json!(h.mid("lib")));
    assert!(g.of.contains_key(&b) && !of.contains_key(&b));
    // (and no project to put another session on, by the person's word or as what one is opened for)
    let own = g.of[&b].as_str().unwrap().to_string();
    assert_eq!(h.m.of_kept(&b).unwrap(), own);
    assert!(!h.m.place(&a, &own, "said", None).unwrap());
    assert!(!h.m.place(&c, &own, "start", None).unwrap());
    assert_eq!(h.m.of_sessions().unwrap()[&a]["id"], json!(h.mid("app")));
    // (a matter merged into another: the one it is in, for the list as for the desk)
    assert!(
        h.m.set(&h.mid("lib"), None, None, Some(&h.mid("app")), None)
            .unwrap()
    );
    assert_eq!(h.m.of_sessions().unwrap()[&d]["id"], json!(h.mid("app")));
    // (a session dropped from the record leaves no placing)
    assert!(h.m.place(&c, &h.mid("lib"), "said", None).unwrap());
    h.book.set(&c, &json!({"archived": now()})).unwrap();
    Book::drop(&h.book, &c).unwrap();
    h.index();
    let left = h
        .book
        .read(|c_| sturnus_store::py::dicts(c_, "SELECT kept FROM placed", []))
        .unwrap();
    assert!(left.is_empty(), "{left:?}");
}

// ---------- Desk ----------

struct Desk {
    h: Home,
    now: f64,
    a: String,
    b: String,
}

impl Desk {
    fn new() -> Desk {
        let h = Home::two();
        let now = now();
        let a = h.session("the app, at work", None, now - 3000.0);
        h.say(&a, "user", "ship the parser", json!(now - 600.0));
        h.say(
            &a,
            "tool",
            &format!("Edit({}/parser.py)", h.repo("app")),
            json!(now - 590.0),
        );
        h.say(&a, "assistant", "shipped", json!(now - 580.0));
        h.say(&a, "user", "and the docs", json!(now - 300.0));
        let b = h.session("the library", None, now - 9.0 * 86400.0);
        h.say(&b, "user", "tidy the library", json!(now - 9.0 * 86400.0));
        h.say(
            &b,
            "tool",
            &format!("Edit({}/util.py)", h.repo("lib")),
            json!(now - 9.0 * 86400.0 + 5.0),
        );
        h.say(&b, "assistant", "tidied", json!(now - 9.0 * 86400.0 + 9.0));
        Desk { h, now, a, b }
    }

    fn cards(&self, live: Value, tasks: &[Value]) -> Vec<Value> {
        self.h.desk(live, tasks, self.now)["cards"]
            .as_array()
            .unwrap()
            .clone()
    }

    fn titles(&self) -> Vec<String> {
        texts(&self.cards(json!({}), &[]), "title")
    }
}

fn by_title(cards: &[Value]) -> HashMap<String, Value> {
    cards
        .iter()
        .map(|c| (c["title"].as_str().unwrap().to_string(), c.clone()))
        .collect()
}

#[test]
fn desk_every_matter_at_its_place_with_how_it_stands() {
    let _s = serial();
    let d = Desk::new();
    let (h, now) = (&d.h, d.now);
    let live = json!({d.a.clone(): {"st": "working", "line": "writing the docs", "at": now - 5.0}, d.b.clone(): {"st": "stopped", "at": now - 9.0 * 86400.0}});
    let cards = d.cards(live, &[]);
    let c = by_title(&cards);
    assert_eq!(texts(&cards, "title"), vec!["lib", "app"]); // (in the order they began; it does not change with what moves)
    same(
        pick(
            &json!([c["app"]]),
            &["st", "active", "text", "words", "space"],
        )[0]
        .clone(),
        json!(["go", true, "writing the docs", 2, h.space]),
    );
    same(
        pick(&json!([c["lib"]]), &["st", "active"])[0].clone(),
        json!(["idle", false]),
    ); // (nothing for more than a week: folded away)
    for (st, want) in [("prompt", "you"), ("unseen", "done"), ("idle", "idle")] {
        assert_eq!(
            by_title(&d.cards(json!({d.a.clone(): {"st": st, "at": now}}), &[]))["app"]["st"],
            json!(want)
        );
    }
    let desk = h.desk(
        json!({d.b.clone(): {"st": "prompt", "ask": "Bash: rm -rf build", "at": now}, d.a.clone(): {"st": "unseen", "replied": now - 60.0, "line": "docs done"}}),
        &[],
        now,
    );
    same(
        pick(&desk["asks"], &["title", "ask", "matter"]),
        json!([["the library", "Bash: rm -rf build", h.mid("lib")]]),
    );
    same(
        pick(&desk["fresh"], &["title", "line"]),
        json!([["the app, at work", "docs done"]]),
    );
    assert!((desk["spoke"].as_f64().unwrap() - (now - 300.0)).abs() <= 1.0);
}

#[test]
fn desk_today_s_words_each_with_what_became_of_it() {
    let _s = serial();
    let d = Desk::new();
    let (h, now) = (&d.h, d.now);
    let desk = h.desk(json!({d.a.clone(): {"st": "working", "at": now}}), &[], now);
    same(
        pick(&desk["today"], &["text", "st", "how", "steps"]),
        json!([
            ["and the docs", "go", "carry", 0],
            ["ship the parser", "done", "steps", 1]
        ]),
    );
    assert_eq!(desk["today"][0]["session"], json!("the app, at work"));
    let desk = h.desk(json!({d.a.clone(): {"st": "stopped"}}), &[], now);
    assert_eq!(desk["today"][0]["st"], json!("none")); // (nothing came, and nothing is working on it)
    h.say(&d.a, "user", "also the changelog", json!(now - 200.0));
    h.say(&d.a, "assistant", "both done", json!(now - 100.0));
    let desk = h.desk(json!({}), &[], now);
    same(
        pick(&desk["today"], &["st"]),
        json!(["done", "with", "done"]),
    ); // (said before an answer came: taken with the next)
}

#[test]
fn desk_work_that_began_and_was_broken_off_is_not_done() {
    let _s = serial();
    let d = Desk::new();
    let (h, now) = (&d.h, d.now);
    let k = h.session("broken off", None, now - 500.0);
    h.say(&k, "user", "read the file and tell me", json!(now - 400.0));
    h.say(&k, "assistant", "I will read it first", json!(now - 399.0));
    h.say(
        &k,
        "tool",
        &format!("Read({}/a.py)", h.repo("app")),
        json!(now - 398.0),
    ); // (and then it was stopped: no answer ended the turn)
    let today = |live: Value| -> HashMap<String, Value> {
        h.desk(live, &[], now)["today"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| (w["text"].as_str().unwrap().to_string(), w["st"].clone()))
            .collect()
    };
    let st = |live: Value| today(live)["read the file and tell me"].clone();
    assert_eq!(
        (
            st(json!({k.clone(): {"st": "working"}})),
            st(json!({k.clone(): {"st": "stopped"}}))
        ),
        (json!("go"), json!("cut"))
    );
    h.say(&k, "user", "never mind", json!(now - 300.0));
    h.say(&k, "assistant", "all right", json!(now - 299.0));
    let t = today(json!({}));
    // (work was under way on it when the next word came: the record does not say whether that stopped it)
    assert_eq!(
        (
            t["read the file and tell me"].clone(),
            t["never mind"].clone()
        ),
        (json!("on"), json!("done"))
    );
}

#[test]
fn desk_a_day_begins_at_four_by_the_clock_on_the_wall_also_when_the_clocks_change() {
    let _s = serial();
    let was = std::env::var("TZ").ok();
    let tz = |v: Option<&str>| {
        // SAFETY: the tests run one at a time (SERIAL); nothing else of the process reads the environment meanwhile.
        unsafe {
            match v {
                Some(v) => std::env::set_var("TZ", v),
                None => std::env::remove_var("TZ"),
            }
            tzset();
        }
    };
    tz(Some("America/Los_Angeles"));
    let at = |y, m, d, hh, mm| mktime(y, m, d, hh, mm, 0).unwrap();
    let got = [
        (
            sturnus_matters::day_start(at(2026, 3, 8, 4, 30)),
            at(2026, 3, 8, 4, 0),
        ), // (the clocks went forward that night)
        (
            sturnus_matters::day_start(at(2026, 3, 8, 1, 30)),
            at(2026, 3, 7, 4, 0),
        ),
        (
            sturnus_matters::day_start(at(2026, 11, 1, 3, 30)),
            at(2026, 10, 31, 4, 0),
        ), // (… and back that night)
        (
            sturnus_matters::day_start(at(2026, 11, 1, 4, 0)),
            at(2026, 11, 1, 4, 0),
        ),
        (
            sturnus_matters::day_start(at(2026, 6, 15, 23, 59)),
            at(2026, 6, 15, 4, 0),
        ),
    ];
    tz(was.as_deref());
    for (a, b) in got {
        assert_eq!(a, b);
    }
}

#[test]
fn desk_what_was_decided_without_the_person_since_yesterday() {
    let _s = serial();
    let d = Desk::new();
    let (h, now) = (&d.h, d.now);
    let scope = (h.m.key_of)(&h.repo("app"));
    let tasks = vec![
        json!({"id": "t-1", "scope": scope, "title": "Parser", "status": "doing", "sessions": [],
               "decisions": [{"what": "keep the old flag", "by": "agent", "at": now - 3600.0, "topic": "flags"}, {"what": "ship on friday", "by": "user", "at": now - 3000.0},
                             {"what": "an old one", "by": "agent", "at": now - 3.0 * 86400.0}]}),
        json!({"id": "t-2", "scope": "w-elsewhere", "title": "Other", "status": "todo", "sessions": [], "decisions": [{"what": "use tabs", "by": "agent", "at": now - 60.0}]}),
    ];
    let desk = h.desk(json!({}), &tasks, now);
    same(
        pick(&desk["decided"], &["what", "matter", "in"]),
        json!([
            ["use tabs", "", "Other"],
            ["keep the old flag", h.mid("app"), "Parser"]
        ]),
    );
}

#[test]
fn desk_an_idea_thrown_in_is_kept_with_the_matter_it_names() {
    let _s = serial();
    let d = Desk::new();
    let (h, now) = (&d.h, d.now);
    h.index();
    assert_eq!(
        h.m.named("could APP get a dark mode?", None).unwrap(),
        Some(h.mid("app"))
    );
    assert_eq!(h.m.named("move it from app to lib", None).unwrap(), None); // (two named: none)
    assert_eq!(h.m.named("an application of it", None).unwrap(), None); // (inside another word: not named)
    let i =
        h.m.idea_add("a home page of everything said", "", "", Some(now - 50.0))
            .unwrap()
            .unwrap();
    let j =
        h.m.idea_add("app: dark mode", &h.mid("app"), "named", Some(now - 40.0))
            .unwrap()
            .unwrap();
    assert_eq!(h.m.idea_add("  ", "", "", None).unwrap(), None);
    let long =
        h.m.idea_add(&"x".repeat(IDEA_MAX), "", "", Some(now - 90.0))
            .unwrap()
            .unwrap(); // (as long as one may be: kept whole)
    let ideas = h.m.ideas(Some("open"), 200).unwrap();
    assert_eq!(
        ideas.iter().find(|x| x["id"] == json!(long)).unwrap()["text"]
            .as_str()
            .unwrap()
            .len(),
        IDEA_MAX
    );
    let e =
        h.m.idea_add(&"x".repeat(IDEA_MAX + 1), "", "", None)
            .unwrap_err(); // (longer: refused whole, never cut)
    assert_eq!(e.downcast_ref::<TooLong>(), Some(&TooLong));
    assert!(h.m.idea_set(&long, Some("dropped"), None, None).unwrap());
    let desk = h.desk(json!({}), &[], now);
    let today = desk["today"].as_array().unwrap();
    same(
        pick(&json!(today[..2]), &["idea", "st", "matter"]),
        json!([[j, "idea", h.mid("app")], [i, "idea", ""]]),
    );
    assert_eq!(desk["ideas"], json!(2));
    assert!(
        h.m.idea_set(&i, Some("used"), None, Some("became the desk"))
            .unwrap()
    );
    same(
        pick(
            &json!(h.m.ideas(Some("used"), 200).unwrap()),
            &["id", "used"],
        ),
        json!([[i, "became the desk"]]),
    );
    assert_eq!(texts(&h.m.ideas(Some("open"), 200).unwrap(), "id"), vec![j]);
    assert!(!h.m.idea_set("i-none", Some("dropped"), None, None).unwrap());
}

#[test]
fn desk_renaming_putting_away_merging_and_moving() {
    let _s = serial();
    let d = Desk::new();
    let (h, now) = (&d.h, d.now);
    h.index();
    let (app, lib) = (h.mid("app"), h.mid("lib"));
    let set =
        |mid: &str,
         title: Option<&str>,
         hidden: Option<bool>,
         into: Option<&str>,
         before: Option<&str>| h.m.set(mid, title, hidden, into, before).unwrap();
    assert!(set(&app, Some("The App"), None, None, None));
    assert!(set(&lib, None, None, Some(&app), None));
    assert!(!set(&app, None, None, Some(&lib), None)); // (not round in a ring)
    assert!(!set(&app, None, None, Some(&app), None)); // (nor into itself)
    assert!(!set(
        &app,
        Some("Another name"),
        Some(true),
        Some("m-none"),
        None
    )); // (asked three things, one of them not possible: none is done)
    same(
        pick(&json!(d.cards(json!({}), &[])), &["title", "words"]),
        json!([["The App", 3]]),
    );
    let third = h.m.add("Third", None).unwrap().unwrap();
    assert!(set(&third, None, None, Some(&lib), None)); // (third → lib → app)
    assert!(!set(&app, None, None, Some(&third), None)); // (… so app into third would close the ring, two steps round)
    assert!(!set(&lib, None, None, Some(&lib), None)); // (one already merged away, into itself)
    assert!(set(&third, None, Some(true), None, None));
    assert!(set(&third, None, None, Some(""), None));
    // (the library's words and session are the app's now)
    same(
        pick(
            &json!(d.cards(json!({}), &[])),
            &["title", "words", "sessions"],
        ),
        json!([["The App", 3, 2]]),
    );
    assert_eq!(
        texts(
            h.view(&app, json!({}), &[], None).unwrap()["merged"]
                .as_array()
                .unwrap(),
            "title"
        ),
        vec!["lib"]
    );
    assert_eq!(
        h.view(&lib, json!({}), &[], None).unwrap()["id"],
        json!(app)
    ); // (its old address leads to where it went)
    assert!(set(&lib, None, None, Some(""), None));
    assert_eq!(d.titles(), vec!["lib", "The App"]);
    assert!(set(&app, None, None, None, Some(&lib)));
    assert_eq!(d.titles(), vec!["The App", "lib"]);
    assert!(set(&lib, None, None, None, Some(&app)));
    assert_eq!(d.titles(), vec!["lib", "The App"]);
    assert!(set(&lib, None, Some(true), None, None));
    assert_eq!(d.titles(), vec!["The App"]);
    let own = h.m.add("Moving house", None).unwrap().unwrap();
    assert_ne!(
        h.m.add("Another, made in the same moment", Some(1.0))
            .unwrap(),
        h.m.add("And a third", Some(1.0)).unwrap()
    );
    for x in h.rows().values() {
        if x["kind"] == "hand" && x["id"] != json!(own) {
            set(x["id"].as_str().unwrap(), None, Some(true), None, None);
        }
    }
    let last = d.cards(json!({}), &[]).last().unwrap().clone();
    same(
        json!([last["title"], last["kind"], last["active"]]),
        json!(["Moving house", "hand", true]),
    );
    assert_eq!(h.m.add(" ", None).unwrap(), None);
    assert!(!set("m-none", Some("x"), None, None, None));
    assert!(own.starts_with("m-"));
    let _ = now;
}

// ---------- Way ----------

struct Way {
    h: Home,
    app: String,
    now: f64,
    k: String,
    tasks: Vec<Value>,
}

/// `{**a, **b}`: B's fields over A's, those A has in their places.
fn merged(a: &Value, b: Value) -> Value {
    let mut o = a.as_object().unwrap().clone();
    for (k, v) in b.as_object().unwrap() {
        o.insert(k.clone(), v.clone());
    }
    Value::Object(o)
}

impl Way {
    fn new() -> Way {
        let h = Home::new(&["app"]);
        let (app, now) = (h.repo("app"), now());
        t_date(Some(format!("{} +0000", now as i64 - 5 * 86400)));
        git(&app, &["tag", "-a", "v1.0", "-m", "Release 1.0"]);
        t_date(Some(format!("{} +0000", now as i64 - 86400)));
        for i in [7, 8] {
            std::fs::write(format!("{app}/f{i}.txt"), "x").unwrap();
            git(&app, &["add", "-A"]);
            git(
                &app,
                &["commit", "-q", "-m", &format!("after the release {i}")],
            );
        }
        t_date(None);
        let k = h.session("the app", None, now - 6.0 * 86400.0);
        h.say(&k, "user", "make the reports", json!(now - 2.0 * 86400.0));
        h.say(
            &k,
            "tool",
            &format!("Edit({app}/reports.py)"),
            json!(now - 2.0 * 86400.0 + 5.0),
        );
        h.say(&k, "assistant", "made", json!(now - 2.0 * 86400.0 + 9.0));
        h.book
            .tx(|c| Ok(c.execute("UPDATE kept SET name = 'app-1' WHERE id = ?", [&k])?))
            .unwrap();
        let scope = (h.m.key_of)(&app);
        let t = |i: &str, status: &str, f: Value| {
            merged(
                &json!({"id": i, "scope": scope, "title": i, "status": status, "now": "", "next": "", "decisions": [], "results": [], "sessions": [], "at": now, "made": now - 3.0 * 86400.0}),
                f,
            )
        };
        let tasks = vec![
            t("later", "backlog", json!({})),
            t("queued", "todo", json!({})),
            t("asked", "waiting", json!({"next": "which colour"})),
            t("at work", "doing", json!({})),
            t(
                "reports",
                "done",
                json!({"closed": now - 86400.0, "results": ["reports.py"], "sessions": [{"name": "app-1"}],
                       "decisions": [{"what": "a day begins at four", "by": "user", "at": now - 2.0 * 86400.0, "topic": "days"}, {"what": "sixty a day at most", "by": "agent", "at": now - 86400.0}]}),
            ),
            t("first cut", "done", json!({"closed": now - 6.0 * 86400.0})),
            t("given up", "dropped", json!({})),
            merged(
                &t("elsewhere", "doing", json!({})),
                json!({"scope": "p-other"}),
            ),
        ];
        Way {
            h,
            app,
            now,
            k,
            tasks,
        }
    }

    fn mid(&self) -> String {
        self.h.mid("app")
    }

    fn by(parts: &[Value]) -> HashMap<String, String> {
        parts
            .iter()
            .map(|p| {
                let t = p["title"].as_str().unwrap_or("");
                (
                    if t.is_empty() {
                        p["kind"].as_str().unwrap().to_string()
                    } else {
                        t.to_string()
                    },
                    p["stage"].as_str().unwrap().to_string(),
                )
            })
            .collect()
    }

    fn row(&self) -> Value {
        self.h.rows()[&self.mid()].clone()
    }

    fn synced_at(&self, at: f64) {
        assert!(self.h.m.synced(&self.mid(), &json!(at), Some(at)).unwrap());
    }

    /// The matter, its tasks (with a part done long ago beside them), its session at rest, and a moment after now
    /// (the repository's first commit was made within this very second).
    fn sync_set(&self) -> (String, Vec<Value>, Value, f64) {
        self.h.index();
        let older = merged(
            &self.tasks[4],
            json!({"id": "older", "title": "older", "closed": self.now - 9.0 * 86400.0, "at": self.now - 9.0 * 86400.0, "decisions": []}),
        );
        let mut tasks = self.tasks.clone();
        tasks.push(older);
        (
            self.mid(),
            tasks,
            json!({self.k.clone(): {"st": "idle", "at": self.now}}),
            self.now + 2.0,
        )
    }

    fn sync(&self, mid: &str, live: &Value, tasks: &[Value], now: f64) -> Value {
        self.h
            .m
            .sync(mid, live, tasks, Some(now), &json!(""))
            .unwrap()
            .unwrap()
    }

    fn check(
        &self,
        cid: &Value,
        answers: Value,
        live: &Value,
        tasks: &[Value],
        now: f64,
    ) -> Option<Value> {
        self.h
            .m
            .check(&self.mid(), cid, &answers, live, tasks, Some(now))
            .unwrap()
    }
}

fn kinds(v: &Value) -> Vec<String> {
    texts(v["checks"].as_array().unwrap(), "kind")
}

fn of_kind<'a>(v: &'a Value, kind: &str) -> &'a Value {
    v["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["kind"] == kind)
        .unwrap()
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

#[test]
fn way_the_parts_stand_in_five_stages_by_counting() {
    let _s = serial();
    let w = Way::new();
    let h = &w.h;
    h.index();
    let m = w.row();
    let (parts, _) = h.m.parts(&m, &w.tasks, Some(w.now), false);
    let want: HashMap<String, String> = [
        ("later", "idea"),
        ("queued", "wait"),
        ("asked", "wait"),
        ("at work", "doing"),
        ("reports", "done"),
        ("first cut", "out"),
        ("v1.0", "out"),
        ("ahead", "done"),
    ]
    .iter()
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .collect();
    assert_eq!(Way::by(&parts), want);
    let ahead = parts.iter().find(|p| p["kind"] == "ahead").unwrap();
    same(
        json!([ahead["n"], ahead["since"], ahead["now"]]),
        json!([2, "v1.0", "after the release 8"]),
    );
    let card = h.desk(json!({}), &w.tasks, w.now)["cards"][0].clone();
    same(
        json!([card["bar"], card["ships"], card["ahead"]]),
        json!([
            [
                ["idea", 1],
                ["wait", 2],
                ["doing", 1],
                ["done", 2],
                ["out", 1]
            ],
            true,
            2
        ]),
    );
    git(&w.app, &["tag", "-a", "v1.1", "-m", "Release 1.1"]); // (released: what was done went out with it, the task closed before or after)
    h.m.repo.cache.lock().unwrap().clear();
    let mut tasks = w.tasks.clone();
    tasks.push(merged(
        &w.tasks[4],
        json!({"id": "closed after", "title": "closed after", "closed": w.now + 60.0}),
    ));
    let (parts, repo) = h.m.parts(&m, &tasks, Some(w.now + 120.0), false);
    let by = Way::by(&parts);
    assert_eq!(
        (
            by["reports"].as_str(),
            by["closed after"].as_str(),
            by["v1.1"].as_str(),
            by.contains_key("ahead")
        ),
        ("out", "out", "out", false)
    );
    assert_eq!(repo.unwrap()["ahead"], json!([]));
    let bare = Home::new(&["plain"]); // (a repository that never had a release: what is done is only done)
    let s = bare.session("", None, 1000.0);
    bare.say(
        &s,
        "user",
        &format!("look at {}/x", bare.repo("plain")),
        json!(w.now),
    );
    bare.index();
    let task = json!({"id": "x", "scope": (bare.m.key_of)(&bare.repo("plain")), "title": "x", "status": "done", "closed": w.now});
    let (parts, _) = bare.m.parts(
        &bare.rows()[&bare.mid("plain")],
        &[task],
        Some(w.now),
        false,
    );
    same(
        pick(&json!(parts), &["title", "stage"]),
        json!([["x", "done"]]),
    );
}

#[test]
fn way_a_matter_opened_and_its_threads_pulled() {
    let _s = serial();
    let w = Way::new();
    let (h, app, now) = (&w.h, w.mid(), w.now);
    let v = h
        .view(
            &app,
            json!({w.k.clone(): {"st": "idle", "at": now}}),
            &w.tasks,
            Some(now),
        )
        .unwrap();
    same(
        json!([
            v["title"],
            v["folder"],
            v["st"],
            v["words"],
            v["ships"],
            v["since_tag"],
            pick(&v["ahead"], &["text"])
        ]),
        json!([
            "app",
            w.app,
            "idle",
            1,
            true,
            "v1.0",
            ["after the release 8", "after the release 7"]
        ]),
    );
    same(
        pick(&v["settled"], &["what", "by", "in"]),
        json!([
            ["sixty a day at most", "agent", "reports"],
            ["a day begins at four", "you", "reports"]
        ]),
    );
    assert_eq!(
        sorted(texts(v["open"].as_array().unwrap(), "title")),
        vec!["asked", "at work", "queued"]
    );
    same(
        pick(&v["sessions"], &["title", "st"]),
        json!([["the app", "idle"]]),
    );
    let word = &v["said"][0];
    let (kid, seg, n) = (
        word["kept"].as_str().unwrap(),
        word["seg"].as_i64().unwrap(),
        word["n"].as_i64().unwrap(),
    );
    let t = h.m.turn(kid, seg, n, 400).unwrap().unwrap(); // (a word pulled: its turn as it is in the record)
    same(
        json!([
            t["text"],
            pick(&t["items"], &["who", "text"]),
            t["went"]["how"]
        ]),
        json!([
            "make the reports",
            [
                ["tool", format!("Edit({}/reports.py)", w.app)],
                ["assistant", "made"]
            ],
            "steps"
        ]),
    );
    assert_eq!(h.m.turn(kid, seg, n + 1, 400).unwrap(), None); // (a step is no word)
    let p =
        h.m.part(&app, "t:reports", &w.tasks, Some(now))
            .unwrap()
            .unwrap(); // (a task pulled: the words that led to it, what was made, who did it)
    same(
        json!([
            pick(&p["said"], &["text"]),
            p["results"],
            pick(&p["sessions"], &["title"]),
            p["decisions"].as_array().unwrap().len()
        ]),
        json!([["make the reports"], ["reports.py"], ["the app"], 2]),
    );
    let p =
        h.m.part(&app, "a:v1.0", &w.tasks, Some(now))
            .unwrap()
            .unwrap();
    same(
        pick(&p["commits"], &["text"]),
        json!(["after the release 8", "after the release 7"]),
    );
    let p =
        h.m.part(&app, "g:v1.0", &w.tasks, Some(now))
            .unwrap()
            .unwrap();
    same(pick(&p["commits"], &["text"]), json!(["change 0"]));
    assert_eq!(h.m.part(&app, "g:v9", &w.tasks, Some(now)).unwrap(), None);
    assert_eq!(h.m.part(&app, "t:none", &w.tasks, Some(now)).unwrap(), None);
    let (id, short) = (
        p["commits"][0]["id"].as_str().unwrap(),
        p["commits"][0]["h"].as_str().unwrap(),
    );
    let c = h.m.commit(&app, id).unwrap().unwrap(); // (a commit pulled, by its whole hash: what it changed)
    same(
        json!([c["text"], c["h"], pick(&c["files"], &["path", "add"])]),
        json!(["change 0", short, [["f0.txt", 1]]]),
    );
    git(&w.app, &["tag", short, "HEAD"]); // (a tag named like that commit's short hash, on another commit)
    assert_eq!(h.m.commit(&app, short).unwrap(), None); // (… which is why a short hash is no name for a commit)
    assert_eq!(
        h.m.commit(&app, id).unwrap().unwrap()["text"],
        json!("change 0")
    );
    git(&w.app, &["tag", "-d", short]);
    assert_eq!(h.m.commit(&app, "--all").unwrap(), None);
    assert_eq!(h.m.commit(&app, "deadbeef00").unwrap(), None);
    assert_eq!(h.m.commit(&app, "main").unwrap(), None); // (a commit is named by its hash: not a branch,
    assert_eq!(h.m.commit(&app, &format!("{id}..main")).unwrap(), None); // … and not a span of them)
    assert_eq!(h.view("m-none", json!({}), &[], None), None);
}

/// What the tasks' record calls the project in the folder P while that is no repository.
fn plain_scope(p: &str) -> String {
    let hex = |b: &[u8]| b.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let real = std::fs::canonicalize(p).unwrap();
    let sum = <sha1::Sha1 as sha1::Digest>::digest(real.to_str().unwrap().as_bytes());
    format!("d-{}", &hex(&sum)[..12])
}

/// A task under way, noted for SCOPE, with one decision of its own.
fn noted_task(id: &str, scope: &str, at: f64) -> Value {
    json!({"id": id, "scope": scope, "title": id, "status": "doing", "now": "", "next": "", "results": [], "sessions": [], "at": at, "made": at,
           "decisions": [{"what": format!("decided in {id}"), "by": "agent", "at": at}]})
}

/// A session at work in each of FOLDERS.
fn at_work(h: &Home, folders: &[&str], now: f64) {
    for (i, f) in folders.iter().enumerate() {
        let at = now - 900.0 + i as f64;
        let k = h.session(&format!("session {i}"), Some(f), at);
        h.say(&k, "user", "go on", json!(at));
        h.say(&k, "tool", &format!("Edit({f}/one.md)"), json!(at + 1.0));
    }
    h.index();
}

/// What agents noted is the project's, whatever its folder is: one without a repository, one that got its repository
/// after the first notes, and one that was made one with another. Each decision keeps its name as others come, the same
/// on the desk and on the project's page.
#[test]
fn way_what_was_noted_for_a_folder_is_its_project_s() {
    let _s = serial();
    let h = Home::two();
    let now = now();
    let atlas = format!("{}/atlas", h.ws);
    write(&format!("{atlas}/one.md"), "one");
    let (app, lib) = (h.repo("app"), h.repo("lib"));
    at_work(&h, &[&app, &lib, &atlas], now);
    let mut tasks = vec![
        noted_task("of the app", &(h.m.key_of)(&app), now - 500.0),
        noted_task("before its git", &plain_scope(&app), now - 400.0),
        noted_task("of the lib", &(h.m.key_of)(&lib), now - 300.0),
        noted_task("of the atlas", &plain_scope(&atlas), now - 200.0),
        noted_task("of no one here", "p-0123456789ab", now - 100.0),
    ];
    let mids = [h.mid("app"), h.mid("lib"), Matters::mid("repo", &atlas)];
    let noted = |mid: &str, tasks: &[Value]| {
        let v = h.view(mid, json!({}), tasks, Some(now)).unwrap();
        (
            sorted(texts(v["open"].as_array().unwrap(), "title")),
            texts(v["settled"].as_array().unwrap(), "what"),
        )
    };
    let own = |open: &[&str]| {
        let all = |f: &dyn Fn(&&str) -> String| open.iter().map(f).collect::<Vec<_>>();
        (all(&|x| x.to_string()), all(&|x| format!("decided in {x}")))
    };
    assert_eq!(
        noted(&mids[0], &tasks),
        own(&["before its git", "of the app"])
    );
    assert_eq!(noted(&mids[1], &tasks), own(&["of the lib"]));
    assert_eq!(noted(&mids[2], &tasks), own(&["of the atlas"]));
    // (which project each decision was for, on the desk: none said for one of a project that is not known here)
    let of = |tasks: &[Value]| {
        let desk = h.desk(json!({}), tasks, now);
        let rows = desk["decided"].as_array().unwrap().clone();
        let name = |d: &Value, k: &str| d[k].as_str().unwrap().to_string();
        rows.iter()
            .map(|d| (name(d, "what"), (name(d, "id"), name(d, "matter"))))
            .collect::<HashMap<_, _>>()
    };
    let was = of(&tasks);
    for (what, mid) in [
        ("of the app", mids[0].as_str()),
        ("before its git", mids[0].as_str()),
        ("of the lib", mids[1].as_str()),
        ("of the atlas", mids[2].as_str()),
        ("of no one here", ""),
    ] {
        assert_eq!(was[&format!("decided in {what}")].1, mid, "{what}");
    }
    // (the library made one with the app: what was noted for it is the app's; and others decided since)
    assert!(h.m.set(&mids[1], None, None, Some(&mids[0]), None).unwrap());
    tasks[0]["decisions"].as_array_mut().unwrap().insert(
        0,
        json!({"what": "decided since", "by": "agent", "at": now - 10.0}),
    );
    let all = ["before its git", "of the app", "of the lib"];
    let v = h.view(&mids[0], json!({}), &tasks, Some(now)).unwrap();
    assert_eq!(sorted(texts(v["open"].as_array().unwrap(), "title")), all);
    let is = of(&tasks);
    assert_eq!(is["decided in of the lib"].1, mids[0]);
    let settled = v["settled"].as_array().unwrap();
    assert_eq!(settled.len(), 4);
    for d in settled {
        let (what, id) = (d["what"].as_str().unwrap(), d["id"].as_str().unwrap());
        assert_eq!(is[what].0, id, "{what}");
        assert!(what == "decided since" || was[what].0 == id, "{what}");
    }
    assert_eq!(
        settled
            .iter()
            .map(|d| &d["id"])
            .collect::<HashSet<_>>()
            .len(),
        4
    );
}

/// Whose the open tasks and the decisions of the project MID are, by its page, by the desk and by a sync of it.
fn all_noted(h: &Home, mid: &str, tasks: &[Value], now: f64) -> Vec<String> {
    let list = |v: &Value, k: &str| sorted(texts(v.as_array().unwrap(), k));
    let v = h.view(mid, json!({}), tasks, Some(now)).unwrap();
    let open = list(&v["open"], "title");
    assert_eq!(list(&v["settled"], "task"), open, "settled, on the page");
    let desk = h.desk(json!({}), tasks, now);
    let mut told = desk["decided"].as_array().unwrap().clone();
    told.retain(|d| d["matter"] == v["id"]);
    assert_eq!(list(&json!(told), "task"), open, "settled, on the desk");
    let sync = (h.m.sync(mid, &json!({}), tasks, Some(now), &json!("")))
        .unwrap()
        .unwrap();
    assert_eq!(list(&sync["open"], "title"), open, "in a sync");
    open
}

/// A folder that had a project of its own and is by now a link to another one's: what was noted in it before is still
/// its own project's, and what is noted in the folder it leads to is that one's, whichever of the two comes first.
#[test]
fn way_a_folder_that_has_become_a_link_takes_nothing_from_the_one_it_leads_to() {
    let _s = serial();
    for (link, real) in [("app", "lib"), ("lib", "app")] {
        let h = Home::two();
        let now = now();
        let (from, to) = (h.repo(link), h.repo(real));
        at_work(&h, &[&from, &to], now);
        let tasks = vec![
            noted_task("before", &(h.m.key_of)(&from), now - 40.0),
            noted_task("before its git", &plain_scope(&from), now - 30.0),
            noted_task("there", &(h.m.key_of)(&to), now - 20.0),
            noted_task("there before its git", &plain_scope(&to), now - 10.0),
        ];
        let check = || {
            assert_eq!(
                all_noted(&h, &h.mid(link), &tasks, now),
                ["before", "before its git"],
                "{link}"
            );
            assert_eq!(
                all_noted(&h, &h.mid(real), &tasks, now),
                ["there", "there before its git"],
                "{real}"
            );
        };
        check();
        std::fs::rename(&from, format!("{from}-before")).unwrap();
        std::os::unix::fs::symlink(&to, &from).unwrap();
        assert_eq!((h.m.key_of)(&from), (h.m.key_of)(&to));
        check();
        // (made one, all of it is there; and each has its own again when they are taken apart)
        let into = |to: &str| h.m.set(&h.mid(link), None, None, Some(to), None).unwrap();
        assert!(into(&h.mid(real)));
        assert_eq!(all_noted(&h, &h.mid(real), &tasks, now).len(), 4);
        assert!(into(""));
        check();
    }
}

/// A folder renamed in the case of its letters only is the same project on a disk that ignores case: what was noted
/// before is its own still, as is what is noted since, by the name the folder has now.
#[test]
fn way_a_folder_renamed_in_the_case_of_its_letters_keeps_what_was_noted() {
    let _s = serial();
    if !cfg!(target_os = "macos") {
        return;
    }
    let h = Home::two();
    let now = now();
    let app = h.repo("app");
    at_work(&h, &[&app], now);
    let mut tasks = vec![
        noted_task("before", &(h.m.key_of)(&app), now - 40.0),
        noted_task("before its git", &plain_scope(&app), now - 30.0),
    ];
    let renamed = app.replace("/app", "/App");
    std::fs::rename(&app, &renamed).unwrap();
    let since = (h.m.key_of)(&renamed);
    assert_ne!(tasks[0]["scope"], json!(since));
    h.index(); // (which folders are known is read at each pass, of what the one before wrote)
    let known = h.m.scopes_known(&renamed);
    assert!(tasks.iter().all(|t| known.iter().any(|k| t["scope"] == *k)));
    tasks.push(noted_task("since", &since, now - 20.0));
    assert_eq!(
        all_noted(&h, &h.mid("app"), &tasks, now),
        ["before", "before its git", "since"]
    );
}

/// What is done is out by the releases of the repository it was noted for: one that never released anything has nothing
/// out by being made one with another that has, whichever of the two the other became.
#[test]
fn way_what_is_done_is_out_by_the_releases_of_its_own_repository() {
    let _s = serial();
    let now = now();
    for into in ["app", "lib"] {
        let h = Home::two();
        let (app, lib) = (h.repo("app"), h.repo("lib"));
        at_work(&h, &[&app, &lib], now);
        git(&app, &["tag", "v1.0"]);
        let done = |id: &str, folder: &str| {
            merged(
                &noted_task(id, &(h.m.key_of)(folder), now - 60.0),
                json!({"status": "done", "closed": now - 60.0}),
            )
        };
        let tasks = [done("of the app", &app), done("of the lib", &lib)];
        let stage = |mid: &str| {
            let v = h.view(mid, json!({}), &tasks, Some(now)).unwrap();
            let mut ps = v["parts"].as_array().unwrap().clone();
            ps.retain(|p| p["kind"] == "task");
            let stages = Way::by(&ps);
            let out = json!(stages.values().any(|x| x == "out"));
            assert_eq!(v["ships"], out, "what is out is said to be: {stages:?}");
            // (as many of each on the desk's card, which has the release beside them where there is one)
            let desk = h.desk(json!({}), &tasks, now);
            let cards = desk["cards"].as_array().unwrap();
            let card = cards.iter().find(|c| c["id"] == v["id"]).unwrap();
            assert_eq!(card["ships"], out);
            for (st, n) in card["bar"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| (&x[0], &x[1]))
            {
                let here = stages.values().filter(|x| *st == json!(x)).count();
                assert_eq!(n, &json!(here), "{st} of {stages:?}");
            }
            stages
        };
        let all = |of: &[(&str, &str)]| {
            (of.iter().map(|(a, b)| (a.to_string(), b.to_string()))).collect::<HashMap<_, _>>()
        };
        let (a, l) = (("of the app", "out"), ("of the lib", "done"));
        assert_eq!(stage(&h.mid("app")), all(&[a]));
        assert_eq!(stage(&h.mid("lib")), all(&[l]));
        let other = if into == "app" { "lib" } else { "app" };
        assert!(
            h.m.set(&h.mid(other), None, None, Some(&h.mid(into)), None)
                .unwrap()
        );
        assert_eq!(stage(&h.mid(into)), all(&[a, l]), "all in the {into}");
    }
}

/// What was finished in a folder that has become a link to another project's repository is not out by the releases of that
/// one, nor are those its own. One that was moved, with a link left in its place, is the same repository still.
#[test]
fn way_a_release_is_of_the_repository_the_work_was_done_in() {
    let _s = serial();
    let now = now();
    for moved in [false, true] {
        let h = Home::two();
        let (app, lib) = (h.repo("app"), h.repo("lib"));
        at_work(&h, &[app.as_str(), &lib][usize::from(moved)..], now);
        let scope = (h.m.key_of)(&lib);
        let to = if moved { format!("{lib}-new") } else { app };
        let aside = if moved {
            to.clone()
        } else {
            format!("{lib}-before")
        };
        std::fs::rename(&lib, aside).unwrap();
        std::os::unix::fs::symlink(&to, &lib).unwrap();
        at_work(&h, &[&to], now + 100.0);
        git(&to, &["tag", "v1.0"]);
        let tasks = [merged(
            &noted_task("of the lib", &scope, now - 60.0),
            json!({"status": "done", "closed": now - 60.0}),
        )];
        let v = h.view(&h.mid("lib"), json!({}), &tasks, Some(now)).unwrap();
        let parts = v["parts"].as_array().unwrap();
        let is = |kind: &str| (parts.iter().filter(|p| p["kind"] == kind)).collect::<Vec<_>>();
        let (stage, tags) = if moved { ("out", 1) } else { ("done", 0) };
        assert_eq!(is("task")[0]["stage"], stage, "moved: {moved}");
        assert_eq!((is("tag").len(), &v["ships"]), (tags, &json!(moved)));
    }
}

/// A question asked of one project has that one's tasks for it, and none where it has none: never another's.
#[test]
fn way_a_question_about_a_project_without_tasks_is_given_no_other_s() {
    let _s = serial();
    let (h, now) = (Home::two(), now());
    let (app, lib) = (h.repo("app"), h.repo("lib"));
    at_work(&h, &[&app, &lib], now);
    let hand = h.m.add("by hand", Some(now)).unwrap().unwrap();
    let tasks = [&app, &lib].map(|p| noted_task(p, &(h.m.key_of)(p), now - 30.0));
    let given = |mid: &str| {
        let (_, src) = h.m.material(&[], 2, mid, &tasks, Some(now), 14000).unwrap();
        src.iter().filter(|x| x["kind"] == "task").count()
    };
    let set = |into: &str| {
        h.m.set(&h.mid("app"), None, None, Some(into), None)
            .unwrap()
    };
    assert_eq!((given(""), given(&h.mid("lib")), given(&hand)), (2, 1, 0));
    assert!(set(&hand));
    assert_eq!((given(&hand), given(&h.mid("app"))), (1, 1));
    assert!(set(""));
    assert_eq!(given(&hand), 0);
}

/// A window in which nothing was said is in no list of sessions: not on its project's page either, and in no count.
#[test]
fn way_a_session_with_nothing_said_is_not_on_its_project_s_page() {
    let _s = serial();
    let w = Way::new();
    let blank = w.h.session("", Some(&w.app), w.now - 60.0);
    w.h.index();
    let live = |unsaid: bool| json!({w.k.clone(): {"st": "idle", "at": w.now}, blank.clone(): {"st": "working", "at": w.now, "unsaid": unsaid}});
    let on = |unsaid| {
        let v = w.h.view(&w.mid(), live(unsaid), &[], Some(w.now)).unwrap();
        let desk = w.h.desk(live(unsaid), &[], w.now);
        let card = desk["cards"][0].clone();
        let in_sync = (w.h.m._stand(&w.mid(), &live(unsaid), &[], w.now)).unwrap();
        (
            sorted(texts(v["sessions"].as_array().unwrap(), "kept")),
            pick(&json!([card]), &["sessions", "lead", "st"])[0].clone(),
            in_sync.unwrap().lv.len(),
        )
    };
    let (own, both) = (vec![w.k.clone()], vec![w.k.clone(), blank.clone()]);
    assert_eq!(on(true), (own, json!([1, w.k, "idle"]), 1));
    assert_eq!(on(false), (sorted(both), json!([2, blank, "go"]), 2));
}

#[test]
fn way_a_tag_named_like_an_option_is_never_handed_to_git() {
    let _s = serial();
    let w = Way::new();
    let (h, app, now) = (&w.h, w.mid(), w.now);
    let victim = format!("{}/Projects/victim.txt", h.home);
    write(&victim, "precious");
    let bad = format!("--output={victim}");
    git(&w.app, &["update-ref", &format!("refs/tags/{bad}"), "HEAD"]); // (a clone brings such a tag as it is)
    h.index();
    h.m.repo.cache.lock().unwrap().clear();
    let (_, repo) = h.m.parts(&w.row(), &w.tasks, Some(now), false);
    let repo = repo.unwrap();
    same(pick(&repo["tags"], &["name"]), json!(["v1.0"])); // (left out: it is no plain name)
    same(
        json!([repo["since"], repo["ahead"].as_array().unwrap().len()]),
        json!(["v1.0", 2]),
    );
    assert_eq!(
        h.m.part(&app, &format!("g:{bad}"), &w.tasks, Some(now))
            .unwrap(),
        None
    );
    let (prev, commits) = h.m.repo.release(&w.app, &bad); // (and even asked for by that name, git takes it for a name, not for an option)
    same(
        json!([prev, pick(&json!(commits), &["text"])]),
        json!(["v1.0", ["after the release 8", "after the release 7"]]),
    );
    assert_eq!(read(&victim), "precious");
    git(&w.app, &["update-ref", "-d", "refs/tags/v1.0"]);
    git(
        &w.app,
        &["update-ref", &format!("refs/tags/{bad}"), "HEAD~1"],
    );
    t_date(Some(format!("{} +0000", now as i64)));
    git(&w.app, &["tag", "-a", "v2.0", "-m", "Release 2.0"]); // (the release before this one is the one named like an option)
    t_date(None);
    h.m.repo.cache.lock().unwrap().clear();
    let p =
        h.m.part(&app, "g:v2.0", &w.tasks, Some(now))
            .unwrap()
            .unwrap();
    assert_eq!(
        texts(p["commits"].as_array().unwrap(), "text")[..1],
        ["after the release 8".to_string()]
    );
    assert_eq!(read(&victim), "precious");
}

#[test]
fn way_the_release_that_counts_is_the_one_the_main_branch_stands_on() {
    let _s = serial();
    let w = Way::new();
    let h = &w.h;
    git(&w.app, &["checkout", "-q", "-b", "side", "v1.0"]);
    std::fs::write(format!("{}/side.txt", w.app), "s").unwrap();
    git(&w.app, &["add", "-A"]);
    git(&w.app, &["commit", "-q", "-m", "on the side"]);
    t_date(Some(format!("{} +0000", w.now as i64 - 3600)));
    git(
        &w.app,
        &["tag", "-a", "v9-side", "-m", "a newer tag, not on main"],
    );
    t_date(None);
    git(&w.app, &["checkout", "-q", "main"]);
    h.index();
    let (parts, repo) = h.m.parts(&w.row(), &w.tasks, Some(w.now), false);
    let (by, repo) = (Way::by(&parts), repo.unwrap());
    same(
        json!([
            repo["since"],
            repo["tags"][0]["name"],
            by["reports"],
            by["first cut"],
            by["ahead"]
        ]),
        json!(["v1.0", "v9-side", "done", "out", "done"]),
    );
}

#[test]
fn way_tags_made_elsewhere_and_a_branch_of_a_tag_s_name_do_not_hide_the_release() {
    let _s = serial();
    let w = Way::new();
    let h = &w.h;
    git(&w.app, &["branch", "v1.0", "main"]); // (a branch called as the tag is: git then spells the tag's short name another way)
    git(&w.app, &["checkout", "-q", "-b", "side", "refs/tags/v1.0"]);
    for i in 0..7 {
        // (more tags than the page shows, all newer, none on the main branch)
        t_date(Some(format!("{} +0000", w.now as i64 - 3000 + i)));
        git(
            &w.app,
            &["commit", "-q", "--allow-empty", "-m", &format!("side {i}")],
        );
        git(
            &w.app,
            &[
                "tag",
                "-a",
                &format!("side-{i}"),
                "-m",
                &format!("side {i}"),
            ],
        );
    }
    t_date(None);
    git(&w.app, &["checkout", "-q", "main"]);
    h.index();
    let (parts, repo) = h.m.parts(&w.row(), &w.tasks, Some(w.now), false);
    let (by, repo) = (Way::by(&parts), repo.unwrap());
    let has = texts(repo["tags"].as_array().unwrap(), "name").contains(&"v1.0".to_string());
    same(
        json!([
            repo["since"],
            repo["ahead"].as_array().unwrap().len(),
            has,
            by["reports"],
            by["ahead"]
        ]),
        json!(["v1.0", 2, false, "done", "done"]),
    );
}

#[test]
fn way_a_task_s_sessions_are_those_whose_conversations_it_names() {
    let _s = serial();
    let w = Way::new();
    let (h, app, now) = (&w.h, w.mid(), w.now);
    let other = h.session("another session, with the old name", None, now - 100.0);
    h.say(
        &other,
        "user",
        "nothing to do with it",
        json!(now - 2.0 * 86400.0 + 60.0),
    );
    h.book
        .tx(|c| {
            c.execute("UPDATE kept SET name = 'app-1' WHERE id = ?", [&other])?;
            c.execute("UPDATE kept SET name = 'app-renamed' WHERE id = ?", [&w.k])?;
            c.execute("INSERT INTO segs (kept, n, kind, conv, path, began, how) VALUES (?, 1, 'claude', 'conv-1', '', ?, 'new')", rusqlite::params![w.k, now])?;
            Ok(())
        })
        .unwrap();
    let part = |sessions: Value| {
        h.m.part(
            &app,
            "t:reports",
            &[merged(&w.tasks[4], json!({"sessions": sessions}))],
            Some(now),
        )
        .unwrap()
        .unwrap()
    };
    let p = part(json!([{"name": "app-1", "sid": "claude:conv-1"}]));
    same(
        json!([
            pick(&p["sessions"], &["title"]),
            pick(&p["said"], &["text"])
        ]),
        json!([["the app"], ["make the reports"]]),
    );
    // (its conversation is not in the record: no session, rather than another's)
    assert_eq!(
        part(json!([{"name": "app-1", "sid": "claude:conv-gone"}]))["sessions"],
        json!([])
    );
    // (it knows no conversation: then by the name)
    same(
        pick(
            &part(json!([{"name": "app-renamed"}]))["sessions"],
            &["title"],
        ),
        json!(["the app"]),
    );
}

#[test]
fn way_a_sync_tells_what_happened_asks_a_few_things_and_tells_only_what_differs() {
    let _s = serial();
    let w = Way::new();
    let h = &w.h;
    let (app, tasks, live, now) = w.sync_set();
    let v = w.sync(&app, &live, &tasks, now);
    // (never gone through: the last seven days)
    same(
        json!([
            v["title"],
            v["last"],
            v["said_n"],
            pick(&v["commits"], &["text"]),
            v["commits_n"],
            v["ships"]
        ]),
        json!([
            "app",
            0,
            1,
            ["after the release 8", "after the release 7", "change 0"],
            3,
            true
        ]),
    );
    assert_eq!(
        sorted(texts(v["moved"].as_array().unwrap(), "title")),
        vec![
            "asked",
            "at work",
            "first cut",
            "later",
            "queued",
            "reports"
        ]
    );
    assert_eq!(v["moved_n"], json!(6));
    same(
        json!([pick(&v["decided"], &["what", "by"]), v["decided_n"]]),
        json!([
            [
                ["sixty a day at most", "agent"],
                ["a day begins at four", "you"]
            ],
            2
        ]),
    );
    assert_eq!(
        texts(v["checks"].as_array().unwrap(), "id"),
        vec!["q0", "q1", "q2", "q3", "q4"]
    );
    assert_eq!(
        sorted(kinds(&v)),
        vec!["decided", "decided", "open", "release", "waiting"]
    );
    // (the page is asked, not told: no answer, and nothing an answer can be read off: not how many commits wait, not a name that is the open part's)
    assert!(
        v["checks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|q| ["truth", "n", "fp"].iter().all(|k| q.get(*k).is_none()))
    );
    let (rel, open, waiting) = (
        of_kind(&v, "release"),
        of_kind(&v, "open"),
        of_kind(&v, "waiting"),
    );
    let titles: Vec<String> = open["titles"]
        .as_object()
        .unwrap()
        .values()
        .map(|t| t.as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        (rel["tag"].clone(), sorted(titles)),
        (
            json!("v1.0"),
            vec!["first cut".to_string(), "queued".into(), "reports".into()]
        )
    ); // (one of the open parts, beside the two done last)
    let q = |what: &str| {
        v["checks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|q| q["what"] == what)
            .unwrap()
            .clone()
    };
    let (agent, you) = (q("sixty a day at most"), q("a day begins at four"));
    let queued = open["titles"]
        .as_object()
        .unwrap()
        .iter()
        .find(|(_, t)| *t == "queued")
        .unwrap()
        .0
        .clone();
    let mut answers = serde_json::Map::new();
    for (k, a) in [
        (&rel["id"], "released"),
        (&agent["id"], "you"),
        (&open["id"], queued.as_str()),
        (&waiting["id"], "no"),
        (&json!("nonsense"), "x"),
        (&you["id"], "perhaps"),
    ] {
        answers.insert(k.as_str().unwrap().to_string(), json!(a));
    }
    let answers = Value::Object(answers);
    let r = w
        .check(&v["check"], answers.clone(), &live, &tasks, now)
        .unwrap();
    let got: HashMap<String, Value> = r["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| {
            (
                x["id"].as_str().unwrap().to_string(),
                json!([x["yours"], x["truth"], x["right"], x["moved"]]),
            )
        })
        .collect();
    let id = |q: &Value| q["id"].as_str().unwrap().to_string();
    same(
        json!([r["asked"], r["wrong"], r["moved"]]),
        json!([4, 2, 0]),
    );
    // (two pictures that differ: it is not released, and that one was decided for them)
    same(
        got[&id(rel)].clone(),
        json!(["released", "unreleased", false, false]),
    );
    same(
        got[&id(&agent)].clone(),
        json!(["you", "agent", false, false]),
    );
    same(got[&id(waiting)].clone(), json!(["no", "no", true, false]));
    same(
        json!([got[&id(open)][2], got[&id(open)][3]]),
        json!([true, false]),
    );
    assert_eq!(
        r["results"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["kind"] == "release")
            .unwrap()["n"],
        json!(2)
    ); // (how many commits wait is told with the answer)
    // (answered once: handed in again with other answers, or by another page a moment later, it gives what it gave)
    assert_eq!(
        w.check(
            &v["check"],
            json!({id(rel): "unreleased"}),
            &live,
            &tasks,
            now + 1.0
        )
        .unwrap()["results"],
        r["results"]
    );
    let again = w.sync(&app, &live, &tasks, now + 3.0); // (and the page opened again shows how it went, not the questions anew)
    let with =
        h.m.sync(&app, &live, &tasks, Some(now + 3.0), &v["check"])
            .unwrap()
            .unwrap();
    same(
        json!([again["check"], again["result"]["wrong"], with["check"]]),
        json!([v["check"], 2, v["check"]]),
    );
    assert_eq!(h.m.model(&tasks).unwrap()["concepts"][3]["n"], json!(1)); // (a check is kept)
    assert_eq!(
        h.m.check("m-none", &v["check"], &answers, &live, &tasks, None)
            .unwrap(),
        None
    );
    assert_eq!(
        w.check(&json!("no-such-one"), answers.clone(), &live, &tasks, now),
        None
    );
    assert_eq!(
        w.check(&Value::Null, answers.clone(), &live, &tasks, now),
        None
    );
    assert_eq!(w.check(&v["check"], json!("yes"), &live, &tasks, now), None);
    w.synced_at(now);
    assert!(!h.m.synced("m-none", &Value::Null, None).unwrap());
    let later = w.sync(&app, &live, &tasks, now + 60.0);
    same(
        json!([
            later["said_n"],
            later["moved"],
            later["decided"],
            later["commits_n"],
            later["tags_n"],
            later["result"]
        ]),
        json!([0, [], [], 0, 0, null]),
    ); // (from here on: nothing yet)
    assert_ne!(later["check"], v["check"]); // (and a check of its own)
    assert_eq!(
        w.check(
            &later["check"],
            json!({"q9": "yes", "q0": 7}),
            &live,
            &tasks,
            now + 60.0
        ),
        None
    ); // (nothing answered: nothing kept, and it can still be answered)
    assert!((later["last"].as_f64().unwrap() - now).abs() <= 0.01);
    assert!(
        (h.view(&app, live.clone(), &tasks, Some(now + 60.0))
            .unwrap()["synced"]
            .as_f64()
            .unwrap()
            - now)
            .abs()
            <= 0.01
    );
    assert!(
        (h.desk(live.clone(), &tasks, now + 60.0)["cards"][0]["synced"]
            .as_f64()
            .unwrap()
            - now)
            .abs()
            <= 0.01
    );
    let first = &later["checks"][0];
    let r2 = w
        .check(
            &later["check"],
            json!({first["id"].as_str().unwrap(): first["options"][0]}),
            &live,
            &tasks,
            now,
        )
        .unwrap(); // (in the same second as the first was: both are kept)
    same(
        json!([
            r2["results"].as_array().unwrap().len(),
            h.m.model(&tasks).unwrap()["concepts"][3]["n"]
        ]),
        json!([1, 2]),
    );
    assert_eq!(
        h.m.sync("m-none", &json!({}), &[], None, &json!(""))
            .unwrap(),
        None
    );
}

#[test]
fn way_two_pages_on_one_sync_come_to_share_its_questions() {
    let _s = serial();
    let w = Way::new();
    let h = &w.h;
    let (app, tasks, live, now) = w.sync_set();
    let sync = |check: &str, now: f64| {
        h.m.sync(&app, &live, &tasks, Some(now), &json!(check))
            .unwrap()
            .unwrap()
    };
    let a = sync("", now)["check"].clone();
    let b = sync("", now)["check"].clone(); // (opened anew: questions made anew, in place of those nobody answered)
    assert_ne!(a, b);
    // (the first page, its own gone, takes the one that is there)
    assert_eq!(
        (
            sync(a.as_str().unwrap(), now)["check"].clone(),
            sync(b.as_str().unwrap(), now)["check"].clone()
        ),
        (b.clone(), b.clone())
    );
    assert_eq!(
        h.book
            .read(|c| Ok(
                sturnus_store::py::one(c, "SELECT COUNT(*) n FROM checks", [])?.unwrap()["n"]
                    .clone()
            ))
            .unwrap(),
        json!(1)
    );
    let x = sync("../x", now)["check"].clone(); // (what is no id is none: a page opened anew)
    assert!(x != a && x != b);
    let none_mid =
        h.m.add("A matter with nothing in it yet", None)
            .unwrap()
            .unwrap();
    let none =
        h.m.sync(&none_mid, &json!({}), &[], Some(now + 1.0), &json!(""))
            .unwrap()
            .unwrap(); // (nothing to ask of: no check is made)
    same(
        json!([none["check"], none["checks"], none["result"]]),
        json!(["", [], null]),
    );
}

#[test]
fn way_a_sync_passes_over_nothing_that_came_while_the_page_was_open() {
    let _s = serial();
    let w = Way::new();
    let h = &w.h;
    let (app, tasks, live, now) = w.sync_set();
    let v = w.sync(&app, &live, &tasks, now); // (what the page was shown)
    h.say(&w.k, "user", "and one more thing", json!(now + 5.0)); // (said after that reading, before the click)
    h.say(
        &w.k,
        "tool",
        &format!("Edit({}/more.py)", w.app),
        json!(now + 6.0),
    );
    h.index();
    assert!(h.m.synced(&app, &v["now"], Some(now + 30.0)).unwrap());
    let nxt = w.sync(&app, &live, &tasks, now + 60.0);
    same(
        json!([nxt["said_n"], pick(&nxt["said"], &["text"])]),
        json!([1, ["and one more thing"]]),
    );
    assert!(
        h.m.synced(&app, &json!(now + 9999.0), Some(now + 40.0))
            .unwrap()
    ); // (a time from ahead is the click's own)
    assert!(
        (w.sync(&app, &live, &tasks, now + 60.0)["last"]
            .as_f64()
            .unwrap()
            - (now + 40.0))
            .abs()
            <= 0.01
    );
    for odd in [
        json!(now - 500.0),
        json!(true),
        json!("yesterday"),
        Value::Null,
        json!(-1),
    ] {
        // (and it never goes back, whatever is handed in)
        assert!(h.m.synced(&app, &odd, Some(now + 40.0)).unwrap());
    }
    assert!(
        (w.sync(&app, &live, &tasks, now + 60.0)["last"]
            .as_f64()
            .unwrap()
            - (now + 40.0))
            .abs()
            <= 0.01
    );
}

#[test]
fn way_the_release_question_is_asked_of_the_release_the_main_branch_stands_on_as_it_is_now() {
    let _s = serial();
    let w = Way::new();
    let h = &w.h;
    let (app, tasks, live, now) = w.sync_set();
    let res = |v: &Value, answer: &str, at: f64| {
        let rel = of_kind(v, "release");
        w.check(
            &v["check"],
            json!({rel["id"].as_str().unwrap(): answer}),
            &live,
            &tasks,
            at,
        )
        .unwrap()
    };
    // (a tag on the head of main, and one made later on an older commit: the head stands on its own)
    git(&w.app, &["tag", "v1.1"]);
    t_date(Some(format!("{} +0000", w.now as i64 + 50)));
    git(
        &w.app,
        &[
            "tag",
            "-a",
            "v1.0.1",
            "-m",
            "made late, on an older commit",
            "HEAD~1",
        ],
    );
    t_date(None);
    let v = w.sync(&app, &live, &tasks, now);
    let r = res(&v, "released", now);
    same(
        json!([
            of_kind(&v, "release")["tag"],
            r["wrong"],
            r["results"][0]["truth"]
        ]),
        json!(["v1.1", 0, "released"]),
    );
    // (read as released a moment ago, and a commit made since: what is told is of now, not of that reading)
    w.synced_at(now);
    h.desk(live.clone(), &tasks, now);
    git(&w.app, &["commit", "-q", "--allow-empty", "-m", "one more"]);
    let v = w.sync(&app, &live, &tasks, now + 1.0);
    let r = res(&v, "released", now + 1.0);
    same(
        json!([r["wrong"], r["results"][0]["truth"], r["results"][0]["n"]]),
        json!([1, "unreleased", 1]),
    );
    // (asked while it was released; a commit lands before the answer: the question has moved, and nothing is told of it)
    w.synced_at(now + 1.0);
    git(&w.app, &["tag", "v1.2"]);
    let v = w.sync(&app, &live, &tasks, now + 2.0);
    git(
        &w.app,
        &[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "landed while they were answering",
        ],
    );
    let r = res(&v, "released", now + 2.0);
    let r0 = &r["results"][0];
    same(
        json!([r["asked"], r["wrong"], r["moved"], r0["moved"], r0["right"]]),
        json!([0, 0, 1, true, false]),
    );
    assert!(r0.get("truth").is_none() && r0.get("n").is_none());
}

#[test]
fn way_no_release_question_where_the_main_branch_stands_on_no_release() {
    let _s = serial();
    let w = Way::new();
    let (app, tasks, live, now) = w.sync_set();
    git(&w.app, &["update-ref", "-d", "refs/tags/v1.0"]);
    git(&w.app, &["checkout", "-q", "-b", "topic"]);
    git(
        &w.app,
        &["commit", "-q", "--allow-empty", "-m", "on the topic"],
    );
    git(
        &w.app,
        &["tag", "-a", "v9-topic", "-m", "a release made on a branch"],
    );
    git(&w.app, &["checkout", "-q", "main"]);
    git(
        &w.app,
        &[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "on main, never released",
        ],
    );
    let v = w.sync(&app, &live, &tasks, now);
    assert!(!kinds(&v).contains(&"release".to_string())); // (tags there are; none says what of main is out)
    assert_eq!(v["ships"], json!(true));
}

#[test]
fn way_who_decided_is_asked_only_where_the_record_names_one_side() {
    let _s = serial();
    let w = Way::new();
    let (app, _, live, now) = w.sync_set();
    let mk = |ds: &[(&str, Value)]| -> Vec<Value> {
        let decisions: Vec<Value> = ds
            .iter()
            .enumerate()
            .map(|(i, (what, f))| {
                merged(
                    &json!({"what": what, "at": w.now - 100.0 - i as f64}),
                    f.clone(),
                )
            })
            .collect();
        vec![merged(&w.tasks[4], json!({"decisions": decisions}))]
    };
    let look = |tasks: &[Value]| {
        let v = w.sync(&app, &live, tasks, now);
        let qs: Vec<Value> = v["checks"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|q| q["kind"] == "decided")
            .map(|q| q["what"].clone())
            .collect();
        (json!(qs), pick(&v["decided"], &["what", "by"]))
    };
    // (neither side named: listed as decided, put down to nobody, and not asked about)
    assert_eq!(
        look(&mk(&[
            ("use sqlite", json!({"by": "other"})),
            ("keep it small", json!({}))
        ])),
        (
            json!([]),
            json!([["use sqlite", ""], ["keep it small", ""]])
        )
    );
    // (one thing the record has as decided by both, under two topics: either answer would be told wrong)
    let both = mk(&[
        ("one thing", json!({"by": "user", "topic": "a"})),
        ("one thing", json!({"by": "agent", "topic": "b"})),
        ("another", json!({"by": "agent"})),
    ]);
    assert_eq!(look(&both).0, json!(["another"]));
    let odd = vec![merged(
        &w.tasks[4],
        json!({"decisions": [{"what": "with no time", "by": "user"}, {"what": "from ahead", "by": "user", "at": now + 500.0}, "not a decision"]}),
    )];
    assert_eq!(look(&odd), (json!([]), json!([])));
    // (asked, and then the record names the other side for it: moved, not told)
    let v = w.sync(
        &app,
        &live,
        &mk(&[("use sqlite", json!({"by": "agent"}))]),
        now,
    );
    let q = of_kind(&v, "decided");
    let r = w
        .check(
            &v["check"],
            json!({q["id"].as_str().unwrap(): "agent"}),
            &live,
            &mk(&[("use sqlite", json!({"by": "user"}))]),
            now,
        )
        .unwrap();
    same(json!([r["asked"], r["moved"]]), json!([0, 1]));
}

#[test]
fn way_the_open_question_offers_three_that_read_differently_and_is_answered_as_it_was_shown() {
    let _s = serial();
    let w = Way::new();
    let (app, _, _, now) = w.sync_set();
    let t = |i: &str, status: &str, title: Option<&str>, f: Value| {
        merged(
            &merged(
                &w.tasks[1],
                json!({"id": i, "title": title.unwrap_or(i), "status": status}),
            ),
            f,
        )
    };
    let twin = vec![
        t("queued", "todo", None, json!({})),
        t(
            "twin",
            "done",
            Some("Queued "),
            json!({"closed": w.now - 60.0}),
        ),
        t("reports", "done", None, json!({"closed": w.now - 86400.0})),
    ];
    let op = |tasks: &[Value]| {
        w.sync(&app, &json!({}), tasks, now)["checks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|q| q["kind"] == "open")
            .cloned()
    };
    assert_eq!(op(&twin), None); // (a done part that reads as the open one does is no choice, and two are not enough)
    let mut more = twin.clone();
    more.push(t("other open", "doing", Some("reports"), json!({})));
    assert_eq!(op(&more), None); // (nor is a done part that reads as another open one does)
    let mut tasks = twin.clone();
    tasks.push(t(
        "first cut",
        "done",
        None,
        json!({"closed": w.now - 6.0 * 86400.0}),
    ));
    let titles = |q: &Value| {
        sorted(
            q["titles"]
                .as_object()
                .unwrap()
                .values()
                .map(|t| t.as_str().unwrap().to_string())
                .collect(),
        )
    };
    assert_eq!(
        titles(&op(&tasks).unwrap()),
        vec!["first cut", "queued", "reports"]
    );
    let v = w.sync(&app, &json!({}), &tasks, now);
    let q = of_kind(&v, "open").clone();
    let mut more = tasks.clone();
    more.push(t("newer", "done", None, json!({"closed": w.now}))); // (another part done meanwhile: the three shown are as they were, and the answer is to them)
    let r = w
        .check(
            &v["check"],
            json!({q["id"].as_str().unwrap(): "t:queued"}),
            &json!({}),
            &more,
            now + 1.0,
        )
        .unwrap();
    same(json!([r["asked"], r["wrong"]]), json!([1, 0]));
    w.synced_at(now);
    let v = w.sync(&app, &json!({}), &tasks, now + 2.0);
    let q = of_kind(&v, "open").clone();
    let closed: Vec<Value> = tasks
        .iter()
        .map(|x| {
            if x["id"] == "queued" {
                merged(x, json!({"status": "done", "closed": now}))
            } else {
                x.clone()
            }
        })
        .collect(); // (the open one closed before the answer: moved)
    let r = w
        .check(
            &v["check"],
            json!({q["id"].as_str().unwrap(): "t:reports"}),
            &json!({}),
            &closed,
            now + 3.0,
        )
        .unwrap();
    same(
        json!([r["asked"], r["wrong"], r["moved"]]),
        json!([0, 0, 1]),
    );
}

#[test]
fn way_a_sync_s_numbers_are_how_many_there_are_not_how_many_are_listed() {
    let _s = serial();
    let w = Way::new();
    let h = &w.h;
    let (app, _, live, now) = w.sync_set();
    let mut tasks: Vec<Value> = (0..31).map(|i| merged(&w.tasks[1], json!({"id": format!("n{i}"), "title": format!("part {i}"), "at": w.now - i as f64}))).collect();
    let decisions: Vec<Value> = (0..31).map(|i| json!({"what": format!("decided {i}"), "by": "agent", "at": w.now - 100.0 - i as f64})).collect();
    tasks.push(merged(&w.tasks[4], json!({"decisions": decisions})));
    t_date(Some(format!("{} +0000", w.now as i64 - 3600)));
    for i in 0..43 {
        git(
            &w.app,
            &["commit", "-q", "--allow-empty", "-m", &format!("more {i}")],
        );
    }
    t_date(Some(format!("{} +0000", w.now as i64 - 30 * 86400)));
    git(
        &w.app,
        &[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "made with a clock set back",
        ],
    ); // (git's own --since stops here and sees none of those under it)
    t_date(None);
    let v = w.sync(&app, &live, &tasks, now);
    let len = |k: &str| v[k].as_array().unwrap().len();
    same(
        json!([
            v["moved_n"],
            len("moved"),
            v["decided_n"],
            len("decided"),
            v["commits_n"],
            len("commits"),
            v["commits_more"]
        ]),
        json!([32, 30, 31, 30, 46, 40, false]),
    );
    let rel = of_kind(&v, "release");
    // (forty-six wait, not the forty that are listed)
    assert_eq!(
        w.check(
            &v["check"],
            json!({rel["id"].as_str().unwrap(): "unsure"}),
            &live,
            &tasks,
            now
        )
        .unwrap()["results"][0]["n"],
        json!(46)
    );
    assert_eq!(
        h.desk(live.clone(), &tasks, now)["cards"][0]["ahead"],
        json!(46)
    );
    for i in 0..8 {
        // (more releases than a matter's page lists)
        git(
            &w.app,
            &["tag", &format!("r{i}"), &format!("HEAD~{}", i + 1)],
        );
    }
    assert_eq!(w.sync(&app, &live, &tasks, now)["tags_n"], json!(9));
}

#[test]
fn way_a_commit_is_in_one_sync_and_only_one() {
    let _s = serial();
    let w = Way::new();
    let (app, tasks, live, _) = w.sync_set();
    let at = w.now as i64 + 100;
    w.synced_at(at as f64 - 50.0);
    t_date(Some(format!("{at} +0000")));
    git(
        &w.app,
        &[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "made in the second of the sync",
        ],
    );
    t_date(None);
    let got = |now: f64| {
        texts(
            w.sync(&app, &live, &tasks, now)["commits"]
                .as_array()
                .unwrap(),
            "text",
        )
    };
    assert_eq!(got(at as f64 + 0.8), Vec::<String>::new()); // (its second is not over: for the next reading)
    w.synced_at(at as f64 + 0.8);
    assert_eq!(got(at as f64 + 5.0), vec!["made in the second of the sync"]);
    w.synced_at(at as f64 + 5.0);
    assert_eq!(got(at as f64 + 9.0), Vec::<String>::new());
}

#[test]
fn way_the_main_branch_is_the_one_the_origin_calls_its_head_not_the_one_checked_out() {
    let _s = serial();
    let w = Way::new();
    let h = &w.h;
    git(&w.app, &["branch", "-m", "main", "trunk"]);
    git(
        &w.app,
        &[
            "update-ref",
            "refs/remotes/origin/trunk",
            "refs/heads/trunk",
        ],
    );
    git(
        &w.app,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/trunk",
        ],
    );
    git(&w.app, &["checkout", "-q", "-b", "topic"]);
    git(
        &w.app,
        &["commit", "-q", "--allow-empty", "-m", "on the topic"],
    );
    let repo = h.m.repo.of(&w.app, None, true);
    same(
        json!([repo["branch"], repo["since"], repo["ahead_n"]]),
        json!(["trunk", "v1.0", 2]),
    );
    let (commits, _, _) = h.m.repo.since(&w.app, 0, w.now as i64 + 100, 40);
    assert!(!texts(&commits, "text").contains(&"on the topic".to_string()));
}

#[test]
fn way_what_was_thrown_in_for_a_matter_is_not_pushed_out_by_what_was_thrown_in_elsewhere() {
    let _s = serial();
    let w = Way::new();
    let h = &w.h;
    let (app, tasks, live, now) = w.sync_set();
    let other = h.m.add("Another matter", None).unwrap().unwrap();
    let mine =
        h.m.idea_add("for the app", &app, "", Some(w.now - 3600.0))
            .unwrap()
            .unwrap();
    let old =
        h.m.idea_add(
            "thrown in long ago, still kept",
            &app,
            "",
            Some(w.now - 90.0 * 86400.0),
        )
        .unwrap()
        .unwrap();
    let gone =
        h.m.idea_add(
            "thrown in long ago, used long ago",
            &app,
            "",
            Some(w.now - 90.0 * 86400.0),
        )
        .unwrap()
        .unwrap();
    let loose =
        h.m.idea_add("of no matter yet", "", "", Some(w.now - 60.0))
            .unwrap()
            .unwrap();
    h.book
        .tx(|c| {
            c.execute(
                "UPDATE ideas SET state = 'used', closed = ? WHERE id = ?",
                rusqlite::params![w.now - 80.0 * 86400.0, gone],
            )?;
            for i in 0..501 {
                c.execute(
                    "INSERT INTO ideas (id, text, at, matter) VALUES (?, ?, ?, ?)",
                    rusqlite::params![
                        format!("i-x{i}"),
                        format!("elsewhere {i}"),
                        w.now - i as f64,
                        other
                    ],
                )?;
            }
            Ok(())
        })
        .unwrap();
    let v = w.sync(&app, &live, &tasks, now);
    assert_eq!(
        sorted(texts(v["ideas"].as_array().unwrap(), "id")),
        sorted(vec![mine, old, loose])
    );
    assert_eq!(v["ideas_n"], json!(3));
}

/// A card's name as card_named gives it: [card, matter, span], or null.
fn card(x: Option<(String, String, String)>) -> Value {
    x.map_or(Value::Null, |(a, b, c)| json!([a, b, c]))
}

/// A page as page_named gives it: [matter, name], or null.
fn page(x: Option<(String, String)>) -> Value {
    x.map_or(Value::Null, |(a, b)| json!([a, b]))
}

fn ids(xs: &[&str]) -> HashSet<String> {
    set(xs)
}

#[test]
fn way_a_page_s_name_is_only_ever_the_whole_of_what_was_said() {
    let _s = serial();
    let w = Way::new();
    let h = &w.h;
    h.index();
    let (app, rows) = (w.mid(), h.rows());
    let named = |t: &str| card(h.m.card_named(t, Some(&rows), "", false).unwrap());
    let all = |ts: &[&str]| Value::Array(ts.iter().map(|t| named(t)).collect());
    same(
        all(&[
            "看板",
            " 打开 看板。",
            "给我看看记住的",
            "Show me the board.",
            "周报",
            "the back",
            "简报",
        ]),
        json!([
            ["board", "", "day"],
            ["board", "", "day"],
            ["mem", "", "day"],
            ["board", "", "day"],
            ["review", "", "week"],
            ["model", "", "day"],
            ["review", "", "day"]
        ]),
    );
    same(
        all(&[
            "app 的看板",
            "show me the board of app",
            "Show me app’s board",
            "app 简报",
            "对齐 app",
        ]),
        json!([
            ["board", app, "day"],
            ["board", app, "day"],
            ["board", app, "day"],
            ["brief", app, "day"],
            ["sync", app, "day"]
        ]),
    );
    // (words for an agent, however short: an answer to its question, an order, a name that only begins as the matter's does)
    let long = "x".repeat(61);
    for words in [
        "同步的",
        "去同步一下",
        "Go sync app",
        "Report to me",
        "app: open appBoard",
        "帮我把看板重做一下",
        "看板上那个按钮坏了",
        "back",
        "app 周报",
        "the board is broken",
        "app",
        "",
        &long,
    ] {
        assert_eq!(named(words), Value::Null, "{words}");
    }
    // (the thing that was built, as it is asked for out loud: its page, its interface, with the small words people put around a wish)
    for words in [
        "那就打开app界面吧",
        "打开app页面，需要在这里打开",
        "打开 app 界面",
        "好，那就把 app 页面打开",
        "把app的界面调出来吧",
        "open the app page here",
        "在这里打开 app 的网页",
        "app 的产品页面",
        "show me the app site",
    ] {
        assert_eq!(named(words), json!(["product", app, "day"]), "{words}");
    }
    same(
        all(&["打开app的看板页面吧", "那就看看简报吧", "把记住的调出来"]),
        json!([
            ["board", app, "day"],
            ["review", "", "day"],
            ["mem", "", "day"]
        ]),
    );
    for words in [
        "app 的界面有点丑，改一下",
        "打开app页面，然后把按钮改成蓝色",
        "把 app 页面打开的按钮改一下",
        "app 页面打不开",
        "打开app页面看看报错",
        "把 app 的页面打开速度优化一下",
        "界面",
        "打开页面",
        "the app page is slow",
    ] {
        // (anything more than the wish to see it: words for its agent. And a page that only a matter has, with no matter named, is no page's name)
        assert_eq!(named(words), Value::Null, "{words}");
    }
    // (said to a matter itself, on its page or picked: its own pages, and only when asked for with a verb; a bare word may be an answer to its agent)
    let own = |t: &str| card(h.m.card_named(t, Some(&rows), &app, true).unwrap());
    same(
        Value::Array(
            [
                "打开产品页面",
                "把界面打开",
                "就在这里打开界面吧",
                "打开看板",
                "打开简报",
                "open the page",
                "打开说过的",
            ]
            .iter()
            .map(|t| own(t))
            .collect(),
        ),
        json!([
            ["product", app, "day"],
            ["product", app, "day"],
            ["product", app, "day"],
            ["board", app, "day"],
            ["brief", app, "day"],
            ["product", app, "day"],
            ["said", "", "day"]
        ]),
    );
    for words in [
        "产品",
        "界面",
        "看板",
        "同步",
        "页面",
        "page",
        "打开产品页面看看报错",
        "打开文件",
    ] {
        assert_eq!(own(words), Value::Null, "{words}");
    }
    assert_eq!(
        [
            "打开 app 的控制台看看",
            "那就调出 app 的日志",
            "open the app console",
            "app 的测试挂了，看看",
            "看看 app 为什么挂了",
            "重新打开一下 app"
        ]
        .map(sturnus_matters::look_asked),
        [true, true, true, false, false, false]
    );
    let lib = h.m.add("Portal", None).unwrap().unwrap(); // (a matter merged into another is still named by the title it had, and its card is the other's)
    h.m.set(&lib, None, None, Some(&app), None).unwrap();
    let rows = h.rows();
    assert_eq!(
        card(
            h.m.card_named("show me the board of Portal", Some(&rows), "", false)
                .unwrap()
        ),
        json!(["board", app, "day"])
    );
    // (a page that is no matter's is not said to be one's)
    let j = h.m.judge_read(
        &serde_json::to_string(
            &json!({"kind": "show", "card": "review", "span": "week", "matter": app}),
        )
        .unwrap(),
        &ids(&[&app]),
        None,
        None,
    );
    assert_eq!(j["matter"], json!(""));
}

#[test]
fn way_the_desk_s_numbers_are_how_many_there_are() {
    let _s = serial();
    let w = Way::new();
    let h = &w.h;
    let ks: Vec<String> = (0..13)
        .map(|i| h.session(&format!("done {i}"), None, w.now - 50.0))
        .collect();
    let decisions: Vec<Value> = (0..9).map(|i| json!({"what": format!("decided {i}"), "by": "agent", "at": w.now - 100.0 - i as f64})).collect();
    let tasks = vec![merged(&w.tasks[4], json!({"decisions": decisions}))];
    let mut live = serde_json::Map::new();
    for (i, k) in ks.iter().enumerate() {
        live.insert(
            k.clone(),
            json!({"st": "unseen", "replied": w.now - i as f64}),
        );
    }
    let d = h.desk(Value::Object(live), &tasks, w.now);
    same(
        json!([
            d["fresh"].as_array().unwrap().len(),
            d["fresh_n"],
            d["decided"].as_array().unwrap().len(),
            d["decided_n"]
        ]),
        json!([12, 13, 8, 9]),
    );
}

#[test]
fn way_a_matter_s_product_is_a_whole_web_address_and_what_is_remarked_on_it_is_kept() {
    let _s = serial();
    let w = Way::new();
    let (h, now) = (&w.h, w.now);
    h.index();
    let app = w.mid();
    let ok = |u: &str| {
        h.m.product_set(&app, &json!(u), &json!(""), None, "", None, false)
            .unwrap()
    };
    assert_eq!(
        [
            "https://app.example/x?y=1#z",
            "http://localhost:3000",
            " http://127.0.0.1:8080/a "
        ]
        .map(ok),
        [true; 3]
    );
    let product = |mid: &str| h.m.product(mid).unwrap();
    assert_eq!(
        product(&app).unwrap()["url"],
        json!("http://127.0.0.1:8080/a")
    );
    // (not an address of the web, not whole, or with a name and password in it: left as it was)
    let long_bad = format!("https://x.example/{}", "a".repeat(2001));
    let bad = [
        "javascript:alert(1)",
        "data:text/html,x",
        "file:///etc/passwd",
        "ftp://x.example",
        "https://",
        "https://a b",
        "https://u:p@app.example/",
        "//app.example",
        "app.example",
        long_bad.as_str(),
    ];
    assert_eq!(bad.map(ok), [false; 10]);
    assert_eq!(
        product(&app).unwrap()["url"],
        json!("http://127.0.0.1:8080/a")
    );
    assert!(
        !h.m.product_set(
            "m-none",
            &json!("https://app.example"),
            &json!(""),
            None,
            "",
            None,
            false
        )
        .unwrap()
    );
    assert_eq!(product("m-none"), None);
    let note =
        |text: Value, url: Value, x: Value, y: Value, ww: Value, hh: Value, at: Option<f64>| {
            h.m.note_add(&app, &text, &url, &x, &y, &ww, &hh, at)
        };
    let a = note(
        json!(" the button is too small "),
        json!("http://127.0.0.1:8080/a"),
        json!(0.344),
        json!(0.12),
        json!(1200),
        json!(800),
        Some(now - 30.0),
    )
    .unwrap()
    .unwrap();
    // (a spot that is none, an address that is none: a remark on the whole)
    let b = note(
        json!("on the whole: too busy"),
        json!("javascript:x"),
        json!(2),
        json!(0.5),
        json!(-1),
        json!("wide"),
        Some(now - 20.0),
    )
    .unwrap()
    .unwrap();
    let n = Value::Null;
    assert_eq!(
        note(
            json!(""),
            json!(""),
            n.clone(),
            n.clone(),
            n.clone(),
            n.clone(),
            None
        )
        .unwrap(),
        None
    );
    assert_eq!(
        h.m.note_add("m-none", &json!("x"), &json!(""), &n, &n, &n, &n, None)
            .unwrap(),
        None
    );
    let e = note(
        json!("x".repeat(NOTE_MAX + 1)),
        json!(""),
        n.clone(),
        n.clone(),
        n.clone(),
        n.clone(),
        None,
    )
    .unwrap_err(); // (too long: refused, not cut short)
    assert_eq!(e.downcast_ref::<TooLong>(), Some(&TooLong));
    let notes: HashMap<String, Value> = product(&app).unwrap()["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| (n["id"].as_str().unwrap().to_string(), n.clone()))
        .collect();
    same(
        json!([notes[&a]["text"], notes[&a]["x"], notes[&a]["w"]]),
        json!(["the button is too small", 0.344, 1200]),
    );
    same(
        json!([
            notes[&b]["url"],
            notes[&b]["x"],
            notes[&b]["y"],
            notes[&b]["w"]
        ]),
        json!(["", null, null, null]),
    );
    assert_eq!(
        ["https://app.example:99999/x", "http://[::1"].map(ok),
        [false, false]
    ); // (an address a browser would not take)
    let long = format!("https://app.example/?q={}", "a".repeat(1970));
    // (kept whole, in the remark too)
    assert!(ok(&long));
    assert_eq!(
        product(&h.m.real(&h.rows(), &app)).unwrap()["url"],
        json!(long)
    );
    assert!(
        note(
            json!("on a long address"),
            json!(long),
            n.clone(),
            n.clone(),
            n.clone(),
            n.clone(),
            None
        )
        .unwrap()
        .is_some()
    );
    assert_eq!(product(&app).unwrap()["notes"][0]["url"], json!(long));
    let other = h.m.add("Another", None).unwrap().unwrap();
    let (real, said, text) =
        h.m.notes_take(&app, &json!([b, a, "n-none", 7, a]))
            .unwrap();
    assert_eq!((real, texts(&said, "id"), text), (app.clone(), vec![a.clone(), b.clone()], "Remarks on the product as it is shown at http://127.0.0.1:8080/a:\n1. [at 34% from the left, 12% from the top of a view 1200x800] the button is too small\n2. on the whole: too busy".to_string()));
    // (taken once: another page asking for the same, or the same asked again, gets nothing; to the page they are still open meanwhile)
    assert_eq!(
        h.m.notes_take(&app, &json!([a, b])).unwrap().1,
        Vec::<Value>::new()
    );
    let states: Vec<Value> = product(&app).unwrap()["notes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["id"] == json!(a) || n["id"] == json!(b))
        .map(|n| n["state"].clone())
        .collect();
    assert_eq!(states, vec![json!("open"), json!("open")]);
    assert!(!h.m.note_set(&app, &json!(a), "dropped").unwrap());
    let went = |ids: &[&String], st: &str| {
        h.m.notes_went(&ids.iter().map(|x| x.to_string()).collect::<Vec<_>>(), st)
            .unwrap()
    };
    assert_eq!(
        (
            went(&[&a], "sent"),
            went(&[&b], "open"),
            went(&[&a], "open"),
            went(&[&a], "gone")
        ),
        (1, 1, 0, 0)
    ); // (one went, one did not and is open again)
    // (what went is not told again; a remark is told only for its own matter)
    for (mid, nids) in [
        (&app, json!([a])),
        (&other, json!([b])),
        (&app, json!([])),
        (&app, json!("x")),
    ] {
        assert_eq!(h.m.notes_take(mid, &nids).unwrap().1, Vec::<Value>::new());
    }
    assert_eq!(
        h.m.notes_take(&app, &json!([b])).unwrap().2,
        "Remarks on the product: on the whole: too busy"
    );
    h.m.settle().unwrap(); // (the deck started again with remarks in hand: open again)
    // (dropped and taken up again, by its own matter only; one that went stays what it is)
    let ns = |mid: &str, nid: &String, st: &str| h.m.note_set(mid, &json!(nid), st).unwrap();
    assert_eq!(
        [
            ns(&other, &b, "dropped"),
            ns(&app, &b, "dropped"),
            ns(&app, &b, "dropped"),
            ns(&app, &b, "open"),
            ns(&app, &a, "open"),
            ns(&app, &a, "dropped"),
            ns(&app, &b, "sent")
        ],
        [false, true, false, true, false, false, false]
    );
    h.book
        .tx(|c| {
            // (three hundred dealt with since: the one still open is on the page all the same)
            for i in 0..300 {
                c.execute("INSERT INTO notes (id, matter, text, at, state) VALUES (?, ?, 'older and done', ?, 'sent')", rusqlite::params![format!("n-x{i}"), app, now + i as f64])?;
            }
            Ok(())
        })
        .unwrap();
    let p = product(&app).unwrap();
    assert_eq!(p["notes"][0]["state"], json!("open"));
    assert!(texts(p["notes"].as_array().unwrap(), "id").contains(&b));
    assert!(ok(""));
    assert_eq!(product(&app).unwrap()["url"], json!(""));
    assert_eq!(
        card(
            h.m.card_named("app 的产品", Some(&h.rows()), "", false)
                .unwrap()
        ),
        json!(["product", app, "day"])
    );
}

#[test]
fn way_a_matter_has_several_pages_each_by_its_name_and_words_call_one_up_by_it() {
    let _s = serial();
    let w = Way::new();
    let h = &w.h;
    h.index();
    let (app, lib) = (w.mid(), h.m.add("Library", None).unwrap().unwrap());
    let pages = |mid: &str| -> Vec<(String, String)> {
        h.m.product(mid).unwrap().unwrap()["pages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                (
                    p["name"].as_str().unwrap().into(),
                    p["url"].as_str().unwrap().into(),
                )
            })
            .collect()
    };
    let by = |mid: &str| -> Vec<Value> {
        h.m.product(mid).unwrap().unwrap()["pages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| json!([p["name"], p["by"], p["ask"]]))
            .collect()
    };
    let pp = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    };
    let put = |url: &str, name: &str| {
        h.m.product_set(&app, &json!(url), &json!(name), None, "", None, false)
            .unwrap()
    };
    let put_at = |url: &str, name: &str, now: f64| {
        h.m.product_set(&app, &json!(url), &json!(name), None, "", Some(now), false)
            .unwrap()
    };
    let put_was = |url: &str, name: &str, was: Value| {
        h.m.product_set(&app, &json!(url), &json!(name), Some(&was), "", None, false)
            .unwrap()
    };
    let field = |k: &str| h.m.product(&app).unwrap().unwrap()[k].clone();
    // ---- the person's own: the first has no name; a page added by a name; the one last given or shown is the one in view
    assert!(put_at("http://127.0.0.1:8790/", "", 1.0));
    assert!(put_at("http://127.0.0.1:22090/", "flexproxy", 2.0));
    assert_eq!(field("page"), json!("flexproxy"));
    assert!(put_at("http://127.0.0.1:8790/", "", 3.0));
    assert_eq!(
        (field("page"), field("url")),
        (json!(""), json!("http://127.0.0.1:8790/"))
    );
    assert_eq!(
        pages(&app),
        pp(&[
            ("", "http://127.0.0.1:8790/"),
            ("flexproxy", "http://127.0.0.1:22090/")
        ])
    );
    assert!(put_at("http://127.0.0.1:1/", "a", 5.0) && put_at("http://127.0.0.1:2/", "b", 5.0));
    assert_eq!(field("page"), json!("b")); // (two given at one moment: the later made)
    put("", "a");
    put("", "b");
    // (a name said again, in other letters or of another width, with another address: the page is now there; an address given again by another name: that page has it now)
    assert!(put("http://127.0.0.1:22091/", "ＦlexProxy"));
    assert_eq!(
        pages(&app)[1],
        (
            "ＦlexProxy".to_string(),
            "http://127.0.0.1:22091/".to_string()
        )
    );
    assert!(put("http://127.0.0.1:22091/", "proxy"));
    assert_eq!(
        pages(&app)[1],
        ("proxy".to_string(), "http://127.0.0.1:22091/".to_string())
    );
    assert!(!put("http://127.0.0.1:8790/", "proxy"));
    assert_eq!(
        pages(&app),
        pp(&[
            ("", "http://127.0.0.1:8790/"),
            ("proxy", "http://127.0.0.1:22091/")
        ])
    );
    // (an address with and without the stroke after its host is one address: said again that way, it is the page it is)
    assert!(put("http://127.0.0.1:8790", "控制台台"));
    assert_eq!(
        pages(&app)[0],
        ("控制台台".to_string(), "http://127.0.0.1:8790/".to_string())
    );
    assert!(put("http://127.0.0.1:8790/", ""));
    assert!(
        h.m.product_set(
            &app,
            &json!("http://127.0.0.1:8790"),
            &json!(""),
            None,
            "agent-1",
            None,
            false
        )
        .unwrap()
    );
    assert_eq!(pages(&app).len(), 2);
    assert!(put_was("http://127.0.0.1:8790/", "", json!("控制台台")));
    // (changed by the name it had: its name, its address, or both, in its place. Not when it is gone, and not into the name or the address of another page: nothing else is touched in its stead)
    assert!(put_was("http://127.0.0.1:8790/", "控制台", json!("")));
    assert!(put_was("http://127.0.0.1:8791/", "控制台", json!("控制台")));
    assert_eq!(
        pages(&app),
        pp(&[
            ("控制台", "http://127.0.0.1:8791/"),
            ("proxy", "http://127.0.0.1:22091/")
        ])
    );
    assert_eq!(
        [
            put_was("http://127.0.0.1:8791/", "proxy", json!("控制台")),
            put_was("http://127.0.0.1:22091/", "控制台", json!("控制台")),
            put_was("http://x.example/", "x", json!("gone")),
            put_was("", "", json!("gone")),
            put_was("", "控制台", json!("gone")),
            put_was("http://x.example/", "控制台", json!(7)),
        ],
        [false; 6]
    );
    assert_eq!(
        pages(&app),
        pp(&[
            ("控制台", "http://127.0.0.1:8791/"),
            ("proxy", "http://127.0.0.1:22091/")
        ])
    );
    // (taken away: by the name it has; one that is not there: nothing to do)
    assert!(put("", "nope"));
    assert!(put_was("", "", json!("proxy")));
    assert_eq!(pages(&app), pp(&[("控制台", "http://127.0.0.1:8791/")]));
    assert!(put("", "控制台"));
    assert_eq!(
        (pages(&app), field("url"), field("page")),
        (Vec::new(), json!(""), json!(""))
    );
    // (only text is an address or a name: nothing else is read as one, or as "none". A string with half a character in it,
    // which the Python's tests also hand in, cannot be a Rust string at all)
    put("http://127.0.0.1:8790/", "");
    let set_ = |u: Value, n: Value| {
        h.m.product_set(&app, &u, &n, None, "", None, false)
            .unwrap()
    };
    let odd = [
        (json!(false), json!("")),
        (Value::Null, json!("")),
        (json!(0), json!("")),
        (json!([]), json!("")),
        (json!("http://x.example/"), json!(7)),
        (json!("http://x.example/"), json!(["a"])),
        (json!("http://x.example/"), json!("n".repeat(41))),
        (json!("http://x.example/"), json!("a<b")),
        (json!("http://x.example/"), json!("a\"b")),
        (json!("http://x.example/"), json!("two\x00lines")),
        (json!("ftp://x.example/"), json!("x")),
        (json!("HTTP://x.example/"), json!("x")),
    ];
    for (u, n) in odd {
        assert!(!set_(u.clone(), n.clone()), "{u} {n}");
    }
    assert!(
        !h.m.product_set(
            "m-none",
            &json!("http://x.example/"),
            &json!("x"),
            None,
            "",
            None,
            false
        )
        .unwrap()
    );
    assert_eq!(pages(&app), pp(&[("", "http://127.0.0.1:8790/")]));
    assert_eq!(
        (
            Matters::page_name(&json!("  the   console ")),
            Matters::page_name(&Value::Null),
            Matters::page_name(&json!(7)),
            Matters::page_name(&json!("x".repeat(40)))
        ),
        (
            Some("the console".to_string()),
            Some(String::new()),
            None,
            Some("x".repeat(40))
        )
    );
    // (no more pages than a matter has)
    let made: Vec<bool> = (0..12)
        .map(|i| put(&format!("http://127.0.0.1:{}/", 3000 + i), &format!("p{i}")))
        .collect();
    assert_eq!(
        (made, pages(&app).len()),
        ([vec![true; 11], vec![false]].concat(), 12)
    );
    for i in 0..11 {
        assert!(put("", &format!("p{i}")));
    }
    assert_eq!(pages(&app), pp(&[("", "http://127.0.0.1:8790/")]));
    // ---- a session's: it adds pages and moves its own; what the person gave it does not change
    let show = |url: &str, name: &str, ask: bool, who: &str| {
        h.m.product_set(&app, &json!(url), &json!(name), None, who, None, ask)
            .unwrap()
    };
    // (the person's page with no name may be given one; the name they gave is theirs, and so is the address)
    assert!(show("http://127.0.0.1:8790/", "控制台", false, "agent-1"));
    assert_eq!(
        (pages(&app), by(&app)),
        (
            pp(&[("控制台", "http://127.0.0.1:8790/")]),
            vec![json!(["控制台", "", false])]
        )
    );
    assert!(show(
        "http://127.0.0.1:8790/",
        "other name",
        false,
        "agent-1"
    ));
    assert!(show("http://127.0.0.1:9999/", "控制台", false, "agent-1"));
    // (shown under a name of theirs: kept beside it, under a name of its own)
    assert_eq!(
        pages(&app),
        pp(&[
            ("控制台", "http://127.0.0.1:8790/"),
            ("控制台 2", "http://127.0.0.1:9999/")
        ])
    );
    assert_eq!(
        by(&app),
        vec![
            json!(["控制台", "", false]),
            json!(["控制台 2", "agent-1", false])
        ]
    );
    // (its own, and another session's: moved to another address, given a name where it had none; out on the web: not to be opened until the person says)
    assert!(show("https://docs.example/a", "docs", true, "agent-1"));
    assert!(show("https://docs.example/b", "docs", true, "agent-2"));
    assert!(show("http://127.0.0.1:5173/", "", false, "agent-1"));
    assert!(show("http://127.0.0.1:5173/", "dev", false, "agent-1"));
    assert_eq!(
        by(&app)[2..],
        [
            json!(["docs", "agent-2", true]),
            json!(["dev", "agent-1", false])
        ]
    );
    // (shown again: the page it is, as it stands; the person's word that it may be opened stays theirs, and what they give themselves needs none)
    assert_eq!(
        [
            h.m.product_ok(&app, &json!("DOCS")).unwrap(),
            h.m.product_ok(&app, &json!("nope")).unwrap(),
            h.m.product_ok("m-none", &json!("docs")).unwrap(),
            h.m.product_ok(&app, &json!(7)).unwrap()
        ],
        [true, false, false, false]
    );
    assert!(show("https://docs.example/b", "docs", true, "agent-2"));
    assert_eq!(by(&app)[2], json!(["docs", "agent-2", false]));
    assert!(show("https://far.example/", "far", true, "agent-1"));
    assert_eq!(by(&app).last().unwrap(), &json!(["far", "agent-1", true]));
    assert!(put("https://far.example/", ""));
    assert_eq!(by(&app).last().unwrap(), &json!(["far", "", false]));
    assert!(show(
        "https://far.example/",
        "far",
        false,
        &"bad\x00 name".repeat(20)
    ));
    assert_eq!(by(&app).len(), 5);
    assert!(
        h.m.product_set(
            &app,
            &json!("http://x.example/"),
            &json!("p"),
            None,
            "a",
            None,
            false
        )
        .unwrap()
    );
    assert!(
        h.m.product_set(&app, &json!(""), &json!("p"), None, "a", None, false)
            .unwrap()
    );
    for n in ["控制台 2", "docs", "dev", "far", "控制台"] {
        put("", n);
    }
    assert_eq!(pages(&app), Vec::new());
    // (the one page a matter had before it could have several is the first of its pages, taken over once)
    h.book
        .tx(|c| {
            Ok(c.execute(
                "INSERT INTO products (matter, url, at) VALUES (?, 'http://localhost:3000', 9)",
                [&lib],
            )?)
        })
        .unwrap();
    let again = || Matters::new(h.book.clone(), Some(h.roots.clone()), None, None).unwrap();
    let a = again();
    assert_eq!(pages(&lib), pp(&[("", "http://localhost:3000")]));
    assert_eq!(
        a.product(&lib).unwrap().unwrap()["url"],
        json!("http://localhost:3000")
    );
    assert!(
        again()
            .product_set(&lib, &json!(""), &json!(""), None, "", None, false)
            .unwrap()
    );
    assert_eq!(again().product(&lib).unwrap().unwrap()["pages"], json!([]));
    // (a matter merged into another: its pages are that one's, to see, to change and to call up; one of a name the other has already stays behind it)
    let old = h.m.add("Old App", None).unwrap().unwrap();
    let on = |mid: &str, url: &str, name: &str| {
        h.m.product_set(mid, &json!(url), &json!(name), None, "", None, false)
            .unwrap()
    };
    on(&old, "http://127.0.0.1:7001/", "legacy");
    on(&old, "http://127.0.0.1:7002/", "shared");
    put("http://127.0.0.1:7003/", "shared");
    h.m.set(&old, None, None, Some(&app), None).unwrap();
    let both = pp(&[
        ("legacy", "http://127.0.0.1:7001/"),
        ("shared", "http://127.0.0.1:7003/"),
    ]);
    assert_eq!((pages(&app), pages(&old)), (both.clone(), both));
    assert_eq!(
        page(h.m.page_named("打开 legacy", None, "", false).unwrap()),
        json!([app, "legacy"])
    );
    assert!(put_was(
        "http://127.0.0.1:7009/",
        "legacy 2",
        json!("legacy")
    ));
    assert_eq!(
        pages(&app),
        pp(&[
            ("legacy 2", "http://127.0.0.1:7009/"),
            ("shared", "http://127.0.0.1:7003/")
        ])
    );
    assert!(put("", "legacy 2") && put("", "shared"));
    assert_eq!(pages(&app), pp(&[("shared", "http://127.0.0.1:7002/")]));
    put("", "shared");
    h.m.set(&old, None, Some(true), None, None).unwrap();
    // ---- called up by name
    put("http://127.0.0.1:8790/", "控制台");
    put("http://127.0.0.1:22090/", "flexproxy");
    on(&lib, "http://127.0.0.1:9000/", "Reading Room");
    on(&lib, "http://127.0.0.1:9001/", "");
    let po = h.m.pages_of(None).unwrap();
    assert_eq!(
        po,
        vec![
            (
                app.clone(),
                vec!["控制台".to_string(), "flexproxy".to_string()]
            ),
            (lib.clone(), vec!["Reading Room".to_string()])
        ]
    );
    let named = |t: &str| page(h.m.page_named(t, None, "", false).unwrap());
    let named_own =
        |t: &str, own: &str, verb: bool| page(h.m.page_named(t, None, own, verb).unwrap());
    for t in [
        "打开 app 的控制台",
        "打开app的控制台",
        "把 app 的控制台调出来吧",
        "app 控制台",
        "打开控制台，需要在这里打开",
        "open the 控制台 of app",
    ] {
        assert_eq!(named(t), json!([app, "控制台"]), "{t}");
    }
    for t in [
        "app flexproxy",
        "打开 flexproxy",
        "把 flexproxy 调出来",
        "打开flexproxy我看看效果怎么样",
        "show me flexproxy",
        "打开 app 的 flexproxy 页面",
    ] {
        assert_eq!(named(t), json!([app, "flexproxy"]), "{t}");
    }
    // (… with what kind of thing it is said after its name, and the small words people put before and after a wish)
    for t in [
        "打开flexproxy控制台",
        "打开 flexproxy 的界面",
        "open flexproxy console",
        "把 flexproxy 页面调出来",
        "同时打开flexproxy控制台呢",
        "打开 app 的 flexproxy 控制台",
        "顺便把 flexproxy 的页面打开吧",
    ] {
        assert_eq!(named(t), json!([app, "flexproxy"]), "{t}");
    }
    assert_eq!(
        [
            "打开 flexproxy 控制台然后改一下",
            "flexproxy 控制台报错了",
            "打开 flexproxy 控制台的日志"
        ]
        .map(named),
        [Value::Null, Value::Null, Value::Null]
    );
    // (the bare name with no matter beside it is no request: a page has the name a session gave it, which may be any word)
    assert_eq!(
        ["flexproxy", "控制台", "reading room", "flexproxy 页面"].map(named),
        [Value::Null, Value::Null, Value::Null, Value::Null]
    );
    // (a page of another matter than the one named is not what the words name)
    assert_eq!(
        [
            named("open the reading room"),
            named("Library 的 reading room"),
            named("打开 app 的 reading room")
        ],
        [
            json!([lib, "Reading Room"]),
            json!([lib, "Reading Room"]),
            Value::Null
        ]
    );
    // (heard a little wrong, as speech put into writing is: still that page when the words ask to see it, and it is near no other)
    assert_eq!(
        [
            "打开flexyproxy我看看效果怎么样",
            "open flex-proxy",
            "open flex-proxy here",
            "flexyproxy",
            "打开 proxy"
        ]
        .map(named),
        [
            json!([app, "flexproxy"]),
            json!([app, "flexproxy"]),
            json!([app, "flexproxy"]),
            Value::Null,
            Value::Null
        ]
    );
    on(&lib, "http://127.0.0.1:9002/", "flexproxi");
    assert_eq!(
        ["打开 flexyproxy", "打开 flexproxy", "打开 flexproxi"].map(named),
        [
            Value::Null,
            json!([app, "flexproxy"]),
            json!([lib, "flexproxi"])
        ]
    ); // (near two: neither)
    // (… unless the matter is named: only its pages count)
    assert_eq!(
        ["打开 app 的 flexyproxy", "打开 library 的 flexyproxy"].map(named),
        [json!([app, "flexproxy"]), json!([lib, "flexproxi"])]
    );
    // (said to a matter itself, words are its agent's unless they are plainly a page: no name is guessed there; and a verb of Latin letters stands by itself)
    on(&app, "http://127.0.0.1:9100/", "api");
    on(&app, "http://127.0.0.1:9101/", "configs");
    assert_eq!(
        [
            "open config",
            "openapi",
            "open api",
            "open configs",
            "打开flexyproxy"
        ]
        .map(|t| named_own(t, &app, true)),
        [
            Value::Null,
            Value::Null,
            json!([app, "api"]),
            json!([app, "configs"]),
            Value::Null
        ]
    );
    assert_eq!(
        ["openapi", "open config", "showapi"].map(named),
        [Value::Null, json!([app, "configs"]), Value::Null]
    );
    on(&app, "", "api");
    on(&app, "", "configs");
    // (anything more in the words, and they are words like any other)
    let long = "x".repeat(61);
    for t in [
        "打开 flexproxy 然后把按钮改成蓝色",
        "flexproxy 的界面太丑了改一下",
        "open flexproxy and fix the bug",
        "控制台报错了",
        "app 的控制台报错了",
        "打开 app",
        &long,
        "",
    ] {
        assert_eq!(named(t), Value::Null, "{t}");
    }
    // (a name two matters' pages have is neither's by itself, and each one's with its matter named or said to it)
    on(&lib, "http://127.0.0.1:9003/", "控制台");
    assert_eq!(
        [
            named("打开控制台"),
            named("打开 app 的控制台"),
            named("打开 library 的控制台"),
            named_own("打开控制台", &lib, false),
            named_own("打开控制台", &app, true)
        ],
        [
            Value::Null,
            json!([app, "控制台"]),
            json!([lib, "控制台"]),
            json!([lib, "控制台"]),
            json!([app, "控制台"])
        ]
    );
    // (said to a matter itself: only with a verb, as an answer to its agent may be the name alone)
    assert_eq!(
        [
            "flexproxy",
            "打开 flexproxy",
            "把flexproxy调出来",
            "打开 app 的 flexproxy"
        ]
        .map(|t| named_own(t, &app, true)),
        [
            Value::Null,
            json!([app, "flexproxy"]),
            json!([app, "flexproxy"]),
            json!([app, "flexproxy"])
        ]
    );
    // (the thing that was built, by more of the words people have for it; with no page of that name, the matter's product)
    on(&app, "", "控制台");
    on(&lib, "", "控制台");
    let cn = |t: &str| card(h.m.card_named(t, None, "", false).unwrap());
    assert_eq!(
        [
            "打开 app 的控制台",
            "app console",
            "把 app 的演示调出来",
            "open the app dashboard",
            "打开 app 前端我看看",
            "控制台",
            "openthe app console",
            "showme the app board"
        ]
        .map(cn),
        [
            json!(["product", app, "day"]),
            json!(["product", app, "day"]),
            json!(["product", app, "day"]),
            json!(["product", app, "day"]),
            json!(["product", app, "day"]),
            Value::Null,
            Value::Null,
            Value::Null
        ]
    );
    // (the lead-in is taken off word by word: words made of nothing but such words, or a great many of them before something else, cost no time)
    let began = std::time::Instant::now();
    let cut = |s: String, n: usize| s.chars().take(n).collect::<String>();
    let many = [
        "那就".repeat(30),
        "那就好的".repeat(15),
        "好的好".repeat(20),
        "在这里这里".repeat(12),
        cut("那 就 好 ".repeat(15), 60),
        format!("打开{}", "看".repeat(58)),
        format!("{}x", "把".repeat(59)),
        format!(
            "{}x",
            cut(
                "那就那么那就好的好现在直接麻烦请帮我给我让我我想我要再在这里".repeat(2),
                59
            )
        ),
        "吧".repeat(60),
        format!("{}x", "please ".repeat(8)),
    ];
    for t in many {
        let t60 = cut(t.clone(), 60);
        let got = (cn(&t60), named(&t60), sturnus_matters::look_asked(&t60));
        assert_eq!(
            got,
            (Value::Null, Value::Null, t.starts_with("打开")),
            "{t}"
        );
    }
    let took = began.elapsed().as_secs_f64();
    assert!(took < 1.0, "{took}");
    assert_eq!(
        sturnus_matters::card_leads("那就把看板"),
        vec!["看板", "把看板", "就把看板", "那就把看板"]
    );
    assert_eq!(
        cn("好的那就帮我把 app 的看板打开吧"),
        json!(["board", app, "day"])
    );
    assert_eq!(
        (
            sturnus_matters::look_asked("那就请直接打开 app 的日志"),
            sturnus_matters::look_asked("pleaseopen x")
        ),
        (true, false)
    );
    // (the judge is told each matter's pages, and may name one of them: by a name the matter has, in whatever letters)
    let cards = [
        json!({"id": app, "title": "app", "st": "idle", "last": "x"}),
        json!({"id": lib, "title": "Library", "st": "idle", "last": ""}),
    ];
    let prompt =
        h.m.judge_prompt("打开那个代理的页面", &cards, None)
            .unwrap();
    assert!(prompt.contains(&format!("{app} | app | idle | x | flexproxy\n{lib} | Library | idle |  | Reading Room, flexproxi")), "{prompt}");
    let po = h.m.pages_of(None).unwrap();
    let read = |pg: Value, mid: &str, card_: &str| {
        h.m.judge_read(
            &serde_json::to_string(
                &json!({"kind": "show", "card": card_, "matter": mid, "page": pg}),
            )
            .unwrap(),
            &ids(&[&app, &lib]),
            Some(&po),
            None,
        )
        .get("page")
        .cloned()
        .unwrap_or(Value::Null)
    };
    assert_eq!(
        [
            read(json!("FlexProxy"), &app, "product"),
            read(json!(" flexproxy "), &app, "product"),
            read(json!("reading room"), &app, "product"),
            read(json!("nope"), &app, "product"),
            read(json!(7), &app, "product"),
            read(json!("flexproxy"), &app, "board"),
            read(json!("Reading Room"), &lib, "product")
        ],
        [
            json!("flexproxy"),
            json!("flexproxy"),
            json!(""),
            json!(""),
            json!(""),
            json!(""),
            json!("Reading Room")
        ]
    );
    let j = h.m.judge_read(
        &serde_json::to_string(&json!({"kind": "say", "matter": app, "page": "flexproxy"}))
            .unwrap(),
        &ids(&[&app]),
        Some(&po),
        None,
    );
    assert!(j.get("page").is_none());
    // (the matter a session's words go to now: where the last of them went)
    let k = h.session("talk", None, w.now - 500.0);
    h.book
        .tx(|c| {
            for (n, mid, at) in [(1, &lib, 10), (2, &app, 20), (3, &String::new(), 30)] {
                c.execute("INSERT OR REPLACE INTO went (kept, seg, n, matter, how, at) VALUES (?, 1, ?, ?, 'steps', ?)", rusqlite::params![k, n, mid, at])?;
            }
            Ok(())
        })
        .unwrap();
    assert_eq!(
        (
            h.m.of_kept(&k).unwrap(),
            h.m.of_kept("k-none").unwrap(),
            h.m.of_kept("").unwrap()
        ),
        (app.clone(), String::new(), String::new())
    );
}

#[test]
fn way_an_answer_s_blocks_are_taken_only_as_what_there_are_templates_for() {
    let _s = serial();
    let w = Way::new();
    let (m, now) = (&w.h.m, w.now);
    let s12 = ids(&["S1", "S2"]);
    let read = |bs: Value| Matters::blocks_read(&bs, &s12, None);
    assert_eq!(
        read(
            json!([{"kind": "numbers", "items": [{"label": "Commits", "value": 18, "note": "since v1"}, {"label": "", "value": "x"}, {"label": "no value"}, "x"]}])
        ),
        vec![
            json!({"kind": "numbers", "items": [{"label": "Commits", "value": "18", "note": "since v1"}]})
        ]
    );
    assert_eq!(
        read(
            json!([{"kind": "table", "title": "T", "columns": ["a", "b"], "rows": [["1"], ["2", "3", "4"], "x", [], ["", ""]]}])
        ),
        vec![
            json!({"kind": "table", "title": "T", "columns": ["a", "b"], "rows": [["1", ""], ["2", "3"]]})
        ]
    );
    assert_eq!(
        read(
            json!([{"kind": "timeline", "items": [{"when": "Mon", "text": "did <b>x</b>", "s": "S1"}, {"text": "no when"}, {"when": "Tue", "text": ""}]}])
        )[0]["items"],
        json!([{"when": "Mon", "text": "did <b>x</b>", "note": "", "s": "S1"}])
    );
    // (a mark that was not handed in is none)
    assert_eq!(
        read(
            json!([{"kind": "list", "title": "Open", "items": [{"text": "p", "note": "n", "s": "S9"}]}])
        )[0]["items"],
        json!([{"when": "", "text": "p", "note": "n", "s": ""}])
    );
    assert_eq!(
        read(
            json!([{"kind": "choices", "question": "q", "options": ["a", "a", "b", "", 7, "c", "d", "e"]}])
        ),
        vec![json!({"kind": "choices", "question": "q", "options": ["a", "b", "7", "c"]})]
    );
    // (what is no block, a kind there is no template for, one with nothing in it, a table of one column, a choice of one: left out)
    assert_eq!(
        read(
            json!(["nope", {"kind": "html", "html": "<script>"}, {"kind": "numbers", "items": []}, {"kind": "table", "columns": ["a"], "rows": [["1"]]}, {"kind": "choices", "options": ["", null]}, {"kind": "list", "items": "x"}])
        ),
        Vec::<Value>::new()
    );
    let twenty: Vec<Value> = (0..20)
        .map(|i| json!({"kind": "list", "items": [{"text": i.to_string()}]}))
        .collect();
    assert_eq!(read(json!(twenty)).len(), sturnus_matters::BLOCK_MAX);
    assert_eq!(read(json!([{"kind": "list", "items": [{"text": "x".repeat(900)}]}]))[0]["items"][0]["text"].as_str().unwrap().chars().count(), 300);
    assert_eq!(
        (
            Matters::blocks_read(&json!("x"), &set(&[]), None),
            Matters::blocks_read(&Value::Null, &set(&[]), None)
        ),
        (vec![], vec![])
    );
    let src = vec![
        json!({"id": "S1", "kind": "turn"}),
        json!({"id": "S2", "kind": "task"}),
        json!({"id": "S3", "kind": "day"}),
    ];
    let reply = serde_json::to_string(&json!({"answer": "Two things.", "used": [], "blocks": [{"kind": "list", "items": [{"text": "one", "s": "S2"}, {"text": "two", "s": "S7"}]}]})).unwrap();
    let (text, used, blocks) = m.answer_read(&reply, &src, None).unwrap();
    // (a source a block rests on is among those shown)
    assert_eq!(
        (
            text.as_str(),
            used.clone(),
            pick(&blocks[0]["items"], &["s"])
        ),
        ("Two things.", vec![src[1].clone()], json!(["S2", ""]))
    );
    let a = m
        .ask_add("what is open", "ask", "", "", "answering", Some(now), None)
        .unwrap();
    m.ask_set(
        &a,
        "answered",
        None,
        Some(&text),
        Some(&json!(used)),
        sturnus_matters::ASK_FROM,
        None,
        Some(&json!(blocks)),
        None,
    )
    .unwrap();
    let plain = m
        .ask_add("plain", "ask", "", "", "answering", Some(now), None)
        .unwrap();
    assert_eq!(
        (
            m.ask(&a).unwrap().unwrap()["blocks"].clone(),
            m.ask(&plain).unwrap().unwrap()["blocks"].clone()
        ),
        (json!(blocks), json!([]))
    );
    // (a record from before answers carried blocks is given the place for them)
    w.h.book
        .tx(|c| Ok(c.execute("ALTER TABLE asks DROP COLUMN blocks", [])?))
        .unwrap();
    let again = Matters::new(w.h.book.clone(), Some(w.h.roots.clone()), None, None).unwrap();
    let v = again.ask(&a).unwrap().unwrap();
    assert_eq!(
        (v["blocks"].clone(), v["answer"].clone()),
        (json!([]), json!("Two things."))
    );
}

#[test]
fn way_what_a_reply_brings_is_kept_and_read_whatever_it_is() {
    let _s = serial();
    let w = Way::new();
    let (h, now) = (&w.h, w.now);
    let m = &h.m;
    let s1 = ids(&["S1"]);
    let read = |bs: Value| Matters::blocks_read(&bs, &s1, None);
    // (nought is a figure; a truth value is none; half a character is no character)
    assert_eq!(
        read(
            json!([{"kind": "numbers", "items": [{"label": "Serious defects", "value": 0}, {"label": "Ratio", "value": 0.0}, {"label": "Flag", "value": true}]}])
        )[0]["items"],
        json!([{"label": "Serious defects", "value": "0", "note": ""}, {"label": "Ratio", "value": "0.0", "note": ""}])
    );
    assert_eq!(
        read(json!([{"kind": "table", "columns": ["a", "b"], "rows": [[0, 4], [0, 0]]}]))[0]["rows"],
        json!([["0", "4"], ["0", "0"]])
    );
    // (a reply's JSON with half a character in it, read as the Python reads it)
    let half = sturnus_matters::py::loads(
        r#"[{"kind": "list", "items": [{"text": "half \ud800 a character"}]}]"#,
    )
    .unwrap();
    assert_eq!(read(half)[0]["items"][0]["text"], json!("half a character"));
    // (one next question is a choice; the same one given many times is one, and what comes after it is still seen)
    let many: Vec<&str> = std::iter::repeat_n("same?", 9)
        .chain(["another?"])
        .collect();
    assert_eq!(
        read(json!([{"kind": "choices", "options": ["only this?"]}]))[0]["options"],
        json!(["only this?"])
    );
    assert_eq!(
        read(json!([{"kind": "choices", "options": many}]))[0]["options"],
        json!(["same?", "another?"])
    );
    let src = vec![json!({"id": "S1", "kind": "turn"})];
    let reply = r#"{"answer": "With \ud800 half a character.", "blocks": [{"kind": "list", "items": [{"text": "kept \udfff too", "s": "S1"}]}]}"#;
    let (text, used, blocks) = m.answer_read(reply, &src, None).unwrap();
    let a = m
        .ask_add("q", "ask", "", "", "answering", Some(now), None)
        .unwrap();
    // (it can be kept: the whole answer is not lost for one bad character)
    assert!(
        m.ask_set(
            &a,
            "answered",
            None,
            Some(&text),
            Some(&json!(used)),
            sturnus_matters::ASK_FROM,
            None,
            Some(&json!(blocks)),
            None
        )
        .unwrap()
    );
    let v = m.ask(&a).unwrap().unwrap();
    assert_eq!(
        (
            v["answer"].clone(),
            v["blocks"][0]["items"][0]["text"].clone()
        ),
        (json!("With  half a character."), json!("kept too"))
    );
    // (a long answer with full blocks is read whole; one that cannot be read is not shown as it came)
    let table = json!({"kind": "table", "columns": ["a", "b", "c", "d", "e", "f"], "rows": vec![vec!["x".repeat(170); 6]; 20]});
    let big = sturnus_base::py::dumps(
        &json!({"answer": "Two tables.", "blocks": [table, table]}),
        true,
    );
    let (t, _, b) = m.answer_read(&big, &src, None).unwrap();
    assert_eq!(
        (big.len() > 40000, t.as_str(), b.len()),
        (true, "Two tables.", 2)
    );
    let e = m
        .answer_read(r#"{"answer": "cut off in the mid"#, &src, None)
        .unwrap_err();
    assert!(e.to_string().contains("could not be read"));
    assert_eq!(
        m.answer_read("Plain words, no braces.", &src, None)
            .unwrap()
            .0,
        "Plain words, no braces."
    );
    // (what is kept is read as a reply is: a row another version wrote does not stop the page; and blocks given as none are none)
    h.book
        .tx(|c| {
            Ok(c.execute(
                "UPDATE asks SET blocks = ?, sources = ? WHERE id = ?",
                rusqlite::params![
                    r#"[null, {"kind": "list", "items": [{"text": "still here", "s": "S9"}]}, 7]"#,
                    r#"[{"id": "S1"}, null, "x"]"#,
                    a
                ],
            )?)
        })
        .unwrap();
    let v = m.ask(&a).unwrap().unwrap();
    assert_eq!(
        (v["blocks"].clone(), v["sources"].clone()),
        (
            json!([{"kind": "list", "title": "", "items": [{"when": "", "text": "still here", "note": "", "s": ""}]}]),
            json!([{"id": "S1"}])
        )
    );
    h.book
        .tx(|c| Ok(c.execute("UPDATE asks SET blocks = 'not json' WHERE id = ?", [&a])?))
        .unwrap();
    assert_eq!(m.ask(&a).unwrap().unwrap()["blocks"], json!([]));
    assert!(
        m.ask_set(
            &a,
            "answered",
            None,
            Some("again"),
            Some(&json!([])),
            &["answered"],
            None,
            Some(&json!([])),
            None
        )
        .unwrap()
    );
    assert_eq!(
        h.book
            .read(|c| {
                Ok(
                    sturnus_store::py::one(c, "SELECT blocks FROM asks WHERE id = ?", [&a])?
                        .unwrap()["blocks"]
                        .clone(),
                )
            })
            .unwrap(),
        json!("[]")
    );
    // (a question asked outright is looked up by what it is about, not by how it is asked)
    let qs = [
        "What did we decide about RocksDB snapshots?",
        "上周 garrulus 定了什么？",
        "没发的 7 个提交是哪些？",
        "how is v0.25.0 going",
        "what",
        "",
    ];
    let want: [&[&str]; 6] = [
        &["RocksDB", "snapshots"],
        &["garrulus"],
        &["没发", "提交"],
        &["v0.25.0", "going"],
        &[],
        &[],
    ];
    for (q, want) in qs.iter().zip(want) {
        assert_eq!(sturnus_matters::terms_of(q, 6), want, "{q}");
    }
}

#[test]
fn way_how_the_back_is_organised_with_what_is_in_it() {
    let _s = serial();
    let w = Way::new();
    let h = &w.h;
    h.index();
    let mo = h.m.model(&w.tasks).unwrap();
    let n: HashMap<String, Value> = mo["concepts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["id"].as_str().unwrap().to_string(), c["n"].clone()))
        .collect();
    same(
        json!([
            n["word"],
            n["step"],
            n["matter"],
            n["session"],
            n["scope"],
            n["rule"],
            n["part"]
        ]),
        json!([1, 1, 1, 1, 1, 2, 7]),
    );
    let layers: HashSet<String> = texts(mo["concepts"].as_array().unwrap(), "layer")
        .into_iter()
        .collect();
    assert_eq!(layers, set(&["yours", "shape", "raw", "own"]));
    let went = &mo["ties"][0];
    same(
        json!([
            went["from"],
            went["to"],
            went["known"],
            went["n"],
            went["how"],
            went["said"]
        ]),
        json!(["word", "matter", "counted", 1, {"steps": 1}, 0]),
    );
    assert_eq!(mo["ties"].as_array().unwrap().len(), 9);
    let known: HashSet<String> = texts(mo["ties"].as_array().unwrap(), "known")
        .into_iter()
        .collect();
    assert_eq!(known, set(&["counted", "judged"]));
}

// ---------- Secretary ----------
// What was said at the line and named no matter: how a model's reading of it is taken, where judged words went in
// the end, and what a question is answered from. No model is called here.

struct Secretary {
    h: Home,
    now: f64,
    k: String,
}

impl Secretary {
    fn new() -> Secretary {
        let h = Home::two();
        let now = now();
        let k = h.session("the app", None, now - 9000.0);
        h.say(
            &k,
            "user",
            "why does the yearly report get rewritten again and again",
            json!(now - 8000.0),
        );
        h.say(
            &k,
            "tool",
            &format!("Read({}/review.py)", h.repo("app")),
            json!(now - 7990.0),
        );
        h.say(&k, "assistant", "The yearly report asked for its months, and each month for its days, without end: each part is now written once per asking.", json!(now - 7900.0));
        let other = h.session("the library", None, now - 5000.0);
        h.say(
            &other,
            "user",
            "tidy the library",
            json!(now - 40.0 * 86400.0),
        );
        h.say(
            &other,
            "tool",
            &format!("Edit({}/util.py)", h.repo("lib")),
            json!(now - 40.0 * 86400.0 + 5.0),
        );
        h.say(
            &other,
            "assistant",
            "The yearly report is not touched here.",
            json!(now - 40.0 * 86400.0 + 9.0),
        );
        h.index();
        Secretary { h, now, k }
    }
}

fn ask_set(m: &Matters, aid: &str, state: &str, final_: Option<&str>) -> bool {
    m.ask_set(
        aid,
        state,
        final_,
        None,
        None,
        sturnus_matters::ASK_FROM,
        None,
        None,
        None,
    )
    .unwrap()
}

#[test]
fn secretary_a_reading_is_acted_on_only_as_far_as_it_is_safe() {
    let _s = serial();
    let s = Secretary::new();
    let (m, ids) = (&s.h.m, ids(&["m-1", "m-2"]));
    let jr = |reply: &str| m.judge_read(reply, &ids, None, None);
    assert_eq!(
        jr(r#"{"kind": "say", "matter": "m-1", "why": "a go-ahead"}"#),
        json!({"kind": "say", "matter": "m-1", "why": "a go-ahead", "terms": [], "days": 7})
    );
    assert_eq!(
        jr("Here you go:\n```json\n{\"kind\": \"say\", \"matter\": \"m-9\", \"why\": \"x\"}\n```")
            ["kind"],
        json!("idea")
    ); // (a matter that was not in the list: words go nowhere)
    assert_eq!(
        jr(r#"{"kind": "say", "matter": "", "why": "x"}"#)["kind"],
        json!("idea")
    );
    assert_eq!(
        jr("no idea what this is"),
        json!({"kind": "idea", "matter": "", "why": "", "terms": [], "days": 7})
    );
    assert_eq!(
        jr(r#"{"kind": "launch", "matter": "m-1"}"#)["kind"],
        json!("idea")
    );
    let j = jr(&format!(
        r#"{{"kind": "ask", "matter": "m-2", "why": "a question {{with braces}}", "terms": ["yearly report", "x", 7, "{}"], "days": 4000}}"#,
        "y".repeat(80)
    ));
    same(
        json!([
            j["kind"],
            j["matter"],
            j["terms"][0],
            j["terms"].as_array().unwrap().len(),
            j["terms"][1].as_str().unwrap().chars().count(),
            j["days"]
        ]),
        json!(["ask", "m-2", "yearly report", 2, 40, 90]),
    );
    assert_eq!(jr(r#"{"kind": "ask", "days": true}"#)["days"], json!(7));
    let show = |j: Value| {
        let r = jr(&serde_json::to_string(&merged(&json!({"kind": "show"}), j)).unwrap());
        json!([
            r["kind"],
            r.get("card").cloned().unwrap_or(Value::Null),
            r.get("span").cloned().unwrap_or(Value::Null),
            r["matter"]
        ])
    };
    assert_eq!(
        show(json!({"card": "board", "matter": "m-1"})),
        json!(["show", "board", "day", "m-1"])
    ); // (a card that is a matter's, and the matter)
    assert_eq!(
        show(json!({"card": "review", "span": "week"})),
        json!(["show", "review", "week", ""])
    );
    assert_eq!(
        show(json!({"card": "review", "span": "century"}))[2],
        json!("day")
    );
    // (no such card, or a matter's card with no matter: answered from the record instead)
    for j in [
        json!({"card": "brief"}),
        json!({"card": "brief", "matter": "m-9"}),
        json!({"card": "rm -rf"}),
        json!({}),
    ] {
        assert_eq!(show(j)[0], json!("ask"));
    }
    // (the board of all; aligning on the one most due)
    assert_eq!(
        (
            show(json!({"card": "board"})),
            show(json!({"card": "sync", "matter": "m-9"}))
        ),
        (
            json!(["show", "board", "day", ""]),
            json!(["show", "sync", "day", ""])
        )
    );
    assert!(
        jr(r#"{"kind": "say", "matter": "m-1", "card": "board"}"#)
            .get("card")
            .is_none()
    );
    let t = std::time::Instant::now();
    assert_eq!(jr(&"{".repeat(30000))["kind"], json!("idea"));
    assert_eq!(
        Matters::_json(
            r#"{"a": "a brace } in words", "b": {"c": 1}} and more"#,
            40000
        ),
        Some(json!({"a": "a brace } in words", "b": {"c": 1}}))
    );
    assert!(t.elapsed().as_secs_f64() < 2.0); // (a reply that is nothing but braces costs no time)
}

/// He asked the bot whether the session of what one matter had built was still there, to go on in it. The sessions'
/// card was no matter's: the list came up at the session last looked at, another matter's, and what he said next went
/// to that one.
#[test]
fn secretary_the_session_of_a_matter_is_asked_for_by_the_matters_name_or_by_a_page_it_built() {
    let _s = serial();
    let s = Secretary::new();
    let h = &s.h;
    h.index();
    let (app, lib) = (h.mid("app"), h.m.add("Library", None).unwrap().unwrap());
    let on = |mid: &str, url: &str, name: &str| {
        h.m.product_set(mid, &json!(url), &json!(name), None, "", None, false)
            .unwrap()
    };
    on(&app, "http://127.0.0.1:8790/", "控制台");
    on(&app, "http://127.0.0.1:22090/", "flexproxy");
    on(&lib, "http://127.0.0.1:8791/", "reader");
    let named = |t: &str| card(h.m.card_named(t, None, "", false).unwrap());
    let sa = json!(["sessions", app, "day"]);
    let sl = json!(["sessions", lib, "day"]);
    // (by the matter's own name, and by the name of a page it alone has: its session, with no model asked)
    assert_eq!(
        [
            "app 的会话",
            "打开 app 的会话",
            "app sessions",
            "打开 flexproxy 的会话",
            "flexproxy 的会话",
            "the sessions of flexproxy",
            "reader 的会话"
        ]
        .map(named),
        [
            sa.clone(),
            sa.clone(),
            sa.clone(),
            sa.clone(),
            sa.clone(),
            sa.clone(),
            sl.clone()
        ]
    );
    assert_eq!(
        ["会话", "打开会话", "sessions"].map(named),
        [
            json!(["sessions", "", "day"]),
            json!(["sessions", "", "day"]),
            json!(["sessions", "", "day"])
        ]
    ); // (no matter named: the sessions, as before)
    // (said to a matter: its own, when asked for with a verb)
    assert_eq!(
        (
            card(h.m.card_named("打开会话", None, &app, true).unwrap()),
            card(h.m.card_named("会话", None, &app, true).unwrap())
        ),
        (sa.clone(), Value::Null)
    );
    // (a page's name beside another card of a matter: that matter's card; beside nothing, or beside the product, it is the page itself, which page_named opens)
    assert_eq!(
        ["flexproxy 的看板", "flexproxy 的简报"].map(named),
        [json!(["board", app, "day"]), json!(["brief", app, "day"])]
    );
    assert_eq!(
        [
            "打开 flexproxy",
            "flexproxy",
            "flexproxy 的产品",
            "flexproxy 的会话还在吗？如果还在的话帮忙打开，我想在那里继续一些事情"
        ]
        .map(named),
        [Value::Null, Value::Null, Value::Null, Value::Null]
    );
    assert_eq!(
        page(h.m.page_named("打开 flexproxy", None, "", false).unwrap()),
        json!([app, "flexproxy"])
    );
    // (a name heard or typed a little wrong is still that page's matter, when it is near no other name)
    assert_eq!(
        [
            "打开 flexyproxy 的会话",
            "flexyproxy 的会话",
            "flexproxi sessions",
            "打开 proxyflex 的会话",
            "打开 reeder 的会话",
            "打开 library 的会话",
            "打开 librari 的会话"
        ]
        .map(named),
        [
            sa.clone(),
            sa.clone(),
            sa.clone(),
            Value::Null,
            Value::Null,
            sl.clone(),
            Value::Null
        ]
    );
    // (a name two matters have a page of names neither; a name too short to be meant is none)
    on(&lib, "http://127.0.0.1:8792/", "flexproxy");
    on(&app, "http://127.0.0.1:8793/", "ui");
    assert_eq!(
        ["flexproxy 的会话", "ui 的会话", "reader 的会话"].map(named),
        [Value::Null, Value::Null, sl.clone()]
    );
    // ---- what a model is told, and what is taken from its reading
    let cards = [
        json!({"id": app, "title": "app", "st": "idle", "last": "x"}),
        json!({"id": lib, "title": "Library", "st": "idle", "last": ""}),
    ];
    let prompt =
        h.m.judge_prompt("flexproxy的会话还在吗", &cards, None)
            .unwrap();
    assert!(prompt.contains("When they ask for the session of ONE matter"));
    assert!(prompt.contains("A matter may be meant by the name of one of its pages too"));
    assert!(prompt.contains(&format!("{app} | app | idle | x | 控制台, flexproxy, ui")));
    let po = h.m.pages_of(None).unwrap();
    let read = |card_: &str, mid: &str| {
        let r = h.m.judge_read(
            &serde_json::to_string(&json!({"kind": "show", "card": card_, "matter": mid})).unwrap(),
            &ids(&[&app, &lib]),
            Some(&po),
            None,
        );
        json!([r["card"], r["matter"]])
    };
    assert_eq!(
        [
            read("sessions", &app),
            read("sessions", ""),
            read("sessions", "m-none"),
            read("said", &app)
        ],
        [
            json!(["sessions", app]),
            json!(["sessions", ""]),
            json!(["sessions", ""]),
            json!(["said", ""])
        ]
    );
}

#[test]
fn secretary_where_judged_words_went_in_the_end_is_what_the_next_judging_is_told() {
    let _s = serial();
    let s = Secretary::new();
    let (h, now) = (&s.h, s.now);
    let m = &h.m;
    let (app, lib) = (h.mid("app"), h.mid("lib"));
    let add = |text: &str, kind: &str, matter: &str, why: &str, state: &str, at: f64| {
        m.ask_add(text, kind, matter, why, state, Some(at), None)
            .unwrap()
    };
    let a = add("ship it", "say", &app, "a go-ahead", "judged", now - 30.0);
    let b = add(
        "the helper is wrong",
        "say",
        &app,
        "a correction",
        "judged",
        now - 20.0,
    );
    let c = add(
        "maybe a dark mode",
        "say",
        &app,
        "for the app",
        "judged",
        now - 10.0,
    );
    let d = add("never sent", "say", &app, "", "judged", now - 5.0);
    assert_eq!(
        [
            ask_set(m, &a, "sent", Some(&app)),
            ask_set(m, &b, "changed", Some(&lib)),
            ask_set(m, &c, "kept", None),
            ask_set(m, &d, "dropped", None)
        ],
        [true; 4]
    );
    assert!(!ask_set(m, &a, "changed", Some(&lib))); // (a sending is noted once)
    assert!(!ask_set(m, "a-none", "sent", None));
    let e = add("once only", "say", &app, "", "judged", now - 4.0);
    let drop_judged = |aid: &str| {
        m.ask_set(
            aid,
            "dropped",
            None,
            None,
            None,
            &["judged"],
            Some("say"),
            None,
            None,
        )
        .unwrap()
    };
    // (taken in hand once; while it is, nothing else is done with it)
    assert_eq!(
        (
            m.ask_claim(&e).unwrap(),
            m.ask_claim(&e).unwrap(),
            drop_judged(&e),
            m.ask(&e).unwrap().unwrap()["state"].clone()
        ),
        (true, false, false, json!("sending"))
    );
    let q = add("a question", "ask", "", "", "answering", now - 3.0);
    assert_eq!((m.ask_claim(&q).unwrap(), drop_judged(&q)), (false, false)); // (a question is no words to send or to stop)
    m.settle().unwrap(); // (the deck starts: nothing is being sent or answered any more)
    let st = |aid: &str| m.ask(aid).unwrap().unwrap()["state"].clone();
    assert_eq!(
        (st(&e), st(&q), st(&a)),
        (json!("judged"), json!("failed"), json!("sent"))
    );
    ask_set(m, &e, "dropped", None);
    ask_set(m, &q, "failed", None);
    let l: Vec<(String, String, String, String)> = m.learned(&h.rows(), 8).unwrap();
    let sv = |x: [&str; 4]| {
        (
            x[0].to_string(),
            x[1].to_string(),
            x[2].to_string(),
            x[3].to_string(),
        )
    };
    // (what they changed first)
    assert_eq!(
        l,
        vec![
            sv(["maybe a dark mode", "", "", "kept"]),
            sv(["the helper is wrong", &lib, "lib", "changed"]),
            sv(["ship it", &app, "app", "sent"])
        ]
    );
    let cards = h.desk(json!({}), &[], now)["cards"]
        .as_array()
        .unwrap()
        .clone();
    let prompt = m.judge_prompt("and the docs too", &cards, None).unwrap();
    assert!(prompt.contains(&format!("{app} | app | idle | why does the yearly report")));
    assert!(prompt.contains(&format!(
        "- <<<the helper is wrong>>> -> matter {lib} (lib) (the person changed it to this)"
    ))); // (by its id: two matters can have one name)
    assert!(prompt.contains("- <<<maybe a dark mode>>> -> kept as an idea"));
    assert!(prompt.contains("<<<and the docs too>>>"));
}

#[test]
fn secretary_a_question_is_answered_from_what_the_record_holds_each_piece_with_its_source() {
    let _s = serial();
    let s = Secretary::new();
    let (h, now) = (&s.h, s.now);
    let m = &h.m;
    let day = sturnus_matters::py::day_text(sturnus_matters::day_start(now) + 3600.0, false);
    let body = sturnus_base::py::dumps(
        &json!({"headline": "Fixed the yearly report", "work": [{"thing": "reports", "project": "app", "did": ["each part once per asking"], "state": "done"}],
                "open": [{"what": "the phone page", "next": "try it"}], "problems": [{"what": "endless rewriting", "cause": "parts asked for parts", "fixed": true}]}),
        true,
    );
    h.book
        .review_put(
            "day",
            &day,
            &json!({"made": now, "whole": 1, "head": "Fixed the yearly report", "body": body}),
        )
        .unwrap();
    let tasks = vec![
        json!({"id": "t-1", "scope": (m.key_of)(&h.repo("app")), "scope_name": "app", "title": "Reports", "status": "done", "now": "merged", "next": "", "at": now - 100.0,
               "decisions": [{"what": "a day begins at four", "by": "user"}], "sessions": []}),
        json!({"id": "t-2", "scope": "p-other", "title": "Elsewhere", "status": "doing", "now": "x", "at": now, "decisions": [], "sessions": []}),
    ];
    let terms = |t: &str| vec![t.to_string()];
    let (text, src) = m
        .material(
            &terms("yearly report"),
            7,
            &h.mid("app"),
            &tasks,
            Some(now),
            14000,
        )
        .unwrap();
    // (what the person said and what was answered, the day's report, the matter's task; not one of forty days ago, nor another matter's task)
    same(
        pick(&json!(src), &["kind", "id"]),
        json!([
            ["turn", "S1"],
            ["turn", "S2"],
            ["review", "S3"],
            ["task", "S4"]
        ]),
    );
    same(
        json!([
            src[0]["kept"],
            src[0]["seg"],
            src[0]["n"],
            src[0]["matter"],
            src[2]["key"],
            src[3]["task"],
            src[3]["matter"]
        ]),
        json!([s.k, 1, 1, h.mid("app"), day, "t-1", h.mid("app")]),
    );
    for want in [
        "[S1] ",
        "each part is now written once per asking",
        "(in answer to: why does the yearly report get rewritten",
        &format!("[S3] the report of {day}"),
        "the person decided: a day begins at four",
        "- problem: endless rewriting; cause: parts asked for parts; solved",
    ] {
        assert!(text.contains(want), "{want}");
    }
    // (ninety days back and no matter in question: the older answer too, and the tasks that moved last)
    assert_eq!(
        m.material(&terms("yearly report"), 90, "", &tasks, Some(now), 14000)
            .unwrap()
            .1
            .len(),
        6
    );
    let (small, few) = m
        .material(
            &terms("yearly report"),
            7,
            &h.mid("app"),
            &tasks,
            Some(now),
            150,
        )
        .unwrap();
    assert_eq!(few.len(), 1); // (no more than there is room for)
    assert_eq!(
        m.material(
            &terms("nothing like it at all"),
            1,
            "m-none",
            &[],
            Some(now - 5.0 * 86400.0),
            14000
        )
        .unwrap(),
        (String::new(), vec![])
    );
    let (a, used, blocks) = m
        .answer_read(
            &serde_json::to_string(&json!({"answer": "Once [S1].", "used": 1})).unwrap(),
            &src,
            None,
        )
        .unwrap(); // (a list of sources that is none)
    assert_eq!(
        (a.as_str(), used, blocks),
        ("Once [S1].", vec![src[0].clone()], vec![])
    );
    assert!(small.chars().count() <= 150); // (marks and labels counted)
    let long = h.session("a long answer", None, now - 500.0);
    h.say(
        &long,
        "user",
        "tell me everything about the parser",
        json!(now - 400.0),
    );
    h.say(
        &long,
        "tool",
        &format!("Read({}/p.py)", h.repo("app")),
        json!(now - 399.0),
    );
    for i in 0..12 {
        // (twelve answers in one turn, each naming the thing far from its start: one piece, and the part the words stand in)
        h.say(
            &long,
            "assistant",
            &format!(
                "{}the quarterly digest is made in step {i}.{}",
                "filler ".repeat(300),
                " more".repeat(200)
            ),
            json!(now - 390.0 + i as f64),
        );
    }
    let digest = [
        json!({"id": "t-9", "scope": "p-x", "title": "Digest", "status": "done", "at": now, "results": ["digest.py", "v0.3.1"], "decisions": ["not a dict"], "sessions": []}),
    ];
    let (text2, src2) = m
        .material(&terms("quarterly digest"), 7, "", &digest, Some(now), 14000)
        .unwrap();
    assert_eq!(
        (
            src2.iter().filter(|x| x["kind"] == "turn").count(),
            text2.contains("the quarterly digest is made in step"),
            text2.contains("made: v0.3.1")
        ),
        (1, true, true)
    );
    let (answer, used, _) =
        m.answer_read(&serde_json::to_string(&json!({"answer": "Each part is written once per asking [S2]. See also [S9].", "used": ["S2", "S3", "S77"]})).unwrap(), &src, None).unwrap();
    // (only sources that were handed to it)
    assert_eq!(
        (answer.as_str(), texts(&used, "id")),
        (
            "Each part is written once per asking [S2]. See also [S9].",
            vec!["S2".to_string(), "S3".to_string()]
        )
    );
    // (an answer that came as plain words)
    assert_eq!(
        m.answer_read("Plainly: once per asking [S1].", &src, None)
            .unwrap(),
        (
            "Plainly: once per asking [S1].".to_string(),
            vec![src[0].clone()],
            vec![]
        )
    );
}

#[test]
fn secretary_what_was_asked_is_on_the_desk_with_what_became_of_it() {
    let _s = serial();
    let s = Secretary::new();
    let (h, now) = (&s.h, s.now);
    let m = &h.m;
    let a = m
        .ask_add(
            "what was fixed today",
            "ask",
            "",
            "",
            "answering",
            Some(now - 60.0),
            None,
        )
        .unwrap();
    let row = |key: &str, id: &str| {
        h.desk(json!({}), &[], now)["today"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w.get(key) == Some(&json!(id)))
            .cloned()
    };
    let r = row("ask", &a).unwrap();
    same(
        json!([r["st"], r["text"]]),
        json!(["asking", "what was fixed today"]),
    );
    let sources = json!([{"id": "S1", "kind": "review", "span": "day", "key": "2026-12-01", "label": "the report"}]);
    assert!(
        m.ask_set(
            &a,
            "answered",
            None,
            Some("The yearly report [S1]."),
            Some(&sources),
            sturnus_matters::ASK_FROM,
            None,
            None,
            None
        )
        .unwrap()
    );
    assert_eq!(row("ask", &a).unwrap()["st"], json!("asked"));
    let v = m.ask(&a).unwrap().unwrap();
    same(
        json!([
            v["state"],
            v["answer"],
            v["sources"][0]["key"],
            !v["done"].is_null()
        ]),
        json!(["answered", "The yearly report [S1].", "2026-12-01", true]),
    );
    assert_eq!(m.ask("a-none").unwrap(), None);
    let b = m
        .ask_add(
            "and yesterday",
            "ask",
            "",
            "",
            "answering",
            Some(now - 30.0),
            None,
        )
        .unwrap();
    m.ask_set(
        &b,
        "failed",
        None,
        Some("TimeoutExpired"),
        Some(&json!([])),
        sturnus_matters::ASK_FROM,
        None,
        None,
        None,
    )
    .unwrap();
    same(
        pick(
            &json!(m.asks(now - 100.0, Some("ask"), 100).unwrap()),
            &["id", "state"],
        ),
        json!([[b, "failed"], [a, "answered"]]),
    );
    // (a card called up is on the desk too, and leads to it again)
    let sh = m
        .ask_add(
            "show me the board of the app",
            "show",
            &h.mid("app"),
            "board",
            "shown",
            Some(now - 20.0),
            None,
        )
        .unwrap();
    let w = row("show", &sh).unwrap();
    same(
        json!([w["st"], w["card"], w["matter"]]),
        json!(["shown", "board", h.mid("app")]),
    );
    assert_eq!(
        m.model(&[]).unwrap()["concepts"][13]["n"],
        json!(sturnus_matters::CARDS.len())
    );
    // (read days ago, and the page was closed before it went)
    let held = m
        .ask_add(
            "change the navigation",
            "say",
            &h.mid("app"),
            "about the app's page",
            "judged",
            Some(now - 86400.0 * 3.0),
            None,
        )
        .unwrap();
    let w = row("held", &held).unwrap();
    same(
        json!([w["st"], w["text"], w["matter"], w["why"]]),
        json!([
            "held",
            "change the navigation",
            h.mid("app"),
            "about the app's page"
        ]),
    );
    ask_set(m, &held, "dropped", None);
    assert!(
        !h.desk(json!({}), &[], now)["today"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w.get("held").is_some_and(|x| !x.is_null()))
    );
}

// ---------- Kept ----------
// What the agents carry from session to session, read where they keep it; and the one change made there.

struct Kept {
    h: Home,
    claude: String,
    mem: String,
    r: Remembered,
}

impl Kept {
    fn new() -> Kept {
        let h = Home::two();
        let (claude, codex) = (format!("{}/.claude", h.home), format!("{}/.codex", h.home));
        let mem = format!("{claude}/projects/{}/memory", Remembered::enc(&h.ws));
        std::fs::create_dir_all(&mem).unwrap();
        std::fs::create_dir_all(format!("{claude}/projects/-nowhere-tmp-a-trial/memory")).unwrap();
        write(
            &format!("{mem}/reply-in-chinese.md"),
            "---\nname: reply-in-chinese\ndescription: \"Every reply in Chinese\"\nmetadata:\n  type: feedback\n  originSessionId: conv-9\n---\n\nThe fact.\n",
        );
        write(
            &format!("{mem}/the-app.md"),
            "---\nname: the-app\ndescription: What the app is\ntype: project\n---\nBody\n",
        );
        write(
            &format!("{mem}/MEMORY.md"),
            "- [Reply in Chinese](reply-in-chinese.md) — every reply\n- [The app](the-app.md) — what it is\n",
        );
        write(
            &format!("{claude}/projects/-nowhere-tmp-a-trial/memory/x.md"),
            "---\nname: x\n---\n",
        );
        write(
            &format!("{claude}/CLAUDE.md"),
            "# Mine\n\n## Copyright\n\nOne line, my name.\n\n| a | b |\n\n## Remotes\n\nFirst my own host.\n",
        );
        write(
            &format!("{claude}/skills/git-home/SKILL.md"),
            "---\nname: git-home\ndescription: Where code is pushed\n---\n# x\n",
        );
        write(
            &format!("{codex}/skills/wrangler/SKILL.md"),
            "---\nname: wrangler\ndescription: A CLI\n---\n",
        );
        write(
            &format!("{}/.claude/skills/deploy/SKILL.md", h.repo("app")),
            "No front matter: how to deploy.\n",
        );
        let r = Remembered::new(Some(&claude), Some(&codex));
        Kept { h, claude, mem, r }
    }

    fn proj(&self) -> String {
        Remembered::enc(&self.h.ws)
    }

    fn set(&self, rid: &str, on: bool) -> bool {
        self.r.rule_set(rid, &json!(on)).unwrap()
    }
}

fn read_bytes(path: &str) -> Vec<u8> {
    std::fs::read(path).unwrap()
}

#[test]
fn kept_rules_are_read_from_the_memory_files_and_the_standing_instructions() {
    let _s = serial();
    let k = Kept::new();
    let mut folders = serde_json::Map::new();
    folders.insert(k.h.ws.clone(), json!("garden"));
    let rules = k.r.rules(Some(&folders));
    // (a trial's record is left out)
    same(
        pick(
            &json!(rules),
            &["name", "type", "scope_name", "agent", "on", "file"],
        ),
        json!([
            [
                "reply-in-chinese",
                "feedback",
                "garden",
                "claude",
                true,
                true
            ],
            ["the-app", "project", "garden", "claude", true, true],
            ["Copyright", "instruction", "", "claude", true, false],
            ["Remotes", "instruction", "", "claude", true, false]
        ]),
    );
    same(
        json!([rules[0]["text"], rules[0]["origin"], rules[2]["text"]]),
        json!(["Every reply in Chinese", "conv-9", "One line, my name."]),
    );
    assert_eq!(k.r.rules(None)[0]["scope_name"], json!("workspace")); // (a folder nobody named: by its last part)
}

#[test]
fn kept_a_memory_put_aside_is_out_of_the_agent_s_index_and_comes_back_whole() {
    let _s = serial();
    let k = Kept::new();
    let mem = &k.mem;
    let rid = k.r.rules(None)[0]["id"].as_str().unwrap().to_string();
    assert!(k.set(&rid, false));
    assert_eq!(
        (
            exists(&format!("{mem}/reply-in-chinese.md")),
            exists(&format!("{mem}/reply-in-chinese.md.off")),
            read(&format!("{mem}/MEMORY.md"))
        ),
        (
            false,
            true,
            "- [The app](the-app.md) — what it is\n".to_string()
        )
    );
    let off =
        k.r.rules(None)
            .into_iter()
            .find(|x| x["name"] == "reply-in-chinese")
            .unwrap();
    same(
        json!([off["on"], off["id"]]),
        json!([false, format!("{rid}.off")]),
    );
    assert!(!k.set(&rid, false)); // (it is aside already)
    assert!(k.set(off["id"].as_str().unwrap(), true));
    assert_eq!(
        (exists(&format!("{mem}/reply-in-chinese.md")), read(&format!("{mem}/MEMORY.md"))),
        (true, "- [The app](the-app.md) — what it is\n- [Reply in Chinese](reply-in-chinese.md) — every reply\n".to_string())
    );
    let p = k.proj();
    for bad in [
        "f:../../etc/x.md".to_string(),
        format!("f:{p}/MEMORY.md"),
        "i:claude:0".into(),
        format!("f:{p}/none.md"),
        "f:nowhere/x.md".into(),
        String::new(),
    ] {
        assert!(!k.set(&bad, false), "{bad}");
    }
    assert_eq!(&read(&format!("{}/CLAUDE.md", k.claude))[..6], "# Mine");
}

#[test]
fn kept_only_plain_files_in_real_folders_under_claude_code_s_own_are_touched() {
    let _s = serial();
    let k = Kept::new();
    let (h, r, proj, claude, mem) = (&k.h, &k.r, k.proj(), &k.claude, &k.mem);
    let outside = format!("{}/outside", h.home);
    std::fs::create_dir_all(&outside).unwrap();
    for name in ["note.md", "x.md"] {
        write(&format!("{outside}/{name}"), "mine");
    }
    write(&format!("{claude}/memory/note.md"), "not a project record");
    let link = |from: &str, to: &str| std::os::unix::fs::symlink(from, to).unwrap();
    link(&outside, &format!("{claude}/projects/-linked")); // (a record that is a link to elsewhere)
    std::fs::create_dir_all(format!("{claude}/projects/-half")).unwrap();
    link(&outside, &format!("{claude}/projects/-half/memory")); // (… and one whose memory folder is)
    write(
        &format!("{claude}/projects/-afile/memory"),
        "a file where a folder is expected",
    );
    link(&format!("{outside}/note.md"), &format!("{mem}/linked.md")); // (a memory file that is a link)
    mkfifo(&format!("{mem}/wait.md")); // (… and one that is a pipe: reading it would never end)
    write(
        &format!("{mem}/two words.md"),
        "---\nname: two words\ndescription: >-\n  A description\n  over two lines\n---\n",
    );
    write(
        &format!("{mem}/MEMORY.md-notes.md"),
        "---\nname: notes\n---\n",
    );
    write(&format!("{claude}/projects/-nowhere-tmp/memory/t.md"), "x");
    let (tx, rx) = std::sync::mpsc::channel();
    let (c, x) = (claude.clone(), format!("{}/.codex", h.home));
    std::thread::spawn(move || {
        let r = Remembered::new(Some(&c), Some(&x));
        let mut names: Vec<String> = r
            .rules(None)
            .iter()
            .filter(|x| x["file"] == true)
            .map(|x| x["name"].as_str().unwrap().to_string())
            .collect();
        names.sort();
        let _ = tx.send(names);
    });
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(5)).unwrap(),
        vec!["notes", "reply-in-chinese", "the-app", "two words"]
    );
    assert_eq!(
        r.rules(None)
            .iter()
            .find(|x| x["name"] == "two words")
            .unwrap()["text"],
        json!("A description over two lines")
    );
    for bad in [
        "f:../note.md".to_string(),
        "f:-linked/x.md".into(),
        "f:-half/x.md".into(),
        format!("f:{proj}/linked.md"),
        format!("f:{proj}/wait.md"),
        format!("f:{proj}/memory.md"),
        format!("f:{proj}/Memory.MD"),
        format!("f:{proj}/../../x.md"),
        format!("f:{proj}/.aside.json"),
    ] {
        assert!(!k.set(&bad, false), "{bad}");
    }
    assert_eq!(
        (
            read(&format!("{outside}/note.md")),
            read(&format!("{outside}/x.md")),
            read(&format!("{claude}/memory/note.md")),
            exists(&format!("{mem}/MEMORY.md"))
        ),
        (
            "mine".to_string(),
            "mine".to_string(),
            "not a project record".to_string(),
            true
        )
    );
    for odd in [Value::Null, json!(0), json!("false"), json!(1)] {
        assert!(
            !r.rule_set(&format!("f:{proj}/the-app.md"), &odd).unwrap(),
            "{odd}"
        ); // (aside or back is said outright)
    }
    link(&format!("{outside}/x.md"), &format!("{mem}/.sturnus-fixed")); // (nothing written goes through a name that stands there)
    assert!(k.set(&format!("f:{proj}/two words.md"), false));
    assert_eq!(
        (
            read(&format!("{outside}/x.md")),
            exists(&format!("{mem}/two words.md.off"))
        ),
        ("mine".to_string(), true)
    );
    std::fs::create_dir_all(format!("{}/.claude/skills/leak", h.repo("app"))).unwrap();
    write(&format!("{outside}/secret.txt"), "a file of the machine");
    link(
        &format!("{outside}/secret.txt"),
        &format!("{}/.claude/skills/leak/SKILL.md", h.repo("app")),
    );
    // (a repository's skill that is a link to elsewhere is not read)
    assert_eq!(
        texts(&r.skills(&[h.repo("app")]), "name"),
        vec!["git-home", "wrangler", "deploy"]
    );
}

#[test]
fn kept_the_index_keeps_every_other_line_as_it_was_and_nothing_is_lost_on_the_way() {
    let _s = serial();
    let k = Kept::new();
    let (proj, mem) = (k.proj(), &k.mem);
    let index_path = format!("{mem}/MEMORY.md");
    write(&format!("{mem}/aa.md"), "---\nname: aa\n---\n");
    let index: &[u8] = b"# Memory\r\n- [The app](the-app.md) \xe2\x80\x94 what it is\r\n- [Reply](reply-in-chinese.md) once\r\n* [AA](aa.md)\r\n- [Reply again](./reply-in-chinese.md) twice\r\n<!-- was: (reply-in-chinese.md) -->\r\nlast line, no newline";
    std::fs::write(&index_path, index).unwrap();
    let rid = format!("f:{proj}/reply-in-chinese.md");
    assert!(k.set(&rid, false));
    // (both of its lines, and no other byte)
    assert_eq!(read_bytes(&index_path), b"# Memory\r\n- [The app](the-app.md) \xe2\x80\x94 what it is\r\n* [AA](aa.md)\r\n<!-- was: (reply-in-chinese.md) -->\r\nlast line, no newline".to_vec());
    write(
        &format!("{mem}/reply-in-chinese.md"),
        "written anew by an agent meanwhile",
    );
    assert!(!k.set(&format!("{rid}.off"), true)); // (never over a file that came to stand there)
    std::fs::remove_file(format!("{mem}/reply-in-chinese.md")).unwrap();
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(&index_path)
        .unwrap();
    std::io::Write::write_all(&mut f, b"\r\n- [New](new.md) added by an agent meanwhile").unwrap();
    drop(f);
    assert!(k.set(&format!("{rid}.off"), true));
    // (both lines back, in the index as it then was, its line ends kept)
    assert_eq!(
        read_bytes(&index_path),
        b"# Memory\r\n- [The app](the-app.md) \xe2\x80\x94 what it is\r\n* [AA](aa.md)\r\n<!-- was: (reply-in-chinese.md) -->\r\nlast line, no newline\r\n- [New](new.md) added by an agent meanwhile\r\n- [Reply](reply-in-chinese.md) once\r\n- [Reply again](./reply-in-chinese.md) twice\r\n".to_vec()
    );
    assert_eq!(
        serde_json::from_str::<Value>(&read(&format!("{mem}/.aside.json"))).unwrap(),
        json!({})
    );
    // (it stopped after the lines were kept and before the file was renamed: the same step again finishes it, and back brings the lines)
    write(
        &format!("{mem}/.aside.json"),
        &sturnus_base::py::dumps(
            &json!({"the-app.md": ["- [The app](the-app.md) — what it is\r\n"]}),
            true,
        ),
    );
    write(&index_path, "# Memory\n");
    assert!(k.set(&format!("f:{proj}/the-app.md"), false));
    assert!(k.set(&format!("f:{proj}/the-app.md.off"), true));
    assert!(read(&index_path).contains("- [The app](the-app.md) — what it is"));
    for junk in ["null", "[1]", r#"{"aa.md": "not a list"}"#, "not json"] {
        write(&format!("{mem}/.aside.json"), junk);
        assert_eq!(
            (
                k.set(&format!("f:{proj}/aa.md"), false),
                k.set(&format!("f:{proj}/aa.md.off"), true)
            ),
            (true, true),
            "{junk}"
        );
    }
    // (a file with no line in the index: only renamed)
    assert_eq!(
        (exists(&format!("{mem}/aa.md")), read(&index_path)),
        (
            true,
            "# Memory\n- [The app](the-app.md) — what it is\n".to_string()
        )
    );
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(&index_path)
        .unwrap();
    std::io::Write::write_all(&mut f, b"* [AA](aa.md)\n").unwrap();
    drop(f);
    // (two at once: each is done whole, one after the other)
    let (kr, pr) = (&k, &proj);
    let done: Vec<bool> = std::thread::scope(|s| {
        let ts: Vec<_> = ["aa", "the-app"]
            .iter()
            .map(|n| s.spawn(move || kr.set(&format!("f:{pr}/{n}.md"), false)))
            .collect();
        ts.into_iter().map(|t| t.join().unwrap()).collect()
    });
    let kept: Value = serde_json::from_str(&read(&format!("{mem}/.aside.json"))).unwrap();
    let mut names: Vec<String> = kept.as_object().unwrap().keys().cloned().collect();
    names.sort();
    let index = read(&index_path);
    assert_eq!(
        (
            done,
            names,
            index.contains("aa.md"),
            index.contains("the-app.md")
        ),
        (
            vec![true, true],
            vec!["aa.md".to_string(), "the-app.md".to_string()],
            false,
            false
        )
    );
}

#[test]
fn kept_skills_tools_and_the_whole_page() {
    let _s = serial();
    let k = Kept::new();
    let h = &k.h;
    same(
        pick(
            &json!(k.r.skills(&[h.repo("app")])),
            &["name", "agent", "scope_name", "text"],
        ),
        json!([
            ["git-home", "claude", "", "Where code is pushed"],
            ["wrangler", "codex", "", "A CLI"],
            ["deploy", "claude", "app", "No front matter: how to deploy."]
        ]),
    );
    let now = now();
    let s = h.session("the app", None, 1000.0);
    for (i, t) in [
        "".to_string(),
        format!("Edit({}/a.py)", h.repo("app")),
        "Bash(ls)".into(),
        "Bash(make)".into(),
        "mcp__x__y()".into(),
    ]
    .iter()
    .enumerate()
    {
        h.say(
            &s,
            if i == 0 { "user" } else { "tool" },
            if i == 0 { "go" } else { t },
            json!(now - 100.0 + i as f64),
        );
    }
    h.say(&s, "tool", "Bash(old)", json!(now - 40.0 * 86400.0));
    h.say(
        &s,
        "tool",
        "[Request interrupted by user]",
        json!(now - 50.0),
    ); // (no tool's call)
    h.say(&s, "tool", "Background task finished", json!(now - 49.0));
    assert_eq!(
        sturnus_matters::tools_used(&h.book, now - 30.0 * 86400.0).unwrap(),
        vec![
            json!(["Bash", 2]),
            json!(["Edit", 1]),
            json!(["mcp__x__y", 1])
        ]
    );
    h.book
        .tx(|c| Ok(c.execute("INSERT INTO segs (kept, n, kind, conv, path, began, how) VALUES (?, 1, 'claude', 'conv-9', '', ?, 'new')", rusqlite::params![s, now])?))
        .unwrap();
    h.index();
    let a =
        h.m.ask_add(
            "the helper is wrong",
            "say",
            &h.mid("app"),
            "x",
            "judged",
            Some(now - 5.0),
            None,
        )
        .unwrap();
    ask_set(&h.m, &a, "changed", Some(&h.mid("app")));
    let tasks = vec![
        json!({"id": "t-1", "scope": (h.m.key_of)(&h.repo("app")), "title": "Reports", "status": "done", "sessions": [],
                             "decisions": [{"what": "a day begins at four", "by": "user", "at": now - 50.0}, {"what": "sixty a day", "by": "agent", "at": now - 40.0}]}),
    ];
    let v = h.m.remembered(&tasks, &k.r, Some(now)).unwrap();
    // (the session a memory came from, when the record has its conversation)
    same(
        json!([
            v["rules"].as_array().unwrap().len(),
            v["rules"][0]["origin"],
            v["rules"][0]["scope_name"],
            v["decided_n"],
            pick(&v["decided"], &["what", "by", "of"])
        ]),
        json!([
            4,
            s,
            "garden",
            2,
            [
                ["sixty a day", "agent", "app"],
                ["a day begins at four", "you", "app"]
            ]
        ]),
    );
    same(
        json!([
            pick(&v["learned"], &["text", "state", "to"]),
            v["skills"].as_array().unwrap().len(),
            v["tools"][0]
        ]),
        json!([[["the helper is wrong", "changed", "app"]], 3, ["Bash", 2]]),
    );
    assert_eq!(
        (
            h.m.forget(&a).unwrap(),
            h.m.forget(&a).unwrap(),
            h.m.remembered(&tasks, &k.r, Some(now)).unwrap()["learned"].clone()
        ),
        (true, false, json!([]))
    );
}

// ---------- Fixed in 0.45.1 (faults the port had kept from the Python) ----------

/// A lightweight tag on a commit with no message has an empty subject; git's output was stripped whole, and `\x1f`
/// is white space to Python's strip, so the last tag listed lost its empty field and was left out.
#[test]
fn fixed_the_last_tag_listed_is_kept_when_its_subject_is_empty() {
    let _s = serial();
    let h = Home::new(&["app"]);
    let (app, now) = (h.repo("app"), now() as i64);
    t_date(Some(format!("{} +0000", now - 10 * 86400)));
    git(
        &app,
        &[
            "commit",
            "-q",
            "--allow-empty",
            "--allow-empty-message",
            "-m",
            "",
        ],
    );
    git(&app, &["tag", "v0.1"]); // (lightweight: its subject is the commit's, which is empty)
    t_date(Some(format!("{} +0000", now - 5 * 86400)));
    git(
        &app,
        &["commit", "-q", "--allow-empty", "-m", "the next change"],
    );
    git(&app, &["tag", "-a", "v1.0", "-m", "Release 1.0"]);
    t_date(None);
    let tags = h.m.repo.tags(&app, 6, None);
    same(
        pick(&json!(tags), &["name", "text"]),
        json!([["v1.0", "Release 1.0"], ["v0.1", ""]]),
    );
    // (the same of a commit with no message listed last: what a release added, what is not released)
    same(
        pick(
            &json!(h.m.repo.log(&app, "refs/heads/main", 2, &[])),
            &["text"],
        ),
        json!(["the next change", ""]),
    );
    let (prev, commits) = h.m.repo.release(&app, "v0.1");
    same(
        json!([prev, pick(&json!(commits), &["text"])]),
        json!(["", ["", "change 0"]]),
    );
    same(
        pick(
            &json!(h.m.repo.log(&app, "refs/tags/v0.1", 1, &[])),
            &["text"],
        ),
        json!([""]),
    );
    // (and as the only one: the oldest is the last listed whatever comes before it)
    git(&app, &["tag", "-d", "v1.0"]);
    same(
        pick(&json!(h.m.repo.tags(&app, 6, None)), &["name", "text"]),
        json!([["v0.1", ""]]),
    );
}

/// Remarks made in the same moment (a page that sends several at once) went to the session in the order of their
/// ids, which are made by chance. They go in the order they were made.
#[test]
fn fixed_remarks_made_in_the_same_moment_go_in_the_order_they_were_made() {
    let _s = serial();
    let h = Home::new(&["app"]);
    let mid = h.m.add("Remarks", None).unwrap().unwrap();
    let n = Value::Null;
    let at = now();
    let words: Vec<String> = (1..=8).map(|i| format!("remark {i}")).collect();
    let ids: Vec<String> = words
        .iter()
        .map(|w| {
            h.m.note_add(&mid, &json!(w), &json!(""), &n, &n, &n, &n, Some(at))
                .unwrap()
                .unwrap()
        })
        .collect();
    let mut by_id = ids.clone();
    by_id.sort();
    assert_ne!(
        by_id, ids,
        "(the ids happen to be in order: the test shows nothing)"
    );
    let mut asked = ids.clone();
    asked.reverse(); // (the page names them in any order)
    let (_, said, text) = h.m.notes_take(&mid, &json!(asked)).unwrap();
    assert_eq!(texts(&said, "text"), words);
    assert_eq!(texts(&said, "id"), ids);
    let lines: Vec<String> = (1..=8).map(|i| format!("{i}. remark {i}")).collect();
    assert_eq!(
        text,
        format!("Remarks on the product:\n{}", lines.join("\n"))
    );
}

// ---------- Put right by the port, held here (the Python's faults in matters.py the Rust does not have) ----------

/// `Repo.show`: a commit with an empty message raised IndexError in the Python (the output stripped of the separators
/// that held the empty fields), so its page failed. Its text and body are empty.
#[test]
fn port_a_commit_with_an_empty_message_has_a_page() {
    let _s = serial();
    let w = Way::new();
    let (h, app) = (&w.h, &w.app);
    git(
        app,
        &[
            "commit",
            "-q",
            "--allow-empty",
            "--allow-empty-message",
            "-m",
            "",
        ],
    );
    let id = git(app, &["rev-parse", "HEAD"]);
    h.index();
    let c = h.m.commit(&w.mid(), &id).unwrap().unwrap();
    same(
        json!([c["id"], c["text"], c["body"], c["by"], c["files"]]),
        json!([id, "", "", "T", []]),
    );
    assert!(c["at"].is_i64() && c["h"].as_str().is_some_and(|x| id.starts_with(x)));
    // (a subject and no body: the body empty, as before)
    git(
        app,
        &["commit", "-q", "--allow-empty", "-m", "only a subject"],
    );
    let id = git(app, &["rev-parse", "HEAD"]);
    let c = h.m.repo.show(app, &id).unwrap();
    same(json!([c["text"], c["body"]]), json!(["only a subject", ""]));
}

/// A task's decision that is no dict (a string) raised AttributeError in the Python's desk, view, model, part and
/// remembered, and the whole page failed. It is passed over in each; the decisions that are dicts are shown.
#[test]
fn port_a_decision_that_is_no_dict_is_passed_over() {
    let _s = serial();
    let w = Way::new();
    let (h, app, now) = (&w.h, w.mid(), w.now);
    h.index();
    let mut tasks = w.tasks.clone();
    let decisions = json!(["not a dict", 7, null, ["a list"], {"what": "keep it short", "by": "agent", "at": now - 600.0}]);
    tasks[4]["decisions"] = decisions;
    let desk = h.m.desk(&json!({}), &tasks, Some(now)).unwrap();
    assert_eq!(pick(&desk["decided"], &["what"]), json!(["keep it short"]));
    let view = h.view(&app, json!({}), &tasks, Some(now)).unwrap();
    assert_eq!(pick(&view["settled"], &["what"]), json!(["keep it short"]));
    let model = h.m.model(&tasks).unwrap();
    let became = model["ties"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["verb"] == "became")
        .unwrap()
        .clone();
    assert_eq!(became["n"], json!(0));
    let part =
        h.m.part(&app, "t:reports", &tasks, Some(now))
            .unwrap()
            .unwrap();
    assert_eq!(
        part["decisions"],
        json!([{"what": "keep it short", "topic": "", "by": "agent", "at": now - 600.0}])
    );
    let rem = Remembered::new(
        Some(&format!("{}/none", h.home)),
        Some(&format!("{}/none", h.home)),
    );
    let r = h.m.remembered(&tasks, &rem, Some(now)).unwrap();
    assert_eq!(pick(&r["decided"], &["what"]), json!(["keep it short"]));
}

/// A model's reply with a surrogate standing alone (`\ud800`): the Python kept the half character in `judge_read`'s
/// `why` and `terms`, and writing that `why` (ask_add) raised UnicodeEncodeError. It is left out as the reply is read,
/// and the ask is written.
#[test]
fn port_a_half_character_in_a_model_s_reply_is_left_out_and_the_ask_is_written() {
    let _s = serial();
    let h = Home::new(&["app"]);
    let j = h.m.judge_read(
        r#"{"kind": "ask", "why": "half \ud800 a char", "terms": ["ab\udfff", "cd"]}"#,
        &HashSet::new(),
        None,
        None,
    );
    assert_eq!(j["kind"], json!("ask"));
    let why = j["why"].as_str().unwrap().to_string();
    assert!(why.starts_with("half") && why.ends_with("a char"), "{why}");
    assert_eq!(j["terms"], json!(["ab", "cd"]));
    let aid =
        h.m.ask_add(
            "what is it",
            "ask",
            "",
            &why,
            "answering",
            Some(now()),
            None,
        )
        .unwrap();
    assert_eq!(h.m.ask(&aid).unwrap().unwrap()["why"], json!(why));
}

/// A `.git` file is read no further than its beginning (the Python's `read(600)` took one chunk of it; the port read it
/// whole, however large, with the record of roots held), and a path longer than any the system takes is walked up from
/// the longest folder above it that can be one (each folder on the way was remembered whole: a path of megabytes, as a
/// file handed in may name, held the deck and its memory).
#[test]
fn a_git_file_s_beginning_alone_is_read_and_an_endless_path_is_walked_from_where_a_folder_can_be() {
    let _s = serial();
    let h = Home::two();
    let lib = h.repo("lib");
    git(
        &lib,
        &[
            "worktree",
            "add",
            "-q",
            &format!("{}/lib-topic", h.ws),
            "-b",
            "topic",
        ],
    );
    // (megabytes after the line that names the checkout, some of them no text at all)
    let file = format!("{}/lib-topic/.git", h.ws);
    let mut b = std::fs::read(&file).unwrap();
    b.extend(std::iter::repeat_n(b'x', 9000));
    b.extend(b"\xff\xfe");
    b.extend(std::iter::repeat_n(b'x', 3 << 20));
    std::fs::write(&file, &b).unwrap();
    assert_eq!(
        Roots::new(Some(&h.home), &[]).of(&format!("{}/lib-topic/a.py", h.ws)),
        Some(lib.clone())
    );
    // (a character cut in two by the end of what is read: what stands before it is the text)
    let odd = format!("{}/odd", h.ws);
    std::fs::create_dir_all(&odd).unwrap();
    let mut b = format!("gitdir: {lib}/.git/worktrees/lib-topic\n").into_bytes();
    b.resize(8191, b' ');
    b.extend("是".repeat(100).as_bytes());
    std::fs::write(format!("{odd}/.git"), &b).unwrap();
    assert_eq!(
        Roots::new(Some(&h.home), &[]).of(&format!("{odd}/a.py")),
        Some(odd.clone())
    ); // (the worktree's own record names the first folder, not this one: its own checkout)
    // (a path of two megabytes under a repository: found, and at once)
    let app = h.repo("app");
    let began = std::time::Instant::now();
    assert_eq!(
        h.roots.of(&format!("{app}/{}f.py", "d/".repeat(1 << 20))),
        Some(app.clone())
    );
    assert_eq!(h.roots.of(&format!("/{}", "是".repeat(1 << 20))), None);
    assert!(began.elapsed().as_secs_f64() < 2.0, "{:?}", began.elapsed());
}

/// `Roots._top`: a `.git` file that is no UTF-8 raised UnicodeDecodeError in the Python (only OSError was caught), so
/// going through a session whose steps name a path in that folder failed, and the index with it. Such a file names
/// nothing: the folder is its own checkout.
#[test]
fn port_a_git_file_that_is_no_text_names_nothing() {
    let _s = serial();
    let h = Home::two();
    let odd = format!("{}/odd", h.ws);
    std::fs::create_dir_all(&odd).unwrap();
    std::fs::write(
        format!("{odd}/.git"),
        b"gitdir: \xff\xfe/nowhere/.git/worktrees/x\n",
    )
    .unwrap();
    assert_eq!(h.roots.of(&format!("{odd}/a.py")), Some(odd.clone()));
    // (a worktree whose own record of its folder is no text: not believed either)
    let lib = h.repo("lib");
    git(
        &lib,
        &[
            "worktree",
            "add",
            "-q",
            &format!("{}/lib-topic", h.ws),
            "-b",
            "topic",
        ],
    );
    std::fs::write(
        format!("{lib}/.git/worktrees/lib-topic/gitdir"),
        b"\xff\xfe\n",
    )
    .unwrap();
    assert_eq!(
        Roots::new(Some(&h.home), &[]).of(&format!("{}/lib-topic/a.py", h.ws)),
        Some(format!("{}/lib-topic", h.ws))
    );
    // (and a session whose steps name a path there is gone through, and the index made)
    let now = now();
    let k = h.session("the odd one", None, now - 100.0);
    h.say(&k, "user", "mend the odd one", json!(now - 90.0));
    h.say(&k, "tool", &format!("Edit({odd}/a.py)"), json!(now - 89.0));
    h.index();
    assert_eq!(h.went(&k).len(), 1);
}

/// `Remembered.rule_set`: `.aside.json` was opened before `plain_file` was asked, so a pipe standing in its place
/// would have made it wait for ever. It is asked first: a pipe there is read as nothing, and replaced by the file.
#[test]
fn port_a_pipe_where_the_lines_put_aside_are_kept_is_not_waited_on() {
    let _s = serial();
    let k = Kept::new();
    let mem = k.mem.clone();
    mkfifo(&format!("{mem}/.aside.json"));
    let rid = k.r.rules(None)[0]["id"].as_str().unwrap().to_string();
    let (tx, rx) = std::sync::mpsc::channel();
    let (claude, codex) = (k.claude.clone(), format!("{}/none", k.h.home));
    std::thread::spawn(move || {
        let r = Remembered::new(Some(&claude), Some(&codex));
        let _ = tx.send(r.rule_set(&rid, &json!(false)).unwrap());
    });
    assert!(
        rx.recv_timeout(Duration::from_secs(5))
            .expect("not waited on")
    );
    let kept: Value = serde_json::from_str(&read(&format!("{mem}/.aside.json"))).unwrap();
    assert_eq!(
        kept,
        json!({"reply-in-chinese.md": ["- [Reply in Chinese](reply-in-chinese.md) — every reply\n"]})
    );
}

/// `part`: a task's sessions were gathered in a set in the Python, so with two or more their order followed Python's
/// string hashing and changed from run to run. They come in the order the task names them, each once.
#[test]
fn port_a_task_s_sessions_come_in_the_order_it_names_them() {
    let _s = serial();
    let w = Way::new();
    let (h, app, now) = (&w.h, w.mid(), w.now);
    let names = ["zeta", "alpha", "mu", "beta"];
    for n in names {
        let k = h.session(&format!("session {n}"), None, now - 100.0);
        h.book
            .tx(|c| Ok(c.execute("UPDATE kept SET name = ? WHERE id = ?", [n, k.as_str()])?))
            .unwrap();
    }
    let sessions: Vec<Value> = ["mu", "zeta", "beta", "alpha", "mu"]
        .iter()
        .map(|n| json!({"name": n}))
        .collect();
    let p =
        h.m.part(
            &app,
            "t:reports",
            &[merged(&w.tasks[4], json!({"sessions": sessions}))],
            Some(now),
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        pick(&p["sessions"], &["title"]),
        json!([
            "session mu",
            "session zeta",
            "session beta",
            "session alpha"
        ])
    );
}

// ---------- one session, one project (new after 0.53: brief 60) ----------

/// (kept id -> the weights its steps gave each project, by the project's name)
fn sums(h: &Home, kid: &str) -> Vec<(String, i64)> {
    h.book
        .read(|c| {
            Ok(sturnus_store::py::dicts(
                c,
                "SELECT COALESCE(m.title, s.matter) t, s.hits FROM went_sum s LEFT JOIN matters m ON m.id = s.matter WHERE s.kept = ? ORDER BY s.first",
                [kid],
            )?
            .iter()
            .map(|r| (r["t"].as_str().unwrap().to_string(), r["hits"].as_i64().unwrap()))
            .collect())
        })
        .unwrap()
}

#[test]
fn one_project_a_session_is_the_project_s_its_steps_touched_most() {
    let _s = serial();
    let h = Home::two();
    let (app, lib) = (h.repo("app"), h.repo("lib"));
    let k = h.session("the parser, with a look at the library", None, 1000.0);
    h.say(&k, "user", "change the parser", json!(10));
    h.say(&k, "tool", &format!("Edit({app}/parser.py)"), json!(11));
    h.say(
        &k,
        "tool",
        &format!("Bash(cd {app} && make test)"),
        json!(12),
    );
    h.say(&k, "user", "how does the library do it", json!(20));
    h.say(&k, "tool", &format!("Read({lib}/c.py)"), json!(21));
    h.index();
    // (its last words went to the library, and it is the app's all the same: a file changed counts three, a step
    // that reads or runs one)
    assert_eq!(h.went(&k), went(&[("app", "steps"), ("lib", "steps")]));
    assert_eq!(
        sums(&h, &k),
        vec![("app".to_string(), 4), ("lib".to_string(), 1)]
    );
    assert_eq!(h.m.of_sessions().unwrap()[&k]["id"], json!(h.mid("app")));
    // (as much of its work on the other: it stays with the one it came to first)
    h.say(&k, "user", "then fix the library", json!(30));
    h.say(&k, "tool", &format!("Edit({lib}/c.py)"), json!(31));
    h.index();
    assert_eq!(
        sums(&h, &k),
        vec![("app".to_string(), 4), ("lib".to_string(), 4)]
    );
    assert_eq!(h.m.of_sessions().unwrap()[&k]["id"], json!(h.mid("app")));
    // (more of it on the other: only now it is the other's)
    h.say(&k, "tool", &format!("Edit({lib}/d.py)"), json!(32));
    h.index();
    assert_eq!(h.m.of_sessions().unwrap()[&k]["id"], json!(h.mid("lib")));
    // (a path in the person's own words counts three as well; a project only named does not count at all)
    let named = h.session("the app, the library named", None, 1100.0);
    h.say(
        &named,
        "user",
        &format!("read {app}/parser.py and tell me how it differs from lib"),
        json!(40),
    );
    h.say(&named, "tool", &format!("Read({lib}/c.py)"), json!(41));
    h.say(&named, "tool", &format!("Read({lib}/d.py)"), json!(42));
    h.index();
    assert_eq!(
        sums(&h, &named),
        vec![("app".to_string(), 3), ("lib".to_string(), 2)]
    );
    assert_eq!(
        h.m.of_sessions().unwrap()[&named]["id"],
        json!(h.mid("app"))
    );
    // (a session whose steps touched no project is where its last words went, as before: the repository of its
    // folder, or nothing but talk)
    let home = h.session("talk in the library", Some(&lib), 1200.0);
    h.say(&home, "user", "what is a parser", json!(50));
    let talk = h.session("nothing but talk", None, 1300.0);
    h.say(&talk, "user", "which projector is better", json!(60));
    h.index();
    let of = h.m.of_sessions().unwrap();
    assert!(sums(&h, &home).is_empty() && sums(&h, &talk).is_empty());
    assert_eq!(of[&home]["id"], json!(h.mid("lib")));
    assert!(!of.contains_key(&talk)); // (a session's own matter is no project)
    assert_eq!(h.went(&talk), went(&[("talk", "talk")]));
    // (the person's own placing stands over all of it)
    let launch = h.m.add("the launch", None).unwrap().unwrap();
    assert!(h.m.place(&k, &launch, "said", None).unwrap());
    assert_eq!(h.m.of_sessions().unwrap()[&k]["id"], json!(launch));
    // (a session dropped leaves no count behind)
    h.book.set(&named, &json!({"archived": now()})).unwrap();
    Book::drop(&h.book, &named).unwrap();
    h.index();
    assert!(sums(&h, &named).is_empty());
}

impl Home {
    /// A second workspace, with repositories of its own: its id, its folder, and theirs.
    fn beside(&self, name: &str, repos: &[&str]) -> (String, String, Vec<String>) {
        let ws = format!("{}/Projects/{name}", self.home);
        std::fs::create_dir_all(&ws).unwrap();
        let repos = (repos.iter().map(|r| repo(&format!("{ws}/{r}"), 1))).collect();
        let id = (self.book).space_add(name, &[ws.as_str()], None, "", None);
        (id.unwrap(), ws, repos)
    }

    /// The project a session is on, by its name, as the list has it: what it hands in is filed there too.
    #[track_caller]
    fn on(&self, kid: &str) -> Option<String> {
        let of = self.m.of_sessions().unwrap();
        let files = self.m.of_kept(kid).unwrap();
        match of.get(kid) {
            Some(m) => assert_eq!(json!(files), m["id"]),
            None => assert!(files.is_empty() || files == Matters::mid("talk", kid)),
        }
        of.get(kid).map(|m| m["title"].as_str().unwrap().into())
    }

    /// A session opened in FOLDER, with what was said and done in it, each a second after the other.
    fn told(&self, folder: &str, at: f64, all: &[(&str, &str)]) -> String {
        let k = self.session("a session", Some(folder), at);
        for (i, (who, text)) in all.iter().enumerate() {
            self.say(&k, who, text, json!(at + i as f64));
        }
        k
    }
}

/// A session is its workspace's. One that clears the disk looks into every project there is, those of other workspaces
/// too, and is about none of them, however often it looked into the largest: it stands in its own workspace by itself, and
/// so do its words.
#[test]
fn one_project_a_session_that_only_looks_into_another_workspace_s_is_on_none() {
    let _s = serial();
    let h = Home::two();
    let (_, field, its) = h.beside("field", &["pad"]);
    let (app, lib, pad) = (h.repo("app"), h.repo("lib"), &its[0]);
    let round = [
        ("user", "the disk is full".to_string()),
        (
            "tool",
            format!("Bash(du -sh {app}/target {lib}/target {pad}/target \"$HOME/Library\")"),
        ),
        ("tool", format!("Bash(git -C {app} worktree list)")),
        ("user", "clear what is left over in it".to_string()),
        (
            "tool",
            format!("Bash(rm -rf {app}/target {app}/dist {lib}/target)"),
        ),
        ("user", "how much is free now".to_string()),
        ("tool", "Bash(df -h)".to_string()),
    ];
    let round: Vec<(&str, &str)> = round.iter().map(|(w, t)| (*w, t.as_str())).collect();
    let k = h.told(&field, 1000.0, &round);
    h.index();
    assert_eq!((h.on(&k), sums(&h, &k)), (None, vec![]));
    let own = [("talk", "talk"), ("talk", "carry"), ("talk", "carry")];
    assert_eq!(h.went(&k), went(&own));
    // (no project has a word of it, and none has come to be by it)
    assert!(h.words(0.0, Some(&h.mid("app"))).is_empty());
    assert!(!h.rows().contains_key(&h.mid("app")));
    // (in the project's own workspace the one it looked into most is its project, as ever; and in no workspace)
    let nowhere = format!("{}/elsewhere", h.home);
    std::fs::create_dir_all(&nowhere).unwrap();
    for (at, folder) in [(1100.0, &h.ws), (1200.0, &nowhere)] {
        let k = h.told(folder, at, &round);
        h.index();
        assert_eq!(h.on(&k).as_deref(), Some("app"));
        let all = [("app", "steps"), ("app", "steps"), ("app", "carry")];
        assert_eq!(h.went(&k), went(&all));
    }
    // (it goes on, and changes a file of one: it is that one's, and its words go there or to the one of its own
    // workspace. The one it only looked into has none of it still)
    h.say(&k, "tool", &format!("Edit({lib}/build.sh)"), json!(1010.0));
    h.index();
    assert_eq!(h.on(&k).as_deref(), Some("lib"));
    let mut left = sums(&h, &k);
    left.sort_by_key(|s| s.1);
    assert_eq!(left, [(Matters::mid("repo", pad), 1), ("lib".into(), 5)]);
    assert_eq!(h.went(&k), went(&[("lib", "steps"); 3]));
    // (and more of its work on one of its own workspace's: of those that count, the one touched most, as ever)
    for f in ["a.md", "b.md"] {
        h.say(&k, "tool", &format!("Edit({pad}/{f})"), json!(1011.0));
    }
    h.index();
    assert_eq!(h.on(&k).as_deref(), Some("pad"));
}

/// What a session changed in a project makes it that one's, whatever workspace it is in: a file changed by a tool or a
/// patch, or work put into the repository by the shell. What only names files there, or clears some away, does not.
#[test]
fn one_project_what_a_session_changed_there_counts_in_any_workspace() {
    let _s = serial();
    let h = Home::two();
    let (_, field, its) = h.beside("field", &["pad"]);
    let (lib, pad) = (h.repo("lib"), &its[0]);
    let on = |did: &str| {
        let look = format!("Read({lib}/a.rs)");
        let all = [
            ("user", "go on"),
            ("tool", &look),
            ("tool", &look),
            ("tool", did),
        ];
        let k = h.told(&field, 1000.0, &all);
        h.index();
        h.on(&k)
    };
    for did in [
        format!("Edit({lib}/build.sh)"),
        format!("Write({lib}/how it is built (short).md)"),
        format!("apply_patch(*** Begin Patch\n*** Add File: {lib}/new file.md\n+a line)"),
        format!(
            r#"exec(await tools.exec_command({{cmd:"apply_patch <<'E'\n*** Begin Patch\n*** Update File: build.sh\n@@\nE",workdir:"{lib}"}}))"#
        ),
        format!(r#"exec({{"cmd":"cd {lib} && apply_patch <<E\n*** Update File: src/a.rs\n@@"}})"#),
        format!("Bash(git -C {lib} commit -qam 'the build')"),
        format!("Bash(cd {lib} && git add -A && git -c user.name=T commit -am x && git push)"),
        format!(
            "Bash(make -C {pad} test; (cd {lib} && GIT_EDITOR=true git rebase main) | tail -3)"
        ),
        format!("Bash(git -C \"{lib}\" merge --ff-only topic)"),
        format!(r#"exec({{"cmd":"git push","workdir":"{lib}"}})"#),
        format!(r#"shell({{"command":["bash","-lc","cd {lib} && git cherry-pick abc"]}})"#),
    ] {
        assert_eq!(on(&did).as_deref(), Some("lib"), "{did}");
    }
    for did in [
        format!("Bash(git -C {lib} log --grep commit)"),
        format!(
            "Bash(git -C {lib} merge-base a b; git -C {lib} worktree prune; git -C {lib} stash)"
        ),
        format!("Bash(rm -rf {lib}/target)"),
        format!("Bash(make -C {lib} test)"),
        format!("Bash(amail send builder \"see {lib}/a.rs, then git commit and git push\")"),
        format!("Bash(cd {lib} && ls; cd {field} && git push)"),
    ] {
        assert_eq!(on(&did), None, "{did}");
    }
    // (put into its own workspace's project, with the words from a file of the other: only the one is changed)
    assert_eq!(
        on(&format!("Bash(git -C {pad} commit -F {lib}/words.txt)")).as_deref(),
        Some("pad")
    );
    // (what a patch puts into a file of its own workspace's project names files of the other: it changed none of those)
    let patch = format!("*** Update File: {pad}/notes.md\n@@\n+see {lib}/one.py and {lib}/two.py");
    assert_eq!(
        on(&format!("apply_patch(*** Begin Patch\n{patch})")).as_deref(),
        Some("pad")
    );
}

/// What a session changed is read of the whole of what its tools were given, as the shell reads it: here the lines of
/// both agents' conversations, copied into the record as the deck copies them. The first of each goes past the end of
/// the words the record keeps of a step.
#[test]
fn one_project_what_a_step_changed_is_told_by_the_whole_of_it() {
    let _s = serial();
    let h = Home::two();
    let (_, field, its) = h.beside("field", &["pad", "My Tool"]);
    let (app, lib) = (h.repo("app"), h.repo("lib"));
    let from = |p: &str| p.replace(&format!("{}/Projects", h.home), "..");
    let (to_app, to_lib) = (from(&app), from(&lib));
    let (long, pad) = ("what is new in it ".repeat(12), "pad".to_string());
    let bash = |c: &str| {
        json!({"type": "assistant", "cwd": &field, "message": {"role": "assistant", "content": [
            {"type": "tool_use", "name": "Bash", "input": {"command": c}}]}})
    };
    let exec = |program: String| json!({"type": "response_item", "payload": {"type": "custom_tool_call", "name": "exec", "input": program}});
    let codex = |c: &str, dir: &str| {
        let given = json!({"cmd": c, "workdir": dir});
        exec(format!(
            "const r = await tools.exec_command({given}); text(r.output);"
        ))
    };
    let patch = |file: &str, more: &str| {
        format!(
            "apply_patch <<'E'\n*** Begin Patch\n*** Update File: {file}\n@@\n-a\n+b{more}\n*** End Patch\nE"
        )
    };
    // (each after two looks into the app, and one into the library)
    let on = |did: &[Value]| {
        let k = h.told(&field, 1000.0, &[("user", "go on")]);
        let mut all: Vec<Value> = ["app", "app", "lib"]
            .map(|r| bash(&format!("cat {}/a.rs", from(&h.repo(r)))))
            .to_vec();
        all.extend_from_slice(did);
        h.lines(&k, &all);
        h.index();
        h.on(&k)
    };
    let the = |name: &str| Some(name.to_string());
    let tag = format!("git -C {to_app} tag -a v2.0 -m '{long}' && git -C {to_app} push --tags");
    let release = format!("git add -A && git commit -m \"{long}\" && git push");
    for (did, want) in [
        (bash(&tag), the("app")),
        (codex(&release, &to_app), the("app")),
        (codex(&release, &app), the("app")),
        // (as Codex writes them down: quotes and line ends within the quotes of the program)
        (
            codex(&format!("git -C \"{to_app}\" push origin main"), "."),
            the("app"),
        ),
        (
            codex(&format!("cd \"{to_app}\"\ngit status\ngit push"), "."),
            the("app"),
        ),
        // (words to somebody else, a text, a search)
        (
            bash(&format!(
                "amail send builder 'then run\ngit -C {to_app} push --tags'"
            )),
            None,
        ),
        (
            codex(
                &format!("amail send builder \"git -C {to_app} fetch && git -C {to_app} push\""),
                ".",
            ),
            None,
        ),
        (
            bash(&format!(
                "cat > pad/notes.md <<'E'\n*** Update File: {to_app}/a.rs\ngit -C {to_app} push\nE"
            )),
            None,
        ),
        (
            bash(&format!("rg -F '*** Update File: {to_app}/a.rs' pad")),
            None,
        ),
        // (what only looks whether it would do)
        (
            bash(&format!("git -C {to_app} push --dry-run origin main")),
            None,
        ),
        (codex("git apply --check fix.patch", &to_app), None),
        // (a patch is of the files it names, wherever it is run)
        (codex(&patch("../lib/f0.txt", ""), &to_app), the("lib")),
        (codex(&patch("../lib/f0.txt", ""), &app), the("lib")),
        (
            bash(&format!(
                "cd {to_app} && {}",
                patch(&format!("{}/a.md", its[0]), &format!(" see {app}/a.rs"))
            )),
            the("pad"),
        ),
        (
            exec(format!(
                "await tools.apply_patch(`*** Begin Patch\n*** Update File: {to_lib}/f0.txt\n@@\n-a\n+b\n*** End Patch`)"
            )),
            the("lib"),
        ),
        // (the ways to say where)
        (
            bash(&format!(
                "git -C {to_app} -c user.name=\"Release Bot\" commit -m release"
            )),
            the("app"),
        ),
        (
            bash(&format!(
                "git -C {} -C app push",
                to_app.rsplit_once('/').unwrap().0
            )),
            the("app"),
        ),
        (
            bash(&format!(
                "git -C \"$HOME/Projects/{}\" push",
                to_app.strip_prefix("../").unwrap()
            )),
            the("app"),
        ),
        (bash(&format!("/usr/bin/git -C {to_app} push")), the("app")),
        // (a shell within the shell, which is left at its end)
        (
            bash(&format!(
                "cd pad; sh -c 'cd ../{to_app} && git log'; git push"
            )),
            Some(pad.clone()),
        ),
        (
            bash(&format!("sh -c 'cd {to_app} && git push'")),
            the("app"),
        ),
        // (a folder with a space in its name)
        (bash("cd 'My Tool' && git commit -qam x"), the("My Tool")),
        (
            json!({"type": "assistant", "cwd": &field, "message": {"role": "assistant", "content": [
            {"type": "tool_use", "name": "Write", "input": {"file_path": format!("{}/a b.md", its[1])}}]}}),
            the("My Tool"),
        ),
    ] {
        assert_eq!(on(std::slice::from_ref(&did)), want, "{did}");
    }
    // (the next step begins where the one before left the shell)
    let at = |dir: &str, c: &str| {
        let mut l = bash(c);
        l["cwd"] = json!(dir);
        l
    };
    assert_eq!(on(&[bash("cd pad"), at(&its[0], "git push")]), Some(pad));
    assert_eq!(on(&[at(&app, "git push")]), the("app"));
}

/// The project a session was opened in, or for, is its own in whatever workspace it is put.
#[test]
fn one_project_the_one_a_session_was_opened_in_or_for_counts_in_any_workspace() {
    let _s = serial();
    let h = Home::two();
    let (space, field, its) = h.beside("field", &["pad"]);
    let (app, lib) = (h.repo("app"), h.repo("lib"));
    let look = |p: &str| format!("Read({p}/a.rs)");
    let in_it = h.told(
        &app,
        1000.0,
        &[
            ("user", "how does it stand"),
            ("tool", "Bash(git status)"),
            ("tool", &look(&app)),
            ("user", "and the library"),
            ("tool", &look(&lib)),
        ],
    );
    h.book.set(&in_it, &json!({"space": space})).unwrap();
    h.index();
    assert_eq!(h.on(&in_it).as_deref(), Some("app"));
    assert_eq!(h.went(&in_it), went(&[("app", "steps"), ("app", "carry")]));
    // (it looks more into another, of that workspace or of neither: it is on that one no more than before)
    for _ in 0..3 {
        h.say(&in_it, "tool", &look(&lib), json!(1010.0));
    }
    h.index();
    assert_eq!(h.on(&in_it).as_deref(), Some("app"));
    let for_it = h.session("for the app", Some(&field), 1100.0);
    assert!(h.m.place(&for_it, &h.mid("app"), "start", None).unwrap());
    for (who, text) in [
        ("user", "go on with it".to_string()),
        ("tool", look(&its[0])),
        ("tool", look(&app)),
        ("tool", look(&app)),
    ] {
        h.say(&for_it, who, &text, json!(1101.0));
    }
    h.index();
    assert_eq!(h.on(&for_it).as_deref(), Some("app"));
    assert_eq!(h.went(&for_it), went(&[("app", "steps")]));
}

/// In a session about a project of its own workspace, what was said while the agent only looked into another workspace's
/// was said for the session's project. A look into another of its own workspace's takes the words there, as ever.
#[test]
fn one_project_words_do_not_go_to_another_workspace_s_that_was_only_looked_into() {
    let _s = serial();
    let h = Home::two();
    let (_, field, its) = h.beside("field", &["pad", "kit"]);
    let app = h.repo("app");
    let k = h.told(
        &field,
        1000.0,
        &[
            ("user", &format!("do it as {app}/README.md has it")),
            ("tool", &format!("Read({app}/README.md)")),
            ("user", "change the pad so"),
            ("tool", &format!("Edit({}/a.rs)", its[0])),
            ("tool", &format!("Edit({}/b.rs)", its[0])),
            ("user", "how does the app test it"),
            ("tool", &format!("Read({app}/tests.rs)")),
            ("user", "and the kit"),
            ("tool", &format!("Read({}/tests.rs)", its[1])),
        ],
    );
    h.index();
    assert_eq!(h.on(&k).as_deref(), Some("pad"));
    assert_eq!(
        h.went(&k),
        went(&[
            ("pad", "lead"),
            ("pad", "steps"),
            ("pad", "carry"),
            ("kit", "steps")
        ])
    );
    assert!(h.words(0.0, Some(&h.mid("app"))).is_empty());
}

/// Which projects count for a session goes by the workspace it is in now, whose each folder is now, and which projects are
/// one now: when one of these has changed it is gone through again, also where nothing was said since.
#[test]
fn one_project_a_session_is_read_again_when_the_workspaces_have_changed() {
    let _s = serial();
    let h = Home::two();
    let (space, field, its) = h.beside("field", &["pad"]);
    let app = h.repo("app");
    let look = format!("Read({app}/a.rs)");
    let k = h.told(
        &field,
        1000.0,
        &[("user", "how is it done"), ("tool", &look)],
    );
    let nowhere = format!("{}/elsewhere", h.home);
    std::fs::create_dir_all(&nowhere).unwrap();
    let free = h.told(&nowhere, 1100.0, &[("user", "and here"), ("tool", &look)]);
    let work = format!("Edit({}/a.rs)", its[0]);
    h.told(&field, 1200.0, &[("user", "the pad"), ("tool", &work)]);
    let was = |on: Option<&str>, again: usize| {
        assert_eq!((h.index(), h.index()), (again, 0));
        assert_eq!(h.on(&k).as_deref(), on);
        assert_eq!(h.on(&free).as_deref(), Some("app"));
        // (asked about by itself, it is read by the same, and once)
        assert!(!h.m.index_one(&k, None).unwrap());
    };
    was(None, 3);
    // (moved by the person into the project's workspace, and back)
    h.book.set(&k, &json!({"space": h.space})).unwrap();
    was(Some("app"), 1);
    h.book.set(&k, &json!({"space": space})).unwrap();
    assert!(h.m.index_one(&k, None).unwrap());
    was(None, 0);
    // (gone through by a program from before this, one that was gone back to for a while: it did not note by what, and
    // counted what was only looked into)
    let old = |c: &rusqlite::Connection| {
        let app = h.mid("app");
        c.execute("UPDATE went SET matter = ? WHERE kept = ?", [&app, &k])?;
        c.execute("UPDATE went_seen SET within = NULL WHERE kept = ?", [&k])?;
        c.execute("INSERT INTO went_sum VALUES (?, ?, 1, 1)", [&k, &app])?;
        Ok(())
    };
    h.book.tx(old).unwrap();
    was(None, 1);
    h.book.tx(old).unwrap();
    assert!(h.m.index_one(&k, None).unwrap());
    was(None, 0);
    // (the project's folder given to its workspace, and taken away again: every session in a workspace is read again, one
    // in none is not)
    h.book.place_add(&space, &app).unwrap();
    was(Some("app"), 2);
    h.book.place_drop(&space, &app).unwrap();
    was(None, 2);
    // (the two projects made one: it is in both workspaces)
    let pad = Matters::mid("repo", &its[0]);
    assert!(
        h.m.set(&h.mid("app"), None, None, Some(&pad), None)
            .unwrap()
    );
    assert_eq!((h.index(), h.index()), (2, 0));
    assert_eq!(h.on(&k).as_deref(), Some("pad"));
    assert_eq!(h.went(&k), went(&[("app", "steps")]));
}

/// A project is in the workspace with the nearest folder above it, and in both where two have that folder; one that was
/// archived takes nothing from the others.
#[test]
fn one_project_of_workspaces_one_inside_the_other_the_nearest_has_the_project() {
    let _s = serial();
    let h = Home::two();
    let (_, field, its) = h.beside("field", &["pad"]);
    let all = format!("{}/Projects", h.home);
    let outer = repo(&format!("{all}/other"), 1);
    let id = h
        .book
        .space_add("all", &[all.as_str()], None, "", None)
        .unwrap();
    let in_space = |space: &str, folder: &str, p: &str| {
        let look = format!("Read({p}/a.rs)");
        let k = h.told(
            folder,
            1000.0,
            &[("user", "how is it done"), ("tool", &look)],
        );
        h.book.set(&k, &json!({"space": space})).unwrap();
        h.index();
        h.on(&k)
    };
    assert_eq!(in_space(&id, &all, &its[0]), None);
    assert_eq!(in_space(&id, &all, &h.repo("app")), None);
    assert_eq!(in_space(&id, &all, &outer).as_deref(), Some("other"));
    // (a workspace kept in …/garden/workspace is what …/garden is for)
    let near = repo(&format!("{all}/garden/tool"), 1);
    assert_eq!(in_space(&id, &all, &near), None);
    assert_eq!(in_space(&h.space, &h.ws, &near).as_deref(), Some("tool"));
    h.book.space_set(&h.space, None, None, Some(true)).unwrap();
    assert_eq!(in_space(&id, &all, &h.repo("lib")).as_deref(), Some("lib"));
    assert_eq!(
        in_space(&h.space, &h.ws, &h.repo("lib")).as_deref(),
        Some("lib")
    );
    // (one folder, written in two ways on a disk that ignores the case of letters)
    if cfg!(target_os = "macos") {
        let again = field.replace("/Projects/", "/projects/");
        let other = h
            .book
            .space_add("Field", &[again.as_str()], None, "", None)
            .unwrap();
        assert_eq!(in_space(&other, &field, &its[0]).as_deref(), Some("pad"));
    }
}

/// The list and what a session hands in say the same of a session that is on no project by its steps: its last word is
/// the last in the record, also where the clock said something else.
#[test]
fn one_project_the_last_word_is_the_last_in_the_record() {
    let _s = serial();
    let h = Home::two();
    let archive = h.m.add("archive", None).unwrap().unwrap();
    let k = h.told(&h.ws, 2000.0, &[("user", "what is there")]);
    let later = [json!({"who": "user", "text": "put this away", "at": 1500.0})];
    let file = format!("{}/next.jsonl", h.home);
    h.book.say(&k, 2, &file, 0, &later, 0, false).unwrap();
    h.index();
    assert!(h.m.r#move(&k, 2, 1, &archive).unwrap());
    assert_eq!(h.on(&k).as_deref(), Some("archive"));
}

#[test]
fn one_project_a_folder_kept_without_git_is_a_project() {
    let _s = serial();
    let h = Home::two();
    let (r, ws) = (&h.roots, h.ws.clone());
    h.index(); // (the workspaces' folders are told to the roots)
    let atlas = format!("{ws}/atlas");
    write(&format!("{atlas}/chapters/one.md"), "one");
    write(
        &format!("{ws}/notes.md"),
        "a file right in the workspace's folder",
    );
    write(&format!("{ws}/output/report.txt"), "handed out");
    write(&format!("{ws}/.cache/x"), "hidden");
    let kit = repo(&format!("{ws}/kit-workspace/repos/kit"), 1);
    write(&format!("{ws}/kit-workspace/docs/plan.md"), "a plan");
    let held = repo(&format!("{ws}/shelf/tool"), 1);
    write(&format!("{ws}/shelf/readme.md"), "what is on the shelf");
    // (the folder right inside the workspace's, for anything in it; a file that is not there too)
    assert_eq!(
        r.project(&format!("{atlas}/chapters/one.md")),
        Some(atlas.clone())
    );
    assert_eq!(
        r.project(&format!("{atlas}/chapters/two.md")),
        Some(atlas.clone())
    );
    assert_eq!(r.project(&atlas), Some(atlas.clone()));
    assert_eq!(r.of(&atlas), None); // (no repository: what needs git is not asked of it)
    // (no project: a file right in the workspace's folder, the workspace's folder, a folder that is not there, one
    // where things are only put by its name, a hidden one, anything outside the workspaces)
    for p in [
        format!("{ws}/notes.md"),
        ws.clone(),
        format!("{ws}/nowhere/a.md"),
        format!("{ws}/output/report.txt"),
        format!("{ws}/.cache/x"),
        format!("{}/elsewhere/a.md", h.home),
    ] {
        assert_eq!(r.project(&p), None, "{p}");
    }
    // (a folder that holds repositories, right inside it or one folder down, is where projects are kept: the
    // repositories are the projects)
    assert_eq!(r.project(&format!("{ws}/kit-workspace/docs/plan.md")), None);
    assert_eq!(r.project(&format!("{kit}/src/a.rs")), Some(kit.clone()));
    assert_eq!(r.project(&format!("{ws}/shelf/readme.md")), None);
    assert_eq!(r.project(&format!("{held}/a.rs")), Some(held));
    // (a repository's files are its own, as ever)
    assert_eq!(
        r.project(&format!("{}/x.py", h.repo("app"))),
        Some(h.repo("app"))
    );

    // (a session that works on it from the workspace's folder, as Codex does: by paths from there)
    let k = h.session("chapter one", None, 1000.0);
    h.say(&k, "user", "write chapter one of the atlas", json!(10));
    h.say(
        &k,
        "tool",
        "exec(/bin/zsh -lc 'cd atlas && ls chapters')",
        json!(11),
    );
    h.say(
        &k,
        "tool",
        "exec(/bin/zsh -lc 'cat atlas/chapters/one.md')",
        json!(12),
    );
    h.say(
        &k,
        "tool",
        "apply_patch(*** Begin Patch\n*** Update File: atlas/chapters/one.md\n@@)",
        json!(13),
    );
    // (and one opened in its folder, with nothing but talk)
    let home = h.session("talk about the atlas", Some(&atlas), 1100.0);
    h.say(&home, "user", "what should chapter two say", json!(20));
    h.index();
    assert_eq!(h.went(&k), went(&[("atlas", "steps")]));
    assert_eq!(sums(&h, &k), vec![("atlas".to_string(), 5)]);
    assert_eq!(h.went(&home), went(&[("atlas", "home")]));
    let of = h.m.of_sessions().unwrap();
    let mid = Matters::mid("repo", &atlas);
    assert_eq!(
        (&of[&k]["id"], &of[&home]["id"]),
        (&json!(mid), &json!(mid))
    );
    let row = &h.rows()[&mid];
    assert_eq!(
        (&row["kind"], &row["key"], &row["title"]),
        (&json!("repo"), &json!(atlas), &json!("atlas"))
    );
    // (given a repository later, it is the same project: known by its folder)
    git_init(&atlas);
    let later = Roots::new(Some(&h.home), std::slice::from_ref(&ws));
    assert_eq!(later.of(&atlas), Some(atlas.clone()));
    assert_eq!(
        later.project(&format!("{atlas}/chapters/one.md")),
        Some(atlas.clone())
    );
}

#[test]
fn one_project_paths_from_the_session_s_folder_are_read_in_any_step() {
    let _s = serial();
    let h = Home::two();
    let (r, ws, app, lib) = (&h.roots, h.ws.clone(), h.repo("app"), h.repo("lib"));
    h.index();
    std::fs::create_dir_all(format!("{app}/src")).unwrap();
    std::fs::create_dir_all(format!("{ws}/atlas/chapters")).unwrap();
    // (a path that begins with a folder there, `cd` and `-C`: each path once)
    assert_eq!(
        r.in_text("exec(/bin/zsh -lc 'sed -n 1,20p app/a.py lib/c.py')", &ws),
        vec![app.clone(), lib.clone()]
    );
    assert_eq!(
        r.in_text("exec(mkdir -p atlas; cd atlas && npm test)", &ws),
        vec![format!("{ws}/atlas")]
    );
    assert_eq!(r.in_text("exec(git -C lib status)", &ws), vec![lib.clone()]);
    assert_eq!(
        r.in_text("exec(cat app/a.py; cat app/a.py)", &ws),
        vec![app.clone()]
    );
    assert_eq!(
        r.in_text("exec(run --out=app/a.py)", &ws),
        vec![app.clone()]
    );
    // (what a file tool names is not counted a second time for the words that name it)
    assert_eq!(r.in_text("Edit(src/a.py)", &app), vec![app.clone()]);
    assert_eq!(
        r.in_text(
            "apply_patch(*** Begin Patch\n*** Update File: app/a.py\n@@)",
            &ws
        ),
        vec![app.clone()]
    );
    // (no path from the folder: one that begins with no folder there, part of an address or of a longer path, one
    // from above or from the home, a word alone; and nothing where the folder is not known)
    for step in [
        "exec(git log origin/main)",
        "exec(curl https://example.com/app/a.py)",
        "exec(ls ../app/src)",
        "exec(ls ~/app/a.py)",
        "exec(echo app lib)",
        "exec(ls $HOME/app/a.py)",
    ] {
        assert_eq!(r.in_text(step, &ws), Vec::<String>::new(), "{step}");
    }
    assert_eq!(r.in_text("exec(cat app/a.py)", ""), Vec::<String>::new());
    // (a step in a session's words: the project is found by them)
    let k = h.session("by paths from the folder", None, 1000.0);
    h.say(&k, "user", "run the tests", json!(10));
    h.say(
        &k,
        "tool",
        "exec(/bin/zsh -lc 'cd lib && make test')",
        json!(11),
    );
    h.index();
    assert_eq!(h.went(&k), went(&[("lib", "steps")]));
    assert_eq!(h.m.of_sessions().unwrap()[&k]["id"], json!(h.mid("lib")));
}

#[test]
fn one_project_a_record_gone_through_by_other_rules_is_gone_through_again_once() {
    let _s = serial();
    let h = Home::two();
    let (app, lib) = (h.repo("app"), h.repo("lib"));
    let k = h.session("the app", None, 1000.0);
    h.say(&k, "user", "change the parser", json!(10));
    h.say(&k, "tool", &format!("Edit({app}/parser.py)"), json!(11));
    h.say(&k, "user", "how does the library do it", json!(20));
    h.say(&k, "tool", &format!("Read({lib}/c.py)"), json!(21));
    let other = h.session("the library", None, 1100.0);
    h.say(&other, "user", "the library", json!(30));
    h.say(&other, "tool", &format!("Read({lib}/c.py)"), json!(31));
    // (a new record is under these rules from the start: gone through once, and not again)
    assert_eq!(
        h.book.meta(TRACED_KEY, None).unwrap().as_deref(),
        Some(TRACED_BY)
    );
    assert_eq!((h.index(), h.index()), (2, 0));
    assert_eq!(h.m.of_sessions().unwrap()[&k]["id"], json!(h.mid("app")));
    // (a record from before them: no word of the rules, no count of what the steps touched. Until it is gone
    // through, each session is where its last words went, as it was then)
    for before in [None, Some("1")] {
        h.book
            .tx(|c| {
                c.execute("DELETE FROM went_sum", [])?;
                c.execute("DELETE FROM meta WHERE key = ?", [TRACED_KEY])?;
                Ok(())
            })
            .unwrap();
        if let Some(b) = before {
            h.book.meta(TRACED_KEY, Some(b)).unwrap();
        }
        // (opened again, as a deck that comes up does: it is not taken for a new one)
        let m = Matters::new(h.book.clone(), Some(h.roots.clone()), None, None).unwrap();
        assert_eq!(h.book.meta(TRACED_KEY, None).unwrap().as_deref(), before);
        assert_eq!(m.of_sessions().unwrap()[&k]["id"], json!(h.mid("lib")));
        assert_eq!(m.index(false, None, false, false).unwrap(), 2);
        assert_eq!(
            h.book.meta(TRACED_KEY, None).unwrap().as_deref(),
            Some(TRACED_BY)
        );
        assert_eq!(m.of_sessions().unwrap()[&k]["id"], json!(h.mid("app")));
        assert_eq!(m.index(false, None, false, false).unwrap(), 0);
        assert_eq!(h.went(&k), went(&[("app", "steps"), ("lib", "steps")]));
    }
    // (asked about by itself before that has begun, a session is gone through then: what is done by the answer is done by
    // these rules. And the going-through of all comes to it once more)
    let stale = || {
        h.book
            .tx(|c| Ok(c.execute("DELETE FROM went_sum", [])?))
            .unwrap();
        h.book.meta(TRACED_KEY, Some("3")).unwrap();
        Matters::new(h.book.clone(), Some(h.roots.clone()), None, None).unwrap()
    };
    let m = stale();
    assert_eq!(m.of_kept(&k).unwrap(), h.mid("lib"));
    assert!(m.index_one(&k, None).unwrap());
    assert_eq!(m.of_kept(&k).unwrap(), h.mid("app"));
    assert_eq!(m.index(false, None, false, false).unwrap(), 2);
    assert!(!m.index_one(&k, None).unwrap());
    // (broken off after the first, and the other dropped from the record before its turn came: nothing of it is left)
    let m = stale();
    h.book
        .tx(|c| {
            Ok(c.execute_batch(&format!(
                "CREATE TRIGGER stop BEFORE INSERT ON went_seen WHEN NEW.kept = '{other}' BEGIN SELECT RAISE(ABORT, 'off'); END"
            ))?)
        })
        .unwrap();
    assert!(m.index(false, None, false, false).is_err());
    h.book
        .tx(|c| Ok(c.execute_batch("DROP TRIGGER stop")?))
        .unwrap();
    assert_eq!(h.went(&k), went(&[("app", "steps"), ("lib", "steps")]));
    h.book.set(&other, &json!({"archived": now()})).unwrap();
    Book::drop(&h.book, &other).unwrap();
    assert_eq!(m.index(false, None, false, false).unwrap(), 0);
    assert!(h.went(&other).is_empty());
    assert!(!m.of_sessions().unwrap().contains_key(&other));
}

/// (the record opened by a program that has just come up: nothing of the disk remembered)
fn again(h: &Home) -> Matters {
    let roots = Arc::new(Roots::new(Some(&h.home), &[]));
    Matters::new(h.book.clone(), Some(roots), None, None).unwrap()
}

/// A project is known by its folder: what was done in it stays its own when the folder is renamed, moved or deleted
/// and the record is gone through again (as after an upgrade, when every session is). The person's name for it, their
/// merge of it and their placing of a session stand. Until 0.53.0 a session with no new words was never gone through
/// again, so this could not be seen; the going-through after the upgrade would have taken the project from every
/// session of a folder that is gone.
#[test]
fn one_project_a_folder_that_is_gone_is_still_its_project_s() {
    let _s = serial();
    let h = Home::two();
    let (app, lib, ws) = (h.repo("app"), h.repo("lib"), h.ws.clone());
    let k = h.session("the parser", None, 1000.0);
    h.say(&k, "user", "change the parser", json!(10));
    h.say(&k, "tool", &format!("Edit({app}/parser.py)"), json!(11));
    // (an agent that names its files from the workspace's folder)
    let c = h.session("the parser, from above", None, 1100.0);
    h.say(&c, "user", "and its tests", json!(20));
    h.say(
        &c,
        "tool",
        "apply_patch(*** Begin Patch\n*** Update File: app/test_parser.py\n@@)",
        json!(21),
    );
    h.say(
        &c,
        "tool",
        "exec(/bin/zsh -lc 'cat app/parser.py')",
        json!(22),
    );
    // (one the person placed on another project, whatever its steps touched)
    let p = h.session("placed by the person", None, 1200.0);
    h.say(&p, "user", "the parser again", json!(30));
    h.say(&p, "tool", &format!("Edit({app}/parser.py)"), json!(31));
    assert_eq!(h.index(), 3);
    let launch = h.m.add("the launch", None).unwrap().unwrap();
    assert!(h.m.place(&p, &launch, "said", None).unwrap());
    // (the person's own project, and the repository's matter merged into it)
    let work = h.m.add("the parser work", None).unwrap().unwrap();
    assert!(
        h.m.set(&h.mid("app"), None, None, Some(&work), None)
            .unwrap()
    );
    let of = h.m.of_sessions().unwrap();
    assert_eq!(
        (&of[&k]["id"], &of[&c]["id"], &of[&p]["id"]),
        (&json!(work), &json!(work), &json!(launch))
    );
    // (the folder renamed: nothing is at the old path any more. And the record gone through again by a program
    // that has just come up, as after an upgrade)
    std::fs::rename(&app, format!("{ws}/parser")).unwrap();
    h.book.meta(TRACED_KEY, Some("1")).unwrap();
    let m = again(&h);
    assert_eq!(m.index(false, None, false, false).unwrap(), 3);
    assert_eq!(h.went(&k), went(&[("app", "steps")]));
    assert_eq!(h.went(&c), went(&[("app", "steps")]));
    assert_eq!(h.went(&p), went(&[("the launch", "placed")]));
    assert_eq!(sums(&h, &k), vec![("app".to_string(), 3)]);
    assert_eq!(sums(&h, &c), vec![("app".to_string(), 4)]);
    let of = m.of_sessions().unwrap();
    assert_eq!(
        (&of[&k]["id"], &of[&c]["id"], &of[&p]["id"]),
        (&json!(work), &json!(work), &json!(launch))
    );
    // (the folder under its new name is a project from the first step in it; a folder that is there says for itself
    // what it is, and a path that was never any project's is none's)
    let n = h.session("under its new name", None, 1300.0);
    h.say(&n, "user", "go on", json!(40));
    h.say(
        &n,
        "tool",
        &format!("Edit({ws}/parser/parser.py)"),
        json!(41),
    );
    assert_eq!(m.index(false, None, false, false).unwrap(), 1);
    assert_eq!(h.went(&n), went(&[("parser", "steps")]));
    let r = Roots::new(Some(&h.home), std::slice::from_ref(&ws));
    r.know([app.as_str(), lib.as_str()]);
    assert_eq!(r.project(&format!("{app}/parser.py")), Some(app.clone()));
    assert_eq!(r.of(&format!("{app}/parser.py")), None); // (what needs git is not sent to a folder that is gone)
    assert_eq!(r.project(&format!("{lib}/c.py")), Some(lib));
    assert_eq!(r.project(&format!("{ws}/never/a.py")), None);
}

/// A session's own matter that the person merged into a project of theirs is their word on that whole session. When
/// the record is gone through again by rules that find the session a project of its folder, the merge is kept as what
/// it meant: the session placed on that project. No second project appears for it, and the person can take it back.
#[test]
fn one_project_a_session_s_own_matter_merged_by_the_person_is_kept_as_its_placing() {
    let _s = serial();
    let h = Home::two();
    let atlas = format!("{}/atlas", h.ws);
    // (a session in a folder that was no project by the older rules — here: not there yet — is its own matter)
    let k = h.session("chapter one", Some(&atlas), 1000.0);
    h.say(&k, "user", "what should chapter one say", json!(10));
    h.say(&k, "tool", "exec(/bin/zsh -lc 'ls')", json!(11));
    assert_eq!(h.index(), 1);
    assert_eq!(h.went(&k), went(&[("talk", "talk")]));
    let research = h.m.add("Research", None).unwrap().unwrap();
    assert!(
        h.m.set(&Matters::mid("talk", &k), None, None, Some(&research), None)
            .unwrap()
    );
    assert_eq!(h.m.of_sessions().unwrap()[&k]["id"], json!(research));
    // (another whose own matter they merged, and which then went on to work in a repository: it was that
    // repository's by its last word, and is not placed)
    let l = h.session("first a question", None, 1050.0);
    h.say(&l, "user", "which library reads this", json!(12));
    assert_eq!(h.index(), 1);
    assert!(
        h.m.set(&Matters::mid("talk", &l), None, None, Some(&research), None)
            .unwrap()
    );
    h.say(&l, "user", "then change it", json!(13));
    h.say(
        &l,
        "tool",
        &format!("Edit({}/c.py)", h.repo("lib")),
        json!(14),
    );
    assert_eq!(h.index(), 1);
    assert_eq!(h.m.of_sessions().unwrap()[&l]["id"], json!(h.mid("lib")));
    // (the folder is there now, a thing kept without git: by these rules a project. The record, as one from
    // before these rules, is opened by a program that has them, and gone through again)
    write(&format!("{atlas}/chapters/one.md"), "one");
    let older = |h: &Home| {
        h.book.meta(TRACED_KEY, Some("1")).unwrap();
        h.book
            .tx(|c| Ok(c.execute("DELETE FROM meta WHERE key = ?", [MERGES_KEY])?))
            .unwrap();
    };
    older(&h);
    let m = again(&h);
    // (kept as a placing when the record is opened, before anything asks by the new rules)
    assert_eq!(m.of_kept(&k).unwrap(), research);
    assert_eq!(m.index(false, None, false, false).unwrap(), 2);
    assert_eq!(h.went(&k), went(&[("Research", "placed")]));
    assert_eq!(m.of_sessions().unwrap()[&k]["id"], json!(research));
    assert_eq!(m.of_kept(&k).unwrap(), research);
    assert_eq!(sums(&h, &k), vec![]);
    let folder_s = Matters::mid("repo", &atlas);
    assert!(!h.rows().contains_key(&folder_s), "a second project for it");
    assert_eq!(m.of_sessions().unwrap()[&l]["id"], json!(h.mid("lib")));
    // (another session of that folder is the folder's project's, as the rules say)
    let other = h.session("chapter two", Some(&atlas), 1100.0);
    h.say(&other, "user", "and chapter two", json!(20));
    assert_eq!(m.index(false, None, false, false).unwrap(), 1);
    assert_eq!(h.went(&other), went(&[("atlas", "home")]));
    // (and the person takes their word back: the session is the folder's too)
    assert!(m.place(&k, "", "said", None).unwrap());
    assert_eq!(h.went(&k), went(&[("atlas", "home")]));
    assert_eq!(m.of_sessions().unwrap()[&k]["id"], json!(folder_s));
    // (taken back, it is not made again: not when the record is opened again, nor when a later program goes
    // through it by other rules)
    h.book.meta(TRACED_KEY, Some("1")).unwrap();
    let m = again(&h);
    assert_eq!(m.index(false, None, false, false).unwrap(), 3);
    assert_eq!(h.went(&k), went(&[("atlas", "home")]));
    assert_eq!(m.of_sessions().unwrap()[&k]["id"], json!(folder_s));
}

/// A step that names no file of any project is done where the session stands: it counts for the project of the
/// session's own folder. A session opened in a project is not moved by the one file of another it looked at. Word by
/// word nothing changes.
#[test]
fn one_project_a_step_that_names_no_file_counts_for_the_project_the_session_stands_in() {
    let _s = serial();
    let h = Home::two();
    let (app, lib) = (h.repo("app"), h.repo("lib"));
    let k = h.session("the tests", Some(&app), 1000.0);
    h.say(&k, "user", "run the tests until they pass", json!(10));
    for n in 0..3 {
        h.say(&k, "tool", "Bash(cargo test)", json!(11 + n));
    }
    h.say(&k, "tool", &format!("Read({lib}/c.py)"), json!(15));
    // (the same from the workspace's folder, which is no project: the commands count for none)
    let above = h.session("the tests, from above", None, 1100.0);
    h.say(&above, "user", "run the tests", json!(20));
    h.say(&above, "tool", "Bash(cargo test)", json!(21));
    h.say(&above, "tool", &format!("Read({lib}/c.py)"), json!(22));
    assert_eq!(h.index(), 2);
    assert_eq!(
        sums(&h, &k),
        vec![("app".to_string(), 3), ("lib".to_string(), 1)]
    );
    assert_eq!(sums(&h, &above), vec![("lib".to_string(), 1)]);
    let of = h.m.of_sessions().unwrap();
    assert_eq!(
        (&of[&k]["id"], &of[&above]["id"]),
        (&json!(h.mid("app")), &json!(h.mid("lib")))
    );
    assert_eq!(h.went(&k), went(&[("lib", "steps")]));
    // (what a file handed in, a page shown and a story go by says the same as the list)
    assert_eq!(h.m.of_kept(&k).unwrap(), h.mid("app"));
    assert_eq!(h.m.of_kept(&above).unwrap(), h.mid("lib"));
    // (a session that goes to work elsewhere: opened in app, it goes into lib and changes a file there. Where the
    // commands after that are run is not known: they count for none, and the session is lib's, however many
    // they are)
    let moved = h.session("moved on", Some(&app), 1200.0);
    h.say(&moved, "user", "now the library", json!(30));
    h.say(&moved, "tool", "Bash(git status)", json!(31));
    h.say(&moved, "tool", "Bash(cd ../lib && cargo build)", json!(32));
    h.say(&moved, "tool", &format!("Edit({lib}/c.py)"), json!(33));
    for n in 0..12 {
        h.say(&moved, "tool", "Bash(cargo test)", json!(34 + n));
        h.say(&moved, "tool", "TodoWrite(the tests)", json!(34 + n));
    }
    // (and one that only changed a file of the other, with no going into it)
    let changed = h.session("one change there", Some(&app), 1300.0);
    h.say(&changed, "user", "and the library's note", json!(60));
    h.say(&changed, "tool", &format!("Edit({lib}/c.py)"), json!(61));
    for n in 0..5 {
        h.say(&changed, "tool", "Bash(cargo test)", json!(62 + n));
    }
    assert_eq!(h.index(), 2);
    assert_eq!(
        sums(&h, &moved),
        vec![("app".to_string(), 1), ("lib".to_string(), 4)]
    );
    assert_eq!(sums(&h, &changed), vec![("lib".to_string(), 3)]);
    let of = h.m.of_sessions().unwrap();
    assert_eq!(
        (&of[&moved]["id"], &of[&changed]["id"]),
        (&json!(h.mid("lib")), &json!(h.mid("lib")))
    );
}

/// Where a session's shell stands is carried from step to step, as Claude Code's keeps its folder: a session opened in
/// the workspace's folder goes into a project once, and every command after that is run there.
#[test]
fn one_project_a_session_works_where_its_shell_stands() {
    let _s = serial();
    let h = Home::two();
    let (app, lib, ws) = (h.repo("app"), h.repo("lib"), h.ws.clone());
    for r in [&app, &lib] {
        std::fs::create_dir_all(format!("{r}/src")).unwrap();
    }
    let r = &h.roots;
    let stands = |text: &str, folder: &str, from: &str| r.step(text, folder, from).stands;
    assert_eq!(stands("Bash(cd lib && ls)", &ws, &ws), lib);
    assert_eq!(stands("Bash(ls)", &ws, &lib), lib);
    assert_eq!(stands("Bash(cd ..)", &ws, &lib), ws);
    assert_eq!(stands("Bash((cd lib && ls))", &ws, &ws), ws); // (a subshell is left again)
    // (as is a shell started by the step, and one whose output it takes: what follows is where it stood before)
    let within = "Bash(cd app && sh -c 'cd ../lib && cat src/b.rs' && cat src/a.rs)";
    assert_eq!(stands(within, &ws, &ws), app);
    assert_eq!(
        r.step(within, &ws, &ws).found,
        [&app, &lib, &lib, &app].map(String::as_str)
    );
    assert_eq!(stands("Bash(bash -lc \"cd lib; ls\")", &ws, &ws), ws);
    assert_eq!(stands("Bash(ls `cd lib && pwd`; cd app)", &ws, &ws), app);
    assert_eq!(stands("Read(lib/c.py)", &ws, &app), app);
    // (out of the session's folder Claude Code puts its shell back; so it does from where it cannot be told)
    assert_eq!(stands(&format!("Bash(cd {lib} && ls)"), &app, &app), app);
    assert_eq!(stands("Bash(cd \"$X\" && ls)", &ws, &lib), ws);
    // (Codex's stands nowhere: each command says where it runs)
    assert_eq!(
        stands(r#"exec_command({"cmd":"cd lib && ls"})"#, &ws, &ws),
        ws
    );
    // (what a step changed by a path from there; one that is not there and is in the session's own folder, from that)
    let changed = |p: &str, from: &str| r.changed(&[p.to_string()], &ws, from);
    for (p, from, want) in [
        (".", &lib, Some(&lib)),
        ("src/new.rs", &lib, Some(&lib)),
        ("../app/a.py", &lib, Some(&app)),
        ("app", &lib, Some(&app)),
        ("a.py", &ws, None),
        ("/etc/hosts", &lib, None),
        ("~/notes.md", &lib, None),
    ] {
        assert_eq!(changed(p, from), Vec::from_iter(want.cloned()), "{p}");
    }
    let k = h.session("the library", None, 1000.0);
    h.say(&k, "user", "make the tests pass", json!(10));
    h.say(&k, "tool", &format!("Read({app}/a.py)"), json!(11));
    h.say(&k, "tool", "Bash(cd lib)", json!(12));
    h.say(&k, "tool", "Bash(cargo test)", json!(13));
    h.say(&k, "tool", "Bash(sed -n 1,80p src/a.rs)", json!(14));
    h.say(&k, "tool", "TodoWrite(the tests)", json!(15));
    // (read as from `lib`, where nothing of that name is: from the session's folder then)
    h.say(&k, "tool", "Bash(cat app/a.py)", json!(16));
    // (a session of two projects as much on the one as on the other is its own folder's; a letter another session
    // had typed there is no word of the person's; and one that comes back to its own files is at home again)
    let even = h.session("both", Some(&app), 1100.0);
    h.say(
        &even,
        "user",
        &format!("[amail] message from lib-1:\n  see {lib}/c.py"),
        json!(20),
    );
    h.say(&even, "tool", "Bash(cd ../lib && cat README)", json!(21));
    h.say(&even, "tool", &format!("Read({lib}/c.py)"), json!(22));
    h.say(&even, "tool", "Bash(cargo build)", json!(23));
    h.say(&even, "tool", "Read(a.py)", json!(24));
    h.say(&even, "tool", "Read(a.py)", json!(25));
    let back = h.session("there and back", Some(&app), 1200.0);
    h.say(&back, "user", "the library, then the app", json!(30));
    h.say(&back, "tool", &format!("Edit({lib}/c.py)"), json!(31));
    h.say(&back, "tool", "Bash(cargo test)", json!(32));
    h.say(&back, "tool", "Edit(a.py)", json!(33));
    h.say(&back, "tool", "Bash(cargo test)", json!(34));
    assert_eq!(h.index(), 3);
    let s = |k: &str| sums(&h, k);
    let two = |a: i64, l: i64| vec![("app".to_string(), a), ("lib".to_string(), l)];
    assert_eq!(
        (s(&k), s(&even), s(&back)),
        (two(2, 4), two(2, 2), two(4, 3))
    );
    let of = h.m.of_sessions().unwrap();
    assert_eq!(
        [&of[&k]["id"], &of[&even]["id"], &of[&back]["id"]],
        [
            &json!(h.mid("lib")),
            &json!(h.mid("app")),
            &json!(h.mid("app"))
        ]
    );
}

/// What only looks like a path from the session's folder, or like a project: paths after the step has gone into
/// another folder, a link, a folder of many files that holds a repository, what lies right in the home folder.
#[test]
fn one_project_paths_after_a_folder_is_gone_into_and_folders_that_only_look_like_projects() {
    let _s = serial();
    let h = Home::two();
    let (r, ws, app, lib) = (&h.roots, h.ws.clone(), h.repo("app"), h.repo("lib"));
    h.index();
    write(&format!("{ws}/docs/plan.md"), "a plan"); // (a thing kept without git, beside the repositories)
    std::fs::create_dir_all(format!("{app}/docs")).unwrap();
    let docs = format!("{ws}/docs");
    // (a step's words are read as a shell reads them: after `cd` a path is from the folder gone into, to the end of
    // the step or of the subshell; a folder named to git with `-C` is where that one command works; gone to a
    // folder that is not named from here, what follows by a path from there is not read)
    for (text, found) in [
        (
            "exec(/bin/zsh -lc 'cd app && sed -n 1,80p docs/plan.md')",
            vec![app.clone(), app.clone()],
        ),
        (
            "exec(/bin/zsh -lc 'git -C app log -- docs/plan.md')",
            vec![app.clone()],
        ),
        ("exec(/bin/zsh -lc 'cd app/docs && ls')", vec![app.clone()]),
        (
            "exec(/bin/zsh -lc 'cat docs/plan.md && cd app && ls docs/x.md')",
            vec![docs.clone(), app.clone(), app.clone()],
        ),
        (
            "exec(/bin/zsh -lc 'cd /somewhere/else && cat docs/plan.md')",
            vec![],
        ),
        ("Bash(cd \"$HOME\" && cat docs/plan.md)", vec![]),
        (
            "exec(/bin/zsh -lc 'sed -n 1,80p docs/plan.md')",
            vec![docs.clone()],
        ),
        (
            "Bash((cd app && ls docs/x.md) && cat docs/plan.md)",
            vec![app.clone(), app.clone(), docs.clone()],
        ),
        (
            "Bash(git -C app log --oneline && git -C lib status)",
            vec![app.clone(), lib.clone()],
        ),
        // (`-C` as other programs take it, and the word in a message, are no going into a folder)
        (
            "Bash(rg -n -C 3 parse app/src/parser.py)",
            vec![app.clone()],
        ),
        ("Bash(grep -C 2 TODO app/a.py)", vec![app.clone()]),
        (
            "Bash(git commit -m \"do not cd into build\" -- app/a.py)",
            vec![app.clone()],
        ),
        // (a patch written out as JSON names its file once)
        (
            "apply_patch(*** Begin Patch\\n*** Update File: app/a.py\\n@@)",
            vec![app.clone()],
        ),
    ] {
        assert_eq!(r.in_text(text, &ws), found, "{text}");
    }
    // (gone into by its whole path — as an agent often does with its own project's folder, in quotes where the
    // path has spaces: what follows is from there. The whole path itself is counted where whole paths are)
    let spaced = repo(&format!("{ws}/two words"), 1);
    std::fs::create_dir_all(format!("{spaced}/src")).unwrap();
    assert_eq!(
        r.in_text(
            &format!("Bash(cd {app} && rg -n parse docs/x.md && cat docs/plan.md)"),
            &ws
        ),
        vec![app.clone(), app.clone(), app.clone()]
    );
    assert_eq!(
        r.in_text(
            &format!("Bash(cd \"{spaced}\" && rg -n parse src/a.rs)"),
            &app
        )
        .last(),
        Some(&spaced)
    );
    // (gone to a folder outside the workspaces' folders: nothing there is asked of the disk)
    assert_eq!(
        r.in_text(
            &format!("Bash(cd {}/elsewhere && cat stuff/a.md)", h.home),
            &ws
        ),
        Vec::<String>::new()
    );
    // (from a project's own folder into the one beside it)
    assert_eq!(
        r.in_text("Bash(cd ../lib && cat c.py && ls docs/x.md)", &app),
        vec![lib.clone()]
    );
    // (what else goes into a folder: Codex's own way of writing a command, and the folder it says one is run in)
    std::fs::create_dir_all(format!("{lib}/guide")).unwrap();
    std::fs::create_dir_all(format!("{app}/guide")).unwrap();
    for (text, from, found) in [
        (
            r#"exec_command({"cmd":"cd lib && sed -n 1,80p guide/x.md","yield_time_ms":1000})"#,
            &ws,
            vec![lib.clone(), lib.clone()],
        ),
        (
            &format!(r#"exec_command({{"cmd":"rg -n foo guide/","workdir":"{lib}"}})"#),
            &app,
            vec![lib.clone(), lib.clone()],
        ),
        (
            r#"exec_command({"cmd":"rg -n foo guide/","workdir":"../lib"})"#,
            &app,
            vec![lib.clone()],
        ),
        // (several commands in one step, each with a folder of its own, or none)
        (
            &format!(
                r#"exec(const r = [tools.exec_command({{cmd:"cat guide/a.md",workdir:"{lib}"}}), tools.exec_command({{cmd:"cat guide/a.md"}})])"#
            ),
            &app,
            vec![lib.clone(), lib.clone(), app.clone()],
        ),
        (
            "exec(await tools.exec_command({cmd:`cd lib && cat guide/a.md`}))",
            &ws,
            vec![lib.clone(), lib.clone()],
        ),
        ("Bash(grep -c cd docs/x.md)", &app, vec![app.clone()]),
    ] {
        assert_eq!(r.in_text(text, from), found, "{text}");
    }
    let into = |text: &str| r.step(text, &app, &app).into;
    assert_eq!(into("Bash(cd ../lib && cargo build)"), vec![lib.clone()]);
    assert_eq!(
        into("Bash(git commit -m 'do not cd into lib')"),
        Vec::<String>::new()
    );
    // (a link is what it leads to: into a repository, that repository; to a folder elsewhere, no project by the
    // link's name)
    std::os::unix::fs::symlink(format!("{app}/docs"), format!("{ws}/appdocs")).unwrap();
    assert_eq!(
        r.project(&format!("{ws}/appdocs/plan.md")),
        Some(app.clone())
    );
    let outside = format!("{}/elsewhere/stuff", h.home);
    write(&format!("{outside}/a.md"), "a");
    std::os::unix::fs::symlink(&outside, format!("{ws}/stuff")).unwrap();
    assert_eq!(r.project(&format!("{ws}/stuff/a.md")), None);
    // (a folder of many files with a repository among its folders is where projects are kept, however many files
    // the disk lists first)
    let shelf = format!("{ws}/shelf");
    for n in 0..260 {
        write(&format!("{shelf}/note-{n:03}.md"), "x");
    }
    let tool = repo(&format!("{shelf}/tool"), 1);
    assert_eq!(r.project(&format!("{shelf}/note-001.md")), None);
    assert_eq!(r.project(&format!("{tool}/a.rs")), Some(tool));
    // (the home folder as a workspace's folder: what lies right in it is the system's and the person's own, not
    // projects; a repository below it is one as ever)
    let at_home = Roots::new(Some(&h.home), std::slice::from_ref(&h.home));
    write(&format!("{}/Library/x.plist", h.home), "x");
    assert_eq!(
        at_home.project(&format!("{}/Library/x.plist", h.home)),
        None
    );
    assert_eq!(
        at_home.in_text("Bash(cp x.plist Library/LaunchAgents/)", &h.home),
        Vec::<String>::new()
    );
    assert_eq!(at_home.project(&format!("{app}/a.py")), Some(app.clone()));
    // (nor is anything there asked of the disk because a step went into it: a session that stands in the home
    // folder and goes into one of the person's own folders is read no further; into a workspace's folder, it is)
    std::fs::create_dir_all(format!("{}/Documents/papers", h.home)).unwrap();
    assert_eq!(
        at_home.in_text("Bash(cd Documents && ls papers/a.md)", &h.home),
        Vec::<String>::new()
    );
    // (nor by a path from there: a repository in one of those folders is not looked for. By its whole path, or
    // from a session that stands in it, it is a project as ever)
    let papers = repo(&format!("{}/Documents/kept", h.home), 1);
    assert_eq!(
        at_home.in_text("Bash(cat Documents/kept/a.md)", &h.home),
        Vec::<String>::new()
    );
    assert_eq!(
        at_home.in_text("Bash(cat src/a.md)", &papers),
        Vec::<String>::new()
    );
    std::fs::create_dir_all(format!("{papers}/notes")).unwrap();
    assert_eq!(
        at_home.in_text("Bash(cat notes/a.md)", &papers),
        vec![papers.clone()]
    );
    let rel = format!("{}/app", &ws[h.home.len() + 1..]);
    assert_eq!(
        r.in_text(&format!("Bash(cd {rel} && ls docs/x.md)"), &h.home),
        vec![app.clone(), app.clone()]
    );
    assert_eq!(
        r.in_text("Bash(git -C ../../elsewhere/stuff log)", &app),
        Vec::<String>::new()
    );
    // (a session that stands in a project whose folder is gone: nothing its steps name can be asked of the disk,
    // and what merely looks like a path — a branch, "and/or" — is not a file of it. From the workspace's folder a
    // path into it is still its own)
    let gone = format!("{ws}/gone");
    let known = Roots::new(Some(&h.home), std::slice::from_ref(&ws));
    known.know([gone.as_str(), app.as_str()]);
    assert_eq!(
        known.in_text("Bash(git diff origin/main -- and/or)", &gone),
        Vec::<String>::new()
    );
    assert_eq!(
        known.in_text("Bash(cat gone/src/a.rs)", &ws),
        vec![gone.clone()]
    );
    assert_eq!(known.project(&format!("{gone}/src/a.rs")), Some(gone));
    // (a folder renamed in the case of its letters only, on a disk that ignores case, is the same project, by the
    // spelling the record has)
    if cfg!(target_os = "macos") && Path::new(&format!("{ws}/APP")).is_dir() {
        let odd = format!("{ws}/APP");
        known.know([odd.as_str()]);
        assert_eq!(known.project(&format!("{app}/a.py")), Some(odd));
    }
}

// ---------- Shipped ----------

#[test]
fn shipped_the_module_and_the_page_s_files_go_out_with_an_install() {
    let here = format!("{}/../..", env!("CARGO_MANIFEST_DIR"));
    let deck = read(&format!("{here}/reference/sturnus")); // (the Python's: its list of the files an install takes)
    let files = deck.lines().find(|l| l.starts_with("FILES = ")).unwrap();
    assert!(files.contains("'matters.py'"));
    assert!(files.contains("'web'"));
    let page = read(&format!("{here}/web/index.html"));
    assert!(page.find("kept.js").unwrap() < page.find("desk.js").unwrap()); // (the desk is loaded over the frame it keeps)
    assert!(page.contains("desk.css"));
    for name in ["desk.js", "desk.css"] {
        assert!(Path::new(&format!("{here}/web/{name}")).is_file());
    }
}
