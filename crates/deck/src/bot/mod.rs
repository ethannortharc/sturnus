//! `bot`: the jobs agents do with the deck's tools, the look-up tools those jobs are given, and the pages built in a
//! project's folder, served on this machine for the cards. (`sturnus`, in `Deck`: the fields `agent_runs` and `shelf`
//! (3408 to 3410), `tools` (5475), `run_job` (5481), `look_matters` to `look_remembered` (5490 to 5576), `bot_read`
//! (5578), `found_pages` (5588), `steps_said` (5611), `product_found` (5622), the action `models_test` (4795);
//! outside it, `folder_about` to `Shelf` (1671 to 1932); the posted `/api/agent/tools` and `/api/agent/call`
//! (`Handler._post` 8483) and the gate's question whether a token is a job's (`Handler.gate` 8143).)
//!
//! An agent is run only through `sturnus_agents::run` (or what the part is given in its place), with the job, the
//! runs, the deck's own address, the program that serves the agent its job's tools (this program, `agent-mcp`), and
//! Claude Code's sign-in for the source `claude`. What the part takes of the world comes in through `World`.

mod folders;
mod found;
mod looks;
mod routes;
pub mod shelf;

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, Weak};

use serde_json::{Map, Value, json};
use sturnus_agents::{Job, Runs, Step, Tool};
use sturnus_base::{py, py_slice, tx};
use sturnus_store::Book;

use crate::api::{self, Ask, Done, Obj};
use crate::config::{Config, TOOL_ROLES, model_for, secret, source_name, work_lang};
use crate::web::Reply;

pub use folders::{
    About, BUILT, LOCAL_URL, built_pages, folder_about, listening_here, listens,
    mentioned_addresses, port_of, servers_in,
};
pub use routes::{Parts, plugin};
pub use shelf::{SHELF_BASE, SHELF_SPAN, Shelf};

/// `AG.run(runner, job, runs, url, here, cwd, env_more)`: (the agent's answer, the calls it made).
pub type RunFn = dyn Fn(
        &str,
        &Job,
        &Runs,
        &str,
        &[&str],
        &Path,
        Option<&[(String, String)]>,
    ) -> anyhow::Result<(String, Vec<Step>)>
    + Send
    + Sync;

/// A name looked up: what it is, or none.
pub type Lookup = dyn Fn(&str) -> Option<String> + Send + Sync;

/// What the part takes of the world, so that a test gives it another. (The Python's tests put functions in the place
/// of `listening`, `T.cwd_of`, `A.proc_args`, `web_probe`, and a runner of their own in `AG.RUNNERS`.)
#[derive(Clone)]
pub struct World {
    /// `time.time()`
    pub clock: Arc<dyn Fn() -> f64 + Send + Sync>,
    /// `listening()`: the TCP ports processes of this user listen on, on this machine: [(port, pid)].
    pub listening: Arc<dyn Fn() -> Vec<(i64, i64)> + Send + Sync>,
    /// `T.cwd_of(pid)`: the folder a process runs in.
    pub cwd_of: Arc<dyn Fn(i64) -> Option<String> + Send + Sync>,
    /// `A.proc_args(pid)`: its command line.
    pub proc_args: Arc<dyn Fn(i64) -> Option<Vec<String>> + Send + Sync>,
    /// `web_probe(url)`: whether a page answers, and lets itself be shown inside the deck.
    pub probe: Arc<dyn Fn(&str) -> Obj + Send + Sync>,
    /// `source in AG.RUNNERS`: whether a job with tools may run on the agent of that source.
    pub runner: Arc<dyn Fn(&str) -> bool + Send + Sync>,
    /// `AG.run`.
    pub run: Arc<RunFn>,
    /// `claude_login()`: the person's Claude Code sign-in while it is good.
    pub claude_login: Arc<dyn Fn() -> Option<String> + Send + Sync>,
    /// `plain_dir()`: where an agent's command line runs.
    pub plain_dir: Arc<dyn Fn() -> PathBuf + Send + Sync>,
    /// `os.environ.get(name)`: a model's key by the name the settings give it.
    pub environ: Arc<Lookup>,
}

impl World {
    /// This machine's.
    pub fn real() -> World {
        World {
            clock: Arc::new(sturnus_base::now),
            listening: listening_here(),
            cwd_of: Arc::new(sturnus_base::procs::proc_cwd),
            proc_args: Arc::new(sturnus_base::procs::proc_args),
            probe: Arc::new(|url| {
                crate::pages::web_probe(
                    &json!(url),
                    &json!(""),
                    true,
                    &[],
                    &crate::pages::near::system_resolve(),
                )
            }),
            runner: Arc::new(|source| sturnus_agents::runner_of(source).is_some()),
            run: Arc::new(sturnus_agents::run),
            claude_login: Arc::new(|| crate::models::claude_login(&std::env::vars().collect())),
            plain_dir: Arc::new(|| {
                crate::models::plain_dir(&std::env::temp_dir(), &sturnus_base::paths::cache())
            }),
            environ: Arc::new(|k| std::env::var(k).ok()),
        }
    }
}

/// What the part is made with.
pub struct With {
    pub cfg: Arc<Config>,
    pub model: Arc<dyn api::Model>,
    /// The record of sessions: where the shelf keeps the port each folder is served on (`meta('shelf')`).
    pub book: Arc<Book>,
    pub sessions: Arc<dyn api::Sessions>,
    pub summaries: Arc<dyn api::Summaries>,
    pub matters: Arc<dyn api::Matters>,
    pub world: World,
    /// The command of the program that serves an agent its job's tools, the program first (the Python's `agents.py`
    /// run by Python; here `[this program, "agent-mcp"]`).
    pub here: Vec<String>,
}

/// The bot's side of the deck.
pub struct Bot {
    pub(crate) cfg: Arc<Config>,
    pub(crate) model: Arc<dyn api::Model>,
    pub(crate) sessions: Arc<dyn api::Sessions>,
    pub(crate) summaries: Arc<dyn api::Summaries>,
    pub(crate) matters: Arc<dyn api::Matters>,
    pub(crate) world: World,
    pub(crate) here: Vec<String>,
    /// `self.agent_runs`: "the jobs agents are doing with the deck's tools: a token each"
    pub agent_runs: Arc<Runs>,
    /// `self.shelf`: "pages built in a project's folder, served on this machine for the cards"
    pub shelf: Arc<Shelf>,
    /// `_about`
    pub about: About,
    /// The part itself, for the tools it hands out (held weakly: a job's tools keep nothing alive).
    me: OnceLock<Weak<Bot>>,
}

/// The look-up tools, by name (`run` in `tools`).
const LOOKS: [&str; 6] = [
    "matters",
    "matter",
    "pages",
    "sessions",
    "search",
    "remembered",
];

/// A look-up's failure as the agent is told of it (`failed: NAME: words`, agents.py 83): named as the Python would
/// have raised it. What the agents' layer cannot tell by itself is an error of the record: Python's sqlite3 raises
/// it as OperationalError, IntegrityError or DatabaseError.
fn named(e: anyhow::Error) -> anyhow::Error {
    if e.chain().any(|c| c.downcast_ref::<py::Raised>().is_some()) {
        return e;
    }
    match sturnus_store::py::name_of(&e).as_str() {
        name @ ("OperationalError" | "IntegrityError" | "DatabaseError") => {
            py::raise(name, e.to_string())
        }
        _ => e,
    }
}

impl Bot {
    pub fn new(with: With) -> Arc<Bot> {
        let bot = Arc::new(Bot {
            cfg: with.cfg,
            model: with.model,
            sessions: with.sessions,
            summaries: with.summaries,
            matters: with.matters,
            world: with.world,
            here: with.here,
            agent_runs: Arc::new(Runs::default()),
            shelf: Arc::new(Shelf::new(with.book)),
            about: About::default(),
            me: OnceLock::new(),
        });
        let _ = bot.me.set(Arc::downgrade(&bot));
        bot
    }

    /// `time.time()`
    pub fn now(&self) -> f64 {
        (self.world.clock)()
    }

    /// `A.ago(t)`, by the part's clock.
    pub(crate) fn ago(&self, t: f64) -> String {
        sturnus_mail::ago_at(t, self.now())
    }

    /// `folder_about(folder, most)`
    pub fn folder_about(&self, folder: &str, most: usize) -> String {
        folder_about(&self.about, folder, most)
    }

    /// One look-up tool asked by an agent: its text.
    pub fn look(&self, name: &str, args: &Obj) -> anyhow::Result<String> {
        match name {
            "matters" => self.look_matters(args),
            "matter" => self.look_matter(args),
            "pages" => self.look_pages(args),
            "sessions" => Ok(self.look_sessions(args)),
            "search" => self.look_search(args),
            "remembered" => self.look_remembered(args),
            other => Err(py::raise("KeyError", py::repr_str(other))),
        }
    }

    /// The deck's look-up tools as agents.py takes them, each answered here: those of NAMES, or all.
    pub fn tools(&self, names: Option<&[&str]>) -> Vec<Tool> {
        let me = self.me.get().cloned().unwrap_or_default();
        sturnus_matters::bot::LOOKUPS
            .iter()
            .filter(|l| LOOKS.contains(&l.name) && names.is_none_or(|n| n.contains(&l.name)))
            .map(|l| {
                let (me, name) = (me.clone(), l.name);
                Tool::new(
                    l.name,
                    l.what,
                    l.takes.clone(),
                    l.needs,
                    move |args: &Map<String, Value>| {
                        let bot = me
                            .upgrade()
                            .ok_or_else(|| py::raise("RuntimeError", "the bot's part is gone"))?;
                        bot.look(name, args).map_err(named)
                    },
                )
            })
            .collect()
    }

    /// PROMPT done by the agent the person set ROLE to, with TOOLS and none of its own: (its answer, the calls it
    /// made). M: the model to use in place of the role's; KEY: its key.
    #[allow(clippy::too_many_arguments)]
    pub fn run_job(
        &self,
        role: &str,
        prompt: &str,
        tools: Vec<Tool>,
        steps: i64,
        timeout: f64,
        m: Option<&Obj>,
        key: Option<&str>,
    ) -> anyhow::Result<(String, Vec<Step>)> {
        let cfg = self.cfg.all();
        let m: Obj = match m.filter(|m| !m.is_empty()) {
            Some(m) => m.clone(),
            None => model_for(&cfg, role).unwrap_or_default(),
        };
        let source = m
            .get("source")
            .ok_or_else(|| py::raise("KeyError", "'source'"))?;
        let src = match source {
            Value::Array(_) | Value::Object(_) => {
                return Err(py::raise(
                    "TypeError",
                    format!("unhashable type: '{}'", py::py_type(source)),
                ));
            }
            Value::String(s) if (self.world.runner)(s) => s.clone(),
            other => {
                let name = match other {
                    Value::String(s) => source_name(s).to_string(),
                    v => py::py_str(v),
                };
                return Err(py::raise(
                    "RuntimeError",
                    tx(
                        &format!("{name} 不能只带 Sturnus 的工具运行"),
                        &format!("{name} cannot run with Sturnus’s tools alone"),
                    ),
                ));
            }
        };
        let mut key = key.map(str::to_string);
        if src == "api" && key.is_none() {
            let of = py::get(&Value::Object(m.clone()), "key_of").clone();
            let kept = secret(&if py::truthy(&of) {
                py::py_str(&of)
            } else {
                role.to_string()
            });
            key = Some(if kept.is_empty() {
                let name = py::text(m.get("key_env").unwrap_or(&Value::Null));
                (self.world.environ)(&name).unwrap_or_default()
            } else {
                kept
            });
        }
        let login = if src == "claude" {
            (self.world.claude_login)().unwrap_or_default()
        } else {
            String::new()
        };
        let lang = py::or(&cfg["work_lang"], "zh");
        let job = Job {
            prompt: format!("{prompt}{}", work_lang(lang.as_str().unwrap_or(""))),
            tools,
            model: py::text(m.get("model").unwrap_or(&Value::Null)),
            timeout,
            steps,
            key: key.unwrap_or_default(),
            url: py::text(m.get("url").unwrap_or(&Value::Null)),
        };
        let url = format!(
            "http://127.0.0.1:{}",
            py::int(&py::or(&self.cfg.get("port"), 7788))
        );
        let here: Vec<&str> = self.here.iter().map(String::as_str).collect();
        let env: Option<Vec<(String, String)>> =
            (!login.is_empty()).then(|| vec![("CLAUDE_CODE_OAUTH_TOKEN".to_string(), login)]);
        (self.world.run)(
            &src,
            &job,
            &self.agent_runs,
            &url,
            &here,
            &(self.world.plain_dir)(),
            env.as_deref(),
        )
    }

    /// The action `models_test`: the model the page would set a role to, tried once. With a role whose work is done
    /// with tools, an agent at work with the deck's tools: asked to use one, and to say what it saw. (4795)
    pub fn models_test(&self, b: &Obj) -> anyhow::Result<Done> {
        let (role, m, key) = match self.summaries.model_from(b) {
            Ok(got) => got,
            Err(e) if sturnus_store::py::name_of(&e) == "ValueError" => {
                return Ok((false, Reply::Msg(py::str_of(&e))));
            }
            Err(e) => return Err(e),
        };
        let t = self.now();
        let failed = |e: &anyhow::Error| {
            let e = py::str_of(e);
            let (zh, en) = (format!("没调通：{e}"), format!("Did not work: {e}"));
            Ok((
                false,
                Reply::Msg(py_slice(tx(&zh, &en), 0, 300).to_string()),
            ))
        };
        if TOOL_ROLES.contains(&role.as_str()) {
            let got = self.run_job(
                &role,
                "Call the tool `matters` once. Then answer with one line: how many matters it listed, and nothing else.",
                self.tools(Some(&["matters"])),
                2,
                90.0,
                Some(&m),
                key.as_deref(),
            );
            let (out, steps) = match got {
                Ok(got) => got,
                Err(e) => return failed(&e),
            };
            let out = py::strip(&out);
            if steps.is_empty() {
                let o = py_slice(out, 0, 60);
                return Ok((
                    false,
                    Reply::Msg(
                        tx(
                            &format!("它回答了，但没有用 Sturnus 的工具：{o}"),
                            &format!("It answered without using Sturnus’s tools: {o}"),
                        )
                        .to_string(),
                    ),
                ));
            }
            let (secs, n, o) = (self.now() - t, steps.len(), py_slice(out, 0, 40));
            return Ok((
                true,
                Reply::Msg(
                    tx(
                        &format!("调通了（{secs:.1} 秒，用了 {n} 次工具）：{o}"),
                        &format!("Works ({secs:.1} s, {n} tool call(s)): {o}"),
                    )
                    .to_string(),
                ),
            ));
        }
        let how = Ask {
            m: Some(m),
            key,
            ..Ask::default()
        };
        let out = match self.model.ask("只回复两个字：好的", &role, &how) {
            Ok(out) => out,
            Err(e) => return failed(&e),
        };
        let (secs, o) = (self.now() - t, py_slice(py::strip(&out), 0, 40).to_string());
        Ok((
            true,
            Reply::Msg(
                tx(
                    &format!("调通了（{secs:.1} 秒）：{o}"),
                    &format!("Works ({secs:.1} s): {o}"),
                )
                .to_string(),
            ),
        ))
    }
}

impl api::Bot for Bot {
    fn bot_read(
        &self,
        text: &str,
        m: Option<&Obj>,
        key: Option<&str>,
    ) -> anyhow::Result<(Obj, Vec<Value>)> {
        Bot::bot_read(self, text, m, key)
    }

    fn found_pages(&self, mid: &str) -> anyhow::Result<Vec<Obj>> {
        Bot::found_pages(self, mid)
    }

    fn product_found(&self, mid: &str, url: &str) -> anyhow::Result<Option<String>> {
        Bot::product_found(self, mid, url)
    }

    fn steps_said(&self, steps: &[Value]) -> anyhow::Result<Vec<Obj>> {
        Bot::steps_said(self, steps)
    }
}
