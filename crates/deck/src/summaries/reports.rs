//! Each session's report: what it is for, what it got done, what was decided and by whom, where it stands, what is
//! next. Made by the summary model when the conversation has moved on (at most every half hour), at once when asked.
//! (`sturnus`: `REPORT` 2322, `class Reports` 2375.)

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

use serde_json::{Value, json};
use sturnus_base::py;
use sturnus_mail::tasks::Closed;

use super::{World, answer_of, at, described, each, lock, read_obj, write_json};
use crate::api::{self, Ask, Model, Obj};
use crate::util::{one_line, transcript_of};

pub struct Reports {
    world: World,
    model: Arc<dyn Model>,
    file: PathBuf,
    data: RwLock<Arc<Obj>>,
    asked: Mutex<Vec<String>>,
    busy: Mutex<Option<String>>,
    error: Mutex<String>,
    /// (sessions that had their last report)
    closing: Mutex<HashSet<String>>,
}

/// `s['state'] in ('gone', 'ended')`
fn over(s: &Obj) -> bool {
    matches!(at(s, "state").as_str(), Some("gone" | "ended"))
}

impl Reports {
    pub fn new(world: World, model: Arc<dyn Model>) -> Reports {
        let file = world.cache.join("reports.json");
        Reports {
            data: RwLock::new(Arc::new(read_obj(&file))),
            asked: Mutex::new(Vec::new()),
            busy: Mutex::new(None),
            error: Mutex::new(String::new()),
            closing: Mutex::new(HashSet::new()),
            world,
            model,
            file,
        }
    }

    fn cur(&self, sid: &str) -> Option<Obj> {
        self.data
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(sid)
            .and_then(Value::as_object)
            .filter(|c| !c.is_empty())
            .cloned()
    }

    /// When a conversation file last changed, its write-ahead log counted (SQLite's: a Cursor chat): 0 when there is
    /// neither. (The Python's `max(…, default=0)`: a time, or the int 0.)
    pub fn moved(path: &str) -> Value {
        let times: Vec<f64> = [path.to_string(), format!("{path}-wal")]
            .iter()
            .filter(|p| py::exists(p))
            .filter_map(|p| py::getmtime(p).ok())
            .collect();
        match times.into_iter().reduce(f64::max) {
            Some(t) => json!(t),
            None => json!(0),
        }
    }

    pub fn due(&self, s: &Obj) -> bool {
        let sid = py::py_str(at(s, "id"));
        if self.is_asked(&sid) {
            return true;
        }
        let path = transcript_of(s);
        let cur = self.cur(&sid);
        let Some(path) = path else { return false };
        if py::truthy(at(s, "starting"))
            || (cur.is_some() && (py::truthy(at(s, "stale")) || over(s)))
        {
            return false;
        }
        match cur {
            None => true,
            Some(c) => {
                py::num0(&Self::moved(&path)) > py::num0(at(&c, "basis")) + 1.0
                    && self.world.now() - py::num0(at(&c, "at")) > 1800.0
            }
        }
    }

    /// A session that has just ended: once more, for what it did after its last report, so that its tasks hear of it.
    pub fn last_due(&self, s: &Obj) -> bool {
        let sid = py::py_str(at(s, "id"));
        if !over(s)
            || py::truthy(at(s, "starting"))
            || py::truthy(at(s, "unknown"))
            || lock(&self.closing).contains(&sid)
            || self.world.now() - py::num0(at(s, "at")) > 6.0 * 3600.0
        {
            return false;
        }
        let Some(path) = transcript_of(s) else {
            return false;
        };
        match self.cur(&sid) {
            None => true,
            Some(c) => py::num0(&Self::moved(&path)) > py::num0(at(&c, "basis")) + 1.0,
        }
    }

    /// The open tasks a report may name: those here, and this session's own wherever they are (it may have been
    /// placed on the workspace at first, and on a project since).
    pub fn offered(&self, s: &Obj, key: &str) -> anyhow::Result<Vec<Obj>> {
        let name = at(s, "name");
        Ok(self
            .world
            .tasks
            .query(Closed::No, Some(false), 500)?
            .into_iter()
            .filter(|t| at(t, "scope").as_str() == Some(key) || mine(t, name))
            .collect())
    }

    /// What a report says of the tasks: by id when the model names one it was offered, else a new one. What is under
    /// way comes last: the last task a session touched counts as the one it is on.
    pub fn absorb(
        &self,
        s: &Obj,
        scope: &str,
        name: &Value,
        items: &Value,
        as_of: &Value,
    ) -> anyhow::Result<()> {
        let here: HashSet<String> = self
            .offered(s, scope)?
            .iter()
            .map(|t| py::py_str(at(t, "id")))
            .collect();
        let me = json!({"name": at(s, "name"), "sid": at(s, "id"), "kind": at(s, "kind")});
        let mut items: Vec<Obj> = match items {
            Value::Array(a) => a
                .iter()
                .take(6)
                .filter_map(|x| x.as_object().cloned())
                .collect(),
            _ => Vec::new(),
        };
        items.sort_by_key(|x| matches!(at(x, "status").as_str(), Some("doing" | "waiting")));
        for x in items {
            let status = at(&x, "status");
            let list = |k: &str| match at(&x, k) {
                Value::Array(a) => Value::Array(a.clone()),
                _ => json!([]),
            };
            let mut op = json!({
                "who": "summary", "as_of": as_of, "session": me, "now": at(&x, "now"), "next": at(&x, "next"),
                "status": if matches!(status.as_str(), Some("todo" | "doing" | "waiting" | "done")) { status.clone() } else { Value::Null },
                "decisions": list("decisions"), "results": list("results"),
            });
            let o = op.as_object_mut().expect("an op is a dict");
            if here.contains(&py::text(at(&x, "id"))) {
                o.insert("do".into(), json!("set"));
                o.insert("id".into(), at(&x, "id").clone());
                o.insert("scope".into(), json!(scope));
                o.insert("scope_name".into(), name.clone());
                self.world.tasks.task_do(op)?;
            } else if !one_line(at(&x, "title"), 120).is_empty() {
                o.insert("do".into(), json!("add"));
                o.insert("scope".into(), json!(scope));
                o.insert("scope_name".into(), name.clone());
                o.insert("title".into(), at(&x, "title").clone());
                self.world.tasks.task_do(op)?;
            }
        }
        Ok(())
    }

    /// A session's report written. DECISIONS: the summaries' (`self.sums.decisions`); STORY: its story, when it has
    /// one; SCOPE: where its tasks are kept, (key, name). Err: what the Python raises before the model is asked (the
    /// tasks offered cannot be read), which the summaries' loop keeps as its error.
    pub fn make(
        &self,
        s: &Obj,
        decisions: &[Obj],
        story: Option<&Obj>,
        scope: Option<(String, String)>,
    ) -> anyhow::Result<()> {
        let sid = py::py_str(at(s, "id"));
        lock(&self.asked).retain(|x| *x != sid);
        let Some(path) = transcript_of(s) else {
            return Ok(());
        };
        let (key, sname) = match &scope {
            Some((k, n)) => (Some(k.as_str()), Some(n.as_str())),
            None => (None, None),
        };
        let tasks: Vec<Obj> = match key {
            Some(k) => self.offered(s, k)?.into_iter().take(30).collect(),
            None => Vec::new(),
        };
        let name = at(s, "name");
        let by = |b: &Value| if b == "user" { "开发者" } else { "agent" };
        let topics: Vec<Value> = story
            .map(|st| each(at(st, "topics")))
            .transpose()?
            .unwrap_or_default();
        let mut known: Vec<String> = Vec::new();
        for x in &topics {
            known.push(format!(
                "- {}：{}（{}）",
                py::py_str(py::item(x, "topic")?),
                py::py_str(py::item(x, "now")?),
                by(py::item(x, "by")?)
            ));
        }
        known.truncate(12);
        if known.is_empty() {
            let mut mine: Vec<String> = Vec::new();
            for d in decisions
                .iter()
                .filter(|d| at(d, "sid").as_str() == Some(sid.as_str()))
            {
                let d = Value::Object(d.clone());
                mine.push(format!(
                    "- {}（{}）",
                    py::py_str(py::item(&d, "what")?),
                    by(py::item(&d, "by")?)
                ));
            }
            known = mine[mine.len().saturating_sub(12)..].to_vec();
        }
        let open: Vec<String> = tasks
            .iter()
            .map(|t| {
                format!(
                    "{}{}｜{}｜{}｜{}",
                    if mine(t, name) { "*" } else { "" },
                    py::py_str(at(t, "id")),
                    py::py_str(at(t, "status")),
                    py::py_str(at(t, "title")),
                    sturnus_base::py_slice(&py::py_str(at(t, "now")), 0, 100)
                )
            })
            .collect();
        // (asked once. Fixed in 0.45.1: the Python asked twice, whether there were any, then what they were)
        let gone = match key {
            Some(k) => self.world.tasks.gone(k)?,
            None => vec![],
        };
        let gone = if gone.is_empty() {
            "（无）".to_string()
        } else {
            gone.iter()
                .map(|x| format!("- {x}"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let or = |v: String, none: &str| if v.is_empty() { none.to_string() } else { v };
        let scope_text = match sname {
            Some(n) if key.is_some() => format!("「{n}」"),
            _ => "（这个会话不在任何项目或工作区里，tasks 给空列表）".to_string(),
        };
        let prompt = py::format(
            super::prompts::REPORT,
            &[
                ("kind", &py::py_str(at(s, "kind"))),
                ("name", &py::py_str(name)),
                ("cwd", &py::py_str(&py::or(at(s, "cwd"), "?"))),
                ("known", &or(known.join("\n"), "（无）")),
                (
                    "opening",
                    &or(
                        sturnus_transcripts::opening(&path, 2500).join("\n"),
                        "（读不到）",
                    ),
                ),
                ("log", &sturnus_transcripts::recent(&path, 16000).join("\n")),
                ("scope", &scope_text),
                ("open", &or(open.join("\n"), "（无）")),
                ("gone", &gone),
            ],
        );
        if over(s) {
            lock(&self.closing).insert(sid.clone());
        }
        *lock(&self.busy) = Some(sid.clone());
        if let Err(e) = self.write(s, &sid, &path, &prompt, key, sname) {
            *lock(&self.error) = described(&e);
            let now = self.world.now();
            let mut data = self.data.write().unwrap_or_else(|e| e.into_inner());
            let data = Arc::make_mut(&mut data);
            let e = data.entry(sid).or_insert_with(
                || json!({"r": null, "basis": 0, "name": at(s, "name"), "kind": at(s, "kind")}),
            );
            if !e.is_object() {
                *e = json!({});
            }
            if let Some(o) = e.as_object_mut() {
                o.insert("at".into(), json!(now));
            }
        }
        *lock(&self.busy) = None;
        Ok(())
    }

    /// The model asked, its answer kept and told to the tasks (the `try` of `make`).
    fn write(
        &self,
        s: &Obj,
        sid: &str,
        path: &str,
        prompt: &str,
        key: Option<&str>,
        sname: Option<&str>,
    ) -> anyhow::Result<()> {
        let basis = Self::moved(path);
        let out = self.model.ask(prompt, "summary", &Ask::default())?;
        let r = answer_of(&out)?;
        let get = |k: &str| py::get(&r, k);
        let lst = |k: &str, n: usize, w: usize| -> anyhow::Result<Vec<String>> {
            Ok(each(get(k))?
                .iter()
                .map(|x| one_line(x, w))
                .filter(|x| !x.is_empty())
                .take(n)
                .collect())
        };
        let mut decisions = Vec::new();
        for d in each(get("decisions"))? {
            let Some(d) = d.as_object() else { continue };
            let what = one_line(at(d, "what"), 160);
            if what.is_empty() {
                continue;
            }
            let by = at(d, "by")
                .as_str()
                .filter(|b| matches!(*b, "user" | "agent"))
                .unwrap_or("");
            decisions.push(json!({"what": what, "by": by}));
        }
        decisions.truncate(8);
        let report = json!({
            "goal": one_line(get("goal"), 160), "done": lst("done", 8, 200)?, "now": one_line(get("now"), 200),
            "next": lst("next", 4, 200)?, "refs": lst("refs", 8, 300)?, "decisions": decisions,
        });
        let group = py::get(at(s, "loc"), "session").clone();
        let row = json!({
            "at": self.world.now(), "basis": basis, "name": at(s, "name"), "kind": at(s, "kind"), "group": group,
            "r": report,
        });
        let all = {
            let mut data = self.data.write().unwrap_or_else(|e| e.into_inner());
            Arc::make_mut(&mut data).insert(sid.to_string(), row);
            data.clone()
        };
        lock(&self.error).clear();
        write_json(&self.file, &Value::Object((*all).clone()))?;
        if let Some(key) = key {
            let name = sname.map_or(Value::Null, |n| json!(n));
            self.absorb(s, key, &name, get("tasks"), &basis)?;
        }
        Ok(())
    }

    /// The person asked for a session's report (`self.reports.asked.add(sid)`, the action `report`).
    pub fn ask(&self, sid: &str) {
        let mut asked = lock(&self.asked);
        if !asked.iter().any(|x| x == sid) {
            asked.push(sid.to_string());
        }
    }

    pub fn is_asked(&self, sid: &str) -> bool {
        lock(&self.asked).iter().any(|x| x == sid)
    }

    /// What the last report failed with, or ''.
    pub fn error(&self) -> String {
        lock(&self.error).clone()
    }
}

/// `any(x['name'] == s['name'] for x in t['sessions'])`: a task this session is on.
fn mine(t: &Obj, name: &Value) -> bool {
    at(t, "sessions")
        .as_array()
        .is_some_and(|xs| xs.iter().any(|x| py::get(x, "name") == name))
}

impl api::Reports for Reports {
    fn data(&self) -> Arc<Obj> {
        self.data.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn get(&self, sid: &str) -> Option<Obj> {
        self.data
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(sid)
            .and_then(Value::as_object)
            .cloned()
    }

    fn asked(&self) -> Vec<String> {
        lock(&self.asked).clone()
    }

    fn busy(&self) -> Option<String> {
        lock(&self.busy).clone()
    }
}
