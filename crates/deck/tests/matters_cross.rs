//! The matters' part against the Python: the same plan of steps gone through by the Python's deck methods (`S.Deck`'s,
//! bound as its tests bind them) and by this part, each side on a record and a folder of its own, with the same canned
//! answers of a model, of the session typed into, of the bot's look-ups and of the probe, and the same clock. Every
//! step's result, every prompt asked and every call made of the parts below compared as JSON text, byte for byte, with
//! the folder of each side, the ids made by chance (a matter made by hand, a remark, a team's job), the ids made from
//! the folder (a repository's matter, its channel), and the times the record's own code takes from the machine's clock
//! (`done`, `closed`) named alike on both sides.
//!
//! No agent is started, no model asked, no address reached: the Python's side asserts `S.DRY` and puts recorders in the
//! place of everything that would; this side is made of stand-ins.

mod p21;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use regex::Regex;
use serde_json::{Value, json};
use sturnus_base::{Lang, py, with_lang};
use sturnus_deck::api::{self, Ask, Done, Obj};
use sturnus_deck::config::Config;
use sturnus_deck::matters::{Desk, With};
use sturnus_deck::tailnet::NoTailnet;
use sturnus_deck::web::{Asked, Came, Req};
use sturnus_matters::{Matters, Remembered, Roots};
use sturnus_store::Book;

use p21::stand::{Kept, Pages, Sessions, Tasks, Wide, lock, obj, said};

// ---------- the stand-ins this test has of its own: a model and a bot that answer from a queue ----------

#[derive(Default)]
struct Canned {
    answers: Mutex<Vec<Value>>,
    asked: Mutex<Vec<Value>>,
}

fn raise_of(a: &Value) -> anyhow::Error {
    py::raise(a[0].as_str().unwrap(), a[1].as_str().unwrap().to_string())
}

impl api::Model for Canned {
    fn ask(&self, prompt: &str, role: &str, how: &Ask) -> anyhow::Result<String> {
        lock(&self.asked).push(json!([role, prompt, how.timeout.map(|t| t as i64)]));
        let a = {
            let mut q = lock(&self.answers);
            if q.is_empty() {
                json!({"raise": ["RuntimeError", "no answer left"]})
            } else {
                q.remove(0)
            }
        };
        if let Some(r) = a.get("raise") {
            return Err(raise_of(r));
        }
        Ok(a["say"].as_str().unwrap().to_string())
    }
    fn can_search(&self, _role: &str) -> bool {
        false
    }
}

#[derive(Default)]
struct Bot {
    read: Mutex<Value>,
    found: Mutex<Value>,
    take: Mutex<Value>,
    calls: Mutex<Vec<Value>>,
}

impl api::Bot for Bot {
    fn bot_read(
        &self,
        text: &str,
        _m: Option<&Obj>,
        _key: Option<&str>,
    ) -> anyhow::Result<(Obj, Vec<Value>)> {
        lock(&self.calls).push(json!(["read", text]));
        let a = lock(&self.read).clone();
        if a.is_null() {
            return Err(py::raise("RuntimeError", "no script"));
        }
        if let Some(r) = a.get("raise") {
            return Err(raise_of(r));
        }
        Ok((obj(a["j"].clone()), py::items(&a["steps"])))
    }
    fn found_pages(&self, mid: &str) -> anyhow::Result<Vec<Obj>> {
        lock(&self.calls).push(json!(["found", mid]));
        Ok(py::items(&lock(&self.found)).into_iter().map(obj).collect())
    }
    fn product_found(&self, mid: &str, url: &str) -> anyhow::Result<Option<String>> {
        lock(&self.calls).push(json!(["take", mid, url]));
        Ok(lock(&self.take).as_str().map(str::to_string))
    }
    fn steps_said(&self, steps: &[Value]) -> anyhow::Result<Vec<Obj>> {
        Ok(steps
            .iter()
            .map(|s| {
                obj(json!({"tool": s["tool"], "arg": py::text(py::get(py::get(s, "args"), "id"))}))
            })
            .collect())
    }
}

// ---------- the Rust side ----------

struct Side {
    root: String,
    cfg: Arc<Config>,
    book: Arc<Book>,
    m: Arc<Matters>,
    d: Arc<Desk>,
    sessions: Arc<Sessions>,
    kept: Arc<Kept>,
    pages: Arc<Pages>,
    tasks: Arc<Tasks>,
    model: Arc<Canned>,
    bot: Arc<Bot>,
    wide: Wide,
    names: HashMap<String, Value>,
    queried: usize,
}

fn git(repo: &str, args: &[&str]) {
    let ok = std::process::Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .env("GIT_AUTHOR_DATE", "2026-01-01T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z")
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok, "git {args:?}");
}

impl Side {
    fn new(root: &Path) -> Side {
        let at = |p: &str| root.join(p).to_string_lossy().into_owned();
        let cfg = Arc::new(Config::load_at(&root.join("conf/config.json")));
        let book = Arc::new(Book::new(Some(&root.join("state/sessions.db"))).unwrap());
        let m = Arc::new(
            Matters::new(
                book.clone(),
                Some(Arc::new(Roots::new(Some(&at("")), &[]))),
                None,
                Some(Box::new(|r: &str| {
                    sturnus_mail::key_of("p", &py::pjoin(r, ".git"))
                })),
            )
            .unwrap(),
        );
        let (sessions, kept, tasks, model, bot) = (
            Arc::new(Sessions::default()),
            Arc::new(Kept::default()),
            Arc::new(Tasks::default()),
            Arc::new(Canned::default()),
            Arc::new(Bot::default()),
        );
        let pages = Arc::new(Pages::new(root, cfg.clone()));
        let wide = Wide::new();
        *lock(&wide.clock) = Some(0.0);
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
            teams_home: at("state/teams"),
            teams_own: String::new(),
            teams_here: p21::here("").to_string_lossy().into_owned(),
            world: wide.world(),
        })
        .unwrap();
        d.bot.set(Some(bot.clone()));
        Side {
            root: root.to_string_lossy().into_owned(),
            cfg,
            book,
            m,
            d,
            sessions,
            kept,
            pages,
            tasks,
            model,
            bot,
            wide,
            names: HashMap::new(),
            queried: 0,
        }
    }

    /// The plan's names put in: '$x' is what was saved as x (inside a text too, the longest names first); '$R' the
    /// test's folder.
    fn sub(&self, v: &Value) -> Value {
        match v {
            Value::String(s) if s.starts_with('$') && self.names.contains_key(&s[1..]) => {
                self.names[&s[1..]].clone()
            }
            Value::String(s) => {
                let mut names: Vec<(&String, &Value)> = self.names.iter().collect();
                names.sort_by_key(|(k, _)| std::cmp::Reverse(k.len()));
                let mut s = s.clone();
                for (k, v) in names {
                    if let Some(v) = v.as_str() {
                        s = s.replace(&format!("${k}"), v);
                    }
                }
                json!(s.replace("$R", &self.root))
            }
            Value::Array(a) => Value::Array(a.iter().map(|x| self.sub(x)).collect()),
            Value::Object(o) => {
                Value::Object(o.iter().map(|(k, x)| (k.clone(), self.sub(x))).collect())
            }
            v => v.clone(),
        }
    }

    fn run(&mut self, plan: &[Value]) -> Vec<Value> {
        let mut out: Vec<Value> = Vec::new();
        for st in plan {
            let st = self.sub(st);
            let lang = if st.get("lang") == Some(&json!("en")) {
                Some(Lang::En)
            } else {
                None
            };
            let r = with_lang(lang, || self.step(&st, &out));
            out.push(json!({"r": r}));
        }
        out
    }

    fn step(&mut self, st: &Value, out: &[Value]) -> Value {
        let text = |k: &str| py::py_str(&st[k]);
        let call = |got: anyhow::Result<Value>| match got {
            Ok(v) => v,
            Err(e) => json!({"raised": sturnus_store::py::described(&e)}),
        };
        let pair = |got: anyhow::Result<Done>| call(got.map(|d| said(&d)));
        let maybe = |got: anyhow::Result<Option<Done>>| {
            call(got.map(|d| d.map_or(Value::Null, |d| said(&d))))
        };
        match st["do"].as_str().unwrap() {
            "clock" => *lock(&self.wide.clock) = Some(st["t"].as_f64().unwrap()),
            "cfg" => self.cfg.set(obj(st["set"].clone())).unwrap(),
            "answers" => *lock(&self.model.answers) = py::items(&st["list"]),
            "tasks" => {
                *lock(&self.wide.tasks) = py::items(&st["list"]);
                self.d.tasks_anew();
            }
            "live" => {
                *lock(&self.kept.rows) = obj(st["kept"].clone());
                *lock(&self.sessions.everyone) =
                    Arc::new(py::items(&st["everyone"]).into_iter().map(obj).collect());
            }
            "say_answer" => {
                let a = st["a"].clone();
                *lock(&self.sessions.say) = Arc::new(move |_| match a.get("raise") {
                    Some(r) => Err(raise_of(r)),
                    None => Ok((a["ok"].as_bool().unwrap(), a["r"].clone())),
                });
            }
            "launch_answer" => {
                *lock(&self.kept.launch_answer) =
                    (st["a"]["ok"].as_bool().unwrap(), st["a"]["r"].clone())
            }
            "new_answer" => {
                let a = st["a"].clone();
                if a["mode"] == "kept" {
                    *lock(&self.kept.new) = Kept::default().new.into_inner().unwrap();
                } else {
                    *lock(&self.kept.new) =
                        Arc::new(move |_, _| Ok((a["ok"].as_bool().unwrap(), a["r"].clone())));
                }
            }
            "scope" => {
                *lock(&self.tasks.scope) = st["v"]
                    .as_array()
                    .map(|v| (py::py_str(&v[0]), py::py_str(&v[1])));
            }
            "probe" => *lock(&self.wide.probe_answer) = obj(st["a"].clone()),
            "way" => *lock(&self.pages.way) = obj(st["v"].clone()),
            "runner" => lock(&self.wide.runners).push(text("source")),
            "bot" => {
                let set = &st["set"];
                if let Some(v) = set.get("read") {
                    *lock(&self.bot.read) = v.clone();
                }
                if let Some(v) = set.get("found") {
                    *lock(&self.bot.found) = v.clone();
                }
                if let Some(v) = set.get("take") {
                    *lock(&self.bot.take) = v.clone();
                }
            }
            "sql" => {
                let args: Vec<Value> = py::items(&st["args"]);
                self.book
                    .tx(|c| {
                        let ps: Vec<sturnus_store::Arg> =
                            args.iter().map(sturnus_store::Arg).collect();
                        c.execute(&text("q"), rusqlite::params_from_iter(ps))?;
                        Ok(())
                    })
                    .unwrap();
            }
            "repo" => {
                let repo = format!("{}/{}", self.root, text("path"));
                std::fs::create_dir_all(&repo).unwrap();
                for (name, t) in st["files"].as_object().cloned().unwrap_or_default() {
                    let f = Path::new(&repo).join(&name);
                    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
                    std::fs::write(f, t.as_str().unwrap()).unwrap();
                }
                git(&repo, &["init", "-q", "-b", "main"]);
                git(&repo, &["add", "-A"]);
                git(
                    &repo,
                    &[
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
                );
                let mid = Matters::mid("repo", &repo);
                let now = self.d.now();
                self.book
                    .tx(|c| {
                        c.execute(
                            "INSERT INTO matters (id, kind, key, title, made) VALUES (?, 'repo', ?, ?, ?)",
                            rusqlite::params![mid, repo, text("title"), now],
                        )?;
                        Ok(())
                    })
                    .unwrap();
                self.names.insert(text("save"), json!(mid));
                return json!(mid);
            }
            "add" => {
                let r = json!(self.m.add(&text("title"), Some(self.d.now())).unwrap());
                self.names.insert(text("save"), r.clone());
                return r;
            }
            "space" => {
                let paths: Vec<String> = py::items(&st["paths"]).iter().map(py::py_str).collect();
                let r = json!(
                    self.book
                        .space_add(&text("name"), &paths, None, "", Some(self.d.now()))
                        .unwrap()
                );
                self.names.insert(text("save"), r.clone());
                return r;
            }
            "space_set" => self
                .book
                .space_set(&text("id"), None, None, st["archived"].as_bool())
                .unwrap(),
            "mkdir" => std::fs::create_dir_all(text("path")).unwrap(),
            "live?" => return Value::Object(self.d.matters_live()),
            "tasks?" => return json!(*self.d.matters_tasks()),
            "act" => return pair(self.d.matter_act(&obj(st["b"].clone()))),
            "say" => {
                return pair(self.d.matter_say(
                    &text("mid"),
                    &st["text"],
                    st.get("exact").is_some_and(|e| e == true),
                ));
            }
            "session" => return call(self.d.matter_session(&text("mid"))),
            "shown" => {
                let page = st.get("page").filter(|p| !p.is_null()).cloned();
                return Value::Object(
                    self.d
                        .shown(&st["card"], &st["span"], &st["matter"], page, &st["why"])
                        .unwrap(),
                );
            }
            "reads" => return json!(self.d.reads(&text("role"))),
            "card" => {
                return maybe(
                    self.d
                        .card_called(&st["text"], &text("only"), st["own"] == true),
                );
            }
            "tell" => return maybe(self.d.secretary_tell(&st["text"], st["keep"] == true)),
            "show" => {
                let ss = st.get("ss").and_then(Value::as_object).cloned();
                return call(
                    self.d
                        .show_page(&obj(st["r"].clone()), ss.as_ref(), st["now"].as_f64())
                        .map(|e| e.map_or(Value::Null, Value::Object)),
                );
            }
            "shows" => return json!(self.d.shows_now()),
            "team" => return pair(self.d.team_act(&obj(st["b"].clone()))),
            "team_start" => {
                return json!(
                    self.d
                        .team_start(&text("kind"), &text("cwd"), &text("prompt"), &text("title"))
                        .unwrap()
                );
            }
            "team_say" => return json!(self.d.team_say(&text("kid"), &text("text")).unwrap()),
            "standing" => {
                let (s, at) = self.d.team_standing(&text("kid")).unwrap();
                // (`l.get('replied') or 0`: an int stays one)
                let at = if at.fract() == 0.0 {
                    json!(at as i64)
                } else {
                    json!(at)
                };
                return json!([s, at]);
            }
            "team_stop" => {
                self.d.team_stop(&text("kid")).unwrap();
            }
            "job" => {
                let j = self.d.teams.job(&text("id")).unwrap();
                return j.map_or(Value::Null, |j| {
                    Value::Object(
                        py::items(&st["keys"])
                            .iter()
                            .map(|k| (py::py_str(k), j[&py::py_str(k)].clone()))
                            .collect(),
                    )
                });
            }
            "wait" => return self.d_wait(&text("ask")),
            "ask" => return self.m.ask(&text("id")).unwrap().unwrap_or(Value::Null),
            "get" => {
                let req = Req::new("GET", &text("path"), "127.0.0.1", &[]);
                let came = Came {
                    via: "本机".into(),
                    https: false,
                };
                let a = self.d.answer(&Asked {
                    req: &req,
                    came: &came,
                    body: &Value::Null,
                });
                let mut body = serde_json::from_slice::<Value>(&a.body).unwrap();
                // (new in 0.45.2, which the Python has not: a matter's workflows as the form shows them (`flows`),
                // and with a team what it was given for its workflow's inputs and the workflow as it has it
                // (`inputs`, `flow`). Tried in matters.rs; left out of what is compared here)
                if text("path").starts_with("/api/team?")
                    && let Some(o) = body.as_object_mut()
                {
                    for k in ["flows", "inputs", "flow"] {
                        o.remove(k);
                    }
                }
                return json!([a.status, body]);
            }
            "record" => {
                let mut r = Obj::new();
                for t in py::items(&st["tables"]) {
                    let t = py::py_str(&t);
                    let rows = self
                        .book
                        .read(|c| {
                            sturnus_store::dicts(
                                c,
                                &format!("SELECT * FROM {t} ORDER BY rowid"),
                                [],
                            )
                        })
                        .unwrap();
                    r.insert(t, json!(rows));
                }
                return Value::Object(r);
            }
            "save" => {
                let mut v = out.last().unwrap()["r"].clone();
                for k in py::items(&st["path"]) {
                    v = match k {
                        Value::Number(n) => v[n.as_u64().unwrap() as usize].clone(),
                        k => v[py::py_str(&k)].clone(),
                    };
                }
                self.names.insert(text("name"), v);
            }
            "calls" => {
                // (what this says Sturnus composed of the words, for the sessions' `say` to write down where they go
                // in, the Python never said: it is the tests' of `know` to look at)
                let said: Vec<Value> = lock(&self.sessions.said)
                    .drain(..)
                    .map(|mut b| {
                        b.shift_remove(sturnus_deck::sessions::SAID_KEY);
                        Value::Object(b)
                    })
                    .collect();
                let launched: Vec<Value> = lock(&self.kept.launched)
                    .drain(..)
                    .map(|(k, p)| json!([k, p]))
                    .collect();
                let started: Vec<Value> = lock(&self.kept.started)
                    .drain(..)
                    .map(Value::Object)
                    .collect();
                let stopped: Vec<Value> = lock(&self.kept.stopped)
                    .drain(..)
                    .map(|(s, k)| json!([s, k]))
                    .collect();
                let notes: Vec<Value> = lock(&self.sessions.notes)
                    .drain(..)
                    .map(|(t, ok)| json!([t, ok]))
                    .collect();
                let done_: Vec<Value> = lock(&self.wide.ops).drain(..).collect();
                let probed: Vec<Value> = lock(&self.wide.probed)
                    .drain(..)
                    .map(|(u, o, v, owns)| json!([u, o, v, owns]))
                    .collect();
                let relayed: Vec<Value> = lock(&self.pages.relayed)
                    .drain(..)
                    .map(|(u, on, o)| json!([u, on, o]))
                    .collect();
                let asked: Vec<Value> = lock(&self.model.asked).drain(..).collect();
                let bot: Vec<Value> = lock(&self.bot.calls).drain(..).collect();
                let q = *lock(&self.wide.queried);
                let queries = q - self.queried;
                self.queried = q;
                return json!({"said": said, "launched": launched, "started": started, "stopped": stopped, "notes": notes,
                              "done": done_, "queries": queries, "probed": probed, "relayed": relayed, "asked": asked, "bot": bot});
            }
            other => panic!("no such step: {other}"),
        }
        Value::Null
    }

    fn d_wait(&self, aid: &str) -> Value {
        for _ in 0..400 {
            let v = self.m.ask(aid).unwrap().unwrap();
            if v["state"] != "answering" {
                return v;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        panic!("the answer never came")
    }
}

// ---------- what both sides gave, named alike ----------

/// The text of what a side gave with its folder, its ids made by chance or from its folder, and the record's own times
/// named alike: by order of first appearance, so that the same course gives the same names.
fn named(text: &str, root: &str) -> Value {
    let inside = {
        let t = py::dumps(&json!(root), false);
        t[1..t.len() - 1].to_string()
    };
    let mut text = text.replace(&inside, "<R>");
    let marks: [(&str, Regex); 6] = [
        ("M", Regex::new(r"\bm-[0-9a-f]{10}\b").unwrap()),
        ("W", Regex::new(r"\bw-[0-9a-f]{8}\b").unwrap()),
        ("N", Regex::new(r"\bn-[0-9a-f]{10}\b").unwrap()),
        ("P", Regex::new(r"\bp-[0-9a-f]{12}\b").unwrap()),
        ("T", Regex::new(r"\b(?:t|team)-([0-9a-f]{8})\b").unwrap()),
        // (a matter made by hand is keyed by the moment and four bytes made by chance)
        ("K", Regex::new(r"\b\d+\.\d{6}-([0-9a-f]{8})\b").unwrap()),
    ];
    for (tag, re) in &marks {
        let mut seen: Vec<String> = vec![];
        let found: Vec<String> = re
            .captures_iter(&text)
            .map(|c| {
                c.get(1)
                    .unwrap_or_else(|| c.get(0).unwrap())
                    .as_str()
                    .to_string()
            })
            .collect();
        for f in found {
            if !seen.contains(&f) {
                seen.push(f);
            }
        }
        for (i, f) in seen.iter().enumerate() {
            if *tag == "N" {
                // (a remark's id ends a task's title made of it: `#{n['id'][-4:]}`)
                text = text.replace(
                    &format!(" #{}\"", &f[f.len() - 4..]),
                    &format!(" #<N{}>\"", i + 1),
                );
            }
            text = text.replace(f.as_str(), &format!("<{tag}{}>", i + 1));
        }
    }
    let mut v = py::loads(&text).unwrap();
    fn times(v: &mut Value) {
        match v {
            Value::Object(o) => {
                // (a team's job, and its log: the teams' own code takes these times from the machine's clock, where the
                // Python's takes the clock the test set, as the record's own code does for when a matter was put away;
                // and a sync's check is named by six bytes made by chance)
                let team = o.contains_key("lead_at")
                    || (o.len() == 3 && o.contains_key("what") && o.contains_key("text"));
                for (k, x) in o.iter_mut() {
                    let check = k == "check"
                        && x.as_str().is_some_and(|c| {
                            c.len() == 12 && c.bytes().all(|b| b.is_ascii_hexdigit())
                        });
                    if (matches!(k.as_str(), "done" | "closed" | "hidden") && x.is_number())
                        || (team && matches!(k.as_str(), "at" | "lead_at"))
                    {
                        *x = json!("<t>");
                    } else if check {
                        *x = json!("<check>");
                    } else {
                        times(x);
                    }
                }
            }
            Value::Array(a) => a.iter_mut().for_each(times),
            _ => {}
        }
    }
    times(&mut v);
    v
}

/// The Python's side and this side through PLAN, compared step by step.
fn cross(plan: &[Value], conf: &Value) {
    let _one = p21::serial();
    let (_pt, py_root) = p21::root("mcross-py");
    let (_rt, rs_root) = p21::root("mcross-rs");
    for root in [&py_root, &rs_root] {
        std::fs::create_dir_all(root.join("conf")).unwrap();
        std::fs::write(root.join("conf/config.json"), conf.to_string()).unwrap();
        std::fs::create_dir_all(root.join("home")).unwrap();
    }
    let at = |root: &Path, p: &str| root.join(p).to_string_lossy().into_owned();
    // (this side reads the environment where the Python's does: the same folders of its own)
    let mut env = p21::EnvGuard::new();
    for (k, p) in [
        ("HOME", "home"),
        ("STURNUS_CONF", "conf/config.json"),
        ("STURNUS_CACHE", "cache"),
        ("AMAIL_HOME", "mail"),
        ("STURNUS_TASKS", "tasks.db"),
        ("AMAIL_CLAUDE_SESSIONS", "none"),
        ("CLAUDE_CONFIG_DIR", "home/.claude"),
        ("CODEX_HOME", "home/.codex"),
        ("ZELLIJ_SOCKET_DIR", "zellij"),
        ("TMUX_TMPDIR", "tmux"),
    ] {
        env.set(k, at(&rs_root, p));
    }
    env.set("STURNUS_DRY", "1");
    let plan_file = py_root.join("plan.json");
    std::fs::write(&plan_file, py::dumps(&json!(plan), true)).unwrap();
    let mut penv: Vec<(&str, String)> = [
        ("HOME", "home"),
        ("STURNUS_CONF", "conf/config.json"),
        ("STURNUS_CACHE", "cache"),
        ("AMAIL_HOME", "mail"),
        ("STURNUS_TASKS", "tasks.db"),
        ("AMAIL_CLAUDE_SESSIONS", "none"),
        ("CLAUDE_CONFIG_DIR", "home/.claude"),
        ("CODEX_HOME", "home/.codex"),
        ("ZELLIJ_SOCKET_DIR", "zellij"),
        ("TMUX_TMPDIR", "tmux"),
    ]
    .iter()
    .map(|(k, p)| (*k, at(&py_root, p)))
    .collect();
    penv.push(("STURNUS_DRY", "1".into()));
    penv.push(("ROOT", py_root.to_string_lossy().into_owned()));
    penv.push(("PATH", std::env::var("PATH").unwrap_or_default()));
    let py_out = p21::python(
        &py_root,
        p21::side::SIDE,
        &[&plan_file.to_string_lossy()],
        &penv,
    );
    let mut side = Side::new(&rs_root);
    let rs_out = side.run(plan);
    let py_side = named(&py_out, &py_root.to_string_lossy());
    let rs_side = named(
        &py::dumps(&json!(rs_out), false),
        &rs_root.to_string_lossy(),
    );
    p21::same(
        plan,
        &py::dumps(&py_side, false),
        py_side_steps(&rs_side).as_slice(),
    );
    drop(env);
}

fn py_side_steps(v: &Value) -> Vec<Value> {
    v.as_array().unwrap().clone()
}

// ---------- the plans ----------

/// The first settings of both sides.
fn conf() -> Value {
    json!({"port": 7788, "models": {"bot": {"source": "none"}}})
}

fn clock(t: f64) -> Value {
    json!({"do": "clock", "t": t})
}

fn calls() -> Value {
    json!({"do": "calls"})
}

/// A session that lasts, in the record, whose last word went to MID.
fn lasting(kid: &str, mid: &str, title: &str, at: f64, archived: bool, folder: &str) -> Vec<Value> {
    vec![
        json!({"do": "sql", "q": "INSERT INTO kept (id, title, folder, kind, name, made, at, archived) VALUES (?, ?, ?, 'claude', '', 1, ?, ?)",
               "args": [kid, title, folder, at, if archived { json!(at) } else { Value::Null }]}),
        json!({"do": "sql", "q": "INSERT INTO went (kept, seg, n, matter, how, at) VALUES (?, 1, 1, ?, 'steps', ?)", "args": [kid, mid, at]}),
    ]
}

/// The matters, their sessions and how each stands: the start of every plan.
fn setup() -> Vec<Value> {
    let mut p = vec![
        clock(1_764_800_000.25),
        json!({"do": "add", "title": "The App", "save": "app"}),
        json!({"do": "add", "title": "The Library", "save": "lib"}),
        json!({"do": "add", "title": "Empty", "save": "empty"}),
        json!({"do": "repo", "path": "repo", "title": "Repo", "files": {"scripts/check.sh": "true\n"}, "save": "rm"}),
        json!({"do": "repo", "path": "fresh", "title": "Fresh", "files": {"Cargo.toml": ""}, "save": "fresh"}),
        json!({"do": "mkdir", "path": "$R/work"}),
    ];
    for (kid, mid, title, at, arch, folder) in [
        ("k-app", "$app", "s", 10.0, false, ""),
        ("k-ask", "$app", "Asker", 12.0, false, ""),
        ("k-arch", "$app", "Arch", 13.0, true, ""),
        ("k-lib", "$lib", "Lib", 11.0, false, ""),
        ("k-old", "$rm", "Old", 9.0, false, "$R/repo"),
        ("k-gone", "$rm", "Gone", 14.0, false, "$R/gone"),
    ] {
        p.extend(lasting(kid, mid, title, at, arch, folder));
    }
    p.push(json!({"do": "live",
        "kept": {
            "k-app": {"live": "claude:app", "at": 30, "note": "the app's note"},
            "k-ask": {"live": "claude:ask"},
            "k-arch": {"live": "claude:arch"},
            "k-lib": {"live": "claude:lib", "replied": 7.5},
            "k-old": {"folder": "$R/repo", "wt": ""},
            "k-gone": {"folder": "$R/gone", "wt": "$R/gone-wt"},
            "k-plan": {"live": "claude:plan"},
            "k-bash": {"live": "claude:bash"},
            "k-wait": {"live": "claude:wait"},
            "k-ended": {"live": "claude:ended", "note": "it ended"},
            "k-unseen": {"unseen": true, "at": 3},
            "k-odd": {"live": 7}
        },
        "everyone": [
            {"id": "claude:app", "state": "idle", "summary": "doing app things", "at": 20},
            {"id": "claude:ask", "state": "waiting", "asking": {"tool": "AskUserQuestion", "input": {"questions": [{"question": "Which one?", "options": [{"label": "A"}, {"label": "B"}]}]}}},
            {"id": "claude:arch", "state": "idle"},
            {"id": "claude:lib", "state": "working", "at": 40.5},
            {"id": "claude:plan", "state": "working", "tool": "ExitPlanMode", "tool_at": 5, "tool_end": 1, "asking": {"input": {"plan": "Step one. Step two."}}},
            {"id": "claude:bash", "state": "waiting", "asking": {"tool": "Bash", "input": {"command": "rm -rf build", "description": "clean"}}},
            {"id": "claude:wait", "state": "waiting", "waiting_for": "an answer in words"},
            {"id": "claude:ended", "state": "ended"}
        ]}));
    p.push(json!({"do": "say_answer", "a": {"ok": true, "r": {"how": "type"}}}));
    p
}

fn act(b: Value) -> Value {
    json!({"do": "act", "b": b})
}

fn tell(text: &str) -> Value {
    json!({"do": "tell", "text": text, "keep": true})
}

fn answers(list: Value) -> Value {
    json!({"do": "answers", "list": list})
}

fn say_model(v: Value) -> Value {
    json!({"say": v.to_string()})
}

fn save(name: &str, path: Value) -> Value {
    json!({"do": "save", "name": name, "path": path})
}

#[test]
fn how_sessions_stand_and_where_words_for_a_matter_go() {
    let mut p = setup();
    p.extend([
        json!({"do": "live?"}),
        json!({"do": "tasks?"}),
        json!({"do": "tasks?"}),
        clock(1_764_800_006.0),
        json!({"do": "tasks", "list": [{"id": "t-x", "title": "A task", "status": "doing"}]}),
        json!({"do": "tasks?"}),
        calls(),
        // (a session at work on it gets the words, and none other)
        json!({"do": "say", "mid": "$app", "text": " go on "}),
        json!({"do": "say", "mid": "$app", "text": "   "}),
        json!({"do": "say", "mid": "$app", "text": 5}),
        json!({"do": "say", "mid": "m-none", "text": "x"}),
        json!({"do": "say", "mid": "$lib", "text": "for the library", "lang": "en"}),
        json!({"do": "say_answer", "a": {"ok": false, "r": "it went away"}}),
        json!({"do": "say", "mid": "$app", "text": "x"}),
        json!({"do": "say_answer", "a": {"ok": false, "r": {"msg": "stopped", "kept": "k-app"}}}),
        json!({"do": "say", "mid": "$app", "text": "y"}),
        json!({"do": "say_answer", "a": {"raise": ["OSError", "the terminal went away"]}}),
        json!({"do": "say", "mid": "$app", "text": "boom"}),
        json!({"do": "say_answer", "a": {"ok": true, "r": "typed"}}),
        json!({"do": "say", "mid": "$app", "text": "as a line"}),
        calls(),
        // (none running: the last one whose folder is there goes on; refused, nothing else is started)
        json!({"do": "say", "mid": "$rm", "text": "go on"}),
        json!({"do": "launch_answer", "a": {"ok": false, "r": "already running"}}),
        json!({"do": "say", "mid": "$rm", "text": "go on"}),
        json!({"do": "launch_answer", "a": {"ok": true, "r": "started"}}),
        json!({"do": "say", "mid": "$rm", "text": "again", "lang": "en"}),
        // (none at all: a new one in the matter's folder; a matter with neither)
        json!({"do": "new_answer", "a": {"mode": "fixed", "ok": true, "r": {"msg": "new", "kept": "k-new"}}}),
        json!({"do": "say", "mid": "$fresh", "text": "begin"}),
        json!({"do": "cfg", "set": {"new_kind": "codex"}}),
        json!({"do": "new_answer", "a": {"mode": "fixed", "ok": false, "r": "no terminal"}}),
        json!({"do": "say", "mid": "$fresh", "text": "begin again"}),
        json!({"do": "say", "mid": "$empty", "text": "anything"}),
        json!({"do": "say", "mid": "$empty", "text": "anything", "lang": "en"}),
        calls(),
        // (the session shown for a matter)
        json!({"do": "session", "mid": "$app"}),
        json!({"do": "session", "mid": "$rm"}),
        json!({"do": "session", "mid": "$lib"}),
        json!({"do": "session", "mid": "$empty"}),
        json!({"do": "session", "mid": "m-none"}),
        json!({"do": "shown", "card": "sessions", "span": "day", "matter": "$app", "why": ""}),
        json!({"do": "shown", "card": "sessions", "span": "day", "matter": "", "why": ""}),
        json!({"do": "shown", "card": "product", "span": "week", "matter": "$app", "page": "console", "why": "asked"}),
        json!({"do": "reads", "role": "summary"}),
        json!({"do": "reads", "role": "assist"}),
        json!({"do": "cfg", "set": {"models": {"summary": {"source": "pi"}, "assist": {"source": "api"}, "bot": {"source": "none"}}}}),
        json!({"do": "reads", "role": "summary"}),
        json!({"do": "reads", "role": "assist"}),
        // (merged into another a moment ago: words meant for that very one are not sent)
        json!({"do": "add", "title": "First", "save": "m1"}),
        json!({"do": "add", "title": "Second", "save": "m2"}),
        act(json!({"do": "set", "id": "$m1", "into": "$m2"})),
        json!({"do": "say", "mid": "$m1", "text": "for the first only", "exact": true}),
        json!({"do": "say", "mid": "$m1", "text": "for the first only", "exact": true, "lang": "en"}),
        calls(),
    ]);
    cross(&p, &conf());
}

#[test]
fn what_is_said_at_the_line() {
    let mut p = setup();
    let say_app = json!({"kind": "say", "matter": "$app", "why": "a go-ahead for it"});
    let tasks = |list: serde_json::Value| json!({"do": "tasks", "list": list});
    let reports = json!([{"id": "t-1", "scope": "p-x", "title": "Reports", "status": "done", "now": "merged yesterday", "at": 1_764_799_000.0, "decisions": [], "sessions": []}]);
    p.extend([
        // (cards called by name, with no model asked)
        json!({"do": "card", "text": "看板", "only": "", "own": false}),
        json!({"do": "card", "text": "show me the board of The App", "only": "", "own": false}),
        json!({"do": "card", "text": "The App 的简报", "only": "", "own": false}),
        json!({"do": "card", "text": "周报", "only": "", "own": false}),
        json!({"do": "card", "text": "打开 proxy", "only": "", "own": false}),
        json!({"do": "card", "text": "看板", "only": "$app", "own": true}),
        json!({"do": "card", "text": "打开看板", "only": "$app", "own": true}),
        json!({"do": "card", "text": "The Library 的看板", "only": "$app", "own": false}),
        json!({"do": "card", "text": 7, "only": "", "own": false}),
        act(json!({"do": "product", "id": "$app", "url": "http://127.0.0.1:8790/", "name": "console"})),
        json!({"do": "card", "text": "打开 console", "only": "", "own": false}),
        json!({"do": "card", "text": "打开 console", "only": "$lib", "own": false}),
        json!({"do": "card", "text": "打开 The App 的会话", "only": "", "own": false}),
        calls(),
        // (each kind a model can answer)
        answers(json!([say_model(json!({"kind": "show", "card": "board", "matter": "$app", "why": "wants to look"}))])),
        tell("how do the parts of the app stand, as a picture"),
        answers(json!([say_model(json!({"kind": "show", "card": "review", "span": "week"}))])),
        tell("what did last week come to"),
        answers(json!([say_model(json!({"kind": "show", "card": "sessions", "matter": "$app", "why": "its session"}))])),
        tell("the proxy 的会话还在吗？在的话打开"),
        answers(json!([say_model(json!({"kind": "show", "card": "product", "matter": "$app", "page": "Console", "why": "the console"}))])),
        tell("那个控制台怎么样了，打开我看一眼"),
        calls(),
        answers(json!([say_model(say_app.clone())])),
        tell(" ship it "),
        save("j1", json!([1, "judged"])),
        json!({"do": "ask", "id": "$j1"}),
        answers(json!([say_model(json!({"kind": "say", "matter": "m-none", "why": "unknown"}))])),
        tell("for nobody known"),
        // (of no matter there is: worked out in the background, which asks the model once more. Waited for: on a busy
        // machine that call took the answer the next step was given)
        save("w0", json!([1, "ask"])),
        json!({"do": "wait", "ask": "$w0"}),
        calls(),
        // (a question: answered from the record in the background; nothing found, then something)
        answers(json!([say_model(json!({"kind": "ask", "matter": "", "why": "about the record", "terms": ["nothing in here"], "days": 3}))])),
        tell("what was done yesterday"),
        save("q1", json!([1, "ask"])),
        json!({"do": "wait", "ask": "$q1"}),
        tasks(reports.clone()),
        answers(json!([
            say_model(json!({"kind": "ask", "matter": "", "why": "about the record", "terms": ["Reports"], "days": 3})),
            say_model(json!({"answer": "It is done [S1].", "used": ["S1"], "blocks": [{"kind": "list", "title": "T", "items": [{"text": "done", "s": "S1"}]}]}))
        ])),
        tell("what happened to the Reports"),
        save("q2", json!([1, "ask"])),
        json!({"do": "wait", "ask": "$q2"}),
        answers(json!([
            say_model(json!({"kind": "ask", "matter": "", "terms": ["Reports"]})),
            {"raise": ["RuntimeError", "exit 1"]}
        ])),
        tell("and the Reports now"),
        save("q3", json!([1, "ask"])),
        json!({"do": "wait", "ask": "$q3"}),
        calls(),
        // (anything else: worked out in the background, to a step the person takes)
        answers(json!([
            say_model(json!({"kind": "idea", "matter": "", "why": "fits none", "terms": ["Reports"]})),
            say_model(json!({"answer": "It bears on the reports [S1].", "used": ["S1"], "next": {"do": "start", "matter": "$app", "prompt": "Add a first page.", "why": "new work"}}))
        ])),
        tell("a first page of everything said"),
        save("w1", json!([1, "ask"])),
        json!({"do": "wait", "ask": "$w1"}),
        // (of one project, which has no task: the Python gives such a question the tasks of all others, the Rust none
        // (crates/matters/tests/cross.rs checks that). So there is none meanwhile)
        tasks(json!([])),
        answers(json!([
            say_model(json!({"kind": "idea", "matter": "$lib", "why": ""})),
            say_model(json!({"answer": "A thought.", "next": {"do": "keep", "matter": "$lib", "why": "a preference"}}))
        ])),
        tell("I like the quiet look better"),
        save("w2", json!([1, "ask"])),
        json!({"do": "wait", "ask": "$w2"}),
        tasks(reports),
        answers(json!([
            {"say": "not json at all"},
            {"raise": ["RuntimeError", "exit 1"]}
        ])),
        tell("tidy the settings page"),
        save("w3", json!([1, "ask"])),
        json!({"do": "wait", "ask": "$w3"}),
        answers(json!([
            say_model(json!({"kind": "idea", "matter": "", "why": ""})),
            say_model(json!({"answer": "x", "next": {"do": "start", "matter": "", "prompt": "Look into the cache."}}))
        ])),
        tell("the cache again"),
        save("w4", json!([1, "ask"])),
        json!({"do": "wait", "ask": "$w4"}),
        calls(),
        // (answers a model gets wrong, one that raises, too long, nothing to read)
        answers(json!([{"raise": ["RuntimeError", "exit 1"]}])),
        tell("said while the model was down"),
        answers(json!([{"raise": ["TimeoutError", "the model took too long"]}])),
        json!({"do": "tell", "text": "said while the model was slow", "keep": true, "lang": "en"}),
        json!({"do": "tell", "text": format!("{}No: only keep it as a note.", "do this. ".repeat(500)), "keep": true}),
        json!({"do": "tell", "text": "x".repeat(20001), "keep": true}),
        json!({"do": "tell", "text": "x".repeat(20001), "keep": true, "lang": "en"}),
        json!({"do": "tell", "text": "", "keep": true}),
        json!({"do": "tell", "text": 5, "keep": true}),
        answers(json!([say_model(json!({"kind": "idea"}))])),
        json!({"do": "tell", "text": "only whether it is something", "keep": false}),
        calls(),
        // (a team asked for: drafted, never typed)
        answers(json!([say_model(json!({"answer": "it bears on the repo [S1]", "used": [], "blocks": [], "next": {"do": "team", "matter": "$rm", "prompt": "The goal, written out", "n": 6, "check": ""}}))])),
        tell("派 4 个 agent 把 Repo 的测试补齐"),
        save("t1", json!([1, "ask"])),
        json!({"do": "wait", "ask": "$t1"}),
        answers(json!([say_model(json!({"answer": "x", "next": {"do": "start", "matter": "$app", "prompt": "Do it alone"}}))])),
        tell("组一个团队重做首页"),
        save("t2", json!([1, "ask"])),
        json!({"do": "wait", "ask": "$t2"}),
        answers(json!([{"raise": ["ZeroDivisionError", "division by zero"]}])),
        tell("派一队，8个agent，把 Repo 做成安全终端"),
        save("t3", json!([1, "ask"])),
        json!({"do": "wait", "ask": "$t3"}),
        calls(),
        // (no model that may read the words: the step as said, at once; and the record not given to one with tools)
        json!({"do": "cfg", "set": {"models": {"summary": {"source": "pi"}, "assist": {"source": "codex"}, "bot": {"source": "none"}}}}),
        tell("派一队把 Repo 做完"),
        save("t4", json!([1, "ask"])),
        json!({"do": "ask", "id": "$t4"}),
        tell("ship it again"),
        json!({"do": "tell", "text": "ship it again", "keep": true, "lang": "en"}),
        act(json!({"do": "ask", "text": "what happened"})),
        save("q4", json!([1, "ask"])),
        json!({"do": "wait", "ask": "$q4"}),
        calls(),
        // (the bot looks first, on the agent it is set to)
        json!({"do": "cfg", "set": {"models": {"bot": {"source": "scripted"}, "summary": {"source": "claude"}, "assist": {"source": "claude"}}}}),
        json!({"do": "runner", "source": "scripted"}),
        // (fixed in 0.45.1: a judging with no span is shown for a day, where the Python raised KeyError after the ask
        // was written; the bot's part always names one, and so does this: held by tests/matters.rs,
        // fixed_a_judging_with_no_span_is_shown_for_a_day_and_written_once)
        json!({"do": "bot", "set": {"read": {"j": {"kind": "show", "card": "product", "span": "day", "matter": "$rm", "url": "file:dist/index.html", "why": "it is the repo",
                                                   "note": "its built page, opened in a card"},
                                              "steps": [{"tool": "matters", "args": {}}, {"tool": "pages", "args": {"id": "$rm"}}]},
                                     "take": "Built page (dist/index.html)"}}),
        tell("在控制台打开新做的游戏"),
        json!({"do": "bot", "set": {"take": null}}),
        tell("再打开一次"),
        json!({"do": "bot", "set": {"read": {"j": {"kind": "say", "matter": "$app", "why": "for it", "note": "to the app"}, "steps": []}}}),
        tell("tell the app to go on"),
        json!({"do": "bot", "set": {"read": {"j": {"kind": "idea", "matter": "", "why": ""}, "steps": [{"tool": "search", "args": {"q": "x"}}]}}}),
        answers(json!([say_model(json!({"answer": "x", "next": {"do": "keep", "matter": ""}}))])),
        tell("a passing thought"),
        save("b1", json!([1, "ask"])),
        json!({"do": "wait", "ask": "$b1"}),
        json!({"do": "bot", "set": {"read": {"raise": ["RuntimeError", "Not logged in"]}}}),
        answers(json!([say_model(say_app.clone())])),
        tell("maybe a dark mode"),
        json!({"do": "bot", "set": {"read": {"raise": ["RuntimeError", "x".repeat(400)]}}}),
        answers(json!([say_model(say_app)])),
        json!({"do": "tell", "text": "maybe a light mode", "keep": true, "lang": "en"}),
        calls(),
        json!({"do": "record", "tables": ["asks", "ideas", "pages"]}),
    ]);
    cross(&p, &conf());
}

#[test]
fn the_step_the_person_takes() {
    let mut p = setup();
    let space = json!({"do": "space", "name": "Work", "paths": ["$R/work", "$R/gone", "$R/spaced "], "save": "sp"});
    let work = |nx: Value| {
        answers(json!([
            say_model(json!({"kind": "idea", "matter": "", "why": ""})),
            say_model(json!({"answer": "x", "next": nx}))
        ]))
    };
    let go = |ask: &str, more: Value| {
        let mut b = obj(more);
        b.insert("do".into(), json!("next"));
        b.insert("ask".into(), json!(format!("${ask}")));
        b.insert("how".into(), json!("go"));
        act(Value::Object(b))
    };
    let told = |text: &str, name: &str| -> Vec<Value> {
        vec![
            tell(text),
            save(name, json!([1, "ask"])),
            json!({"do": "wait", "ask": format!("${name}")}),
        ]
    };
    p.extend([
        space,
        json!({"do": "mkdir", "path": "$R/spaced "}),
        json!({"do": "mkdir", "path": "$R/spaced"}),
    ]);
    p.push(work(
        json!({"do": "start", "matter": "$app", "prompt": "Do it."}),
    ));
    p.extend(told("one", "a"));
    p.extend([
        // (the step taken: the words go to the matter's session; once)
        go("a", json!({})),
        go("a", json!({})),
        json!({"do": "ask", "id": "$a"}),
        act(json!({"do": "next", "ask": "$a", "how": "keep"})),
        act(json!({"do": "next", "ask": "$a", "how": "what"})),
        act(json!({"do": "next", "ask": "a-none", "how": "go"})),
        calls(),
    ]);
    p.push(work(
        json!({"do": "keep", "matter": "$lib", "why": "a preference"}),
    ));
    p.extend(told("I like the quiet look better", "b"));
    p.extend([
        // (kept as a thought; still theirs to have done, in a folder of a workspace)
        go("b", json!({"place": "$R/gone"})),
        go("b", json!({"place": "/etc"})),
        go("b", json!({"place": "$R/work/"})),
        go("b", json!({"place": " $R/work"})),
        go("b", json!({"place": "$R/spaced "})),
        go("b", json!({"place": "$R/spaced"})),
        go("b", json!({"place": ["x"]})),
        go("b", json!({"place": 7})),
        json!({"do": "new_answer", "a": {"mode": "fixed", "ok": true, "r": {"msg": "opened", "kept": "k-new", "marker": "m"}}}),
        go("b", json!({"place": "$R/work"})),
        json!({"do": "ask", "id": "$b"}),
        json!({"do": "record", "tables": ["ideas"]}),
        calls(),
    ]);
    p.push(work(
        json!({"do": "start", "matter": "m-nowhere", "prompt": "Look into the cache."}),
    ));
    p.extend(told("the cache again", "c"));
    p.extend([
        // (no matter named: not gone until one is; then to another, in other words)
        go("c", json!({})),
        go("c", json!({"matter": "$lib", "text": "   "})),
        go("c", json!({"matter": "$lib", "text": ""})),
        go("c", json!({"matter": "$lib", "text": "x".repeat(20001)})),
        go(
            "c",
            json!({"matter": "$lib", "text": " Look into the cache of the library. "}),
        ),
        json!({"do": "ask", "id": "$c"}),
        calls(),
    ]);
    p.push(work(json!({"do": "start", "matter": "", "prompt": "x"})));
    p.extend(told("maybe a dark look", "e"));
    p.push(work(json!({"do": "start", "matter": "", "prompt": "x"})));
    p.extend(told("never mind this", "f"));
    p.extend([
        act(json!({"do": "next", "ask": "$e", "how": "keep"})),
        act(json!({"do": "next", "ask": "$f", "how": "drop", "lang": "en"})),
        act(json!({"do": "next", "ask": "$e", "how": "drop"})),
        act(json!({"do": "next", "ask": "$e", "how": "keep"})),
        json!({"do": "ask", "id": "$e"}),
        json!({"do": "ask", "id": "$f"}),
        calls(),
    ]);
    p.push(work(
        json!({"do": "start", "matter": "$app", "prompt": "Do it."}),
    ));
    p.extend(told("and this one", "g"));
    p.extend([
        // (sending that fails leaves the step open; one that raises says the words may have gone)
        json!({"do": "say_answer", "a": {"ok": false, "r": {"msg": "stopped at a prompt", "kept": "k-app"}}}),
        go("g", json!({})),
        json!({"do": "ask", "id": "$g"}),
        json!({"do": "say_answer", "a": {"raise": ["OSError", "the terminal went away"]}}),
        go("g", json!({})),
        json!({"do": "ask", "id": "$g"}),
        json!({"do": "say_answer", "a": {"ok": true, "r": {"how": "start"}}}),
        go("g", json!({})),
        json!({"do": "ask", "id": "$g"}),
        json!({"do": "space_set", "id": "$sp", "archived": true}),
        calls(),
    ]);
    // (a team as the step: sent as the person left it, once)
    p.push(answers(json!([say_model(json!({"answer": "it bears on the repo [S1]", "used": [], "blocks": [], "next": {"do": "team", "matter": "$rm", "prompt": "The goal", "n": 6, "check": ""}}))])));
    p.extend(told("派 4 个 agent 把 Repo 的测试补齐", "t"));
    p.extend([
        json!({"do": "new_answer", "a": {"mode": "kept"}}),
        go("t", json!({"matter": "$app", "text": "g", "n": 2, "check": "true"})),
        go("t", json!({"matter": "$rm", "text": "  ", "n": 2, "check": "true"})),
        go("t", json!({"matter": "$rm", "text": "Add the tests", "n": "2", "check": "true"})),
        go("t", json!({"matter": "$rm", "text": "Add the tests", "n": 2, "check": "true"})),
        save("job", json!([1, "team"])),
        go("t", json!({"matter": "$rm", "text": "again", "n": 2, "check": "true"})),
        json!({"do": "ask", "id": "$t"}),
        json!({"do": "job", "id": "$job", "keys": ["state", "matter", "goal", "n", "kind", "check", "workflow", "branch"]}),
        calls(),
        json!({"do": "record", "tables": ["asks", "ideas"]}),
    ]);
    cross(&p, &conf());
}

#[test]
fn every_word_on_a_matter_and_the_routes() {
    let mut p = setup();
    let get = |path: &str| json!({"do": "get", "path": path});
    let show = |now: f64, r: Value| {
        json!({"do": "show", "r": r, "now": now,
        "ss": {"agent-1": {"id": "claude:app", "name": "agent-1", "title": "Building the app", "cwd": "/nowhere"},
               "bad": {"id": "x", "title": "ti\u{7}tle", "cwd": 7}}})
    };
    p.extend([
        // (the product: its pages, given by name and renamed; never the deck; only text)
        act(json!({"do": "product", "id": "$app", "url": "http://127.0.0.1:8790/", "name": "console"})),
        act(json!({"do": "product", "id": "$app", "url": "http://127.0.0.1:22090/", "name": "flexproxy"})),
        act(json!({"do": "product", "id": "$app", "url": "http://127.0.0.1:22091/", "name": "proxy", "was": "flexproxy"})),
        act(json!({"do": "product", "id": "$app", "url": "http://127.0.0.1:7788/", "name": "deck"})),
        act(json!({"do": "product", "id": "$app", "url": "http://localhost:7788/#/desk"})),
        act(json!({"do": "product", "id": "$app", "url": "http://x.example/", "name": "n".repeat(41)})),
        json!({"do": "act", "b": {"do": "product", "id": "$app", "url": "http://x.example/", "name": "n".repeat(41)}, "lang": "en"}),
        act(json!({"do": "product", "id": "$app", "url": "http://x.example/", "name": 7})),
        act(json!({"do": "product", "id": "$app", "url": false, "name": "console"})),
        act(json!({"do": "product", "id": "$app", "url": "", "name": "console", "was": 7})),
        act(json!({"do": "product", "id": "$app", "url": "http://127.0.0.1:8790/", "name": "proxy", "was": "console"})),
        json!({"do": "act", "b": {"do": "product", "id": "$app", "url": "http://x.example/", "name": "x", "was": "gone"}, "lang": "en"}),
        act(json!({"do": "product_ok", "id": "$app", "name": "nope"})),
        act(json!({"do": "product_ok", "id": "$app", "name": 7})),
        act(json!({"do": "product_ok", "id": "$app", "name": "console"})),
        // (what the bot's part finds, and one of those taken)
        json!({"do": "bot", "set": {"found": [{"url": "file:dist/index.html", "what": "1 KB", "kind": "built"}], "take": "Built page"}}),
        act(json!({"do": "product_find", "id": "$rm"})),
        act(json!({"do": "product_take", "id": "$rm", "url": "file:dist/leak.txt"})),
        act(json!({"do": "product_take", "id": "$rm", "url": "file:dist/index.html"})),
        json!({"do": "bot", "set": {"take": null}}),
        json!({"do": "act", "b": {"do": "product_take", "id": "$rm", "url": "file:dist/index.html"}, "lang": "en"}),
        act(json!({"do": "product_take", "id": "$rm", "url": 7})),
        calls(),
        // (remarks: kept, dropped, sent to the session as one message, kept as tasks)
        act(json!({"do": "note", "id": "$app", "text": "first remark", "url": "http://localhost:3000/", "x": 0.5, "y": 0.25, "w": 900, "h": 600})),
        save("n1", json!([1, "note"])),
        // (two remarks made in one moment are ordered by their ids, which are made by chance: one moment each)
        clock(1_764_800_001.0),
        act(json!({"do": "note", "id": "$app", "text": "second remark", "url": "http://localhost:3001/"})),
        save("n2", json!([1, "note"])),
        act(json!({"do": "note", "id": "$app", "text": " "})),
        act(json!({"do": "note", "id": "$app", "text": "x".repeat(2001)})),
        json!({"do": "act", "b": {"do": "note", "id": "$app", "text": "x".repeat(2001)}, "lang": "en"}),
        act(json!({"do": "note_send", "id": "$app", "notes": [], "how": "say"})),
        act(json!({"do": "note_send", "id": "$app", "notes": ["$n1"]})),
        act(json!({"do": "note_set", "id": "$app", "note": "$n1", "state": "dropped"})),
        act(json!({"do": "note_set", "id": "$app", "note": "$n1", "state": "open"})),
        act(json!({"do": "note_set", "id": "$app", "note": "$n1", "state": "what"})),
        json!({"do": "say_answer", "a": {"ok": false, "r": "nobody there"}}),
        act(json!({"do": "note_send", "id": "$app", "notes": ["$n1", "$n2"], "how": "say"})),
        json!({"do": "say_answer", "a": {"ok": true, "r": {"how": "type"}}}),
        act(json!({"do": "note_send", "id": "$app", "notes": ["$n1", "$n2"], "how": "say"})),
        act(json!({"do": "note_send", "id": "$app", "notes": ["$n1"], "how": "say"})),
        act(json!({"do": "note", "id": "$rm", "text": "a third"})),
        save("n3", json!([1, "note"])),
        clock(1_764_800_002.0),
        act(json!({"do": "note", "id": "$rm", "text": format!("{}and one end", "the same beginning ".repeat(8))})),
        save("n4", json!([1, "note"])),
        act(json!({"do": "note_send", "id": "$rm", "notes": ["$n3", "$n4"], "how": "task"})),
        json!({"do": "scope", "v": ["p-app", "app"]}),
        act(json!({"do": "note_send", "id": "$rm", "notes": ["$n3", "$n4"], "how": "task"})),
        act(json!({"do": "note", "id": "$lib", "text": "on a matter with no repository"})),
        save("n5", json!([1, "note"])),
        act(json!({"do": "note_send", "id": "$lib", "notes": ["$n5"], "how": "task"})),
        json!({"do": "act", "b": {"do": "note_send", "id": "$lib", "notes": ["$n5"], "how": "sya"}, "lang": "en"}),
        calls(),
        // (where a word belongs, ideas, matters made and changed)
        act(json!({"do": "idea", "text": "maybe a dark mode"})),
        save("i1", json!([1, "idea"])),
        act(json!({"do": "idea", "text": "about The App", "matter": ""})),
        act(json!({"do": "idea", "text": "for the library", "matter": "$lib"})),
        act(json!({"do": "idea", "text": "   "})),
        act(json!({"do": "idea", "text": "x".repeat(20001)})),
        act(json!({"do": "idea", "text": "y"})),
        act(json!({"do": "idea_set", "idea": "$i1", "state": "dropped"})),
        act(json!({"do": "idea_set", "idea": "$i1", "state": "used", "matter": "$app", "used": 5})),
        act(json!({"do": "idea_set", "idea": "i-none", "state": "open"})),
        act(json!({"do": "add", "title": "  "})),
        act(json!({"do": "add", "title": "  A matter   of mine "})),
        act(json!({"do": "move", "kept": "k-app", "seg": "1", "n": 1, "to": "$lib"})),
        act(json!({"do": "move", "kept": "k-app", "seg": null, "n": 1, "to": "$lib"})),
        act(json!({"do": "move", "kept": "k-app", "seg": "x", "n": 1, "to": "$lib"})),
        act(json!({"do": "move", "kept": "k-none", "seg": 1, "n": 1, "to": "$lib"})),
        act(json!({"do": "set", "id": "$lib", "title": "The Library, renamed", "hidden": "yes"})),
        act(json!({"do": "set", "id": "$empty", "hidden": true})),
        act(json!({"do": "set", "id": "m-none", "title": "x"})),
        act(json!({"do": "synced", "id": "$app", "at": 5})),
        act(json!({"do": "synced", "id": "m-none", "at": 5})),
        act(json!({"do": "check", "id": "$app", "check": "c-none", "answers": {}})),
        act(json!({"do": "rule", "rule": "r-none", "on": true})),
        act(json!({"do": "rule", "rule": "r-none", "on": 1})),
        act(json!({"do": "forget", "judged": "a-none"})),
        act(json!({"do": "relay", "url": "http://127.0.0.1:8790/", "from": "http://127.0.0.1:7788"})),
        act(json!({"do": "relay", "url": "http://127.0.0.1:8790/", "on": false, "from": 7})),
        act(json!({"do": "relay", "url": 7})),
        act(json!({"do": "what"})),
        act(json!({"do": 7})),
        json!({"do": "act", "b": {}, "lang": "en"}),
        calls(),
        // (words said to a matter: judged first, or sent; named, with a card's name, a team, a look)
        answers(json!([say_model(json!({"kind": "say", "matter": "$app", "why": "x"}))])),
        tell("ship it"),
        save("j1", json!([1, "judged"])),
        act(json!({"do": "say", "id": "$app", "text": "ship it", "judged": "$j1"})),
        act(json!({"do": "say", "id": "$app", "text": "ship it", "judged": "$j1"})),
        act(json!({"do": "unsay", "judged": "$j1"})),
        json!({"do": "ask", "id": "$j1"}),
        answers(json!([say_model(json!({"kind": "say", "matter": "$app", "why": "x"}))])),
        tell("the helper is wrong"),
        save("j2", json!([1, "judged"])),
        act(json!({"do": "say", "id": "$lib", "text": "other words", "judged": "$j2"})),
        act(json!({"do": "say", "id": "$lib", "text": "the helper is wrong", "judged": "$j2"})),
        json!({"do": "ask", "id": "$j2"}),
        answers(json!([say_model(json!({"kind": "say", "matter": "$app", "why": "x"}))])),
        tell("not this one"),
        save("j3", json!([1, "judged"])),
        act(json!({"do": "unsay", "judged": "$j3"})),
        act(json!({"do": "unsay", "judged": "$j3"})),
        act(json!({"do": "idea", "text": "not this one", "judged": "$j3"})),
        answers(json!([say_model(json!({"kind": "say", "matter": "$app", "why": "x"}))])),
        tell("keep this one"),
        save("j4", json!([1, "judged"])),
        act(json!({"do": "idea", "text": "keep this one", "judged": "$j4"})),
        act(json!({"do": "forget", "judged": "$j2"})),
        answers(json!([say_model(json!({"kind": "say", "matter": "$app", "why": "x"}))])),
        tell("it will not go"),
        save("j5", json!([1, "judged"])),
        json!({"do": "say_answer", "a": {"raise": ["OSError", "the terminal went away"]}}),
        act(json!({"do": "say", "id": "$app", "text": "it will not go", "judged": "$j5"})),
        json!({"do": "ask", "id": "$j5"}),
        json!({"do": "say_answer", "a": {"ok": true, "r": {"how": "type"}}}),
        act(json!({"do": "say", "id": "$app", "text": "The App 的看板", "named": true})),
        act(json!({"do": "say", "id": "$app", "text": "看板"})),
        act(json!({"do": "say", "id": "$app", "text": "打开看板"})),
        act(json!({"do": "say", "id": "$app", "text": "打开 proxy"})),
        act(json!({"do": "say", "id": "$lib", "text": "打开 proxy"})),
        answers(json!([say_model(json!({"kind": "show", "card": "product", "matter": "$app", "why": "its admin side"}))])),
        act(json!({"do": "say", "id": "$app", "text": "打开 The App 的管理端", "named": true})),
        answers(json!([say_model(json!({"kind": "idea", "matter": "", "why": "unclear"}))])),
        act(json!({"do": "say", "id": "$app", "text": "打开 The App 的那个东西", "named": true})),
        act(json!({"do": "say", "id": "$app", "text": "The App 的测试挂了，看看", "named": true})),
        answers(json!([say_model(json!({"answer": "x", "next": {"do": "team", "matter": "", "prompt": "Make it secure", "n": 3}}))])),
        act(json!({"do": "say", "id": "$rm", "named": true, "text": "继续派一队agent去优化 Repo"})),
        save("t1", json!([1, "ask"])),
        json!({"do": "wait", "ask": "$t1"}),
        act(json!({"do": "say", "id": "$rm", "text": 5})),
        calls(),
        // (a page a session shows, kept with its matter and told to the desk)
        show(100.5, json!({"from": "agent-1", "url": " http://127.0.0.1:8790/ ", "name": " the  console ", "for": "the app"})),
        show(101.5, json!({"from": "agent-1", "url": "http://127.0.0.1:8790/"})),
        show(102.5, json!({"from": "agent-1", "url": "http://127.0.0.1:8790/admin", "name": "admin"})),
        show(103.5, json!({"from": "agent-1", "url": "http://localhost:5173/", "cwd": "$R/repo/scripts"})),
        show(104.5, json!({"from": "agent-1", "url": "http://10.0.0.7:9000/x", "name": "staging"})),
        show(105.5, json!({"from": "agent-9", "url": "https://elsewhere.example/x"})),
        show(105.5, json!({"from": "agent-1", "url": "https://docs.example/guide", "name": "guide", "for": "The Library, renamed"})),
        show(106.0, json!({"from": "bad\u{0}", "url": "http://127.0.0.1:6200/", "name": "ok", "for": 9, "cwd": ["x"]})),
        show(107.0, json!({"from": "bad", "url": "http://127.0.0.1:6201/"})),
        show(108.0, json!({"from": "agent-1", "url": "javascript:alert(1)"})),
        show(108.0, json!({"from": "agent-1", "url": "http://127.0.0.1:7788/#/desk"})),
        show(108.0, json!({"from": "agent-1", "url": "http://x.example/", "name": 7})),
        show(108.0, json!({"from": "agent-1", "url": "http://[::1"})),
        // (fixed in 0.45.1: a page in the record whose address urlsplit refuses is passed over, where the Python raised
        // ValueError at every page shown; that page is no longer put in the record here: held by tests/matters.rs,
        // fixed_a_page_address_in_the_record_that_urlsplit_refuses_is_passed_over)
        show(109.0, json!({"from": "agent-9", "url": "http://127.0.0.1:6300/"})),
        json!({"do": "shows"}),
        // (a team's sessions, through the deck)
        json!({"do": "new_answer", "a": {"mode": "kept"}}),
        json!({"do": "standing", "kid": "k-none"}),
        json!({"do": "team_start", "kind": "claude", "cwd": "$R/repo", "prompt": "do it", "title": "a step"}),
        json!({"do": "standing", "kid": "k1"}),
        json!({"do": "live", "kept": {"k1": {"live": "claude:1", "replied": null}}, "everyone": [{"id": "claude:1", "state": "idle"}]}),
        json!({"do": "standing", "kid": "k1"}),
        json!({"do": "live", "kept": {"k1": {"live": "claude:1", "unseen": true, "replied": 5.5}}, "everyone": [{"id": "claude:1", "state": "idle"}]}),
        json!({"do": "standing", "kid": "k1"}),
        json!({"do": "team_say", "kid": "k1", "text": "again"}),
        json!({"do": "live", "kept": {"k1": {"unseen": true, "replied": 5}}, "everyone": []}),
        json!({"do": "standing", "kid": "k1"}),
        json!({"do": "team_say", "kid": "k1", "text": "more"}),
        json!({"do": "team_start", "kind": "claude", "cwd": "$R/repo", "prompt": "do it", "title": "another"}),
        clock(1_764_800_200.0),
        json!({"do": "standing", "kid": "k2"}),
        json!({"do": "live", "kept": {"k1": {"live": "claude:1"}}, "everyone": [{"id": "claude:1", "state": "working"}]}),
        json!({"do": "team_stop", "kid": "k1"}),
        json!({"do": "team_stop", "kid": "k-none"}),
        calls(),
        // (what the person does with a team)
        json!({"do": "team", "b": {"do": "team", "id": "$app", "goal": "g", "n": 2, "check": "true"}}),
        json!({"do": "team", "b": {"do": "team", "id": "m-none", "goal": "g", "n": 2, "check": "true"}}),
        json!({"do": "team", "b": {"do": "team", "id": "$rm", "goal": "g", "n": 2}}),
        json!({"do": "team", "b": {"do": "team", "id": "$rm", "goal": "", "n": 2, "check": "true"}}),
        json!({"do": "team", "b": {"do": "team", "id": "$rm", "goal": "g", "n": "2", "check": "true"}}),
        json!({"do": "team", "b": {"do": "team", "id": "$rm", "goal": "g", "n": 9, "check": "true"}, "lang": "en"}),
        json!({"do": "team", "b": {"do": "team", "id": "$rm", "goal": "g".repeat(8001), "n": 2, "check": "true"}}),
        json!({"do": "team", "b": {"do": "team", "id": "$rm", "goal": "g", "n": 2, "check": "c".repeat(1001)}, "lang": "en"}),
        json!({"do": "team", "b": {"do": "team", "id": "$rm", "goal": "add a thing", "n": 2, "kind": "bash", "check": "true"}}),
        save("job", json!([1, "team"])),
        json!({"do": "job", "id": "$job", "keys": ["state", "matter", "goal", "n", "kind", "check", "workflow", "branch", "lead"]}),
        json!({"do": "team", "b": {"do": "team", "id": "$rm", "goal": "another", "n": 1, "check": "true"}}),
        json!({"do": "team", "b": {"do": "team_merge", "team": "$job"}}),
        json!({"do": "team", "b": {"do": "team_clear", "team": "$job"}}),
        json!({"do": "team", "b": {"do": "team_stop", "team": "t-none"}, "lang": "en"}),
        json!({"do": "team", "b": {"do": "team_x"}}),
        act(json!({"do": "team_merge", "team": "t-none"})),
        get("/api/desk"),
        get("/api/team?matter=$rm"),
        get("/api/team?id=$job"),
        json!({"do": "team", "b": {"do": "team_stop", "team": "$job"}}),
        json!({"do": "job", "id": "$job", "keys": ["state"]}),
        calls(),
        // (the routes)
        get("/api/desk"),
        get("/api/matter?id=$app"),
        get("/api/matter?id=$rm"),
        get("/api/matter?id=m-none"),
        get("/api/matter;x?id=$lib"),
        get("/api/matter/part?id=$app&p=x"),
        get("/api/matter/turn?kept=k-app&seg=1&n=1"),
        get("/api/matter/turn?kept=k-app&seg=x&n=1"),
        get("/api/matter/commit?id=$rm&h=0000000"),
        get("/api/words"),
        get("/api/words?since=1764800000&until=1764899999.5&limit=0&matter=$app"),
        get("/api/words?since=1e5&limit=1500"),
        get("/api/model"),
        get("/api/ask?id=$j1"),
        get("/api/ask?id=a-none"),
        get("/api/mem"),
        get("/api/sync?id=$app"),
        get("/api/sync?id=$app&check=c-none"),
        get("/api/product?id=$app"),
        get("/api/product?id=m-none"),
        get("/api/team"),
        get("/api/team?matter=m-none"),
        get("/api/team?id=t-none"),
        get("/api/web?url=http%3A%2F%2F127.0.0.1%3A8790%2F&from=http%3A%2F%2F127.0.0.1%3A7788"),
        json!({"do": "way", "v": {"relay": "can"}}),
        json!({"do": "probe", "a": {"ok": false, "why": "cert"}}),
        get("/api/web?url=https%3A%2F%2F127.0.0.1%3A8443%2F&from=http%3A%2F%2F127.0.0.1%3A7788"),
        json!({"do": "cfg", "set": {"https_port": 443}}),
        get("/api/web?url=https%3A%2F%2F127.0.0.1%3A8443%2F"),
        get("/api/desks"),
        get("/api/model/x"),
        calls(),
        json!({"do": "record", "tables": ["asks", "ideas", "notes", "pages", "matters"]}),
    ]);
    cross(&p, &conf());
}

/// A record with no matter yet: what a model is told then, and the routes over nothing.
#[test]
fn with_no_matter_yet() {
    let p = vec![
        clock(1_764_900_000.5),
        json!({"do": "say_answer", "a": {"ok": true, "r": {"how": "type"}}}),
        json!({"do": "live?"}),
        answers(json!([
            say_model(json!({"kind": "idea", "matter": "", "why": ""})),
            say_model(
                json!({"answer": "x", "next": {"do": "start", "matter": "", "prompt": "Begin."}})
            )
        ])),
        tell("something to begin"),
        save("w", json!([1, "ask"])),
        json!({"do": "wait", "ask": "$w"}),
        answers(json!([say_model(
            json!({"answer": "x", "next": {"do": "team", "matter": "", "prompt": "All of it"}})
        )])),
        tell("派一队把它做完"),
        save("t", json!([1, "ask"])),
        json!({"do": "wait", "ask": "$t"}),
        act(
            json!({"do": "next", "ask": "$t", "how": "go", "text": "All of it", "n": 2, "check": "true"}),
        ),
        act(json!({"do": "next", "ask": "$w", "how": "go"})),
        calls(),
        json!({"do": "get", "path": "/api/desk"}),
        json!({"do": "get", "path": "/api/words"}),
        json!({"do": "get", "path": "/api/model"}),
        json!({"do": "get", "path": "/api/mem"}),
        json!({"do": "record", "tables": ["asks", "ideas"]}),
    ];
    cross(&p, &conf());
}
