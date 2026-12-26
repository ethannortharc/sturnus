//! Stand-ins of the parts the matters' part calls, and a deck made of them round a real record of matters on a
//! temporary book: what the Python's tests build with `types.SimpleNamespace`, `S.Deck`'s methods bound to it, and
//! functions in the place of `act`, `launch`, `new_session`, `stop`, `ask_model`, `A.task_do`. Nothing here runs an
//! agent, asks a model or reaches an address: each records what it was asked and answers what the test set.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Value, json};
use sturnus_base::py;
use sturnus_deck::api::{self, Ask, Done, Obj};
use sturnus_deck::config::Config;
use sturnus_deck::matters::{Desk, With, World};
use sturnus_deck::pages::{Near, Served, Times};
use sturnus_deck::tailnet::NoTailnet;
use sturnus_deck::web::Reply;
use sturnus_matters::{Matters, Remembered, Roots};
use sturnus_store::Book;

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn obj(v: Value) -> Obj {
    match v {
        Value::Object(o) => o,
        _ => Obj::new(),
    }
}

/// `(ok, msg)` from a value: a str is a line, a dict data.
pub fn done(ok: bool, v: Value) -> Done {
    match v {
        Value::Object(o) => (ok, Reply::Data(o)),
        Value::String(s) => (ok, Reply::Msg(s)),
        other => (ok, Reply::Msg(py::py_str(&other))),
    }
}

/// What an action gave, as the Python's tuple reads: `[ok, msg]`.
pub fn said(d: &Done) -> Value {
    match &d.1 {
        Reply::Msg(m) => json!([d.0, m]),
        Reply::Data(o) => json!([d.0, o]),
    }
}

/// `r` of an action's `(ok, r)`: the line, or the data.
pub fn r(d: &Done) -> Value {
    said(d)[1].clone()
}

type SayFn = dyn Fn(&Obj) -> anyhow::Result<(bool, Value)> + Send + Sync;
type NewFn = dyn Fn(&Kept, &Obj) -> anyhow::Result<(bool, Value)> + Send + Sync;
type AnswerFn = dyn Fn(&str, &str) -> anyhow::Result<String> + Send + Sync;

// ---------- the sessions ----------

pub struct Sessions {
    pub everyone: Mutex<Arc<Vec<Obj>>>,
    /// The sessions `find_name` finds by their names: none unless a test gives them (a session that asks for a team).
    pub named: Mutex<Vec<Obj>>,
    /// What `say` was given, in order.
    pub said: Mutex<Vec<Obj>>,
    pub say: Mutex<Arc<SayFn>>,
    pub notes: Mutex<Vec<(String, bool)>>,
    /// Called as `say` is: a test looks at what holds then.
    pub on_say: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    /// The sessions started and not seen to run yet, as a test says.
    pub awaited: Mutex<Vec<String>>,
}

impl Default for Sessions {
    fn default() -> Sessions {
        Sessions {
            everyone: Mutex::new(Arc::new(vec![])),
            named: Mutex::default(),
            said: Mutex::default(),
            say: Mutex::new(Arc::new(|_| Ok((true, json!(""))))),
            notes: Mutex::default(),
            on_say: Mutex::default(),
            awaited: Mutex::default(),
        }
    }
}

impl Sessions {
    pub fn said(&self) -> Vec<(String, String)> {
        lock(&self.said)
            .iter()
            .map(|b| (py::py_str(&b["id"]), py::py_str(&b["text"])))
            .collect()
    }
}

impl api::Sessions for Sessions {
    /// (`find=lambda i: {'id': i}`)
    fn find(&self, sid: &str) -> Option<Obj> {
        Some(obj(json!({"id": sid})))
    }
    fn find_name(&self, name: &str) -> Option<Obj> {
        lock(&self.named)
            .iter()
            .find(|s| s.get("name").and_then(Value::as_str) == Some(name))
            .cloned()
    }
    fn note(&self, text: &str, ok: bool) {
        lock(&self.notes).push((text.to_string(), ok));
    }
    fn say(&self, b: &Obj) -> anyhow::Result<Done> {
        if let Some(f) = lock(&self.on_say).clone() {
            f();
        }
        lock(&self.said).push(b.clone());
        let f = lock(&self.say).clone();
        let (ok, v) = f(b)?;
        Ok(done(ok, v))
    }
    fn everyone(&self) -> Arc<Vec<Obj>> {
        lock(&self.everyone).clone()
    }
    fn all(&self) -> Arc<Vec<Obj>> {
        self.everyone()
    }
    fn everyone_update(&self, _sid: &str, _fields: Obj) {}
    fn state(&self) -> Arc<Obj> {
        Arc::new(Obj::new())
    }
    fn state_put(&self, _keys: Obj) {}
    fn changed_notify(&self) {}
    fn changed_wait(&self, _secs: f64) {}
    fn launched_put(&self, _marker: &str, _l: Obj) {}
    fn launched_kept(&self, kid: &str) -> bool {
        lock(&self.awaited).iter().any(|k| k == kid)
    }
    fn pending_put(&self, _marker: &str, _name: &str) {}
    fn linking_put(&self, _marker: &str, _l: Obj) {}
    fn projects(&self) -> Arc<dyn api::Projects> {
        unreachable!("the matters read no projects")
    }
    fn talk_all(&self) -> Vec<Obj> {
        vec![]
    }
}

// ---------- the sessions that last ----------

pub struct Kept {
    /// `self.kept`: the sessions as the page lists them, by id.
    pub rows: Mutex<Obj>,
    pub launched: Mutex<Vec<(String, String)>>,
    pub launch_answer: Mutex<(bool, Value)>,
    pub started: Mutex<Vec<Obj>>,
    pub new: Mutex<Arc<NewFn>>,
    pub stopped: Mutex<Vec<(String, Option<String>)>>,
    /// The sessions whose terminal runs the person's setup command now, before the agent (as a test says).
    pub preparing: Mutex<Vec<String>>,
    /// The sessions whose setup command was ended while it ran, in order.
    pub setups_stopped: Mutex<Vec<String>>,
}

impl Default for Kept {
    fn default() -> Kept {
        Kept {
            rows: Mutex::default(),
            launched: Mutex::default(),
            launch_answer: Mutex::new((true, json!({"msg": "started"}))),
            started: Mutex::default(),
            // (`d.new_session = lambda b: (self.started.append(b), d.kept.setdefault(f'k{n}', {}), (True, {'kept':
            // f'k{n}'}))[2]`: the session is listed as one that lasts)
            new: Mutex::new(Arc::new(|k: &Kept, _b: &Obj| {
                let n = lock(&k.started).len();
                let kid = format!("k{n}");
                lock(&k.rows)
                    .entry(kid.clone())
                    .or_insert_with(|| json!({}));
                Ok((true, json!({"kept": kid})))
            })),
            stopped: Mutex::default(),
            preparing: Mutex::default(),
            setups_stopped: Mutex::default(),
        }
    }
}

impl Kept {
    pub fn set(&self, kid: &str, row: Value) {
        lock(&self.rows).insert(kid.to_string(), row);
    }
    pub fn started(&self) -> Vec<Obj> {
        lock(&self.started).clone()
    }
}

impl api::Kept for Kept {
    fn kept_view(&self, _sessions: &mut [Obj]) -> anyhow::Result<(Vec<Obj>, Vec<Obj>)> {
        unreachable!()
    }
    fn recover_view(&self, _kept: &[Obj]) -> Vec<String> {
        vec![]
    }
    fn kept_refresh(&self) -> anyhow::Result<()> {
        Ok(())
    }
    fn kept_words(&self, _args: &[String]) -> String {
        String::new()
    }
    fn launch(
        &self,
        kid: &str,
        prompt: &str,
        _group: &str,
        _kind: &str,
        _force: bool,
    ) -> anyhow::Result<Done> {
        lock(&self.launched).push((kid.to_string(), prompt.to_string()));
        let (ok, v) = lock(&self.launch_answer).clone();
        Ok(done(ok, v))
    }
    fn new_session(&self, b: &Obj) -> anyhow::Result<Done> {
        lock(&self.started).push(b.clone());
        let f = lock(&self.new).clone();
        let (ok, v) = f(self, b)?;
        Ok(done(ok, v))
    }
    /// (the words a team's workflow adds to the agent's command line are kept with what was asked, as `_more`; with
    /// none, what was asked is kept as it always was)
    fn new_session_how(&self, b: &Obj, more: &[String]) -> anyhow::Result<Done> {
        if more.is_empty() {
            return self.new_session(b);
        }
        let mut with = b.clone();
        with.insert("_more".into(), json!(more));
        lock(&self.started).push(with);
        let f = lock(&self.new).clone();
        let (ok, v) = f(self, b)?;
        Ok(done(ok, v))
    }
    fn rest_pass(&self, _now: Option<f64>) -> anyhow::Result<Vec<String>> {
        Ok(vec![])
    }
    fn stop(&self, s: &Obj, kid: Option<&str>, _why: &str) -> anyhow::Result<bool> {
        lock(&self.stopped).push((py::py_str(&s["id"]), kid.map(str::to_string)));
        Ok(true)
    }
    fn preparing(&self, kid: &str) -> bool {
        lock(&self.preparing).iter().any(|k| k == kid)
    }
    fn stop_setup(&self, kid: &str, _why: &str) -> anyhow::Result<Option<bool>> {
        let mut p = lock(&self.preparing);
        let Some(i) = p.iter().position(|k| k == kid) else {
            return Ok(None);
        };
        p.remove(i);
        lock(&self.setups_stopped).push(kid.to_string());
        Ok(Some(true))
    }
    /// (what it is handed: the setup that runs, and the agent that does)
    fn stop_kept(&self, kid: &str, s: Option<&Obj>, why: &str) -> anyhow::Result<bool> {
        let setup = self.stop_setup(kid, why)?.is_some();
        Ok(s.map_or(Ok(false), |s| self.stop(s, Some(kid), why))? || setup)
    }
    fn type_in(&self, _s: Option<&Obj>, _text: &str, _enter: bool) -> (bool, String) {
        unreachable!("the matters type into nothing themselves")
    }
    fn kept_page(&self, _kid: &str) -> anyhow::Result<Option<Obj>> {
        Ok(None)
    }
    fn kept(&self) -> Arc<Obj> {
        Arc::new(lock(&self.rows).clone())
    }
    fn kept_of(&self, kid: &str) -> Option<Obj> {
        lock(&self.rows)
            .get(kid)
            .and_then(Value::as_object)
            .cloned()
    }
}

// ---------- the pages: which addresses are the deck's and near, as the real part says; nothing passed on ----------

pub struct Pages {
    pub real: sturnus_deck::pages::Pages,
    pub relayed: Mutex<Vec<(String, bool, String)>>,
    pub way: Mutex<Obj>,
}

/// No tailscale on this machine, as far as the pages part is told.
struct NoServe;

impl sturnus_deck::pages::Serve for NoServe {
    fn tailscale(&self) -> Option<Vec<String>> {
        None
    }
    fn run(&self, argv: &[String], _timeout: f64) -> sturnus_deck::util::Ran {
        panic!("nothing is run here: {argv:?}")
    }
}

impl Pages {
    pub fn new(dir: &Path, cfg: Arc<Config>) -> Pages {
        let resolve: sturnus_deck::pages::Resolve = Arc::new(|_host: &str, _port: u16| {
            Err(std::io::Error::other("no names are looked up here"))
        });
        let access =
            Arc::new(sturnus_deck::access::Access::open(&dir.join("access.json")).unwrap());
        Pages {
            real: sturnus_deck::pages::Pages::new(
                cfg,
                Arc::new(NoTailnet),
                Arc::new(Served::new(Arc::new(NoServe))),
                Arc::new(Near::new(resolve)),
                access,
                dir.join("relays.json"),
                true,
                Times::default(),
            ),
            relayed: Mutex::default(),
            way: Mutex::default(),
        }
    }
}

impl api::Pages for Pages {
    fn is_deck(&self, url: &str) -> bool {
        api::Pages::is_deck(&self.real, url)
    }
    fn is_near(&self, url: &str) -> bool {
        api::Pages::is_near(&self.real, url)
    }
    fn web_relay(&self, url: &str, on: bool, origin: &str) -> anyhow::Result<Done> {
        lock(&self.relayed).push((url.to_string(), on, origin.to_string()));
        Ok((true, Reply::Msg(String::new())))
    }
    fn web_way(&self, _url: &str, _origin: &str) -> anyhow::Result<Obj> {
        Ok(lock(&self.way).clone())
    }
}

// ---------- the tasks: where a folder's tasks are kept ----------

#[derive(Default)]
pub struct Tasks {
    pub scope: Mutex<Option<(String, String)>>,
}

impl api::Tasks for Tasks {
    fn scope_at(&self, _folder: &str) -> Option<(String, String)> {
        lock(&self.scope).clone()
    }
    fn scope_of(&self, _s: &Obj) -> Option<(String, String)> {
        None
    }
    fn task_brief(&self, _t: &Obj) -> String {
        String::new()
    }
    fn tasks_tick(&self, _sessions: &[Obj]) -> Vec<Obj> {
        vec![]
    }
    fn tidy_tasks(&self) -> anyhow::Result<()> {
        Ok(())
    }
    fn tasks_current(&self) -> Obj {
        Obj::new()
    }
}

// ---------- a model: what the test says, and what it was asked ----------

pub struct Model {
    pub answer: Mutex<Arc<AnswerFn>>,
    pub asked: Mutex<Vec<(String, String)>>,
}

impl Default for Model {
    fn default() -> Model {
        Model {
            answer: Mutex::new(Arc::new(|_, _| {
                Err(py::raise("RuntimeError", "no answer was set for this test"))
            })),
            asked: Mutex::default(),
        }
    }
}

impl Model {
    pub fn set(&self, f: impl Fn(&str, &str) -> anyhow::Result<String> + Send + Sync + 'static) {
        *lock(&self.answer) = Arc::new(f);
    }
    /// A model that must not be asked.
    pub fn never(&self) {
        self.set(|role, _| panic!("a model was asked ({role})"));
    }
    pub fn asked(&self) -> Vec<(String, String)> {
        lock(&self.asked).clone()
    }
    pub fn roles(&self) -> Vec<String> {
        self.asked().into_iter().map(|(r, _)| r).collect()
    }
}

impl api::Model for Model {
    fn ask(&self, prompt: &str, role: &str, _how: &Ask) -> anyhow::Result<String> {
        lock(&self.asked).push((role.to_string(), prompt.to_string()));
        let f = lock(&self.answer).clone();
        f(role, prompt)
    }
    fn can_search(&self, _role: &str) -> bool {
        false
    }
}

// ---------- the bot: an agent that does what the test says ----------

type ReadFn = dyn Fn(&str) -> anyhow::Result<(Obj, Vec<Value>)> + Send + Sync;

pub struct Bot {
    pub read: Mutex<Arc<ReadFn>>,
    pub found: Mutex<Vec<Obj>>,
    /// (matter, url) -> the name a page was kept by
    pub taken: Mutex<Vec<(String, String)>>,
    pub take: Mutex<Option<String>>,
}

impl Default for Bot {
    fn default() -> Bot {
        Bot {
            read: Mutex::new(Arc::new(|_| Err(py::raise("RuntimeError", "no script")))),
            found: Mutex::default(),
            taken: Mutex::default(),
            take: Mutex::default(),
        }
    }
}

impl api::Bot for Bot {
    fn bot_read(
        &self,
        text: &str,
        _m: Option<&Obj>,
        _key: Option<&str>,
    ) -> anyhow::Result<(Obj, Vec<Value>)> {
        let f = lock(&self.read).clone();
        f(text)
    }
    fn found_pages(&self, _mid: &str) -> anyhow::Result<Vec<Obj>> {
        Ok(lock(&self.found).clone())
    }
    fn product_found(&self, mid: &str, url: &str) -> anyhow::Result<Option<String>> {
        lock(&self.taken).push((mid.to_string(), url.to_string()));
        Ok(lock(&self.take).clone())
    }
    /// (`[{tool, arg}]`: the tool, and the matter it was asked of, by the id given)
    fn steps_said(&self, steps: &[Value]) -> anyhow::Result<Vec<Obj>> {
        Ok(steps
            .iter()
            .map(|s| obj(json!({"tool": s["tool"], "arg": py::text(&s["args"]["id"])})))
            .collect())
    }
}

// ---------- a deck of them ----------

/// What the probe was asked: the address, the origin, whether the certificate was checked, the deck's own addresses.
pub type Probed = (String, String, bool, Vec<String>);

/// The world the part is given: a clock that may be held, amail's tasks, what was asked of them, and the probe.
pub struct Wide {
    /// None: the machine's clock.
    pub clock: Arc<Mutex<Option<f64>>>,
    pub tasks: Arc<Mutex<Vec<Value>>>,
    pub queried: Arc<Mutex<usize>>,
    pub ops: Arc<Mutex<Vec<Value>>>,
    pub probed: Arc<Mutex<Vec<Probed>>>,
    pub probe_answer: Arc<Mutex<Obj>>,
    /// The sources a job with tools may run on, beside the real ones.
    pub runners: Arc<Mutex<Vec<String>>>,
}

impl Wide {
    pub fn new() -> Wide {
        Wide {
            clock: Arc::default(),
            tasks: Arc::default(),
            queried: Arc::default(),
            ops: Arc::default(),
            probed: Arc::default(),
            probe_answer: Arc::new(Mutex::new(obj(
                json!({"ok": true, "why": "", "status": 200}),
            ))),
            runners: Arc::default(),
        }
    }

    pub fn world(&self) -> World {
        let (clock, tasks, queried, ops, probed, answer, runners) = (
            self.clock.clone(),
            self.tasks.clone(),
            self.queried.clone(),
            self.ops.clone(),
            self.probed.clone(),
            self.probe_answer.clone(),
            self.runners.clone(),
        );
        World {
            clock: Arc::new(move || lock(&clock).unwrap_or_else(sturnus_base::now)),
            tasks_query: Arc::new(move || {
                *lock(&queried) += 1;
                Ok(lock(&tasks).clone())
            }),
            task_do: Arc::new(move |op| {
                let mut ops = lock(&ops);
                ops.push(op);
                Ok(Some(format!("t-{}", ops.len())))
            }),
            probe: Arc::new(move |url, origin, verify, owns| {
                lock(&probed).push((url.into(), origin.into(), verify, owns.to_vec()));
                lock(&answer).clone()
            }),
            runner: Arc::new(move |source| {
                lock(&runners).iter().any(|r| r == source)
                    || sturnus_agents::runner_of(source).is_some()
            }),
        }
    }
}

pub struct Deck {
    pub _tmp: tempfile::TempDir,
    pub dir: PathBuf,
    pub book: Arc<Book>,
    pub m: Arc<Matters>,
    pub d: Arc<Desk>,
    pub cfg: Arc<Config>,
    pub sessions: Arc<Sessions>,
    pub kept: Arc<Kept>,
    pub pages: Arc<Pages>,
    pub tasks: Arc<Tasks>,
    pub model: Arc<Model>,
    pub bot: Arc<Bot>,
    pub wide: Wide,
}

/// `ONCE`: "the bot judging once, as before it looked things up: the tests of what comes of a judging".
pub fn once() -> Value {
    json!({"models": {"bot": {"source": "none"}}})
}

impl Deck {
    /// A deck with settings CFG on a new record in a folder of its own: the record of matters on roots of that folder
    /// (`S.MT.Matters(self.book, roots=S.MT.Roots(self.dir))`), the teams' jobs in `jobs` there.
    pub fn new(tag: &str, cfg: Value) -> Deck {
        Deck::new_own(tag, cfg, "")
    }

    /// `new`, with the person's own workflows and skills in the folder OWN of the test's own ('' for none).
    pub fn new_own(tag: &str, cfg: Value, own: &str) -> Deck {
        let (tmp, dir) = super::root(tag);
        let at = |p: &str| dir.join(p).to_string_lossy().into_owned();
        std::fs::create_dir_all(dir.join("conf")).unwrap();
        std::fs::write(dir.join("conf/config.json"), cfg.to_string()).unwrap();
        let cfg = Arc::new(Config::load_at(&dir.join("conf/config.json")));
        let book = Arc::new(Book::new(Some(&dir.join("sessions.db"))).unwrap());
        let roots = Arc::new(Roots::new(Some(&at("")), &[]));
        let m = Arc::new(Matters::new(book.clone(), Some(roots), None, None).unwrap());
        let (sessions, kept, tasks, model, bot) = (
            Arc::new(Sessions::default()),
            Arc::new(Kept::default()),
            Arc::new(Tasks::default()),
            Arc::new(Model::default()),
            Arc::new(Bot::default()),
        );
        let pages = Arc::new(Pages::new(&dir, cfg.clone()));
        let wide = Wide::new();
        let d = Desk::new(With {
            cfg: cfg.clone(),
            model: model.clone(),
            book: book.clone(),
            sessions: sessions.clone(),
            pages: pages.clone(),
            tasks: tasks.clone(),
            kept: kept.clone(),
            tailnet: Arc::new(NoTailnet),
            matters: Some(m.clone()),
            remembered: Remembered::new(Some(&at("none")), Some(&at("none"))),
            teams_home: at("jobs"),
            teams_own: if own.is_empty() {
                String::new()
            } else {
                at(own)
            },
            teams_here: super::here("").to_string_lossy().into_owned(),
            world: wide.world(),
        })
        .unwrap();
        Deck {
            _tmp: tmp,
            dir,
            book,
            m,
            d,
            cfg,
            sessions,
            kept,
            pages,
            tasks,
            model,
            bot,
            wide,
        }
    }

    /// The folder of the test, as text.
    pub fn at(&self, p: &str) -> String {
        if p.is_empty() {
            self.dir.to_string_lossy().into_owned()
        } else {
            self.dir.join(p).to_string_lossy().into_owned()
        }
    }

    /// The settings laid over with these (`d.cfg = {...}`: the keys named are replaced whole).
    pub fn cfg(&self, v: Value) {
        self.cfg.set(obj(v)).unwrap();
    }

    /// The bot loaded (taken late, as when its part comes up).
    pub fn with_bot(&self) {
        self.d.bot.set(Some(self.bot.clone()));
    }

    /// `matter_act(b)`
    pub fn act(&self, b: Value) -> Done {
        self.d.matter_act(&obj(b)).unwrap()
    }

    /// `matter_act(b)`, `[ok, r]`.
    pub fn act_v(&self, b: Value) -> Value {
        said(&self.act(b))
    }

    /// Wait for the ask to be answered (or to fail), with a time limit: "the answer never came".
    pub fn wait(&self, aid: &str) -> Value {
        for _ in 0..200 {
            let v = self.m.ask(aid).unwrap().unwrap();
            if v["state"] != "answering" {
                return v;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        panic!("the answer never came")
    }

    /// A git repository with one commit, at P under the test's folder.
    pub fn repo(&self, p: &str, files: &[(&str, &str)]) -> String {
        let repo = self.at(p);
        std::fs::create_dir_all(&repo).unwrap();
        for (name, text) in files {
            let f = Path::new(&repo).join(name);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, text).unwrap();
        }
        for a in [
            vec!["init", "-q", "-b", "main"],
            vec!["add", "-A"],
            vec![
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@example.invalid",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "base",
            ],
        ] {
            let ok = std::process::Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(a)
                .output()
                .unwrap()
                .status
                .success();
            assert!(ok);
        }
        repo
    }

    /// A matter of a repository, put in the record by hand (`INSERT INTO matters (id, kind, key, title, made)`).
    pub fn repo_matter(&self, repo: &str, title: &str) -> String {
        let mid = Matters::mid("repo", repo);
        self.book
            .tx(|c| {
                c.execute(
                    "INSERT INTO matters (id, kind, key, title, made) VALUES (?, 'repo', ?, ?, ?)",
                    rusqlite::params![mid, repo, title, sturnus_base::now()],
                )?;
                Ok(())
            })
            .unwrap();
        mid
    }

    pub fn add(&self, title: &str) -> String {
        self.m.add(title, None).unwrap().unwrap()
    }

    /// A session that lasts, in the record, whose last word went to MID: its id and title, when it last stirred, put
    /// away or not, the folder it was opened in.
    pub fn lasting(
        &self,
        kid: &str,
        mid: &str,
        title: &str,
        at: f64,
        archived: bool,
        folder: &str,
    ) {
        self.book
            .tx(|c| {
                c.execute(
                    "INSERT INTO kept (id, title, folder, kind, name, made, at, archived) VALUES (?, ?, ?, 'claude', '', 1, ?, ?)",
                    rusqlite::params![kid, title, folder, at, if archived { Some(at) } else { None }],
                )?;
                c.execute(
                    "INSERT INTO went (kept, seg, n, matter, how, at) VALUES (?, 1, 1, ?, 'steps', ?)",
                    rusqlite::params![kid, mid, at],
                )?;
                Ok(())
            })
            .unwrap();
    }

    /// A session that lasts, running now as the session LIVE, which stands as STATE (`working`, `idle`, `waiting`):
    /// as `self.kept` and the collect's sessions say. FIELDS go on the row of `self.kept`.
    pub fn running(&self, kid: &str, live: &str, state: &str, fields: Value) {
        let mut row = obj(fields);
        row.insert("live".into(), json!(live));
        self.kept.set(kid, Value::Object(row));
        let mut all: Vec<Obj> = lock(&self.sessions.everyone).iter().cloned().collect();
        all.retain(|s| s["id"] != live);
        all.push(obj(json!({"id": live, "name": live, "state": state})));
        *lock(&self.sessions.everyone) = Arc::new(all);
    }
}
