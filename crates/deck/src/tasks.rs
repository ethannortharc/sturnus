//! `tasks`: the tasks as shown. (`sturnus`: the class `Deck`'s `scope_name` (4324), `scope_of`, `scope_at`,
//! `task_shown`, `task_row`, `tasks_sweep`, `tasks_tick` (4384), `import_tasks`, `tidy_tasks` (4440), `task_brief`,
//! `task_view`, `tasks_find`, `task_act` (4492); the action `task` (4544) and the routes `/api/tasks` (8370) and
//! `/api/task` (8375); the function `tasks_between` (161) and the prompt `TIDY` (2716).)
//!
//! The tasks themselves are amail's (`sturnus_mail`: `task_do`, `task_get`, `tasks_query`, …), read and written
//! through it in the store `STURNUS_TASKS` names. This part shows them: each task with the sessions on it as they
//! stand now.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, LazyLock, Mutex, RwLock};

use regex::Regex;
use serde_json::{Value, json};
use sturnus_base::py::{self, raise, truthy};
use sturnus_base::{now, py_slice, tx};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_mail::Closed;

use crate::api::{self, Done, Late, Obj};
use crate::config::{self, Config};
use crate::part;
use crate::util::{one_line, record_trouble, standing, ws_name};
use crate::web::{Answer, Asked, Reply, Web};

/// (seconds in a day)
pub const DAY: f64 = 86400.0;

pub const TIDY: &str = r#"你在整理「{name}」的任务列表，让它一直干净可用。下面是没做完的任务，一行一个：id｜状态｜标题｜现状｜接着做｜最后更新。

{rows}

只输出 JSON：{{"merge": [{{"keep": "留下的 id", "drop": ["并进去的 id"]}}], "done": [{{"id": "任务 id", "now": "为什么算做完，一句话，照它的现状写"}}]}}
merge：明确是同一件事、只是说法不同的才合并，留下说得最清楚的那个。done：现状已经写明做完了、只是状态没改的才算。拿不准就不动，什么都不用动就给两个空列表。"#;

/// `re.search(r'\{.*\}', out, re.S)`: what a model's answer holds between its first `{` and its last `}`. It is read
/// with `py::loads_answer`: its first whole value with a key at one of its braces, what follows it let go. (Fixed in
/// 0.45.1: the Python read the whole stretch, and refused good JSON followed by words holding a `}` with "Extra
/// data"; braces in the words before the JSON made it no answer, or `{}`.)
pub(crate) static BRACED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)\{.*\}").unwrap());

// ---------- what the Python does without saying, as this part meets it ----------

/// `d.get(k)` of a dict; None when it has no such key.
pub(crate) fn at<'a>(d: &'a Obj, k: &str) -> &'a Value {
    d.get(k).unwrap_or(&Value::Null)
}

/// `d[k]`: KeyError when there is no such key.
pub(crate) fn key<'a>(d: &'a Obj, k: &str) -> anyhow::Result<&'a Value> {
    d.get(k).ok_or_else(|| raise("KeyError", py::repr_str(k)))
}

/// `v.get(k)` of a value that should be a dict: AttributeError for one that is not.
fn dget<'a>(v: &'a Value, k: &str) -> anyhow::Result<&'a Value> {
    match v {
        Value::Object(o) => Ok(at(o, k)),
        other => Err(raise(
            "AttributeError",
            format!("'{}' object has no attribute 'get'", py::py_type(other)),
        )),
    }
}

/// `(b.get(k) or '').strip()`: AttributeError for a value that is true and no text.
pub(crate) fn stripped(b: &Obj, k: &str) -> anyhow::Result<String> {
    let v = at(b, k);
    match v {
        Value::String(s) => Ok(py::strip(s).to_string()),
        v if !truthy(v) => Ok(String::new()),
        other => Err(raise(
            "AttributeError",
            format!("'{}' object has no attribute 'strip'", py::py_type(other)),
        )),
    }
}

/// `except ValueError`: what amail refuses in words, and Python's own errors of that kind.
pub(crate) fn value_error(e: &anyhow::Error) -> bool {
    sturnus_mail::is_value_error(e)
        || e.downcast_ref::<py::Raised>().is_some_and(|r| {
            matches!(
                r.kind.as_str(),
                "ValueError" | "JSONDecodeError" | "UnicodeDecodeError" | "UnicodeEncodeError"
            )
        })
}

/// `repr(e)` (`crate::util::repr_of`: amail's refusals are ValueErrors).
pub(crate) fn repr_err(e: &anyhow::Error) -> String {
    crate::util::repr_of(e)
}

/// A number the Python takes away from a float: TypeError for one that is none.
fn minus(v: &Value) -> anyhow::Result<f64> {
    py::num(v).ok_or_else(|| {
        raise(
            "TypeError",
            format!(
                "unsupported operand type(s) for -: 'float' and '{}'",
                py::py_type(v)
            ),
        )
    })
}

/// The sessions by id and by name (`{s['id']: s for s in sessions}`, `{s['name']: s …}`: the later one of a key
/// stands).
pub fn sessions_by(sessions: &[Obj]) -> (HashMap<&str, &Obj>, HashMap<&str, &Obj>) {
    let (mut by_sid, mut by_name) = (HashMap::new(), HashMap::new());
    for s in sessions {
        if let Some(id) = at(s, "id").as_str() {
            by_sid.insert(id, s);
        }
        if let Some(name) = at(s, "name").as_str() {
            by_name.insert(name, s);
        }
    }
    (by_sid, by_name)
}

/// "The tasks ended, or last touched, from SINCE up to UNTIL (a task says only when it was last changed)." (161: what
/// the reports of days and weeks are given.)
pub fn tasks_between(since: f64, until: f64) -> anyhow::Result<Vec<Obj>> {
    // (`closed=since`: those ended since then too, 0 being a time like any other. Fixed in 0.45.1: the Python's
    // `closed=0` is false, and asked for the open ones only)
    let ts = sturnus_mail::tasks_query(None, Closed::Since(since), None, 3000, 5.0, None)?;
    Ok(ts
        .into_iter()
        .filter(|t| {
            let ended = py::num0(py::or_ref(
                at(t, "closed"),
                py::or_ref(at(t, "at"), &Value::Null),
            ));
            let touched = py::num0(at(t, "at"));
            (since <= ended && ended < until) || (since <= touched && touched < until)
        })
        .collect())
}

/// How a task stands in the store as far as the words on several at once change it: (put away, status); None for one
/// it does not hold, or holds deleted.
fn standing_of(c: &rusqlite::Connection, id: &str) -> Option<(bool, String)> {
    c.query_row(
        "SELECT * FROM tasks WHERE id = ? AND deleted IS NULL",
        [id],
        |r| {
            // (a store no version that archives has written yet has no such column: none put away)
            let away = r
                .get::<_, rusqlite::types::Value>("archived")
                .is_ok_and(|v| v != rusqlite::types::Value::Null);
            Ok((
                away,
                r.get::<_, Option<String>>("status")?.unwrap_or_default(),
            ))
        },
    )
    .ok()
}

/// "How a task stands as the person sees it: what its sessions do now, over what was written down." (a static
/// method) LIVE: its sessions that run now.
pub fn task_shown(t: &Obj, live: &[&Obj]) -> String {
    let status = py::text_opt(t.get("status"));
    if sturnus_mail::TASK_CLOSED.contains(&status.as_str()) {
        return status;
    }
    let st: Vec<&str> = live.iter().map(|s| standing(s).0).collect();
    if status == "waiting" || st.contains(&"waiting") {
        return "needs".into();
    }
    if st.contains(&"working") {
        "working"
    } else if status == "backlog" {
        "backlog"
    } else if status == "todo" {
        "todo"
    } else {
        "paused"
    }
    .into()
}

/// What the part is made with: the settings, the models, the parts below it.
pub struct With {
    pub cfg: Arc<Config>,
    pub model: Arc<dyn api::Model>,
    pub sessions: Arc<dyn api::Sessions>,
    pub summaries: Arc<dyn api::Summaries>,
}

/// When a scope's list was last looked over, and what it held then: (id, when changed) of each task, in order.
type Tidied = (f64, Vec<(String, f64)>);

/// What each tick keeps for the next (the Python's `tasks_lock` is held over it).
struct Tick {
    /// The store as last read: the time its file was written (ns), the tasks (`tasks_seen`).
    seen: (i128, Vec<Obj>),
    /// When the store was last trimmed (`tasks_kept`).
    kept: f64,
    /// What the store last failed with, said once (`tasks_error`).
    error: String,
}

pub struct Tasks {
    pub cfg: Arc<Config>,
    pub model: Arc<dyn api::Model>,
    pub sessions: Arc<dyn api::Sessions>,
    pub summaries: Arc<dyn api::Summaries>,
    /// (the matters, told to read the tasks anew after the person's change: had while they are loaded)
    pub matters: Arc<Late<dyn api::Matters>>,
    /// Held over a tick, as `tasks_lock`: the store's changes are made by one at a time. The parts called under it (the
    /// projects, the reports, the summaries) take no lock of this part's; lines for the page are said after it.
    tick: Mutex<Tick>,
    /// (session name -> the task it touched last)
    current: RwLock<Obj>,
    /// (scope -> when tidied, what it had)
    tidied: Mutex<HashMap<String, Tidied>>,
}

impl Tasks {
    pub fn new(with: With) -> Tasks {
        Tasks {
            cfg: with.cfg,
            model: with.model,
            sessions: with.sessions,
            summaries: with.summaries,
            matters: Late::new(),
            tick: Mutex::new(Tick {
                seen: (0, Vec::new()),
                kept: 0.0,
                error: String::new(),
            }),
            current: RwLock::new(Obj::new()),
            tidied: Mutex::new(HashMap::new()),
        }
    }

    fn tick_lock(&self) -> std::sync::MutexGuard<'_, Tick> {
        self.tick.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The name of a project or a workspace by its key; None when it is neither.
    pub fn scope_name(&self, key: &str) -> Value {
        let projects = self.sessions.projects();
        let p = projects
            .known_of(key)
            .filter(|p| !p.is_empty())
            .or_else(|| projects.ws_channel(key).filter(|w| !w.is_empty()));
        p.and_then(|p| p.get("name").cloned())
            .unwrap_or(Value::Null)
    }

    /// One task as the page lists it: its sessions as they stand now (BY_SID, BY_NAME: the sessions of the collect).
    pub fn task_row(
        &self,
        t: &Obj,
        by_sid: &HashMap<&str, &Obj>,
        by_name: &HashMap<&str, &Obj>,
    ) -> Obj {
        let mut links = Vec::new();
        for x in at(t, "sessions").as_array().into_iter().flatten() {
            let Some(x) = x.as_object() else { continue };
            // (`by_sid.get(x.get('sid')) or by_name.get(x['name'])`)
            let s = at(x, "sid")
                .as_str()
                .and_then(|sid| by_sid.get(sid))
                .copied()
                .filter(|s| !s.is_empty())
                .or_else(|| at(x, "name").as_str().and_then(|n| by_name.get(n)).copied())
                .filter(|s| !s.is_empty());
            let on = s.filter(|s| {
                !matches!(at(s, "state").as_str(), Some("gone" | "ended"))
                    && !truthy(at(s, "hidden"))
            });
            let mut l = Obj::new();
            l.insert("name".into(), at(x, "name").clone());
            l.insert("kind".into(), at(x, "kind").clone());
            l.insert(
                "sid".into(),
                on.map_or_else(|| at(x, "sid").clone(), |s| at(s, "id").clone()),
            );
            l.insert("live".into(), json!(on.is_some()));
            l.insert("at".into(), at(x, "at").clone());
            l.insert(
                "st".into(),
                on.map_or(Value::Null, |s| standing(s).0.into()),
            );
            l.insert(
                "label".into(),
                on.map_or(Value::Null, |s| standing(s).1.into()),
            );
            l.insert(
                "title".into(),
                on.map_or(Value::Null, |s| at(s, "title").clone()),
            );
            links.push(l);
        }
        // (a session on several tasks is on the one it touched last: the others do not light up with it)
        let current = self.current.read().unwrap_or_else(|e| e.into_inner());
        let live: Vec<&Obj> = links
            .iter()
            .filter(|x| {
                at(x, "live") == &json!(true)
                    && at(x, "name")
                        .as_str()
                        .and_then(|n| current.get(n))
                        .is_some_and(|c| py::eq(c, at(t, "id")))
            })
            .filter_map(|x| {
                at(x, "sid")
                    .as_str()
                    .and_then(|sid| by_sid.get(sid))
                    .copied()
            })
            .collect();
        let mut row = Obj::new();
        for k in [
            "id",
            "scope",
            "scope_name",
            "title",
            "status",
            "now",
            "next",
            "at",
            "made",
            "closed",
        ] {
            row.insert(k.into(), at(t, k).clone());
        }
        row.insert("shown".into(), task_shown(t, &live).into());
        row.insert("archived".into(), at(t, "archived").clone());
        // (it waits on the person, and no session is there for the answer)
        let orphan =
            at(t, "status") == "waiting" && !links.iter().any(|x| at(x, "live") == &json!(true));
        row.insert("orphan".into(), orphan.into());
        let decisions = at(t, "decisions").as_array().cloned().unwrap_or_default();
        let results = at(t, "results").as_array().map_or(0, Vec::len);
        row.insert(
            "sessions".into(),
            Value::Array(links.into_iter().map(Value::Object).collect()),
        );
        row.insert(
            "decs".into(),
            json!(decisions[decisions.len().saturating_sub(2)..]),
        );
        row.insert("nd".into(), json!(decisions.len()));
        row.insert("nr".into(), json!(results));
        row
    }

    /// Tasks nobody has touched for long are tidied (config task_days): one that waited on the person with no session
    /// left on it is put aside, as is one "under way" with no session; an ended one goes to the archive, and one put
    /// aside does after longer. What the person set stays as they set it. Returns how many were put aside and archived.
    pub fn tasks_sweep(&self, sessions: &[Obj], now: Option<f64>) -> anyhow::Result<(i64, i64)> {
        let (aside, away, said) = self.sweep(sessions, now)?;
        if let Some(said) = said {
            self.sessions.note(&said, true);
        }
        Ok((aside, away))
    }

    /// `tasks_sweep`, with the line it has for the page given back rather than said.
    fn sweep(
        &self,
        sessions: &[Obj],
        now_: Option<f64>,
    ) -> anyhow::Result<(i64, i64, Option<String>)> {
        let mut days = match config::defaults()["task_days"].clone() {
            Value::Object(d) => d,
            _ => Obj::new(),
        };
        match self.cfg.get("task_days") {
            Value::Object(mine) => days.extend(mine),
            v if !truthy(&v) => {}
            v => {
                return Err(raise(
                    "TypeError",
                    format!("'{}' object is not a mapping", py::py_type(&v)),
                ));
            }
        }
        let day = |k: &str| days.get(k).cloned().unwrap_or(Value::Null);
        let now_ = now_.filter(|n| *n != 0.0).unwrap_or_else(now);
        let (mut aside, mut away) = (0, 0);
        let running = |s: &&Obj| !matches!(at(s, "state").as_str(), Some("gone" | "ended"));
        let names: Vec<&Value> = sessions
            .iter()
            .filter(running)
            .map(|s| at(s, "name"))
            .collect();
        let ids: Vec<&Value> = sessions
            .iter()
            .filter(running)
            .map(|s| at(s, "id"))
            .collect();
        for t in sturnus_mail::tasks_query(None, Closed::All, None, 5000, 5.0, Some(false))? {
            let on = at(&t, "sessions")
                .as_array()
                .into_iter()
                .flatten()
                .any(|x| {
                    names.iter().any(|n| py::eq(n, py::get(x, "name")))
                        || ids.iter().any(|i| py::eq(i, py::get(x, "sid")))
                });
            let status = py::text_opt(t.get("status"));
            let age = (now_ - minus(at(&t, "at"))?) / DAY;
            let limit = day(match status.as_str() {
                "waiting" => "needs",
                "doing" => "doing",
                _ => "backlog",
            });
            let held = at(&t, "held")
                .as_array()
                .is_some_and(|h| h.iter().any(|x| x == "status"));
            let over = |limit: &Value, age: f64| -> anyhow::Result<bool> {
                Ok(truthy(limit) && age > py::ordered(">", limit)?)
            };
            if matches!(status.as_str(), "waiting" | "doing") && !on && over(&limit, age)? && !held
            {
                // (what the person set stays theirs)
                sturnus_mail::task_do(
                    json!({"do": "set", "who": "deck", "id": at(&t, "id"), "status": "backlog", "at": now_}),
                )?;
                aside += 1;
                continue;
            }
            let closed = sturnus_mail::TASK_CLOSED.contains(&status.as_str())
                && over(&day("closed"), {
                    let ended = py::or_ref(at(&t, "closed"), at(&t, "at"));
                    (now_ - minus(ended)?) / DAY
                })?;
            if closed || (status == "backlog" && over(&day("backlog"), age)?) {
                sturnus_mail::task_do(
                    json!({"do": "archive", "who": "deck", "id": at(&t, "id"), "at": now_}),
                )?;
                away += 1;
            }
        }
        let said = (aside != 0 || away != 0).then(|| {
            tx(
                &format!("任务整理：{aside} 件等了很久没人接的移到搁置，{away} 件归档"),
                &format!("Tasks tidied: {aside} long unanswered put aside, {away} archived"),
            )
            .to_string()
        });
        Ok((aside, away, said))
    }

    /// Once: what the reports already say becomes tasks, so it outlasts their sessions. Unless its session runs, or it
    /// ended in the last three days with something left to do, it comes in as done: it can be looked up, and pretends
    /// to nothing.
    pub fn import_tasks(&self, sessions: &[Obj]) -> anyhow::Result<()> {
        if sturnus_mail::task_meta("imported", None)?.is_some_and(|v| !v.is_empty()) {
            return Ok(());
        }
        let (by, _) = sessions_by(sessions);
        let summaries = self.summaries.clone();
        let reports = summaries.reports().data();
        for (sid, v) in reports.iter() {
            let r = dget(v, "r")?;
            if !truthy(r) {
                continue;
            }
            let s = match by.get(sid.as_str()) {
                Some(s) => (*s).clone(),
                None => {
                    // (ended: placed as it would be while it ran, by its folder and the files it worked on)
                    let (kind, session) = sid.split_once(':').unwrap_or((sid.as_str(), ""));
                    let mut probe = Obj::new();
                    probe.insert("kind".into(), kind.into());
                    probe.insert("session".into(), session.into());
                    let path = crate::util::transcript_of(&probe);
                    let cwd =
                        sturnus_transcripts::transcript_cwd(path.as_deref()).unwrap_or(Value::Null);
                    let mut s = Obj::new();
                    s.insert("id".into(), sid.as_str().into());
                    s.insert("name".into(), py::or(dget(v, "name")?, sid.as_str()));
                    s.insert("kind".into(), kind.into());
                    s.insert("session".into(), session.into());
                    s.insert("cwd".into(), cwd.clone());
                    s.insert("home".into(), cwd);
                    s.insert("state".into(), "gone".into());
                    s.insert("transcript".into(), json!(path));
                    self.sessions.projects().attribute(&mut s);
                    s
                }
            };
            let Some((scope, scope_name)) = api::Tasks::scope_of(self, &s) else {
                continue;
            };
            let gone = matches!(at(&s, "state").as_str(), Some("gone" | "ended"));
            let old = gone && {
                let made = match v.get("at") {
                    None => 0.0,
                    Some(x) => minus(x)?,
                };
                now() - made > 3.0 * DAY || !truthy(dget(r, "next")?)
            };
            let title = {
                let sum = summaries.sums().get(sid).unwrap_or_default();
                py::or(at(&sum, "title"), dget(r, "goal")?.clone())
            };
            if sturnus_mail::task_line(Some(&title), 120).is_empty() {
                // (neither a summary's title nor a goal: nothing a task can be called, passed over. Fixed in 0.45.1:
                // the store's ValueError stopped the import before `imported` was noted, and every hour the reports
                // before this one were written again over what had changed since)
                continue;
            }
            let next = py::join("；", &py::or(dget(r, "next")?, json!([])))?;
            let mut decisions = Vec::new();
            for d in py::iterate(&py::or(dget(r, "decisions")?, json!([])))? {
                decisions.push(
                    json!({"topic": "", "what": py::item(&d, "what")?, "by": py::item(&d, "by")?}),
                );
            }
            sturnus_mail::task_do(json!({
                "do": "add", "who": "summary", "scope": scope, "scope_name": scope_name, "at": dget(v, "at")?,
                "status": if old { "done" } else { "doing" }, "title": title, "now": dget(r, "now")?, "next": next,
                "decisions": decisions, "results": py::or(dget(r, "refs")?, json!([])),
                "session": {"name": dget(v, "name")?, "sid": sid, "kind": dget(v, "kind")?},
            }))?;
        }
        sturnus_mail::task_meta("imported", Some("1"))?;
        Ok(())
    }

    /// One task in full, for its page.
    pub fn task_view(&self, tid: &str) -> anyhow::Result<Obj> {
        let t = sturnus_mail::task_get(tid)?;
        let by = self.sessions.everyone();
        let (by_sid, by_name) = sessions_by(&by);
        let mut row = self.task_row(&t, &by_sid, &by_name);
        if let Some(Value::Array(links)) = row.get_mut("sessions") {
            // (how to go back to one that has ended)
            for x in links.iter_mut().filter_map(Value::as_object_mut) {
                let sid = py::text_opt(x.get("sid"));
                let (kind, session) = sid.split_once(':').unwrap_or((sid.as_str(), ""));
                let resume = if truthy(at(x, "live")) || session.is_empty() {
                    Value::Null
                } else if kind == "claude" {
                    format!("claude --resume {session}").into()
                } else if kind == "codex" {
                    format!("codex resume {session}").into()
                } else {
                    Value::Null
                };
                x.insert("resume".into(), resume);
            }
        }
        for k in ["decisions", "results", "log"] {
            row.insert(k.into(), at(&t, k).clone());
        }
        row.insert("brief".into(), api::Tasks::task_brief(self, &t).into());
        Ok(row)
    }

    /// Tasks beyond the page's own list: the long-ended, those that mention something (the archived among them), or
    /// the archive itself.
    pub fn tasks_find(
        &self,
        q: &str,
        scope: &str,
        closed: bool,
        archived: bool,
    ) -> anyhow::Result<Obj> {
        let by = self.sessions.everyone();
        let (by_sid, by_name) = sessions_by(&by);
        let ts = sturnus_mail::tasks_query(
            Some(scope).filter(|s| !s.is_empty()),
            if archived || closed {
                Closed::All
            } else {
                Closed::No
            },
            Some(q),
            if archived { 400 } else { 200 },
            5.0,
            if archived {
                Some(true)
            } else if !q.is_empty() {
                None
            } else {
                Some(false)
            },
        )?;
        let rows: Vec<Value> = ts
            .iter()
            .map(|t| Value::Object(self.task_row(t, &by_sid, &by_name)))
            .collect();
        let mut out = Obj::new();
        out.insert("ok".into(), true.into());
        out.insert("tasks".into(), Value::Array(rows));
        Ok(out)
    }

    /// What the person does to a task.
    pub fn task_act(&self, b: &Obj) -> anyhow::Result<Done> {
        let do_ = at(b, "do");
        let tid = py::text(at(b, "id"));
        let s = Some(at(b, "sid"))
            .filter(|v| truthy(v))
            .and_then(Value::as_str)
            .and_then(|sid| self.sessions.find(sid));
        let me = s
            .as_ref()
            .map(|s| json!({"name": at(s, "name"), "sid": at(s, "id"), "kind": at(s, "kind")}));
        let name_of = |s: &Obj| py::py_str(at(s, "name"));
        let msg = |ok: bool, text: &str| -> anyhow::Result<Done> {
            Ok((ok, Reply::Msg(text.to_string())))
        };
        if do_ == "add" {
            let scope = py::text(at(b, "scope"));
            let name = self.scope_name(&scope);
            if !truthy(&name) {
                return msg(
                    false,
                    tx(
                        "先选一个项目或工作区",
                        "Pick a project or a workspace first",
                    ),
                );
            }
            if one_line(at(b, "title"), 120).is_empty() {
                return msg(false, tx("先写任务名", "Write what the task is first"));
            }
            let new = sturnus_mail::task_do(json!({
                "do": "add", "who": "person", "scope": scope, "scope_name": name, "title": at(b, "title"),
                "now": at(b, "now"), "next": at(b, "next"),
            }))?;
            if let Some(s) = &s {
                // (given to a session as it is written down)
                sturnus_mail::task_do(json!({
                    "do": "set", "who": sturnus_mail::task_who(Some(&name_of(s))), "id": new, "session": me,
                    "status": "doing",
                }))?;
            }
            let mut out = Obj::new();
            out.insert("id".into(), json!(new));
            out.insert("msg".into(), tx("记下了", "Added").into());
            return Ok((true, Reply::Data(out)));
        }
        let several = do_
            .as_str()
            .filter(|d| matches!(*d, "archive" | "unarchive" | "aside"));
        if let (Some(d), Some(ids)) = (several, at(b, "ids").as_array()) {
            // (several at once: put away, brought back, or put aside; each counted only when it changed: there, not
            // deleted, and not so already. Fixed in 0.45.1: the Python counted the ids asked)
            let ids: Vec<String> = ids.iter().take(1000).map(py::py_str).collect();
            let store = sturnus_mail::tasks_read(5.0).ok().flatten();
            let stands = |x: &str| store.as_ref().and_then(|c| standing_of(c, x));
            let mut n = 0;
            for x in &ids {
                let before = stands(x);
                let op = if d == "aside" {
                    json!({"do": "set", "who": "person", "id": x, "status": "backlog"})
                } else {
                    json!({"do": d, "who": "person", "id": x})
                };
                let took = match sturnus_mail::task_do(op) {
                    Err(e)
                        if value_error(&e)
                            || e.downcast_ref::<py::Raised>()
                                .is_some_and(|r| r.kind == "KeyError") =>
                    {
                        false
                    }
                    r => {
                        r?;
                        true
                    }
                };
                // (with no store to read before the first word, what it took is what changed)
                if took && (store.is_none() || before.is_some_and(|b| Some(b) != stands(x))) {
                    n += 1;
                }
            }
            let said = match d {
                "archive" => tx(&format!("归档了 {n} 件"), &format!("{n} archived")).to_string(),
                "unarchive" => {
                    tx(&format!("{n} 件取消归档"), &format!("{n} brought back")).to_string()
                }
                _ => tx(&format!("{n} 件移到搁置"), &format!("{n} put aside")).to_string(),
            };
            let mut out = Obj::new();
            out.insert("n".into(), json!(n));
            out.insert("msg".into(), said.into());
            return Ok((true, Reply::Data(out)));
        }
        let t = sturnus_mail::task_get(&tid)?;
        let (id, title) = (at(&t, "id").clone(), py::py_str(at(&t, "title")));
        match do_.as_str().unwrap_or("") {
            d @ ("archive" | "unarchive") => {
                sturnus_mail::task_do(json!({"do": d, "who": "person", "id": id}))?;
                if d == "archive" {
                    msg(
                        true,
                        tx(
                            &format!("「{title}」已归档"),
                            &format!("“{title}” archived"),
                        ),
                    )
                } else {
                    msg(
                        true,
                        tx(
                            &format!("「{title}」取消归档"),
                            &format!("“{title}” brought back"),
                        ),
                    )
                }
            }
            "set" => {
                let mut op = json!({"do": "set", "who": "person", "id": id});
                for k in ["title", "now", "next", "status"] {
                    if let Some(v) = b.get(k).filter(|v| !v.is_null()) {
                        op[k] = v.clone();
                    }
                }
                // (what was longer than is kept: how much of it there is, so that the page does not take the rest for kept)
                let cut: Obj = sturnus_mail::TASK_LONG
                    .iter()
                    .filter(|(k, n)| {
                        let all = |n| sturnus_mail::task_line(op.get(*k), n).chars().count();
                        all(usize::MAX) > all(*n)
                    })
                    .map(|(k, n)| (k.to_string(), json!(n)))
                    .collect();
                sturnus_mail::task_do(op)?;
                let mut out = Obj::new();
                if !cut.is_empty() {
                    out.insert("cut".into(), Value::Object(cut));
                }
                Ok((true, Reply::Data(out)))
            }
            "delete" => {
                sturnus_mail::task_do(json!({"do": "delete", "who": "person", "id": id}))?;
                msg(
                    true,
                    tx(&format!("删掉了「{title}」"), &format!("Deleted “{title}”")),
                )
            }
            "unlink" => {
                let name = py::text(at(b, "name"));
                sturnus_mail::task_do(
                    json!({"do": "unlink", "who": "person", "id": id, "session": {"name": name}}),
                )?;
                msg(true, tx("不再关联", "Unlinked"))
            }
            d @ ("link" | "give") => {
                let Some(s) = &s else {
                    return msg(false, tx("这个会话已经不在了", "That session is gone"));
                };
                let told = if d == "give" {
                    let brief = api::Tasks::task_brief(self, &t);
                    let mut say = Obj::new();
                    say.insert("id".into(), at(s, "id").clone());
                    say.insert("text".into(), brief.clone().into());
                    // (the brief is Sturnus's words, though the session takes them as the person's: said so, and
                    // written down where they are typed in, so that what is found of that turn later says so)
                    if let Some(o) =
                        crate::deck_said::Offer::of(crate::deck_said::Kind::Task, &brief, now())
                    {
                        say.insert(crate::sessions::SAID_KEY.into(), o.to_json());
                    }
                    Some(self.sessions.say(&say)?)
                } else {
                    None
                };
                if let Some((false, r)) = told {
                    // (it did not get there: nothing has changed)
                    return Ok((false, r));
                }
                // (the session's act, not the person's word on the status: its own updates and the summaries go on
                // moving it)
                let status = if d == "give" || at(&t, "status") == "todo" {
                    json!("doing")
                } else {
                    Value::Null
                };
                sturnus_mail::task_do(json!({
                    "do": "set", "who": sturnus_mail::task_who(Some(&name_of(s))), "id": id, "session": me,
                    "status": status,
                }))?;
                match told {
                    Some(told) => Ok(told),
                    None => {
                        let n = name_of(s);
                        msg(
                            true,
                            tx(
                                &format!("{n} 关联上了这个任务"),
                                &format!("{n} is linked to this task"),
                            ),
                        )
                    }
                }
            }
            _ => msg(false, tx("不知道要做什么", "Unknown action")),
        }
    }

    /// The action `task` (`act`, 4544): what `task_act` raises is said in words, the matters are told to read the tasks
    /// anew, and the page is given the tasks at once (not at the next collect).
    pub fn act_task(&self, b: &Obj) -> anyhow::Result<Done> {
        let out = match self.task_act(b) {
            Ok(out) => out,
            Err(e) if value_error(&e) => return Ok((false, Reply::Msg(py::str_of(&e)))),
            Err(e) if record_trouble(&e) => {
                let e = py::str_of(&e);
                let said = tx(
                    &format!("任务库现在写不进去，这次没有保存：{e}"),
                    &format!("The task store cannot be written just now; this was not saved: {e}"),
                )
                .to_string();
                return Ok((false, Reply::Msg(said)));
            }
            // (what the Python's handler says of what nothing else caught: `ok, msg = False, repr(e)`)
            Err(e) => return Ok((false, Reply::Msg(repr_err(&e)))),
        };
        // (and the matters read the tasks anew: not what they read a moment before the change)
        if let Some(matters) = self.matters.get() {
            matters.matters_tasks_anew();
        }
        // (the page shows it at once, not at the next collect)
        let rows = api::Tasks::tasks_tick(self, &self.sessions.everyone());
        let mut put = Obj::new();
        put.insert(
            "tasks".into(),
            Value::Array(rows.into_iter().map(Value::Object).collect()),
        );
        self.sessions.state_put(put);
        Ok(out)
    }

    /// `/api/tasks`: all of them, the long-ended too, or those that mention something.
    fn tasks_route(&self, a: &Asked) -> Answer {
        let one = |k: &str| a.req.query(k).unwrap_or_default();
        match self.tasks_find(
            &one("q"),
            &one("scope"),
            !one("closed").is_empty(),
            !one("archived").is_empty(),
        ) {
            Ok(out) => Answer::json(a.req, &Value::Object(out), 200),
            Err(e) => failed(a, &e),
        }
    }

    /// `/api/task`: one task in full.
    fn task_route(&self, a: &Asked) -> Answer {
        match self.task_view(&a.req.query("id").unwrap_or_default()) {
            Ok(t) => Answer::json(a.req, &json!({"ok": true, "task": t}), 200),
            Err(e) if value_error(&e) => {
                Answer::json(a.req, &json!({"ok": false, "msg": py::str_of(&e)}), 404)
            }
            Err(e) => failed(a, &e),
        }
    }
}

/// What a route answers when what it stands on fails (the Python's handler ends the connection with nothing said;
/// here the page is told).
fn failed(a: &Asked, e: &anyhow::Error) -> Answer {
    Answer::json(a.req, &json!({"ok": false, "msg": repr_err(e)}), 500)
}

/// The time the store's file was last written, in nanoseconds (`os.stat(A.TASKS).st_mtime_ns`).
fn written_at() -> anyhow::Result<i128> {
    let m = std::fs::metadata(sturnus_base::paths::tasks_db())?.modified()?;
    Ok(match m.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d.as_nanos() as i128,
        Err(e) => -(e.duration().as_nanos() as i128),
    })
}

impl api::Tasks for Tasks {
    fn scope_at(&self, folder: &str) -> Option<(String, String)> {
        let at_ = self.sessions.projects().r#where(folder);
        let (p, w) = (at(&at_, "project"), at(&at_, "workspace"));
        if truthy(p) {
            return Some((
                py::py_str(py::get(p, "key")),
                py::py_str(py::get(p, "name")),
            ));
        }
        if truthy(w) {
            let w = py::py_str(w);
            return Some((sturnus_mail::key_of("w", &w), ws_name(&w)));
        }
        None
    }

    fn scope_of(&self, s: &Obj) -> Option<(String, String)> {
        let key = py::or_ref(at(s, "project"), at(s, "workspace"));
        if !truthy(key) {
            return None;
        }
        let key = py::py_str(key);
        let name = self.scope_name(&key);
        let name = if truthy(&name) {
            py::py_str(&name)
        } else {
            key.clone()
        };
        Some((key, name))
    }

    fn task_brief(&self, t: &Obj) -> String {
        let i = py::py_str(at(t, "id"));
        let title = py::py_str(at(t, "title"));
        let (now_, next) = (at(t, "now"), at(t, "next"));
        let told = truthy(py::or_ref(now_, next));
        let (now_s, next_s) = (py::py_str(now_), py::py_str(next));
        let zh = format!("接着做任务 {i}「{title}」。")
            + if told {
                "之前记下的，供参考，以实际情况为准："
            } else {
                ""
            }
            + &if truthy(now_) {
                format!("现状：{now_s}。")
            } else {
                String::new()
            }
            + &if truthy(next) {
                format!("接着做：{next_s}。")
            } else {
                String::new()
            }
            + &format!(
                "开始时运行 amail task start {i}；有进展用 amail task update {i} --now \"现状\" --next \"接着做\"；做完运行 amail task done {i}。"
            );
        let en = format!("Pick up task {i} \"{title}\". ")
            + if told {
                "Noted earlier, for reference; check it against what you find: "
            } else {
                ""
            }
            + &if truthy(now_) {
                format!("Where it stands: {now_s}. ")
            } else {
                String::new()
            }
            + &if truthy(next) {
                format!("Next: {next_s}. ")
            } else {
                String::new()
            }
            + &format!(
                "Start with: amail task start {i}. As it moves: amail task update {i} --now \"where it stands\" --next \"next step\". When finished: amail task done {i}."
            );
        one_line(&Value::String(tx(&zh, &en).to_string()), 1500)
    }

    fn tasks_tick(&self, sessions: &[Obj]) -> Vec<Obj> {
        let mut said = Vec::new();
        let rows = {
            let mut tick = self.tick_lock();
            let mut pass = || -> anyhow::Result<()> {
                sturnus_mail::task_flush()?;
                if now() - tick.kept > 3600.0 {
                    tick.kept = now();
                    sturnus_mail::tasks_trim(None)?;
                    self.import_tasks(sessions)?;
                    let (_, _, swept) = self.sweep(sessions, None)?;
                    said.extend(swept.map(|s| (s, true)));
                }
                let m = written_at()?;
                if m != tick.seen.0 {
                    let ts = sturnus_mail::tasks_query(
                        None,
                        Closed::Since(now() - 7.0 * DAY),
                        None,
                        800,
                        5.0,
                        Some(false),
                    )?;
                    tick.seen = (m, ts);
                }
                tick.error = String::new();
                Ok(())
            };
            if let Err(e) = pass() {
                let e = repr_err(&e);
                if e != tick.error {
                    // (said once, not on every pass)
                    let line = tx(
                        &format!("任务库出错：{e}"),
                        &format!("The task store failed: {e}"),
                    )
                    .to_string();
                    tick.error = e;
                    said.push((line, false));
                }
            }
            let mut on: Vec<(String, (f64, Value))> = Vec::new();
            for t in &tick.seen.1 {
                if sturnus_mail::TASK_CLOSED.contains(&py::text_opt(t.get("status")).as_str()) {
                    continue;
                }
                for x in at(t, "sessions").as_array().into_iter().flatten() {
                    let name = py::py_str(py::get(x, "name"));
                    let when = py::num0(py::get(x, "at"));
                    match on.iter_mut().find(|(n, _)| *n == name) {
                        Some((_, was)) if when >= was.0 => *was = (when, at(t, "id").clone()),
                        Some(_) => {}
                        None if when >= 0.0 => on.push((name, (when, at(t, "id").clone()))),
                        None => {}
                    }
                }
            }
            *self.current.write().unwrap_or_else(|e| e.into_inner()) =
                on.into_iter().map(|(n, (_, id))| (n, id)).collect();
            let (by_sid, by_name) = sessions_by(sessions);
            tick.seen
                .1
                .iter()
                .map(|t| self.task_row(t, &by_sid, &by_name))
                .collect()
        };
        for (line, ok) in said {
            self.sessions.note(&line, ok);
        }
        rows
    }

    fn tidy_tasks(&self) -> anyhow::Result<()> {
        let mut by: Vec<(String, Vec<Obj>)> = Vec::new();
        for t in sturnus_mail::tasks_query(None, Closed::No, None, 500, 5.0, Some(false))? {
            let scope = py::py_str(at(&t, "scope"));
            match by.iter_mut().find(|(s, _)| *s == scope) {
                Some((_, ts)) => ts.push(t),
                None => by.push((scope, vec![t])),
            }
        }
        for (scope, ts) in by {
            let mut sig: Vec<(String, f64)> = ts
                .iter()
                .map(|t| (py::py_str(at(t, "id")), py::num0(at(t, "at"))))
                .collect();
            sig.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
            {
                let mut tidied = self.tidied.lock().unwrap_or_else(|e| e.into_inner());
                let (when, seen) = match tidied.get(&scope) {
                    Some((when, seen)) => (*when, Some(seen)),
                    None => (0.0, None),
                };
                if ts.len() < 6 || seen == Some(&sig) || now() - when < 6.0 * 3600.0 {
                    continue;
                }
                tidied.insert(scope.clone(), (now(), sig));
            }
            let as_of = now();
            let mut rows = Vec::new();
            for t in ts.iter().take(60) {
                let hours = ((now() - minus(at(t, "at"))?) / 3600.0).floor() as i64;
                rows.push(format!(
                    "{}｜{}｜{}｜{}｜{}｜{hours} 小时前",
                    py::py_str(at(t, "id")),
                    py::py_str(at(t, "status")),
                    py::py_str(at(t, "title")),
                    py_slice(&py::py_str(at(t, "now")), 0, 120),
                    py_slice(&py::py_str(at(t, "next")), 0, 80),
                ));
            }
            let name = py::str_or(&[at(&ts[0], "scope_name"), &Value::String(scope.clone())]);
            let prompt = py::format(TIDY, &[("name", &name), ("rows", &rows.join("\n"))]);
            let out = self.model.ask(&prompt, "summary", &api::Ask::default())?;
            let found = BRACED.find(&out).ok_or_else(|| {
                raise(
                    "AttributeError",
                    "'NoneType' object has no attribute 'group'",
                )
            })?;
            let r = py::loads_answer(found.as_str())?;
            let ids: Vec<&str> = ts.iter().filter_map(|t| at(t, "id").as_str()).collect();
            for m in py::iterate(&py::or(py::get(&r, "merge"), json!([])))? {
                let Some(m) = m.as_object() else { continue };
                if py::in_keys(at(m, "keep"), &ids)? && at(m, "drop").is_array() {
                    let mut drop = Vec::new();
                    for x in at(m, "drop").as_array().into_iter().flatten() {
                        if py::in_keys(x, &ids)? {
                            drop.push(x.clone());
                        }
                    }
                    sturnus_mail::task_do(json!({
                        "do": "merge", "who": "summary", "as_of": as_of, "id": at(m, "keep"), "drop": drop,
                    }))?;
                }
            }
            for d in py::iterate(&py::or(py::get(&r, "done"), json!([])))? {
                let Some(d) = d.as_object() else { continue };
                if py::in_keys(at(d, "id"), &ids)? {
                    sturnus_mail::task_do(json!({
                        "do": "set", "who": "summary", "as_of": as_of, "id": at(d, "id"), "status": "done",
                        "now": at(d, "now"),
                    }))?;
                }
            }
            return Ok(());
        }
        Ok(())
    }

    fn tasks_current(&self) -> Obj {
        self.current
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

/// The tasks' part: provided as `tasks`, its action and its two routes on the web side, the matters taken late.
pub fn plugin() -> Rc<dyn Plugin> {
    plugin_fn(
        api::TASKS,
        Inject::new(api::needs(api::TASKS).iter().copied()),
        |ctx, _| {
            let cfg = ctx.get::<Config>(api::CONFIG)?;
            let model = ctx.get::<Arc<dyn api::Model>>(api::MODELS)?;
            let web = ctx.get::<Web>(api::WEB)?;
            let sessions = ctx.get::<Arc<dyn api::Sessions>>(api::SESSIONS)?;
            let summaries = ctx.get::<Arc<dyn api::Summaries>>(api::SUMMARIES)?;
            let tasks = Arc::new(Tasks::new(With {
                cfg,
                model: (*model).clone(),
                sessions: (*sessions).clone(),
                summaries: (*summaries).clone(),
            }));
            ctx.provide(api::TASKS, Arc::new(tasks.clone() as Arc<dyn api::Tasks>))?;
            api::late(ctx, api::MATTERS, &tasks.matters)?;
            let t = tasks.clone();
            part::route(
                ctx,
                &web,
                120,
                "GET",
                "/api/tasks",
                Arc::new(move |a| t.tasks_route(a)),
            )?;
            let t = tasks.clone();
            part::route(
                ctx,
                &web,
                130,
                "GET",
                "/api/task",
                Arc::new(move |a| t.task_route(a)),
            )?;
            let t = tasks.clone();
            part::action(
                ctx,
                &web,
                "task",
                Arc::new(move |a| {
                    let b = a.body.as_object().cloned().unwrap_or_default();
                    t.act_task(&b)
                }),
            )?;
            Ok(())
        },
    )
}
