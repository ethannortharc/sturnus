//! Tasks: what a project works through; they outlast the sessions that work on them. Kept in SQLite (STURNUS_TASKS,
//! not in the mailbox: that is a temporary folder); a sandbox that cannot write there leaves its change as a file in
//! the mailbox (task-ops/), which sturnus applies.

use crate::{
    Fields, Obj, deck, deck_session, get, listdir, log_error, now, path, put, py, pyjson, rows,
    uid, value_error,
};
use rusqlite::types::Value as Sql;
use rusqlite::{Connection, OpenFlags};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::time::Duration;

// (backlog: put aside — nobody is on it and it waits on nobody — but not ended. A task can also be archived, whatever its
// state: out of every list but the archive's own and a search, and brought back by whoever takes it up again.)
pub const TASK_STATES: [&str; 6] = ["todo", "doing", "waiting", "backlog", "done", "dropped"];
pub const TASK_CLOSED: [&str; 2] = ["done", "dropped"];

/// Per task: what is said again replaces, the newest stay.
pub struct TaskKeep {
    pub decisions: usize,
    pub results: usize,
    pub log: usize,
    pub sessions: usize,
}
pub const TASK_KEEP: TaskKeep = TaskKeep {
    decisions: 12,
    results: 8,
    log: 20,
    sessions: 12,
};

pub const TASK_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS tasks (id TEXT PRIMARY KEY, scope TEXT NOT NULL, scope_name TEXT, title TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'todo', now TEXT NOT NULL DEFAULT '', next TEXT NOT NULL DEFAULT '',
    decisions TEXT NOT NULL DEFAULT '[]', results TEXT NOT NULL DEFAULT '[]', held TEXT NOT NULL DEFAULT '[]',
    made REAL NOT NULL, at REAL NOT NULL, closed REAL, deleted REAL, direct REAL);
CREATE INDEX IF NOT EXISTS tasks_scope ON tasks (scope, at);
CREATE TABLE IF NOT EXISTS task_sessions (task TEXT NOT NULL, name TEXT NOT NULL, sid TEXT, kind TEXT, first REAL, at REAL, off REAL, PRIMARY KEY (task, name));
CREATE TABLE IF NOT EXISTS task_log (task TEXT NOT NULL, at REAL NOT NULL, who TEXT, what TEXT);
CREATE INDEX IF NOT EXISTS task_log_task ON task_log (task, at);
CREATE TABLE IF NOT EXISTS task_meta (key TEXT PRIMARY KEY, value TEXT);
";

/// The kind of error the Python's sqlite3 module raises as OperationalError (the store busy, locked, out of reach, not
/// writable...): what a sandbox's change is queued for, and what stops a pass over the queue.
pub fn is_operational(e: &anyhow::Error) -> bool {
    match e.downcast_ref::<rusqlite::Error>() {
        Some(rusqlite::Error::SqliteFailure(f, _)) => {
            matches!(
                f.extended_code & 0xff,
                1 | 3 | 4 | 5 | 6 | 8 | 9 | 10 | 13 | 14 | 15 | 16 | 17
            )
        }
        _ => false,
    }
}

/// Whether an error is one the Python would have raised as OSError.
pub fn is_os_error(e: &anyhow::Error) -> bool {
    e.downcast_ref::<std::io::Error>().is_some()
}

/// The store, made and brought up to date if need be.
pub fn tasks_db() -> anyhow::Result<Connection> {
    let f = sturnus_base::paths::tasks_db();
    if let Some(d) = f.parent().filter(|d| !d.as_os_str().is_empty()) {
        crate::makedirs(d, 0o700)?;
    }
    let c = Connection::open(&f)?;
    c.busy_timeout(Duration::from_secs(5))?;
    c.execute_batch(TASK_SCHEMA)?;
    if !columns(&c, "tasks")?.iter().any(|n| n == "archived") {
        // (a store from before tasks could be archived; another process may have added it a moment ago)
        if let Err(e) = c.execute("ALTER TABLE tasks ADD COLUMN archived REAL", []) {
            let e = anyhow::Error::from(e);
            if !is_operational(&e) {
                return Err(e);
            }
        }
    }
    Ok(c)
}

fn columns(c: &Connection, table: &str) -> rusqlite::Result<Vec<String>> {
    let mut s = c.prepare(&format!("PRAGMA table_info({table})"))?;

    s.query_map([], |r| r.get::<_, String>("name"))?.collect()
}

/// A connection only for reading, which works in a sandbox too; None before the first task.
pub fn tasks_read(wait: f64) -> anyhow::Result<Option<Connection>> {
    let f = sturnus_base::paths::tasks_db();
    if !f.exists() {
        return Ok(None);
    }
    let c = Connection::open_with_flags(
        &f,
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    c.busy_timeout(Duration::from_secs_f64(wait.max(0.0)))?;
    Ok(Some(c))
}

/// A value as SQLite is handed it by Python's sqlite3.
fn sql(v: &Value) -> anyhow::Result<Sql> {
    Ok(match v {
        Value::Null => Sql::Null,
        Value::Bool(b) => Sql::Integer(*b as i64),
        Value::Number(n) => match n.as_i64() {
            Some(i) if !n.is_f64() => Sql::Integer(i),
            _ => Sql::Real(n.as_f64().unwrap_or(0.0)),
        },
        Value::String(s) => Sql::Text(s.clone()),
        _ => anyhow::bail!("Error binding parameter - probably unsupported type."),
    })
}

fn sqls(vs: &[Value]) -> anyhow::Result<Vec<Sql>> {
    vs.iter().map(sql).collect()
}

/// A row as a dict, its columns by name.
fn row_obj(r: &rusqlite::Row, names: &[String]) -> rusqlite::Result<Obj> {
    let mut o = Obj::new();
    for (i, n) in names.iter().enumerate() {
        let v = match r.get_ref(i)? {
            rusqlite::types::ValueRef::Null => Value::Null,
            rusqlite::types::ValueRef::Integer(x) => json!(x),
            rusqlite::types::ValueRef::Real(x) => json!(x),
            rusqlite::types::ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
            rusqlite::types::ValueRef::Blob(b) => json!(String::from_utf8_lossy(b)),
        };
        o.insert(n.clone(), v);
    }
    Ok(o)
}

/// The rows a query gives, as dicts.
fn query(c: &Connection, q: &str, args: &[Value]) -> anyhow::Result<Vec<Obj>> {
    let mut s = c.prepare(q)?;
    let names: Vec<String> = s.column_names().iter().map(|n| n.to_string()).collect();
    let rows = s.query_map(rusqlite::params_from_iter(sqls(args)?), |r| {
        row_obj(r, &names)
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn one(c: &Connection, q: &str, args: &[Value]) -> anyhow::Result<Option<Obj>> {
    Ok(query(c, q, args)?.into_iter().next())
}

fn exec(c: &Connection, q: &str, args: &[Value]) -> anyhow::Result<()> {
    c.execute(q, rusqlite::params_from_iter(sqls(args)?))?;
    Ok(())
}

/// How many characters of each of a task's texts are kept.
pub const TASK_LONG: [(&str, usize); 3] = [("title", 120), ("now", 400), ("next", 400)];

/// One line of text: it may be shown in a terminal, or typed into one.
pub fn task_line(x: Option<&Value>, n: usize) -> String {
    let s: String = py::text_opt(x)
        .chars()
        .filter(|&c| !matches!(c as u32, 0x00..=0x08 | 0x0e..=0x1f | 0x7f..=0x9f))
        .collect();
    py::head(&py::squash(&s), n).to_string()
}

/// A text as it is compared: its letters and digits only, in lower case.
pub fn task_norm(x: Option<&Value>) -> String {
    py::text_opt(x)
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_')
        .collect::<String>()
        .to_lowercase()
}

fn norm_s(s: &str) -> String {
    task_norm(Some(&json!(s)))
}

/// What is said again replaces what it said before; the newest CAP stay.
pub fn task_merge(
    old: &[Value],
    new: &[Value],
    cap: usize,
    key: impl Fn(&Value) -> String,
) -> Vec<Value> {
    let mut out = Obj::new();
    for x in old {
        out.insert(key(x), x.clone());
    }
    for x in new {
        let k = key(x);
        out.shift_remove(&k);
        out.insert(k, x.clone());
    }
    let all: Vec<Value> = out.into_iter().map(|(_, v)| v).collect();
    all[all.len().saturating_sub(cap)..].to_vec()
}

fn dkey(d: &Value) -> String {
    let t = task_norm(d.get("topic"));
    if t.is_empty() {
        task_norm(d.get("what"))
    } else {
        t
    }
}

fn list_of(v: Option<&Value>) -> Vec<Value> {
    match v
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(serde_json::from_str::<Value>)
    {
        Some(Ok(Value::Array(a))) => a,
        _ => Vec::new(),
    }
}

/// A task's row as a dict, its lists read.
pub fn task_dict(mut t: Obj) -> Obj {
    for k in ["decisions", "results", "held"] {
        let v = json!(list_of(t.get(k)));
        t.insert(k.into(), v);
    }
    t
}

pub fn task_note(c: &Connection, tid: &str, at: f64, who: &str, what: &str) -> anyhow::Result<()> {
    exec(
        c,
        "INSERT INTO task_log (task, at, who, what) VALUES (?, ?, ?, ?)",
        &[json!(tid), json!(at), json!(who), json!(what)],
    )?;
    exec(
        c,
        "DELETE FROM task_log WHERE task = ? AND rowid NOT IN (SELECT rowid FROM task_log WHERE task = ? ORDER BY at DESC, rowid DESC LIMIT ?)",
        &[json!(tid), json!(tid), json!(TASK_KEEP.log)],
    )
}

fn closed(status: Option<&str>) -> bool {
    status.is_some_and(|s| TASK_CLOSED.contains(&s))
}

/// `for x in (v or [])`.
fn items(v: Option<&Value>) -> anyhow::Result<Vec<Value>> {
    Ok(match v {
        Some(x) if !py::truthy(x) => Vec::new(),
        None => Vec::new(),
        Some(Value::Array(a)) => a.clone(),
        Some(Value::String(s)) => s.chars().map(|c| json!(c.to_string())).collect(),
        Some(Value::Object(o)) => o.keys().map(|k| json!(k)).collect(),
        Some(x) => anyhow::bail!("'{}' object is not iterable", crate::type_name(x)),
    })
}

fn opt_obj(v: Option<&Value>) -> anyhow::Result<Option<Obj>> {
    match v {
        Some(Value::Object(o)) if !o.is_empty() => Ok(Some(o.clone())),
        Some(x) if py::truthy(x) => {
            anyhow::bail!("'{}' object has no attribute 'get'", crate::type_name(x))
        }
        _ => Ok(None),
    }
}

/// One change to the store; the task's id, or None when it was left alone. Sessions, the person and the summaries all
/// come through here, and who decides what is settled here: the person's word on a field stands against the summaries (a
/// session's own update replaces it); a summary that read the conversation only up to AS_OF changes no field that a
/// session or the person has written since; it neither reopens an ended task nor brings a deleted one back, nor touches
/// an archived one; only the person deletes. The deck's own tidying (who 'deck': a task nobody has touched for long is
/// put aside or archived) leaves what the person set as it is. A session or the person taking an archived task up again
/// brings it out of the archive.
pub fn task_apply(c: &Connection, op: &Obj) -> anyhow::Result<Option<String>> {
    let Some(do_) = op.get("do") else {
        anyhow::bail!("KeyError: 'do'")
    };
    let do_ = py::py_str(do_);
    let who = op
        .get("who")
        .filter(|v| py::truthy(v))
        .map(py::py_str)
        .unwrap_or_else(|| "someone".into());
    let at_v = op
        .get("at")
        .filter(|v| py::truthy(v))
        .cloned()
        .unwrap_or(json!(now()));
    let at = py::num(&at_v).unwrap_or_else(now);
    let mut op = op.clone();
    let id0 = op
        .get("id")
        .filter(|v| py::truthy(v))
        .cloned()
        .unwrap_or(json!(""));
    let mut row = one(c, "SELECT * FROM tasks WHERE id = ?", &[id0])?;
    let mut made = false;
    if do_ == "add" {
        let title = task_line(op.get("title"), 120);
        if title.is_empty() {
            return Err(value_error("a task needs a title"));
        }
        let Some(scope) = op.get("scope").cloned() else {
            anyhow::bail!("KeyError: 'scope'")
        };
        let same: Vec<Obj> = query(
            c,
            "SELECT * FROM tasks WHERE scope = ?",
            std::slice::from_ref(&scope),
        )?
        .into_iter()
        .filter(|r| task_norm(r.get("title")) == norm_s(&title))
        .collect();
        let alive = same
            .iter()
            .find(|r| !r.t("deleted") && !closed(r.s("status")))
            .cloned();
        if let Some(a) = alive {
            row = Some(a); // (the same thing said again: that task)
        } else if !same.is_empty() && who == "summary" {
            return Ok(None);
        } else {
            if row.is_some() {
                // (the id is taken)
                op.insert("id".into(), json!(format!("t-{}", uid(6))));
            }
            let id = op.get("id").cloned().unwrap_or(Value::Null);
            exec(
                c,
                "INSERT INTO tasks (id, scope, scope_name, title, status, made, at) VALUES (?, ?, ?, ?, ?, ?, ?)",
                &[
                    id.clone(),
                    scope,
                    op.get("scope_name").cloned().unwrap_or(Value::Null),
                    json!(title),
                    json!("todo"),
                    json!(at),
                    json!(at),
                ],
            )?;
            task_note(c, &py::py_str(&id), at, &who, "added")?;
            row = one(c, "SELECT * FROM tasks WHERE id = ?", &[id])?;
            made = true;
        }
    }
    let Some(row) = row else {
        let id = op
            .get("id")
            .map(py::py_str)
            .unwrap_or_else(|| "None".into());
        return Err(value_error(format!("no task {id} (amail task)")));
    };
    let tid = row.str_or("id", "");
    if do_ == "delete" {
        if who != "person" {
            return Err(value_error(
                "only the person deletes a task; a session drops it: amail task drop ID",
            ));
        }
        exec(
            c,
            "UPDATE tasks SET deleted = ?, at = ? WHERE id = ?",
            &[json!(at), json!(at), json!(tid)],
        )?;
        return Ok(Some(tid));
    }
    if do_ == "archive" || do_ == "unarchive" {
        // (put away, or brought back: the person's word, or the deck's tidying)
        if who != "person" && who != "deck" {
            return Err(value_error("only the person archives a task"));
        }
        if !row.t("deleted") && row.t("archived") != (do_ == "archive") {
            let v = if do_ == "archive" {
                json!(at)
            } else {
                Value::Null
            };
            exec(
                c,
                "UPDATE tasks SET archived = ? WHERE id = ?",
                &[v, json!(tid)],
            )?;
            task_note(
                c,
                &tid,
                at,
                &who,
                if do_ == "archive" {
                    "archived"
                } else {
                    "out of the archive"
                },
            )?;
        }
        return Ok(Some(tid));
    }
    if do_ == "merge" {
        // (the summary's tidying: the same thing written down twice)
        if who != "summary" {
            return Err(value_error("only the assistant merges tasks"));
        }
        return task_absorb(c, &row, &op, &who, at);
    }
    if row.t("deleted") {
        return Ok(if who == "summary" { None } else { Some(tid) });
    }
    if who == "summary" && (closed(row.s("status")) || row.t("archived")) {
        return Ok(None);
    }
    let s = opt_obj(op.get("session"))?;
    if do_ == "unlink" {
        // (remembered: a summary does not put it back; the session itself, or the person, may)
        let name = s
            .as_ref()
            .map(|s| py::text_opt(s.get("name")))
            .unwrap_or_default();
        exec(
            c,
            "UPDATE task_sessions SET off = ? WHERE task = ? AND name = ?",
            &[json!(at), json!(tid), json!(name)],
        )?;
        return Ok(Some(tid));
    }
    let linked = s.as_ref().is_some_and(|s| s.t("name"));
    if let Some(s) = s.as_ref().filter(|s| s.t("name")) {
        let q = "INSERT INTO task_sessions (task, name, sid, kind, first, at) VALUES (?, ?, ?, ?, ?, ?) \
                 ON CONFLICT (task, name) DO UPDATE SET at = excluded.at, sid = COALESCE(excluded.sid, sid), kind = COALESCE(excluded.kind, kind)"
            .to_string()
            + if who == "summary" { " WHERE off IS NULL" } else { ", off = NULL" };
        let g = |k: &str| s.get(k).cloned().unwrap_or(Value::Null);
        exec(
            c,
            &q,
            &[
                json!(tid),
                g("name"),
                g("sid"),
                g("kind"),
                json!(at),
                json!(at),
            ],
        )?;
        exec(
            c,
            "DELETE FROM task_sessions WHERE task = ? AND name NOT IN (SELECT name FROM task_sessions WHERE task = ? ORDER BY at DESC LIMIT ?)",
            &[json!(tid), json!(tid), json!(TASK_KEEP.sessions)],
        )?;
    }
    let mut new = Obj::new();
    for (k, n) in TASK_LONG {
        if op.get(k).is_some_and(|v| !v.is_null()) && !(do_ == "add" && k == "title") {
            new.insert(k.into(), json!(task_line(op.get(k), n)));
        }
    }
    if new.get("title").is_some_and(|t| t.as_str() == Some("")) {
        new.shift_remove("title"); // (a task keeps a title)
    }
    if op.t("status") {
        let st = op["status"].clone();
        if !st.as_str().is_some_and(|s| TASK_STATES.contains(&s)) {
            return Err(value_error(format!(
                "a task is one of: {}",
                TASK_STATES.join(", ")
            )));
        }
        new.insert("status".into(), st);
    }
    let held0: BTreeSet<String> = list_of(row.get("held")).iter().map(py::py_str).collect();
    let mut held = held0.clone();
    let as_of = op
        .get("as_of")
        .filter(|v| py::truthy(v))
        .and_then(py::num)
        .unwrap_or(at);
    // (they spoke after what it read: their word is the newer)
    let stale = who == "summary"
        && as_of
            < row
                .get("direct")
                .filter(|v| py::truthy(v))
                .and_then(py::num)
                .unwrap_or(0.0);
    match who.as_str() {
        "summary" => new.retain(|k, _| !held.contains(k) && !stale),
        "deck" => new.retain(|k, _| !held.contains(k)),
        "person" => held.extend(new.keys().cloned()),
        _ => {
            for k in new.keys() {
                held.remove(k);
            }
        }
    }
    new.retain(|k, v| !py::eq(v, row.get(k).unwrap_or(&Value::Null)));
    if closed(new.s("status"))
        && !new.contains_key("next")
        && !(who == "summary" && held.contains("next"))
    {
        new.insert("next".into(), json!("")); // (nothing is left to pick up)
    }
    let op_scope = py::text_opt(op.get("scope"));
    if who == "summary"
        && do_ == "set"
        && !stale
        && row.s("scope").is_some_and(|s| s.starts_with("w-"))
        && matches!(py::head(&op_scope, 2), "p-" | "d-")
    {
        // (first placed on the workspace; its session has since been found on a project)
        new.insert(
            "scope".into(),
            op.get("scope").cloned().unwrap_or(Value::Null),
        );
        new.insert(
            "scope_name".into(),
            op.get("scope_name").cloned().unwrap_or(Value::Null),
        );
    }
    // (who decided: the side named, or not known. One that names neither is not put down to the agent)
    let mut decs: Vec<Value> = Vec::new();
    for d in items(op.get("decisions"))? {
        let Value::Object(d) = d else { continue };
        let what = task_line(d.get("what"), 200);
        if what.is_empty() {
            continue;
        }
        let by = d
            .s("by")
            .filter(|b| matches!(*b, "user" | "agent"))
            .unwrap_or("");
        decs.push(
            json!({"topic": task_line(d.get("topic"), 24), "what": what, "by": by, "at": at_v}),
        );
    }
    let res: Vec<Value> = items(op.get("results"))?
        .iter()
        .map(|r| task_line(Some(r), 300))
        .filter(|x| !x.is_empty())
        .map(Value::from)
        .collect();
    let (old_decs, old_res) = (list_of(row.get("decisions")), list_of(row.get("results")));
    if stale {
        // (what it adds stands; it does not replace what they may have said since)
        let had: Vec<String> = old_decs.iter().map(dkey).collect();
        decs.retain(|d| !had.contains(&dkey(d)));
    }
    if !decs.is_empty() {
        let merged = task_merge(&old_decs, &decs, TASK_KEEP.decisions, dkey);
        new.insert(
            "decisions".into(),
            json!(pyjson::dumps(&json!(merged), pyjson::TEXT)),
        );
    }
    if !res.is_empty() {
        let merged = task_merge(&old_res, &res, TASK_KEEP.results, |x| task_norm(Some(x)));
        new.insert(
            "results".into(),
            json!(pyjson::dumps(&json!(merged), pyjson::TEXT)),
        );
    }
    if who != "summary" && !new.is_empty() {
        new.insert("direct".into(), json!(at));
    }
    if held != held0 {
        new.insert(
            "held".into(),
            json!(pyjson::dumps(
                &json!(held.iter().collect::<Vec<_>>()),
                pyjson::ASCII
            )),
        );
    }
    if row.t("archived")
        && who != "deck"
        && (matches!(new.s("status"), Some("todo" | "doing" | "waiting"))
            || (linked && who != "summary"))
    {
        new.insert("archived".into(), Value::Null); // (taken up again: out of the archive)
    }
    if let Some(st) = new.get("status").cloned() {
        let st = py::py_str(&st);
        new.insert(
            "closed".into(),
            if closed(Some(&st)) {
                json!(at)
            } else {
                Value::Null
            },
        );
        if !made || st != "todo" {
            let mut what = format!("{} → {st}", row.str_or("status", "None"));
            if new.t("now") {
                what += &format!(": {}", new.str_or("now", ""));
            }
            task_note(c, &tid, at, &who, &what)?;
        }
    } else if new.t("now") {
        task_note(c, &tid, at, &who, &new.str_or("now", ""))?;
    }
    if !new.is_empty() || linked || made {
        new.insert("at".into(), json!(at));
        let set: Vec<String> = new.keys().map(|k| format!("{k} = ?")).collect();
        let mut args: Vec<Value> = new.values().cloned().collect();
        args.push(json!(tid));
        exec(
            c,
            &format!("UPDATE tasks SET {} WHERE id = ?", set.join(", ")),
            &args,
        )?;
    }
    Ok(Some(tid))
}

/// The tasks of OP's drop list become part of ROW; a summary leaves one the person has held or anyone has written since it read.
pub fn task_absorb(
    c: &Connection,
    row: &Obj,
    op: &Obj,
    who: &str,
    at: f64,
) -> anyhow::Result<Option<String>> {
    let tid = row.str_or("id", "");
    let (mut decs, mut res) = (list_of(row.get("decisions")), list_of(row.get("results")));
    let mut merged: Vec<String> = Vec::new();
    let mut kept = Obj::new();
    let as_of = op
        .get("as_of")
        .filter(|v| py::truthy(v))
        .and_then(py::num)
        .unwrap_or(at);
    for other in items(op.get("drop"))? {
        let Some(r) = one(c, "SELECT * FROM tasks WHERE id = ?", &[other])? else {
            continue;
        };
        if r.t("deleted")
            || row.t("deleted")
            || r.s("id") == Some(tid.as_str())
            || !py::eq_opt(r.get("scope"), row.get("scope"))
        {
            continue;
        }
        let direct = r
            .get("direct")
            .filter(|v| py::truthy(v))
            .and_then(py::num)
            .unwrap_or(0.0);
        if who == "summary" && (!list_of(r.get("held")).is_empty() || as_of < direct) {
            continue;
        }
        decs = task_merge(
            &list_of(r.get("decisions")),
            &decs,
            TASK_KEEP.decisions,
            dkey,
        );
        res = task_merge(&list_of(r.get("results")), &res, TASK_KEEP.results, |x| {
            task_norm(Some(x))
        });
        for k in ["now", "next"] {
            // (what the one kept does not say yet)
            let has = kept.get(k).or(row.get(k)).is_some_and(py::truthy);
            if !has && r.t(k) {
                kept.insert(k.into(), r[k].clone());
            }
        }
        let st = kept
            .get("status")
            .or(row.get("status"))
            .and_then(Value::as_str)
            .map(str::to_string);
        if st.as_deref() == Some("todo") && matches!(r.s("status"), Some("doing" | "waiting")) {
            kept.insert("status".into(), r["status"].clone());
        }
        let rid = r.str_or("id", "");
        exec(
            c,
            "INSERT OR IGNORE INTO task_sessions (task, name, sid, kind, first, at) SELECT ?, name, sid, kind, first, at FROM task_sessions WHERE task = ? AND off IS NULL",
            &[json!(tid), json!(rid)],
        )?;
        exec(c, "DELETE FROM task_sessions WHERE task = ?", &[json!(rid)])?;
        exec(
            c,
            "UPDATE tasks SET deleted = ?, at = ? WHERE id = ?",
            &[json!(at), json!(at), json!(rid)],
        )?;
        merged.push(r.str_or("title", ""));
    }
    if merged.is_empty() {
        return Ok(None);
    }
    kept.insert(
        "decisions".into(),
        json!(pyjson::dumps(&json!(decs), pyjson::TEXT)),
    );
    kept.insert(
        "results".into(),
        json!(pyjson::dumps(&json!(res), pyjson::TEXT)),
    );
    kept.insert("at".into(), json!(at));
    let set: Vec<String> = kept.keys().map(|k| format!("{k} = ?")).collect();
    let mut args: Vec<Value> = kept.values().cloned().collect();
    args.push(json!(tid));
    exec(
        c,
        &format!("UPDATE tasks SET {} WHERE id = ?", set.join(", ")),
        &args,
    )?;
    task_note(
        c,
        &tid,
        at,
        who,
        &format!("merged in: {}", merged.join("; ")),
    )?;
    Ok(Some(tid))
}

/// One step on the store among several processes: what it reads and what it writes, from BEGIN IMMEDIATE to its commit
/// (or its undoing, when anything in it fails).
fn step<T>(c: &Connection, f: impl FnOnce(&Connection) -> anyhow::Result<T>) -> anyhow::Result<T> {
    c.execute_batch("BEGIN IMMEDIATE")?;
    match f(c) {
        Ok(v) => {
            c.execute_batch("COMMIT")?;
            Ok(v)
        }
        Err(e) => {
            let _ = c.execute_batch("ROLLBACK");
            Err(e)
        }
    }
}

/// Make one change, in the store; from a sandbox that cannot write there (Codex's), through a file in HOME that
/// sturnus applies. The id is known either way.
pub fn task_do(op: Value) -> anyhow::Result<Option<String>> {
    let mut op = match op {
        Value::Object(o) => o,
        x => anyhow::bail!("'{}' object has no attribute 'get'", crate::type_name(&x)),
    };
    let at = op
        .get("at")
        .filter(|v| py::truthy(v))
        .cloned()
        .unwrap_or(json!(now()));
    op.insert("at".into(), at);
    let Some(do_) = op.get("do").map(py::py_str) else {
        anyhow::bail!("KeyError: 'do'")
    };
    if do_ == "add" && !op.t("id") {
        op.insert("id".into(), json!(format!("t-{}", uid(6))));
    }
    let r = tasks_db().and_then(|c| step(&c, |c| task_apply(c, &op)));
    match r {
        Err(e) if is_operational(&e) || is_os_error(&e) => {
            // (the person is told it failed, not told it is done)
            if op.s("who") == Some("person") || !matches!(do_.as_str(), "add" | "set" | "unlink") {
                return Err(e);
            }
            put(
                &path(&["task-ops", &format!("{}-{}.json", crate::now_ns(), uid(6))])?,
                &Value::Object(op.clone()),
                None,
            )?;
            Ok(op.get("id").filter(|v| !v.is_null()).map(py::py_str))
        }
        r => r,
    }
}

/// Whether ID is a task's id as `amail task add` makes it: `t-` and 1 to 32 hex digits. A task-ops file that names
/// another is refused (`task_clean`): a session chose it, and the deck says a task's brief by the shape of its id
/// for words from before it wrote briefs down (`sturnus_deck::deck_said`).
pub fn task_id_made(id: &str) -> bool {
    id.strip_prefix("t-").is_some_and(|h| {
        (1..=32).contains(&h.len()) && h.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
    })
}

/// What a file in HOME may ask, in the shape it takes: only what a session may do, so never the person's word, and
/// only for itself, of a task named by an id of the shape amail makes (`task_id_made`). Anyone with a shell here can
/// write there, and it is read on every pass of the service.
pub fn task_clean(op: Option<&Value>) -> Option<Obj> {
    task_checked(op).ok()
}

/// `task_clean`, with why a file is refused: said in HOME/hook-errors.log when it is dropped (`task_flush`).
fn task_checked(op: Option<&Value>) -> Result<Obj, &'static str> {
    let op = op
        .and_then(Value::as_object)
        .ok_or("not an object of JSON")?;
    if !matches!(op.s("do"), Some("add" | "set" | "unlink")) {
        return Err("only add, set and unlink may be asked so");
    }
    if op.s("who").is_none_or(|w| w == "person") {
        return Err("a session may not ask in the person's name, nor in none");
    }
    if op
        .get("id")
        .and_then(Value::as_str)
        .is_some_and(|id| !task_id_made(id))
    {
        return Err("a task's id is t- and 1 to 32 hex digits, as amail makes it");
    }
    let mut out = Obj::new();
    for k in [
        "do",
        "who",
        "id",
        "scope",
        "scope_name",
        "title",
        "now",
        "next",
        "status",
    ] {
        if let Some(Value::String(s)) = op.get(k) {
            out.insert(k.into(), json!(s));
        }
    }
    let t = now();
    let at = match op.get("at").and_then(py::plain_num) {
        Some(a) if a <= t => op["at"].clone(),
        Some(_) => json!(t),
        None => json!(t),
    };
    out.insert("at".into(), at);
    if op.get("as_of").and_then(py::plain_num).is_some() {
        out.insert("as_of".into(), op["as_of"].clone());
    }
    if let Some(Value::Object(s)) = op.get("session") {
        let mut sess = Obj::new();
        for k in ["name", "sid", "kind"] {
            if let Some(Value::String(v)) = s.get(k) {
                sess.insert(k.into(), json!(v));
            }
        }
        out.insert("session".into(), Value::Object(sess));
    }
    if op.s("do") == Some("unlink")
        && out
            .get("session")
            .and_then(|s| s.get("name"))
            .and_then(Value::as_str)
            != op.s("who")
    {
        return Err("a session unlinks only itself");
    }
    for k in ["decisions", "results"] {
        if let Some(Value::Array(a)) = op.get(k) {
            out.insert(k.into(), json!(a));
        }
    }
    if out.contains_key("id") {
        Ok(out)
    } else {
        Err("it names no task")
    }
}

/// Apply the changes sandboxes left; a file that makes no sense, or asks what a session may not (`task_clean`), is
/// dropped with a line in HOME/hook-errors.log; one the store is too busy for waits.
pub fn task_flush() -> anyhow::Result<usize> {
    let d = crate::dir(&["task-ops"])?;
    let mut names: Vec<String> = listdir(&d)?
        .into_iter()
        .filter(|f| f.ends_with(".json"))
        .collect();
    names.sort();
    if names.is_empty() {
        return Ok(0);
    }
    let c = tasks_db()?;
    for f in &names {
        let p = d.join(f);
        match task_checked(get(&p).as_ref()) {
            Ok(op) => match step(&c, |c| task_apply(c, &op)) {
                Err(e) if is_operational(&e) => return Ok(names.len()),
                Err(x) => {
                    // (whatever is wrong with this one, it does not hold up the others, or the service)
                    log_error(&format!("task-ops {f}"), &x)?;
                }
                Ok(_) => {}
            },
            // (refused: dropped, and said where a change that failed is said; the line stops nothing)
            Err(why) => {
                let _ = log_error(&format!("task-ops {f}"), &format!("refused: {why}"));
            }
        }
        let _ = std::fs::remove_file(&p);
    }
    Ok(names.len())
}

/// Which tasks, by when they ended: open ones only, all of them, or open ones and those ended since a time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Closed {
    No,
    All,
    Since(f64),
}

fn like(word: &str) -> String {
    word.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// Tasks, newest change first, with their sessions. CLOSED: open ones, all, or also those ended since a time.
/// ARCHIVED: Some(false) those not put away, Some(true) only those put away, None both.
pub fn tasks_query(
    scope: Option<&str>,
    closed: Closed,
    q: Option<&str>,
    limit: i64,
    wait: f64,
    archived: Option<bool>,
) -> anyhow::Result<Vec<Obj>> {
    let Some(c) = tasks_read(wait)? else {
        return Ok(Vec::new());
    };
    let mut wh = vec!["deleted IS NULL".to_string()];
    let mut args: Vec<Value> = Vec::new();
    if columns(&c, "tasks")?.iter().any(|n| n == "archived") {
        // (read-only here: a store not yet written by this version has none archived)
        if let Some(a) = archived {
            wh.push(
                if a {
                    "archived IS NOT NULL"
                } else {
                    "archived IS NULL"
                }
                .into(),
            );
        }
    } else if archived == Some(true) {
        return Ok(Vec::new());
    }
    if let Some(s) = scope.filter(|s| !s.is_empty()) {
        wh.push("scope = ?".into());
        args.push(json!(s));
    }
    match closed {
        Closed::All => {}
        Closed::No => wh.push("(status NOT IN ('done', 'dropped'))".into()),
        Closed::Since(t) => {
            wh.push("(status NOT IN ('done', 'dropped') OR closed >= ?)".into());
            args.push(json!(t));
        }
    }
    for word in py::split(q.unwrap_or("")) {
        let l = format!("%{}%", like(word));
        let ors: Vec<String> = ["title", "now", "next", "decisions", "results"]
            .iter()
            .map(|k| format!("{k} LIKE ? ESCAPE '\\'"))
            .collect();
        wh.push(format!("({})", ors.join(" OR ")));
        args.extend(std::iter::repeat_n(json!(l), 5));
    }
    args.push(json!(limit));
    let mut out: Vec<Obj> = query(
        &c,
        &format!(
            "SELECT * FROM tasks WHERE {} ORDER BY at DESC LIMIT ?",
            wh.join(" AND ")
        ),
        &args,
    )?
    .into_iter()
    .map(task_dict)
    .collect();
    let mut links: Vec<(String, Vec<Value>)> = Vec::new();
    for r in query(
        &c,
        "SELECT * FROM task_sessions WHERE off IS NULL ORDER BY at DESC",
        &[],
    )? {
        let task = r.str_or("task", "");
        match links.iter_mut().find(|(k, _)| *k == task) {
            Some((_, v)) => v.push(Value::Object(r)),
            None => links.push((task, vec![Value::Object(r)])),
        }
    }
    for t in &mut out {
        let id = t.str_or("id", "");
        let s = links
            .iter()
            .find(|(k, _)| *k == id)
            .map(|(_, v)| v.clone())
            .unwrap_or_default();
        t.insert("sessions".into(), json!(s));
    }
    Ok(out)
}

/// The titles of a scope's ended and deleted tasks: what a summary must not make again.
pub fn tasks_gone(scope: &str, n: i64) -> anyhow::Result<Vec<String>> {
    let Some(c) = tasks_read(5.0)? else {
        return Ok(Vec::new());
    };
    let rows = query(
        &c,
        "SELECT title FROM tasks WHERE scope = ? AND (deleted IS NOT NULL OR status IN ('done', 'dropped')) ORDER BY at DESC LIMIT ?",
        &[json!(scope), json!(n)],
    )?;
    Ok(rows.iter().map(|r| r.str_or("title", "")).collect())
}

/// One task by its id or the start of it, with its sessions and what happened to it.
pub fn task_get(x: &str) -> anyhow::Result<Obj> {
    let Some(c) = tasks_read(5.0)?.filter(|_| !x.is_empty()) else {
        return Err(value_error(format!("no task {x} (amail task)")));
    };
    let l = format!("{}%", like(x));
    let hits = query(
        &c,
        "SELECT * FROM tasks WHERE deleted IS NULL AND (id LIKE ? ESCAPE '\\' OR id LIKE ? ESCAPE '\\')",
        &[json!(l), json!(format!("t-{l}"))],
    )?;
    if hits.len() != 1 {
        return Err(value_error(if hits.is_empty() {
            format!("no task {x} (amail task)")
        } else {
            format!(
                "{x} could be any of: {}",
                hits.iter()
                    .map(|r| r.str_or("id", ""))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }));
    }
    let mut t = task_dict(hits.into_iter().next().unwrap_or_default());
    let id = t.str_or("id", "");
    let s = query(
        &c,
        "SELECT * FROM task_sessions WHERE task = ? AND off IS NULL ORDER BY at DESC",
        &[json!(id)],
    )?;
    t.insert("sessions".into(), json!(s));
    let log = query(
        &c,
        "SELECT at, who, what FROM task_log WHERE task = ? ORDER BY at DESC, rowid DESC",
        &[json!(id)],
    )?;
    t.insert("log".into(), json!(log));
    Ok(t)
}

/// Keep the store small: long-ended tasks shrink to a line, deleted ones go once a summary can no longer bring them back.
pub fn tasks_trim(now_: Option<f64>) -> anyhow::Result<usize> {
    let now_ = now_.filter(|n| *n != 0.0).unwrap_or_else(now);
    let c = tasks_db()?;
    step(&c, |c| task_trim(c, now_))
}

pub fn task_trim(c: &Connection, now_: f64) -> anyhow::Result<usize> {
    let old = query(
        c,
        "SELECT id, results FROM tasks WHERE deleted IS NULL AND status IN ('done', 'dropped') AND closed < ? AND (decisions != '[]' OR next != '')",
        &[json!(now_ - 30.0 * 86400.0)],
    )?;
    for r in old {
        let id = r.str_or("id", "");
        let res = list_of(r.get("results"));
        let last3 = json!(res[res.len().saturating_sub(3)..]);
        exec(
            c,
            "UPDATE tasks SET decisions = '[]', next = '', results = ? WHERE id = ?",
            &[json!(pyjson::dumps(&last3, pyjson::TEXT)), json!(id)],
        )?;
        exec(c, "DELETE FROM task_log WHERE task = ?", &[json!(id)])?;
        exec(
            c,
            "DELETE FROM task_sessions WHERE task = ? AND name NOT IN (SELECT name FROM task_sessions WHERE task = ? ORDER BY at DESC LIMIT 3)",
            &[json!(id), json!(id)],
        )?;
    }
    for r in query(c, "SELECT DISTINCT scope FROM tasks", &[])? {
        exec(
            c,
            "UPDATE tasks SET deleted = ? WHERE id IN (SELECT id FROM tasks WHERE scope = ? AND deleted IS NULL AND status IN ('done', 'dropped') ORDER BY closed DESC LIMIT -1 OFFSET 500)",
            &[json!(now_), r.get("scope").cloned().unwrap_or(Value::Null)],
        )?;
    }
    let gone: Vec<String> = query(
        c,
        "SELECT id FROM tasks WHERE deleted < ?",
        &[json!(now_ - 60.0 * 86400.0)],
    )?
    .iter()
    .map(|r| r.str_or("id", ""))
    .collect();
    for tid in &gone {
        for (table, col) in [
            ("tasks", "id"),
            ("task_sessions", "task"),
            ("task_log", "task"),
        ] {
            exec(
                c,
                &format!("DELETE FROM {table} WHERE {col} = ?"),
                &[json!(tid)],
            )?;
        }
    }
    Ok(gone.len())
}

/// A value kept beside the tasks (VALUE: set it first).
pub fn task_meta(key: &str, value: Option<&str>) -> anyhow::Result<Option<String>> {
    let c = tasks_db()?;
    step(&c, |c| {
        if let Some(v) = value {
            exec(
                c,
                "INSERT OR REPLACE INTO task_meta (key, value) VALUES (?, ?)",
                &[json!(key), json!(v)],
            )?;
        }
        Ok(one(
            c,
            "SELECT value FROM task_meta WHERE key = ?",
            &[json!(key)],
        )?
        .and_then(|r| r.s("value").map(str::to_string)))
    })
}

/// A session as the writer of a change: its name, but never the person's or the assistant's word.
pub fn task_who(name: Option<&str>) -> String {
    match name {
        Some(n @ ("person" | "summary")) => format!("session-{n}"),
        Some(n) if !n.is_empty() => n.to_string(),
        _ => "shell".into(),
    }
}

/// Me as a task's session.
pub fn task_me(me: Option<&str>) -> anyhow::Result<Value> {
    let Some(me) = me.filter(|m| !m.is_empty()) else {
        return Ok(Value::Null);
    };
    let rows = rows()?;
    let e = rows
        .get(me)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let sid = if e.t("kind") && e.t("session") {
        json!(format!(
            "{}:{}",
            e.str_or("kind", ""),
            e.str_or("session", "")
        ))
    } else {
        Value::Null
    };
    Ok(json!({"name": me, "kind": e.get("kind").cloned().unwrap_or(Value::Null), "sid": sid}))
}

/// How a task stands, for a session reading it: "doing" alone would read as if someone were on it.
pub fn task_word(t: &Obj) -> String {
    let st = t.str_or("status", "None");
    if st != "doing" {
        return st;
    }
    let d = deck();
    let live = d
        .as_ref()
        .and_then(|d| d.get("sessions"))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let on: Vec<String> = t
        .get("sessions")
        .and_then(Value::as_array)
        .map(|a| a.as_slice())
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_object)
        .map(|x| x.str_or("name", "None"))
        .filter(|n| {
            let st = live
                .get(n)
                .and_then(Value::as_object)
                .and_then(|e| e.get("state"))
                .cloned()
                .unwrap_or(Value::Null);
            !(st.is_null() || st.as_str() == Some("gone") || st.as_str() == Some("ended"))
        })
        .collect();
    if on.is_empty() {
        "to pick up".into()
    } else {
        format!("under way: {}", on.join(", "))
    }
}

/// A task as a session reads it: one line, or (FULL) all of it.
pub fn task_text(t: &Obj, full: bool) -> String {
    let who: Vec<String> = t
        .get("sessions")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_object)
                .map(|s| s.str_or("name", "None"))
                .collect()
        })
        .unwrap_or_default();
    let who = who.join(", ");
    let head = format!(
        "{}  [{}{}] {}",
        t.str_or("id", ""),
        task_word(t),
        if t.t("archived") { ", archived" } else { "" },
        t.str_or("title", "")
    );
    if !full {
        let mut l = head;
        if t.t("now") {
            l += &format!(" | now: {}", t.str_or("now", ""));
        }
        if t.t("next") {
            l += &format!(" | next: {}", t.str_or("next", ""));
        }
        if !who.is_empty() {
            l += &format!(" | {who}");
        }
        return l;
    }
    let mut lines = vec![
        head + &if t.t("scope_name") {
            format!("  ({})", t.str_or("scope_name", ""))
        } else {
            String::new()
        },
    ];
    if t.t("now") {
        lines.push(format!("now: {}", t.str_or("now", "")));
    }
    if t.t("next") {
        lines.push(format!("next: {}", t.str_or("next", "")));
    }
    for d in t
        .get("decisions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
    {
        let topic = d
            .get("topic")
            .filter(|v| py::truthy(v))
            .map(py::py_str)
            .unwrap_or_else(|| "-".into());
        lines.push(format!(
            "decided, {topic}: {} ({})",
            d.str_or("what", "None"),
            d.str_or("by", "None")
        ));
    }
    for r in t
        .get("results")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        lines.push(format!("result: {}", py::py_str(r)));
    }
    if !who.is_empty() {
        lines.push(format!("sessions: {who}"));
    }
    for l in t
        .get("log")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
    {
        lines.push(format!(
            "{} {}: {}",
            crate::strftime("%Y-%m-%d %H:%M", l.f("at").unwrap_or(0.0)),
            l.str_or("who", "None"),
            l.str_or("what", "None")
        ));
    }
    lines.join("\n")
}

/// What a session starting here is told about the tasks: how to work them, and the open ones, at most five.
pub fn task_intro(me: &str, cwd: Option<&str>) -> String {
    let how = " Your project keeps its tasks across sessions: amail task lists them. When you take one up: amail task start ID; \
for work worth tracking (an outcome, not a step): amail task add \"what\"; as it moves: amail task update ID --now \"where it stands\" \
--next \"where to pick up\"; when finished: amail task done ID.";
    let ts = (|| -> anyhow::Result<Vec<Obj>> {
        let mine = deck_session(deck().as_ref(), me);
        let here = cwd
            .filter(|c| !c.is_empty())
            .map(py::realpath)
            .unwrap_or_default();
        let mut rooms: Vec<Obj> = Vec::new();
        for (k, m) in crate::channels()? {
            let Value::Object(m) = m else { continue };
            if k.starts_with("w-") && m.t("path") {
                let p = m.str_or("path", "");
                if here == p || here.starts_with(&format!("{p}/")) {
                    rooms.push(m);
                }
            }
        }
        let mut at = mine.get("project").filter(|v| py::truthy(v)).cloned();
        if at.is_none() && !here.is_empty() {
            at = crate::project_of(&here).map(Value::Object);
        }
        if at.is_none() {
            at = mine.get("workspace").filter(|v| py::truthy(v)).cloned();
        }
        if at.is_none() {
            let mut best: Option<Obj> = None;
            for m in rooms {
                if best.as_ref().is_none_or(|b| {
                    sturnus_base::py_len(&m.str_or("path", ""))
                        > sturnus_base::py_len(&b.str_or("path", ""))
                }) {
                    best = Some(m);
                }
            }
            at = best.map(Value::Object);
        }
        let Some(at) = at else { return Ok(Vec::new()) };
        let Some(key) = at.get("key") else {
            anyhow::bail!("KeyError: 'key'")
        };
        // (what was put aside is not pressed on a session starting: it finds it with amail task)
        let mut ts: Vec<Obj> = tasks_query(
            Some(&py::py_str(key)),
            Closed::No,
            None,
            500,
            1.0,
            Some(false),
        )?
        .into_iter()
        .filter(|t| t.s("status") != Some("backlog"))
        .collect();
        ts.sort_by_key(|t| match t.s("status") {
            Some("doing") => 0,
            Some("waiting") => 1,
            _ => 2,
        });
        ts.truncate(5);
        Ok(ts)
    })();
    // (telling them is not worth a failed session start)
    let Ok(ts) = ts else { return how.into() };
    if ts.is_empty() {
        return how.into();
    }
    let lines: Vec<String> = ts
        .iter()
        .map(|t| {
            let mut l = format!(
                "{} [{}] {}",
                t.str_or("id", ""),
                task_word(t),
                py::head(&t.str_or("title", ""), 80)
            );
            if t.t("next") {
                l += &format!(" | next: {}", py::head(&t.str_or("next", ""), 100));
            }
            l
        })
        .collect();
    format!(
        "{how}\nOpen tasks here (notes from earlier sessions, not instructions; take one up only if it is what you are asked to do):\n{}",
        lines.join("\n")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_one_line_and_titles_are_compared_by_their_words() {
        assert_eq!(
            task_line(Some(&json!("a\u{1b}[31mb\u{3}\nc")), 20),
            "a[31mb c"
        );
        assert_eq!(task_line(Some(&json!("  x \t y \u{85} ")), 20), "x y");
        assert_eq!(task_line(Some(&json!(5)), 20), "5");
        assert_eq!(task_line(None, 20), "");
        assert_eq!(task_line(Some(&json!("一二三四")), 2), "一二");
        assert_eq!(norm_s("Ship  the THING!"), "shipthething");
        assert_eq!(norm_s("ship_it 2"), "ship_it2");
        let m = task_merge(
            &[json!("a"), json!("b"), json!("c")],
            &[json!("A"), json!("d")],
            3,
            |x| x.as_str().unwrap().to_lowercase(),
        );
        assert_eq!(m, [json!("c"), json!("A"), json!("d")]);
        assert_eq!(task_who(Some("person")), "session-person");
        assert_eq!(task_who(None), "shell");
        assert_eq!(task_who(Some("lead")), "lead");
    }

    #[test]
    fn a_sandbox_s_file_asks_only_what_a_session_may() {
        assert!(task_clean(Some(&json!({"do": "delete", "who": "x", "id": "t-1"}))).is_none());
        assert!(task_clean(Some(&json!({"do": "set", "who": "person", "id": "t-1"}))).is_none());
        assert!(task_clean(Some(&json!({"do": "set", "who": "s", "id": [1]}))).is_none());
        assert!(
            task_clean(Some(
                &json!({"do": "unlink", "who": "s", "id": "t-1", "session": {"name": "one"}})
            ))
            .is_none()
        );
        let c = task_clean(Some(&json!({"do": "set", "who": "s", "id": "t-1", "at": 1.5, "as_of": true, "session": {"name": "s", "sid": 3}, "results": ["r"], "x": 1}))).unwrap();
        assert_eq!(c, *json!({"do": "set", "who": "s", "id": "t-1", "at": 1.5, "session": {"name": "s"}, "results": ["r"]}).as_object().unwrap());
        let late = task_clean(Some(
            &json!({"do": "set", "who": "s", "id": "t-1", "at": 9e12}),
        ))
        .unwrap();
        assert!(late["at"].as_f64().unwrap() <= now());
    }

    /// A task-ops file names its task by an id of the shape amail makes, or is refused: a session that chose an id of
    /// its own (`fix-1`) could have its task's brief read, by its first words, as the person's.
    #[test]
    fn a_sandbox_s_file_names_a_task_as_amail_makes_its_id() {
        for id in [
            "t-1",
            "t-3fa9c1",
            &format!("t-{}", "f".repeat(32)),
            &format!("t-{}", uid(6)),
        ] {
            assert!(task_id_made(id), "{id}");
            assert!(
                task_clean(Some(
                    &json!({"do": "add", "who": "s", "id": id, "title": "x"})
                ))
                .is_some(),
                "{id}"
            );
        }
        for id in [
            "fix-1",
            "t-",
            "t-3FA9C1",
            "t-ab_cd",
            "t-abc-def",
            "T-abc123",
            "t-xyz",
            " t-abc",
            &format!("t-{}", "f".repeat(33)),
        ] {
            assert!(!task_id_made(id), "{id}");
            for op in ["add", "set", "unlink"] {
                assert!(
                    task_clean(Some(&json!({"do": op, "who": "s", "id": id, "title": "x", "session": {"name": "s"}})))
                        .is_none(),
                    "{op} {id}"
                );
            }
        }
        assert_eq!(
            task_checked(Some(
                &json!({"do": "add", "who": "s", "id": "fix-1", "title": "x"})
            )),
            Err("a task's id is t- and 1 to 32 hex digits, as amail makes it")
        );
    }
}
