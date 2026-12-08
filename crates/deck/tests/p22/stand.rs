//! Stand-ins of the parts the bot's part calls, the world it is given, and a deck made of them: the real matters'
//! part (`Desk`) on a real record with this bot loaded in it, as the Python's `BotLooksFirst` binds `S.Deck`'s
//! methods to one `types.SimpleNamespace`. Nothing here runs an agent, asks a model or reaches an address: the agent
//! is a script the test gives (as the Python's `Scripted` runner), and each stand-in records what it was asked.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Value, json};
use sturnus_agents::Job;
use sturnus_base::{py, py_slice, tx};
use sturnus_deck::api::{self, Ask, Done, Obj};
use sturnus_deck::bot::{self, Bot};
use sturnus_deck::config::{Config, ROLES, SOURCES, TOOL_ROLES, TOOL_SOURCES, source_name};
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

// ---------- the sessions ----------

#[derive(Default)]
pub struct Sessions {
    pub everyone: Mutex<Arc<Vec<Obj>>>,
    /// `self.state`: what `look_sessions` reads (`state['sessions']`).
    pub state: Mutex<Obj>,
    pub said: Mutex<Vec<Obj>>,
    pub notes: Mutex<Vec<(String, bool)>>,
}

impl api::Sessions for Sessions {
    fn find(&self, sid: &str) -> Option<Obj> {
        Some(obj(json!({"id": sid})))
    }
    fn find_name(&self, _name: &str) -> Option<Obj> {
        None
    }
    fn note(&self, text: &str, ok: bool) {
        lock(&self.notes).push((text.to_string(), ok));
    }
    fn say(&self, b: &Obj) -> anyhow::Result<Done> {
        lock(&self.said).push(b.clone());
        Ok(done(true, json!("")))
    }
    fn everyone(&self) -> Arc<Vec<Obj>> {
        lock(&self.everyone).clone()
    }
    fn all(&self) -> Arc<Vec<Obj>> {
        self.everyone()
    }
    fn everyone_update(&self, _sid: &str, _fields: Obj) {}
    fn state(&self) -> Arc<Obj> {
        Arc::new(lock(&self.state).clone())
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
        unreachable!("the bot reads no projects")
    }
    fn talk_all(&self) -> Vec<Obj> {
        vec![]
    }
}

// ---------- the sessions that last: none (what the matters' part reads of them) ----------

#[derive(Default)]
pub struct Kept {
    pub rows: Mutex<Obj>,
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
        _kid: &str,
        _prompt: &str,
        _group: &str,
        _kind: &str,
        _force: bool,
    ) -> anyhow::Result<Done> {
        unreachable!("the bot's tests start no session")
    }
    fn new_session(&self, _b: &Obj) -> anyhow::Result<Done> {
        unreachable!("the bot's tests start no session")
    }
    fn rest_pass(&self, _now: Option<f64>) -> anyhow::Result<Vec<String>> {
        Ok(vec![])
    }
    fn stop(&self, _s: &Obj, _kid: Option<&str>, _why: &str) -> anyhow::Result<bool> {
        unreachable!()
    }
    fn type_in(&self, _s: Option<&Obj>, _text: &str, _enter: bool) -> (bool, String) {
        unreachable!()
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

// ---------- the pages: which addresses are the deck's and near, as the real part says ----------

pub struct Pages {
    pub real: sturnus_deck::pages::Pages,
}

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
    fn web_relay(&self, _url: &str, _on: bool, _origin: &str) -> anyhow::Result<Done> {
        unreachable!()
    }
    fn web_way(&self, _url: &str, _origin: &str) -> anyhow::Result<Obj> {
        Ok(Obj::new())
    }
}

#[derive(Default)]
pub struct Tasks;

impl api::Tasks for Tasks {
    fn scope_at(&self, _folder: &str) -> Option<(String, String)> {
        None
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

type AnswerFn = dyn Fn(&str, &str) -> anyhow::Result<String> + Send + Sync;
/// What a model was asked: (role, prompt, the model given in the role's place, its key).
pub type Asked = (String, String, Option<Obj>, Option<String>);

pub struct Model {
    pub answer: Mutex<Arc<AnswerFn>>,
    pub asked: Mutex<Vec<Asked>>,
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
    pub fn roles(&self) -> Vec<String> {
        lock(&self.asked).iter().map(|x| x.0.clone()).collect()
    }
}

impl api::Model for Model {
    fn ask(&self, prompt: &str, role: &str, how: &Ask) -> anyhow::Result<String> {
        lock(&self.asked).push((
            role.to_string(),
            prompt.to_string(),
            how.m.clone(),
            how.key.clone(),
        ));
        let f = lock(&self.answer).clone();
        f(role, prompt)
    }
    fn can_search(&self, _role: &str) -> bool {
        false
    }
}

// ---------- the summaries: the one thing the bot asks of them ----------

/// `model_from` as the Python's `Deck.model_from` (6837) reads what the page sent; the rest of the part is not
/// reached by the bot.
#[derive(Default)]
pub struct Summaries;

impl api::Summaries for Summaries {
    fn model_from(&self, b: &Obj) -> anyhow::Result<(String, Obj, Option<String>)> {
        let bad = |zh: &str, en: &str| Err(py::raise("ValueError", tx(zh, en)));
        let Some(role) = py::at(b, "role")
            .as_str()
            .filter(|r| ROLES.iter().any(|(k, _, _)| k == r))
        else {
            return bad("不认识的模型用途", "Unknown model role");
        };
        let Some(src) = py::at(b, "source")
            .as_str()
            .filter(|s| SOURCES.iter().any(|(k, _)| k == s))
        else {
            return bad("选一个来源", "Pick a source");
        };
        if TOOL_ROLES.contains(&role) && !TOOL_SOURCES.contains(&src) {
            let name = source_name(src);
            let zh: Vec<&str> = TOOL_SOURCES.iter().map(|x| source_name(x)).collect();
            return bad(
                &format!(
                    "{name} 自带的工具关不掉，不能给它只用 Sturnus 的工具：选 {}",
                    zh.join("、")
                ),
                &format!(
                    "{name}’s own tools cannot be taken away, so it cannot be given Sturnus’s alone: pick {}",
                    zh.join(", ")
                ),
            );
        }
        let mut m = Obj::new();
        m.insert("source".into(), json!(src));
        m.insert(
            "model".into(),
            json!(py_slice(py::strip(&py::text(py::at(b, "model"))), 0, 80)),
        );
        if src == "api" {
            let url = py::strip(&py::text(py::at(b, "url"))).to_string();
            m.insert("url".into(), json!(url));
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                return bad(
                    "接口地址要以 http:// 或 https:// 开头",
                    "The API address must start with http:// or https://",
                );
            }
            if m["model"] == "" {
                return bad("填上模型名", "Fill in the model name");
            }
            if py::truthy(py::at(b, "key_env")) {
                m.insert(
                    "key_env".into(),
                    json!(py::strip(&py::py_str(py::at(b, "key_env")))),
                );
            }
        }
        let key = match py::at(b, "key") {
            Value::String(k)
                if !k.is_empty() && !k.contains('…') && k != "已设置" && k != "set" =>
            {
                Some(k.clone())
            }
            _ => None,
        };
        Ok((role.to_string(), m, key))
    }
    fn models_view(&self) -> Obj {
        Obj::new()
    }
    fn review_cfg(&self) -> Obj {
        Obj::new()
    }
    fn voice_view(&self) -> Obj {
        Obj::new()
    }
    fn sums(&self) -> Arc<dyn api::Sums> {
        unreachable!()
    }
    fn reports(&self) -> Arc<dyn api::Reports> {
        unreachable!()
    }
    fn stories(&self) -> Arc<dyn api::Stories> {
        unreachable!()
    }
    fn digests(&self) -> Arc<dyn api::Digests> {
        unreachable!()
    }
    fn reviews_brief(&self) -> Value {
        Value::Null
    }
}

// ---------- the matters, for a bot loaded by itself: a real record, the live state and tasks as the test says ----------

pub struct Looked {
    pub record: Arc<Matters>,
    pub live: Mutex<Obj>,
    pub tasks: Mutex<Vec<Value>>,
    pub remembered: Remembered,
    pub clock: Arc<Mutex<Option<f64>>>,
}

impl api::Matters for Looked {
    fn matters_live(&self) -> Obj {
        lock(&self.live).clone()
    }
    fn matters_tasks(&self) -> Arc<Vec<Value>> {
        Arc::new(lock(&self.tasks).clone())
    }
    fn show_page(
        &self,
        _r: &Obj,
        _ss: Option<&Obj>,
        _now: Option<f64>,
    ) -> anyhow::Result<Option<Obj>> {
        unreachable!()
    }
    fn record(&self) -> Arc<Matters> {
        self.record.clone()
    }
    fn remembered_view(&self) -> anyhow::Result<Value> {
        let now = lock(&self.clock).unwrap_or_else(sturnus_base::now);
        self.record
            .remembered(&lock(&self.tasks), &self.remembered, Some(now))
    }
    fn teams_tick(&self) -> anyhow::Result<()> {
        Ok(())
    }
    fn matters_tasks_anew(&self) {}
}

// ---------- the world of the matters' part, and the bot's ----------

/// The matters' part's world: a clock that may be held, no tasks, every page answering, and the sources a job with
/// tools may run on (the test's `scripted` among them).
pub fn desk_world(clock: Arc<Mutex<Option<f64>>>, runners: Arc<Mutex<Vec<String>>>) -> World {
    World {
        clock: Arc::new(move || lock(&clock).unwrap_or_else(sturnus_base::now)),
        tasks_query: Arc::new(|| Ok(vec![])),
        task_do: Arc::new(|_| Ok(None)),
        probe: Arc::new(|_, _, _, _| obj(json!({"ok": true, "why": "", "status": 200}))),
        runner: Arc::new(move |source| {
            lock(&runners).iter().any(|r| r == source)
                || sturnus_agents::runner_of(source).is_some()
        }),
    }
}

/// What an agent does at a job, as the test says: the job, and the call of a tool by its name (what it answered).
pub type Script =
    dyn Fn(&Job, &dyn Fn(&str, Value) -> String) -> anyhow::Result<String> + Send + Sync;

/// The bot's world: this machine as the test makes it up.
pub struct Machine {
    pub clock: Arc<Mutex<Option<f64>>>,
    /// `listening()`
    pub listening: Arc<Mutex<Vec<(i64, i64)>>>,
    /// How many times `listening()` was read.
    pub listened: Arc<Mutex<usize>>,
    /// `T.cwd_of`
    pub cwd: Arc<Mutex<HashMap<i64, String>>>,
    /// `A.proc_args`: by pid.
    pub args: Arc<Mutex<HashMap<i64, Vec<String>>>>,
    /// `web_probe`: by address, else `{'ok': True, 'why': '', 'status': 200}`.
    pub probe: Arc<Mutex<HashMap<String, Obj>>>,
    pub probed: Arc<Mutex<Vec<String>>>,
    /// Sources taken for runners beside the real ones (`AG.RUNNERS['scripted'] = Scripted()`).
    pub runners: Arc<Mutex<Vec<String>>>,
    /// The agent at each job (`Scripted.run`).
    pub script: Arc<Mutex<Arc<Script>>>,
    /// What each job was handed: `{source, prompt, tools, model, timeout, steps, key, url, deck, here, cwd, env}`.
    pub jobs: Arc<Mutex<Vec<Value>>>,
    /// `claude_login()`
    pub login: Arc<Mutex<Option<String>>>,
    /// `plain_dir()`
    pub plain: PathBuf,
    /// `os.environ`
    pub environ: Arc<Mutex<HashMap<String, String>>>,
}

impl Machine {
    pub fn new(plain: PathBuf) -> Machine {
        Machine {
            clock: Arc::default(),
            listening: Arc::default(),
            listened: Arc::default(),
            cwd: Arc::default(),
            args: Arc::default(),
            probe: Arc::default(),
            probed: Arc::default(),
            runners: Arc::new(Mutex::new(vec!["scripted".into()])),
            script: Arc::new(Mutex::new(Arc::new(|_, _| {
                Err(py::raise("RuntimeError", "no script"))
            }))),
            jobs: Arc::default(),
            login: Arc::default(),
            plain,
            environ: Arc::default(),
        }
    }

    pub fn script(
        &self,
        f: impl Fn(&Job, &dyn Fn(&str, Value) -> String) -> anyhow::Result<String>
        + Send
        + Sync
        + 'static,
    ) {
        *lock(&self.script) = Arc::new(f);
    }

    pub fn world(&self) -> bot::World {
        let listened = self.listened.clone();
        let (
            clock,
            listening,
            cwd,
            args,
            probe,
            probed,
            runners,
            script,
            jobs,
            login,
            plain,
            environ,
        ) = (
            self.clock.clone(),
            self.listening.clone(),
            self.cwd.clone(),
            self.args.clone(),
            self.probe.clone(),
            self.probed.clone(),
            self.runners.clone(),
            self.script.clone(),
            self.jobs.clone(),
            self.login.clone(),
            self.plain.clone(),
            self.environ.clone(),
        );
        bot::World {
            clock: Arc::new(move || lock(&clock).unwrap_or_else(sturnus_base::now)),
            listening: Arc::new(move || {
                *lock(&listened) += 1;
                lock(&listening).clone()
            }),
            cwd_of: Arc::new(move |pid| lock(&cwd).get(&pid).cloned()),
            proc_args: Arc::new(move |pid| lock(&args).get(&pid).cloned()),
            probe: Arc::new(move |url| {
                lock(&probed).push(url.to_string());
                lock(&probe)
                    .get(url)
                    .cloned()
                    .unwrap_or_else(|| obj(json!({"ok": true, "why": "", "status": 200})))
            }),
            runner: Arc::new(move |source| {
                lock(&runners).iter().any(|r| r == source)
                    || sturnus_agents::runner_of(source).is_some()
            }),
            // (`AG.run` for a runner given its tools as functions: a token opened, each call asked of the runs, the
            // token given back however the agent ends)
            run: Arc::new(move |source, job, runs, deck, here, cwd, env| {
                lock(&jobs).push(json!({
                    "source": source, "prompt": job.prompt,
                    "tools": job.tools.iter().map(|t| t.spec()).collect::<Vec<_>>(),
                    "model": job.model, "timeout": job.timeout, "steps": job.steps, "key": job.key,
                    "url": job.url, "deck": deck, "here": here, "cwd": cwd.to_string_lossy(),
                    "env": env.map(|e| e.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>()),
                }));
                let tok = runs.open(job)?;
                let f = lock(&script).clone();
                let call = |name: &str, args: Value| runs.call(&tok, &json!(name), &args).1;
                let text = f(job, &call);
                let steps = runs.close(&tok);
                Ok((text?, steps))
            }),
            claude_login: Arc::new(move || lock(&login).clone()),
            plain_dir: Arc::new(move || plain.clone()),
            environ: Arc::new(move |k| lock(&environ).get(k).cloned()),
        }
    }
}

// ---------- a deck of them ----------

pub struct Deck {
    pub _tmp: tempfile::TempDir,
    pub dir: PathBuf,
    pub book: Arc<Book>,
    pub m: Arc<Matters>,
    pub d: Arc<Desk>,
    pub cfg: Arc<Config>,
    pub sessions: Arc<Sessions>,
    pub model: Arc<Model>,
    pub machine: Machine,
    pub bot: Arc<Bot>,
}

impl Deck {
    /// A deck with settings CFG on a new record in a folder of its own: the record of matters on roots of that folder
    /// (`S.MT.Matters(self.book, roots=S.MT.Roots(self.dir))`), and this bot loaded in the matters' part.
    pub fn new(tag: &str, cfg: Value) -> Deck {
        let (tmp, dir) = super::root(tag);
        let at = |p: &str| dir.join(p).to_string_lossy().into_owned();
        std::fs::create_dir_all(dir.join("conf")).unwrap();
        std::fs::write(dir.join("conf/config.json"), cfg.to_string()).unwrap();
        let cfg = Arc::new(Config::load_at(&dir.join("conf/config.json")));
        let book = Arc::new(Book::new(Some(&dir.join("sessions.db"))).unwrap());
        let roots = Arc::new(Roots::new(Some(&at("")), &[]));
        let m = Arc::new(Matters::new(book.clone(), Some(roots), None, None).unwrap());
        let (sessions, model) = (Arc::new(Sessions::default()), Arc::new(Model::default()));
        let machine = Machine::new(dir.join("look"));
        let d = Desk::new(With {
            cfg: cfg.clone(),
            model: model.clone(),
            book: book.clone(),
            sessions: sessions.clone(),
            pages: Arc::new(Pages::new(&dir, cfg.clone())),
            tasks: Arc::new(Tasks),
            kept: Arc::new(Kept::default()),
            tailnet: Arc::new(NoTailnet),
            matters: Some(m.clone()),
            remembered: Remembered::new(Some(&at("none")), Some(&at("none"))),
            teams_home: at("jobs"),
            teams_own: String::new(),
            teams_here: super::here("").to_string_lossy().into_owned(),
            world: desk_world(machine.clock.clone(), machine.runners.clone()),
        })
        .unwrap();
        let bot = Bot::new(bot::With {
            cfg: cfg.clone(),
            model: model.clone(),
            book: book.clone(),
            sessions: sessions.clone(),
            summaries: Arc::new(Summaries),
            matters: d.clone(),
            world: machine.world(),
            here: vec!["/made/up/sturnus".into(), "agent-mcp".into()],
        });
        d.bot.set(Some(bot.clone()));
        Deck {
            _tmp: tmp,
            dir,
            book,
            m,
            d,
            cfg,
            sessions,
            model,
            machine,
            bot,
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

    /// `matter_act(b)`
    pub fn act(&self, b: Value) -> Done {
        self.d.matter_act(&obj(b)).unwrap()
    }

    /// A matter of a repository, put in the record by hand, made a day ago, at place POS.
    pub fn repo_matter(&self, repo: &str, title: &str, pos: i64) -> String {
        let mid = Matters::mid("repo", repo);
        self.book
            .tx(|c| {
                c.execute(
                    "INSERT INTO matters (id, kind, key, title, made, pos) VALUES (?, 'repo', ?, ?, ?, ?)",
                    rusqlite::params![mid, repo, title, sturnus_base::now() - 86400.0, pos],
                )?;
                Ok(())
            })
            .unwrap();
        mid
    }
}

impl Drop for Deck {
    /// No server of the shelf is left behind (`self.addCleanup(d.shelf.stop)`).
    fn drop(&mut self) {
        self.bot.shelf.close();
        self.d.bot.set(None);
    }
}

// ---------- HTTP, as a test asks the shelf ----------

/// One request said to 127.0.0.1:PORT as it is (the head and an empty line after it): the whole answer, as it came.
pub fn ask_raw(port: i64, head: &str) -> Vec<u8> {
    use std::io::{Read, Write};
    let mut c = std::net::TcpStream::connect(("127.0.0.1", port as u16)).unwrap();
    c.set_read_timeout(Some(std::time::Duration::from_secs(10)))
        .unwrap();
    c.write_all(head.as_bytes()).unwrap();
    let mut out = Vec::new();
    let _ = c.read_to_end(&mut out);
    out
}

/// A GET of PATH with HOST (the shelf's own name for itself when none is given): the status, and the body.
pub fn get(port: i64, path: &str, host: Option<&str>) -> (u16, Vec<u8>) {
    let host = host.map_or_else(|| format!("127.0.0.1:{port}"), str::to_string);
    let raw = ask_raw(
        port,
        &format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"),
    );
    let text = String::from_utf8_lossy(&raw);
    let status = text
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let body = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map_or_else(Vec::new, |i| raw[i + 4..].to_vec());
    (status, body)
}
