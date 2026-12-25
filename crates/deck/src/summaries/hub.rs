//! The part's hub: the classes, the reviews, the models' settings, and what `Deck` did with them (`assist` 3950,
//! `recommend` 3986, `summarize_loop` 4250, `review_cfg` 4293, `review_step` 4301, `report` 4321, `voice_view` 6822,
//! `models_view` 6827, `model_from` 6837, and this part's branches of `Deck.act`).

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use sturnus_base::{Lang, py, py_slice, tx};
use sturnus_mail::tasks::Closed;
use sturnus_reviews::{self as rv, Reviews};
use sturnus_store::Book;

use super::digests::Digests;
use super::reports::Reports;
use super::stories::Stories;
use super::sums::Summaries;
use super::voice::{self, Voice, is_service, silence, stt_model, voice_cfg, voice_label};
use super::{World, answer_of, at, lock};
use crate::api::{self, Ask, Done, Late, Model, Obj, Sessions};
use crate::config::{
    self, Config, ROLES, SOURCES, TOOL_ROLES, TOOL_SOURCES, model_for, model_label,
};
use crate::util::{standing, transcript_of};
use crate::web::Reply;

/// What the hub is made with: the settings, the models, the record, the sessions' part, the world.
pub struct With {
    pub cfg: Arc<Config>,
    pub model: Arc<dyn Model>,
    pub book: Arc<Book>,
    pub sessions: Arc<dyn Sessions>,
    pub world: World,
}

pub struct Hub {
    pub cfg: Arc<Config>,
    pub model: Arc<dyn Model>,
    pub book: Arc<Book>,
    pub sessions: Arc<dyn Sessions>,
    pub world: World,
    pub sums: Arc<Summaries>,
    pub reports: Arc<Reports>,
    pub stories: Arc<Stories>,
    pub digests: Arc<Digests>,
    pub voice: Voice,
    /// (looking back: reports of days, weeks, months and years, read from the record of what was said)
    pub reviews: Arc<Reviews>,
    /// (a report the person opened gets every other pass)
    review_turn: Mutex<bool>,
    /// (when a report last got its turn: the first unasked one waits for the summaries, ten minutes at most)
    reviewed: Mutex<f64>,
    // (the parts above this one, had while they are loaded)
    pub mind: Arc<Late<dyn api::Mind>>,
    pub tasks: Arc<Late<dyn api::Tasks>>,
    pub queue: Arc<Late<dyn api::Queue>>,
}

/// The tasks ended, or last touched, from SINCE up to UNTIL (a task says only when it was last changed).
pub fn tasks_between(
    tasks: &dyn super::TaskStore,
    since: f64,
    until: f64,
) -> anyhow::Result<Vec<Obj>> {
    // (`closed=since`: those ended since then too, 0 being a time like any other. Fixed in 0.45.1: the Python's
    // `closed=0` is false, and asked for the open ones only)
    Ok(tasks
        .query(Closed::Since(since), None, 3000)?
        .into_iter()
        .filter(|t| {
            let ended = py::num0(py::or_ref(at(t, "closed"), at(t, "at")));
            let touched = py::num0(at(t, "at"));
            (since <= ended && ended < until) || (since <= touched && touched < until)
        })
        .collect())
}

/// What a look outside must not name: the workspaces, every folder on the way to where a session ran or a workspace
/// lies (below the home folder), and the git repositories right in those folders: the projects. review.py leaves the
/// ordinary words out.
pub fn own_names(book: &Book, more: &[Value]) -> anyhow::Result<Vec<String>> {
    let home = format!("{}/", py::expanduser("~").trim_end_matches('/'));
    let mut out: Vec<String> = more
        .iter()
        .filter_map(|x| x.as_str().map(String::from))
        .collect();
    let mut paths: Vec<String> = book
        .all()?
        .iter()
        .map(|k| py::text(at(k, "folder")))
        .collect();
    for w in book.spaces()? {
        out.push(py::py_str(at(&w, "name")));
        for p in py::items(at(&w, "places")) {
            paths.push(py::py_str(py::get(&p, "path")));
        }
    }
    paths.sort();
    paths.dedup();
    for p in &paths {
        let rel = p.strip_prefix(&home).unwrap_or(p);
        out.extend(rel.split('/').filter(|x| !x.is_empty()).map(String::from));
        // (and the projects in it: a session often runs in the folder that holds them)
        if let Ok(it) = std::fs::read_dir(p) {
            for e in it.take(2000).flatten() {
                let path = e.path();
                if path.is_dir() && path.join(".git").exists() {
                    out.push(e.file_name().to_string_lossy().into_owned());
                }
            }
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// `str(x or '').strip()` of the body's KEY.
fn stripped(b: &Obj, k: &str) -> String {
    py::strip(&py::text(at(b, k))).to_string()
}

fn msg(ok: bool, text: impl Into<String>) -> anyhow::Result<Done> {
    Ok((ok, Reply::Msg(text.into())))
}

fn data(ok: bool, v: Value) -> anyhow::Result<Done> {
    Ok((ok, Reply::Data(v.as_object().cloned().unwrap_or_default())))
}

/// `(k[:3] + '…' + k[-4:]) if len(k) > 10 else (tx('已设置', 'set') if k else '')`: a key as the page is shown it.
fn mask(k: &str) -> String {
    if k.chars().count() > 10 {
        format!("{}…{}", py::head(k, 3), py::tail(k, 4))
    } else if k.is_empty() {
        String::new()
    } else {
        tx("已设置", "set").to_string()
    }
}

/// The key the page sent, when it is one: the masked one shown back is not a new key. (A key that is no text is
/// taken as none.)
fn new_key(v: &Value) -> Option<String> {
    v.as_str()
        .filter(|k| !k.is_empty() && !k.contains('…') && !matches!(*k, "已设置" | "set"))
        .map(String::from)
}

/// `x[-n:]` of the history the page sent: Python's TypeError for what cannot be sliced.
fn last_of(v: &Value, n: usize) -> anyhow::Result<Vec<Value>> {
    match v {
        Value::Array(a) => Ok(a[a.len().saturating_sub(n)..].to_vec()),
        Value::String(s) => {
            let c: Vec<char> = s.chars().collect();
            Ok(c[c.len().saturating_sub(n)..]
                .iter()
                .map(|c| json!(c.to_string()))
                .collect())
        }
        Value::Object(_) => Err(py::raise("TypeError", "unhashable type: 'slice'")),
        v => Err(py::raise(
            "TypeError",
            format!("'{}' object is not subscriptable", py::py_type(v)),
        )),
    }
}

/// `(s.get('loc') or {}).get('session', '')`
fn group_of(s: &Obj) -> String {
    py::text(py::get(at(s, "loc"), "session"))
}

impl Hub {
    pub fn new(with: With) -> anyhow::Result<Hub> {
        let With {
            cfg,
            model,
            book,
            sessions,
            world,
        } = with;
        let ask = Self::ask_of(&model);
        let search = Self::search_of(&model);
        let tasks = world.tasks.clone();
        let between: rv::Tasks =
            Box::new(move |since, until| tasks_between(tasks.as_ref(), since, until));
        let clock = world.clock.clone();
        let reviews = Reviews::new(
            book.clone(),
            ask,
            Some(search),
            Some(between),
            Some(Box::new(move || clock())),
        )?;
        let reviewed = world.now();
        Ok(Hub {
            sums: Arc::new(Summaries::new(world.clone(), model.clone())),
            reports: Arc::new(Reports::new(world.clone(), model.clone())),
            stories: Arc::new(Stories::new(world.clone(), model.clone())),
            digests: Arc::new(Digests::new(world.clone(), model.clone())),
            voice: Voice::new(world.clone()),
            reviews: Arc::new(reviews),
            review_turn: Mutex::new(false),
            reviewed: Mutex::new(reviewed),
            mind: Late::new(),
            tasks: Late::new(),
            queue: Late::new(),
            cfg,
            model,
            book,
            sessions,
            world,
        })
    }

    /// The model a report is written by (seven minutes). (`sturnus review` gives `Reviews` the same.)
    pub fn ask_of(model: &Arc<dyn Model>) -> rv::Model {
        let m = model.clone();
        Arc::new(move |p: &str| {
            m.ask(
                p,
                "report",
                &Ask {
                    timeout: Some(420.0),
                    ..Ask::default()
                },
            )
        })
    }

    /// The model with the web search alone (a report's look outside: fifteen minutes).
    pub fn search_of(model: &Arc<dyn Model>) -> rv::Model {
        let m = model.clone();
        Arc::new(move |p: &str| {
            m.ask(
                p,
                "report",
                &Ask {
                    timeout: Some(900.0),
                    search: true,
                    ..Ask::default()
                },
            )
        })
    }

    // ---------- the models ----------

    pub fn models_view(&self) -> Obj {
        let cfg = self.cfg.all();
        let mut out = Obj::new();
        for (role, _, _) in ROLES {
            let m = model_for(&cfg, role).unwrap_or_default();
            let k = config::secret_at(&self.world.secrets, role);
            let field = |f: &str| py::or(m.get(f).unwrap_or(&Value::Null), "");
            let sources: Vec<&str> = if TOOL_ROLES.contains(&role) {
                TOOL_SOURCES.to_vec()
            } else {
                SOURCES.iter().map(|(k, _)| *k).collect()
            };
            out.insert(
                role.into(),
                json!({
                    "source": m.get("source"), "model": field("model"), "url": field("url"), "key_env": field("key_env"),
                    "sources": sources, "key": mask(&k), "label": model_label(&cfg, role),
                }),
            );
        }
        out
    }

    /// The model a role is to be set to, from what the page sent. Err: why not (the Python's ValueError).
    pub fn model_from(&self, b: &Obj) -> anyhow::Result<(String, Obj, Option<String>)> {
        let bad = |zh: &str, en: &str| Err(py::raise("ValueError", tx(zh, en)));
        let Some(role) = at(b, "role")
            .as_str()
            .filter(|r| ROLES.iter().any(|(k, _, _)| k == r))
        else {
            return bad("不认识的模型用途", "Unknown model role");
        };
        let Some(src) = at(b, "source")
            .as_str()
            .filter(|s| SOURCES.iter().any(|(k, _)| k == s))
        else {
            return bad("选一个来源", "Pick a source");
        };
        if TOOL_ROLES.contains(&role) && !TOOL_SOURCES.contains(&src) {
            let name = config::source_name(src);
            let zh: Vec<&str> = TOOL_SOURCES
                .iter()
                .map(|x| config::source_name(x))
                .collect();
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
            json!(py_slice(py::strip(&py::text(at(b, "model"))), 0, 120)),
        );
        if src == "api" {
            let url = py::strip(&py::text(at(b, "url"))).to_string();
            m.insert("url".into(), json!(url));
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                return bad(
                    "接口地址要以 http:// 或 https:// 开头",
                    "The API address must start with http:// or https://",
                );
            }
            if m.get("model").is_some_and(|x| x == "") {
                return bad("填上模型名", "Fill in the model name");
            }
            if py::truthy(at(b, "key_env")) {
                m.insert(
                    "key_env".into(),
                    json!(py::strip(&py::py_str(at(b, "key_env")))),
                );
            }
        }
        Ok((role.to_string(), m, new_key(at(b, "key"))))
    }

    // ---------- voice input ----------

    pub fn voice_view(&self) -> Obj {
        let v = voice_cfg(&self.cfg.all());
        let mut out = v.clone();
        let keys: Obj = voice::STT
            .iter()
            .map(|(p, _)| (p.to_string(), json!(mask(&self.voice.voice_key(p)))))
            .collect();
        out.insert("keys".into(), Value::Object(keys));
        out.insert("label".into(), json!(voice_label(&v)));
        let defaults: Obj = voice::STT_MODEL
            .iter()
            .map(|(p, m)| (p.to_string(), json!(m)))
            .collect();
        out.insert("defaults".into(), Value::Object(defaults));
        out
    }

    // ---------- the reports of days, weeks, months and years ----------

    /// How the reports are made, as the settings say: on, look, flows, per_day.
    fn review_settings(&self) -> (bool, bool, Vec<rv::Flow>, i64) {
        let cfg = self.cfg.all();
        let mut r = json!({"on": true, "look": true});
        // (a setting written by hand as something else: the usual)
        if let (Some(r), Value::Object(mine)) = (r.as_object_mut(), py::get(&cfg, "review")) {
            r.extend(mine.clone());
        }
        let mut whole = cfg.clone();
        if let Some(c) = whole.as_object_mut() {
            c.insert("review".into(), r.clone());
        }
        let per_day = match py::get(&r, "per_day") {
            Value::Number(n) if !n.is_f64() => n.as_i64().filter(|x| *x >= 0),
            _ => None,
        };
        let lang = if py::get(&cfg, "work_lang") == "en" {
            "en"
        } else {
            "zh"
        };
        (
            py::get(&r, "on") != &json!(false),
            py::get(&r, "look") != &json!(false) && self.model.can_search("report"),
            rv::flows_of(&whole, lang),
            per_day.unwrap_or(rv::PER_DAY),
        )
    }

    pub fn review_cfg(&self) -> Obj {
        let (on, look, flows, per_day) = self.review_settings();
        let flows: Vec<Value> = flows
            .into_iter()
            .map(|f| json!({"id": f.id, "name": f.name, "ask": f.ask, "on": f.on}))
            .collect();
        obj(json!({"on": on, "look": look, "flows": flows, "per_day": per_day}))
    }

    /// One report written, if one is asked for or due. Whatever goes wrong here, the sessions' summaries go on.
    pub fn review_step(&self) -> bool {
        let went = (|| -> anyhow::Result<bool> {
            let (on, look, flows, per_day) = self.review_settings();
            *lock(&self.reviews.search) = self
                .model
                .can_search("report")
                .then(|| Self::search_of(&self.model));
            let names: Vec<Value> = self
                .sessions
                .projects()
                .known()
                .values()
                .map(|p| py::get(p, "name").clone())
                .collect();
            let own = own_names(&self.book, &names)?;
            self.reviews.step(on, look, &flows, &own, per_day)
        })();
        match went {
            Ok(did) => {
                if did {
                    *lock(&self.reviewed) = self.world.now();
                }
                did
            }
            Err(e) => {
                lock(&self.reviews.errors)
                    .insert(("step".into(), String::new()), super::described(&e));
                *lock(&self.reviewed) = self.world.now(); // (not at once again)
                false
            }
        }
    }

    /// A session's report written, with what is known of it.
    pub fn report(&self, s: &Obj) -> anyhow::Result<()> {
        let sid = py::py_str(at(s, "id"));
        let story = api::Stories::get(self.stories.as_ref(), &sid);
        let scope = self.tasks.get().and_then(|t| t.scope_of(s));
        let decisions = api::Sums::decisions(self.sums.as_ref());
        self.reports.make(s, &decisions, story.as_ref(), scope)
    }

    /// One pass of the summaries' loop: what the person asked for first (a report of a span, a session's report,
    /// its story), then a workspace's overview while its dashboard is open, then the summaries that are due; with
    /// none due, a report, a story, the last report of a session that ended, a report of a span, the task lists.
    /// The seconds to rest after it: none after what was asked for, four otherwise.
    pub fn step(&self) -> f64 {
        match self.pass() {
            Ok(rest) => rest,
            Err(e) => {
                self.sums
                    .set_error(py_slice(&crate::util::repr_of(&e), 0, 300).to_string());
                4.0
            }
        }
    }

    fn pass(&self) -> anyhow::Result<f64> {
        let state = self.sessions.state();
        let live: Vec<Obj> = py::items(at(&state, "sessions"))
            .into_iter()
            .filter_map(|s| s.as_object().cloned())
            .filter(|s| !py::truthy(at(s, "unknown")) || py::truthy(at(s, "transcript")))
            .collect();
        let turn = {
            let mut t = lock(&self.review_turn);
            let asked = !lock(&self.reviews.asked).is_empty();
            let turn = (asked && !*t) || self.world.now() - *lock(&self.reviewed) > 600.0;
            *t = false;
            turn
        };
        // (a report the person opened, every other pass: the sessions' summaries go on between its parts; or one that
        // is due, when none got its turn for ten minutes)
        if turn && self.review_step() {
            *lock(&self.review_turn) = true;
            return Ok(0.0);
        }
        let id = |s: &Obj| py::py_str(at(s, "id"));
        // (what the person asked for first: a report, then a story)
        if let Some(s) = live.iter().find(|s| self.reports.is_asked(&id(s))) {
            self.report(s)?;
            return Ok(0.0);
        }
        for s in live.iter().filter(|s| self.stories.is_asked(&id(s))) {
            if self.stories.due(s)? {
                self.stories.make(s)?;
                return Ok(0.0);
            }
        }
        // (a dashboard open: what its workspace is doing, before the next summaries)
        for w in py::items(at(&state, "workspaces")) {
            let Some(w) = w.as_object() else { continue };
            let wkey = py::py_str(py::item(&Value::Object(w.clone()), "key")?);
            let ss = Digests::sessions(&wkey, &live);
            if self.digests.due(&wkey, &ss) {
                let projects = self.sessions.projects();
                let pname = |s: &Obj| {
                    projects
                        .known_of(&py::text(at(s, "project")))
                        .map(|p| at(&p, "name").clone())
                        .unwrap_or(Value::Null)
                };
                self.digests.make(w, &ss, &pname);
                return Ok(0.0);
            }
        }
        let cfg = self.cfg.all();
        let mut order: Vec<&Obj> = live.iter().collect();
        let rank = |s: &Obj| match at(s, "state").as_str() {
            Some("working") => 0,
            Some("waiting") => 1,
            _ => 2,
        };
        order.sort_by(|a, b| {
            rank(a)
                .cmp(&rank(b))
                .then(super::newest(a, "at").total_cmp(&super::newest(b, "at")))
        });
        for s in &order {
            if let Some(basis) = self.sums.due(s, &cfg) {
                self.sums.make(s, &basis);
                return Ok(4.0);
            }
        }
        // (no summary due: a report, else a story)
        let mut by_time: Vec<&Obj> = live.iter().collect();
        by_time.sort_by(|a, b| super::newest(a, "at").total_cmp(&super::newest(b, "at")));
        if let Some(s) = by_time.iter().find(|s| self.reports.due(s)) {
            self.report(s)?;
            return Ok(4.0);
        }
        for s in &by_time {
            if self.stories.due(s)? {
                self.stories.make(s)?;
                return Ok(4.0);
            }
        }
        // (nothing else to do: a session that has ended, then the task lists)
        let everyone = self.sessions.everyone();
        if let Some(s) = everyone.iter().find(|s| self.reports.last_due(s)) {
            self.report(s)?;
        } else if !self.review_step() {
            // (then a day's, week's, month's or year's report that is due)
            if let Some(tasks) = self.tasks.get() {
                tasks.tidy_tasks()?;
            }
        }
        Ok(4.0)
    }

    // ---------- the assistant ----------

    /// The deck's assistant: a question about the sessions, answered from everything the deck knows (and, for the
    /// sessions the question names, their latest conversation).
    pub fn assist(&self, q: &str, history: &Value) -> anyhow::Result<Done> {
        if q.is_empty() {
            return msg(false, tx("先写问题", "Write a question first"));
        }
        let now = self.world.now();
        let all = self.sessions.all();
        let live: Vec<&Obj> = all
            .iter()
            .filter(|s| !py::truthy(at(s, "hidden")))
            .collect();
        let dur = |t: &Value| -> String {
            let Some(t) = py::num(t).filter(|t| *t != 0.0) else {
                return "刚刚".into();
            };
            let d = now - t;
            if d < 60.0 {
                "刚刚".into()
            } else if d < 3600.0 {
                format!("{} 分钟前", (d / 60.0).floor() as i64)
            } else if d < 86400.0 {
                format!("{} 小时前", (d / 3600.0).floor() as i64)
            } else {
                format!("{} 天前", (d / 86400.0).floor() as i64)
            }
        };
        let home = py::expanduser("~");
        let line = |s: &Obj| -> String {
            let label = standing(s).1;
            let g = group_of(s);
            let g = g.strip_prefix("tmux:").unwrap_or(&g);
            let g = if !g.is_empty() {
                g.to_string()
            } else if py::truthy(at(s, "parent_id")) {
                "子 agent".to_string()
            } else {
                "未托管".to_string()
            };
            let kids: Vec<String> = live
                .iter()
                .filter(|c| at(c, "parent_id") == at(s, "id"))
                .map(|c| py::py_str(at(c, "name")))
                .collect();
            let cwd = py::py_str(&py::or(at(s, "cwd"), "?")).replace(&home, "~");
            let mut out = format!(
                "- {}（{} · {g} · {label} · {cwd} · {}）：{} — {}",
                py::py_str(at(s, "name")),
                py::py_str(at(s, "kind")),
                dur(at(s, "at")),
                py::text(at(s, "title")),
                py::str_or(&[at(s, "summary"), at(s, "said")]),
            );
            if py::truthy(at(s, "needs_you")) {
                out += &format!("；要他：{}", py::py_str(at(s, "needs_you")));
            }
            if py::truthy(at(s, "parent_id")) {
                out += &format!("；由 {} 启动", py::py_str(at(s, "parent")));
            }
            if !kids.is_empty() {
                out += &format!("；子 agent：{}", kids.join("、"));
            }
            if py::truthy(at(s, "stale")) {
                out += "；一天以上没动静";
            }
            out
        };
        let mut reps = Vec::new();
        let reports = api::Reports::data(self.reports.as_ref());
        let mut by_time: Vec<&Value> = reports.values().collect();
        by_time.sort_by(|a, b| {
            let at_ = |v: &Value| -(py::num(py::get(v, "at")).unwrap_or(0.0));
            at_(a).total_cmp(&at_(b))
        });
        for v in by_time {
            let r = py::get(v, "r");
            if py::truthy(r) && live.iter().any(|s| at(s, "name") == py::get(v, "name")) {
                let joined = |k: &str, sep: &str| -> anyhow::Result<String> {
                    py::join(sep, &py::or(py::get(r, k), json!([])))
                };
                let field = |k: &str| match r.get(k) {
                    Some(x) => py::py_str(x),
                    None => String::new(),
                };
                let mut line = format!(
                    "- {}：为了 {}；现在 {}；接下来 {}",
                    py::py_str(py::item(v, "name")?),
                    field("goal"),
                    field("now"),
                    joined("next", "；")?
                );
                if py::truthy(py::get(r, "refs")) {
                    line += &format!("；产出 {}", joined("refs", "、")?);
                }
                reps.push(line);
            }
        }
        let decisions = api::Sums::decisions(self.sums.as_ref());
        let decs: Vec<String> = decisions[decisions.len().saturating_sub(25)..]
            .iter()
            .map(|d| {
                format!(
                    "- {}（{}，{}）：{}",
                    py::py_str(at(d, "name")),
                    if at(d, "by") == "user" {
                        "他定的"
                    } else {
                        "agent 定的"
                    },
                    dur(at(d, "at")),
                    py::py_str(at(d, "what"))
                )
            })
            .collect();
        let talk: Vec<String> = self
            .sessions
            .talk_all()
            .iter()
            .take(15)
            .map(|m| {
                format!(
                    "- {} → {}（{}）：{}",
                    py::py_str(at(m, "from")),
                    py::py_str(at(m, "to")),
                    dur(at(m, "at")),
                    py_slice(&py::py_str(at(m, "text")), 0, 220)
                )
            })
            .collect();
        let queue: Vec<String> = self
            .queue
            .get()
            .map(|q| q.queue())
            .unwrap_or_default()
            .iter()
            .filter(|i| {
                matches!(
                    at(i, "status").as_str(),
                    Some("waiting" | "held" | "checking" | "ready")
                )
            })
            .map(|i| {
                let to = py::or(&py::or(at(i, "to"), at(i, "group").clone()), "先空的");
                let text = i.get("text").cloned().unwrap_or(json!(""));
                format!(
                    "- 交给 {}（{}）：{}",
                    py::py_str(&to),
                    py::py_str(at(i, "status")),
                    py_slice(&py::py_str(&text), 0, 160)
                )
            })
            .collect();
        let state = self.sessions.state();
        let locks: Vec<String> = py::items(at(&state, "locks"))
            .iter()
            .map(|l| {
                format!(
                    "- {} of {}：{} 持有，{}",
                    py::py_str(py::get(l, "branch")),
                    py::basename(&py::text(py::get(l, "repo"))),
                    py::py_str(py::get(l, "holder")),
                    dur(py::get(l, "since"))
                )
            })
            .collect();
        let ql = py::lower(q);
        let named: Vec<&&Obj> = live
            .iter()
            .filter(|s| {
                ql.contains(&py::lower(&py::py_str(at(s, "name"))))
                    || (py::truthy(at(s, "title")) && q.contains(&py::py_str(at(s, "title"))))
            })
            .take(2)
            .collect();
        let mut detail = String::new();
        for s in named {
            if let Some(path) = transcript_of(s) {
                detail += &format!(
                    "\n会话 {} 最近的对话：\n{}\n",
                    py::py_str(at(s, "name")),
                    sturnus_transcripts::recent(&path, 5000).join("\n")
                );
            }
        }
        let hist: Vec<String> = last_of(history, 6)?
            .iter()
            .filter(|h| h.is_object())
            .map(|h| {
                format!(
                    "{}：{}",
                    if py::get(h, "who") == "user" {
                        "他"
                    } else {
                        "你"
                    },
                    py_slice(&py::text(py::get(h, "text")), 0, 600)
                )
            })
            .collect();
        let or = |v: &[String], none: &str| {
            if v.is_empty() {
                none.to_string()
            } else {
                v.join("\n")
            }
        };
        let t = py::localtime(now);
        let when = format!(
            "{:04}-{:02}-{:02} {:02}:{:02}",
            t.year, t.mon, t.mday, t.hour, t.min
        );
        let sessions: Vec<String> = live.iter().map(|s| line(s)).collect();
        let prompt = py::format(
            super::prompts::ASSIST,
            &[
                ("now", &when),
                ("sessions", &or(&sessions, "（没有会话）")),
                ("reports", &or(&reps, "（还没有）")),
                ("decisions", &or(&decs, "（还没有）")),
                ("talk", &or(&talk, "（没有）")),
                ("queue", &or(&queue, "（没有）")),
                ("locks", &or(&locks, "（没有）")),
                ("detail", &detail),
                ("history", &or(&hist, "（这是第一个问题）")),
                ("q", py_slice(q, 0, 2000)),
            ],
        );
        match self.model.ask(&prompt, "assist", &Ask::default()) {
            Ok(a) => data(true, json!({"answer": py::strip(&a)})),
            Err(e) => {
                let e = py::str_of(&e);
                let said = tx(
                    &format!("助手没答上来：{e}"),
                    &format!("The assistant had no answer: {e}"),
                )
                .to_string();
                msg(false, py_slice(&said, 0, 300))
            }
        }
    }

    /// Who should take a task: within a project or a group, or a new session there.
    pub fn recommend(&self, text: &str, group: &str, project: &str) -> anyhow::Result<Done> {
        if text.is_empty() {
            return msg(false, tx("先写要做的事", "Write what to do first"));
        }
        let all = self.sessions.all();
        let live: Vec<&Obj> = all
            .iter()
            .filter(|s| {
                !py::truthy(at(s, "parent_id"))
                    && !py::truthy(at(s, "unknown"))
                    && !matches!(at(s, "state").as_str(), Some("gone" | "ended"))
                    && if !project.is_empty() {
                        at(s, "project") == project
                    } else {
                        group.is_empty() || py::get(at(s, "loc"), "session") == group
                    }
            })
            .collect();
        let proj = self.sessions.projects().known_of(project);
        let decisions = api::Sums::decisions(self.sums.as_ref());
        let home = py::expanduser("~");
        let line = |s: &Obj| -> String {
            let label = standing(s).1;
            let mine: Vec<String> = decisions
                .iter()
                .filter(|d| at(d, "sid") == at(s, "id"))
                .map(|d| py::py_str(at(d, "what")))
                .collect();
            let decs = &mine[mine.len().saturating_sub(3)..];
            let g = group_of(s);
            let g = g.strip_prefix("tmux:").unwrap_or(&g);
            let g = if g.is_empty() { "未托管" } else { g };
            let cwd = py::py_str(&py::or(at(s, "cwd"), "?")).replace(&home, "~");
            let mut out = format!(
                "- {}（{}，组 {g}，{label}，目录 {cwd}）：{} — {}",
                py::py_str(at(s, "name")),
                py::py_str(at(s, "kind")),
                py::text(at(s, "title")),
                py::text(at(s, "summary")),
            );
            if !decs.is_empty() {
                out += &format!("；定过：{}", decs.join("；"));
            }
            out
        };
        let scope = match &proj {
            Some(p) => format!(
                "只在项目「{}」（{}）的会话里挑；新开的会话也开在这个项目里。",
                py::py_str(at(p, "name")),
                py::py_str(at(p, "path"))
            ),
            None if !group.is_empty() => {
                format!(
                    "只在组「{}」里挑。",
                    group.strip_prefix("tmux:").unwrap_or(group)
                )
            }
            None => "尽量在同一个组里挑。".to_string(),
        };
        let lines: Vec<String> = live.iter().map(|s| line(s)).collect();
        let sessions = if lines.is_empty() {
            "（这里还没有会话）".to_string()
        } else {
            lines.join("\n")
        };
        let prompt = py::format(
            super::prompts::RECOMMEND,
            &[("scope", &scope), ("text", text), ("sessions", &sessions)],
        );
        let r = match self
            .model
            .ask(&prompt, "assist", &Ask::default())
            .and_then(|out| answer_of(&out))
        {
            Ok(r) => r,
            Err(e) => {
                let e = py::str_of(&e);
                let said = tx(
                    &format!("助手没给出建议：{e}"),
                    &format!("The assistant gave no suggestion: {e}"),
                )
                .to_string();
                return msg(false, py_slice(&said, 0, 200));
            }
        };
        let to = live.iter().find(|s| at(s, "name") == py::get(&r, "to"));
        // (an empty object offers no new session. Fixed in 0.45.1: the Python gave back `new: {}`, and the page offered
        // "a new undefined session")
        let mut new = match py::get(&r, "new") {
            Value::Object(n) if !n.is_empty() => Some(n.clone()),
            _ => None,
        };
        if let Some(n) = new.as_ref() {
            let to_cwd = to.map_or(&Value::Null, |t| at(t, "cwd"));
            let mut cwd = py::or(&py::or(at(n, "cwd"), to_cwd.clone()), "~");
            if let Some(p) = &proj {
                // (in the project by the path's parts. Fixed in 0.45.1: it was by its text, and `/x/game-other` passed
                // for a folder in `/x/game`)
                let real = py::realpath(&py::expanduser(&py::py_str(&cwd)));
                let root = py::py_str(at(p, "path"));
                let under = format!("{}/", root.trim_end_matches('/'));
                if !(real == root.trim_end_matches('/') || real.starts_with(&under)) {
                    cwd = at(p, "path").clone();
                }
            }
            let kind = at(n, "kind")
                .as_str()
                .filter(|k| matches!(*k, "claude" | "codex"))
                .unwrap_or("claude");
            let name = if sturnus_terms::NAME.is_match(&py::text(at(n, "name"))) {
                at(n, "name").clone()
            } else {
                json!("")
            };
            let group = if !group.is_empty() {
                group.to_string()
            } else {
                let theirs = to.map(|t| group_of(t)).unwrap_or_default();
                if !theirs.is_empty() {
                    theirs
                } else {
                    let ws = self
                        .mind
                        .get()
                        .and_then(|m| m.ws_group(proj.as_ref()))
                        .filter(|g| !g.is_empty());
                    ws.unwrap_or_else(|| {
                        let state = self.sessions.state();
                        at(&state, "groups")
                            .as_object()
                            .and_then(|g| g.keys().next().cloned())
                            .unwrap_or_default()
                    })
                }
            };
            let made = json!({
                "kind": kind, "cwd": cwd, "name": name, "why": py_slice(&py::text(at(n, "why")), 0, 200), "group": group,
            });
            new = made.as_object().cloned();
        }
        let to = to.map(|t| {
            json!({"name": at(t, "name"), "id": at(t, "id"), "title": py::or(at(t, "title"), ""), "group": py::get(at(t, "loc"), "session")})
        });
        data(
            true,
            json!({"to": to, "why": py_slice(&py::text(py::get(&r, "why")), 0, 200), "new": new}),
        )
    }

    // ---------- the actions ----------

    /// One of this part's actions, as the page asks for it (`Deck.act(what, body)`, for those of `ACTS`).
    pub fn act(&self, what: &str, b: &Obj) -> anyhow::Result<Done> {
        let s = at(b, "id")
            .as_str()
            .filter(|id| !id.is_empty())
            .and_then(|id| self.sessions.find(id));
        match what {
            // (a question to the deck's assistant)
            "assistant" => self.assist(&stripped(b, "q"), &py::or(at(b, "history"), json!([]))),
            // (who should take a task: within a project or a group, or a new session there)
            "recommend" => self.recommend(
                &stripped(b, "text"),
                &py::text(at(b, "group")),
                &py::text(at(b, "project")),
            ),
            // (something a session asked of the person: handled)
            "ask_done" => self.sums.ask_done(&py::text(at(b, "ask"))),
            // (a report now, before the next summaries)
            "report" => {
                let Some(s) = s.filter(|s| transcript_of(s).is_some()) else {
                    return msg(
                        false,
                        tx(
                            "读不到这个会话的对话，写不了报告",
                            "Can’t read this session’s conversation, so no report",
                        ),
                    );
                };
                let sid = py::py_str(at(&s, "id"));
                self.reports.ask(&sid);
                self.stories.ask(&sid);
                data(true, json!({}))
            }
            "summarize" => {
                let Some(s) = s else {
                    return msg(false, tx("找不到这个会话", "Session not found"));
                };
                self.sums.forget(&py::py_str(at(&s, "id")));
                msg(true, tx("马上重新总结", "Summarizing again now"))
            }
            // (a report written again, or its week's look outside made again; or how reports are made)
            "review" => self.act_review(b),
            "models" => self.act_models(b),
            "voice" | "voice_test" => self.act_voice(what, b),
            "draft" => {
                let Some(s) = s else {
                    return msg(false, tx("找不到这个会话", "Session not found"));
                };
                let lines = transcript_of(&s)
                    .map(|p| sturnus_transcripts::recent(&p, 5000))
                    .unwrap_or_default();
                let need = py::or(
                    &py::or(at(&s, "needs_you"), at(&s, "waiting_for").clone()),
                    py::or(at(&s, "summary"), ""),
                );
                let text = if lines.is_empty() {
                    py::text(at(&s, "said"))
                } else {
                    lines.join("\n")
                };
                let prompt = py::format(
                    super::prompts::DRAFT,
                    &[
                        ("name", &py::py_str(at(&s, "name"))),
                        ("need", &py::py_str(&need)),
                        ("text", &text),
                    ],
                );
                match self.model.ask(&prompt, "assist", &Ask::default()) {
                    Ok(t) => {
                        let draft = py_slice(py::strip(&t), 0, 600);
                        // (held, so that the draft sent as it was written, or changed but still holding it, is said
                        // to be the assistant's, not the person's: a model wrote it from what the session said. On the
                        // clock its use is judged by, `sessions`' `say`)
                        crate::deck_said::offer(
                            &format!("session:{}", py::py_str(at(&s, "id"))),
                            crate::deck_said::Kind::Draft,
                            draft,
                            sturnus_base::now(),
                        );
                        data(true, json!({"draft": draft}))
                    }
                    Err(e) => {
                        let e = py::str_of(&e);
                        let said = tx(&format!("起草失败：{e}"), &format!("Drafting failed: {e}"))
                            .to_string();
                        msg(false, py_slice(&said, 0, 300))
                    }
                }
            }
            // (the language the models write in for the person)
            "work_lang" => {
                let v = if at(b, "lang") == "en" { "en" } else { "zh" };
                self.cfg.set_saved(obj(json!({"work_lang": v})))?;
                // (what is written with no request behind it follows at once, as the Python reads it at each word)
                sturnus_base::lang::set_work_lang(if v == "en" { Lang::En } else { Lang::Zh });
                msg(
                    true,
                    if v == "en" {
                        "Agents now write in English: summaries, reports and answers from here on"
                    } else {
                        "agent 的工作语言：中文。之后写的总结、简报、回答都用中文"
                    },
                )
            }
            _ => msg(
                false,
                tx(
                    &format!("不认识的操作 {what}"),
                    &format!("Unknown action {what}"),
                ),
            ),
        }
    }

    fn act_review(&self, b: &Obj) -> anyhow::Result<Done> {
        if b.contains_key("set") {
            // (settings that are no object are refused, as a span that is none is. Fixed in 0.45.1: the Python saved
            // the settings unchanged and said they were saved)
            let Value::Object(set) = at(b, "set").clone() else {
                return msg(false, tx("没有这样的设置", "No such settings"));
            };
            let mut r = match self.cfg.get("review") {
                Value::Object(o) => o,
                _ => Obj::new(),
            };
            for k in ["on", "look"] {
                if let Some(v) = set.get(k) {
                    r.insert(k.into(), json!(py::truthy(v)));
                }
            }
            match set.get("flows") {
                Some(Value::Null) => {
                    r.shift_remove("flows"); // (back to the usual list)
                }
                Some(Value::Array(flows)) => {
                    let mut made = Vec::new();
                    for f in flows {
                        if !f.is_object() || rv::one(py::get(f, "ask"), 400).is_empty() {
                            continue;
                        }
                        let id = rv::one(&py::text(py::get(f, "id")), 24);
                        let id = if id.is_empty() {
                            format!("f{}", (self.world.token)(3))
                        } else {
                            id
                        };
                        made.push(json!({
                            "id": id, "name": rv::one(py::get(f, "name"), 60), "ask": rv::one(py::get(f, "ask"), 400),
                            "on": py::get(f, "on") != &json!(false),
                        }));
                    }
                    made.truncate(12);
                    r.insert("flows".into(), Value::Array(made));
                }
                _ => {}
            }
            let on = !matches!(set.get("on"), Some(v) if !py::truthy(v));
            self.cfg.switch(obj(json!({"review": r})), on)?;
            return msg(true, tx("已保存", "Saved"));
        }
        let span = at(b, "span");
        let key = py::text(at(b, "key"));
        let how = at(b, "how")
            .as_str()
            .filter(|h| matches!(*h, "anew" | "look"))
            .unwrap_or("anew");
        let span = span.as_str().filter(|s| rv::SPANS.contains(s));
        let Some(span) = span.filter(|s| {
            rv::days(s, &key).is_some()
                && rv::bounds(s, &key).is_ok_and(|(since, _)| since <= self.world.now())
        }) else {
            return msg(false, tx("没有这段时间", "No such span"));
        };
        if how == "look" && (span != "week" || !self.model.can_search("report")) {
            return msg(
                false,
                tx(
                    "只有周报有「外面的新东西」，并且简报模型要用 Claude Code",
                    "Only a week has a look outside, and it needs Claude Code as the briefing model",
                ),
            );
        }
        if !self.reviews.has(span, &key)? {
            return msg(
                false,
                tx("这段时间没有记录", "Nothing was said in this span"),
            );
        }
        self.reviews.want(span, &key, how);
        msg(true, "")
    }

    fn act_models(&self, b: &Obj) -> anyhow::Result<Done> {
        let (role, m, key) = match self.model_from(b) {
            Ok(x) => x,
            Err(e) => return msg(false, py::str_of(&e)),
        };
        let mut models = match self.cfg.get("models") {
            Value::Object(o) => o,
            _ => Obj::new(),
        };
        models.insert(role.clone(), Value::Object(m));
        self.cfg.set_saved(obj(json!({"models": models})))?;
        if let Some(key) = key {
            config::put_secret_at(&self.world.secrets, &role, &key)?;
        }
        let (zh, en) = ROLES
            .iter()
            .find(|(k, _, _)| *k == role)
            .map(|(_, zh, en)| (*zh, *en))
            .unwrap_or(("", ""));
        let label = model_label(&self.cfg.all(), &role);
        self.publish_models(); // (the page reads it back at once)
        msg(
            true,
            tx(
                &format!("{zh}已换成 {label}"),
                &format!("The {en} model is now {label}"),
            ),
        )
    }

    fn act_voice(&self, what: &str, b: &Obj) -> anyhow::Result<Done> {
        if what == "voice" && b.contains_key("only_on") {
            // (the switch: at once, the rest as it was)
            let mut v = voice_cfg(&self.cfg.all());
            let on = py::truthy(at(b, "only_on"));
            v.insert("on".into(), json!(on));
            self.cfg.switch(obj(json!({"voice": v})), on)?;
            self.publish_voice(); // (the page reads it back at once)
            let label = voice_label(&v);
            return msg(
                true,
                tx(
                    &format!(
                        "语音输入{}",
                        if on {
                            format!("已开启：{label}")
                        } else {
                            "已关闭".into()
                        }
                    ),
                    &format!(
                        "Voice input {}",
                        if on {
                            format!("turned on: {label}")
                        } else {
                            "turned off".into()
                        }
                    ),
                ),
            );
        }
        let mut v = voice_cfg(&self.cfg.all());
        if !is_service(at(b, "provider")) {
            return msg(false, tx("选一个语音服务", "Pick a voice service"));
        }
        let provider = py::py_str(at(b, "provider"));
        let model = py_slice(py::strip(&py::text(at(b, "model"))), 0, 80).to_string();
        let model = if Some(model.as_str()) == stt_model(&provider) {
            String::new()
        } else {
            model
        };
        let lang = at(b, "lang")
            .as_str()
            .filter(|l| matches!(*l, "zh" | "en"))
            .unwrap_or("");
        let url = py::strip(&py::text(at(b, "url"))).to_string();
        for (k, x) in [
            ("on", json!(py::truthy(at(b, "on")))),
            ("provider", json!(provider)),
            ("model", json!(model)),
            ("url", json!(url)),
            ("lang", json!(lang)),
        ] {
            v.insert(k.into(), x);
        }
        if !(url.is_empty() || url.starts_with("http://") || url.starts_with("https://")) {
            return msg(
                false,
                tx(
                    "接口地址要以 http:// 或 https:// 开头",
                    "The API address must start with http:// or https://",
                ),
            );
        }
        let key = new_key(at(b, "key"));
        if what == "voice_test" {
            let t = self.world.now();
            let k = key
                .clone()
                .unwrap_or_else(|| self.voice.voice_key(&provider));
            if let Err(e) = self.voice.transcribe(&silence(), "audio/wav", &v, &k) {
                if provider == "openai" {
                    // (the model a compatible server lacks: the ones it has, to pick from)
                    let ids = self.voice.voice_models(&v, &k).ok();
                    let model = py::text(at(&v, "model"));
                    let model = if model.is_empty() {
                        "gpt-4o-mini-transcribe".into()
                    } else {
                        model
                    };
                    if let Some(ids) = ids.filter(|ids| !ids.is_empty() && !ids.contains(&model)) {
                        let said = tx(
                            &format!("这个接口没有模型 {model}。它有下面这些，点一个换上，再测试："),
                            &format!("This endpoint has no model {model}. It has the ones below: pick one, then test again:"),
                        )
                        .to_string();
                        return data(
                            false,
                            json!({"msg": said, "models": ids.iter().take(30).collect::<Vec<_>>()}),
                        );
                    }
                }
                let e = py::str_of(&e);
                let label = voice_label(&v);
                let said = tx(
                    &format!("{label} 没调通：{e}"),
                    &format!("{label} did not work: {e}"),
                )
                .to_string();
                return msg(false, py_slice(&said, 0, 300));
            }
            let (typed, bases) = if provider == "openai" && !url.is_empty() {
                self.voice.voice_bases(&v)
            } else {
                (String::new(), vec![String::new()])
            };
            // (found under /v1: said, so the person knows what was used)
            let found = if bases[0] != typed {
                tx(
                    &format!("；接口在 {}", bases[0]),
                    &format!("; the API is at {}", bases[0]),
                )
                .to_string()
            } else {
                String::new()
            };
            let label = voice_label(&v);
            let took = self.world.now() - t;
            return msg(
                true,
                tx(
                    &format!("{label} 调通了（{took:.1} 秒{found}）"),
                    &format!("{label} works ({took:.1} s{found})"),
                ),
            );
        }
        self.cfg.set_saved(obj(json!({"voice": v})))?;
        if let Some(key) = key {
            config::put_secret_at(&self.world.secrets, &format!("voice:{provider}"), &key)?;
        }
        self.publish_voice(); // (the page reads it back at once)
        let label = voice_label(&v);
        let on = py::truthy(at(&v, "on"));
        msg(
            true,
            tx(
                &format!(
                    "已保存：{label}{}",
                    if on {
                        ""
                    } else {
                        "（语音输入还关着）"
                    }
                ),
                &format!(
                    "Saved: {label}{}",
                    if on {
                        ""
                    } else {
                        " (voice input is still off)"
                    }
                ),
            ),
        )
    }

    /// The models as they stand now, in what the page reads next.
    fn publish_models(&self) {
        let mut keys = Obj::new();
        keys.insert("models".into(), Value::Object(self.models_view()));
        self.sessions.state_put(keys);
    }

    /// `self.state['voice'] = self.voice_view()`
    fn publish_voice(&self) {
        let mut keys = Obj::new();
        keys.insert("voice".into(), Value::Object(self.voice_view()));
        self.sessions.state_put(keys);
    }
}

/// A dict made with `json!`.
fn obj(v: Value) -> Obj {
    v.as_object().cloned().unwrap_or_default()
}
