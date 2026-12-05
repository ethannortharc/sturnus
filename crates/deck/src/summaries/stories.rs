//! Each session's story: a timeline cut at the person's words (what they asked, what got done, what was settled, what
//! came out), and what was settled merged by topic, the latest word on each (what it replaced kept under it). Built by
//! the summary model a few pieces at a time, when a turn has ended. (`sturnus`: `turn_at` 2566, `TURNS` 2571, `TOPICS`
//! 2581, `class Stories` 2594.)

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use sturnus_base::{py, py_len, py_slice};

use super::cuts::{Cuts, Seg};
use super::{
    DAY, World, answer_of, at, described, each, io_raise, lock, makedirs, read_obj, write_json,
};
use crate::api::{self, Ask, Model, Obj};
use crate::util::{one_line, transcript_of};

/// When the turn a topic points at began (none once that turn is read anew).
pub fn turn_at(turns: &[Value], n: &Value) -> Value {
    // (`isinstance(n, int)`: True is 1 to Python)
    let n = match n {
        Value::Number(x) if !x.is_f64() => x.as_i64(),
        Value::Bool(b) => Some(i64::from(*b)),
        _ => None,
    };
    match n {
        Some(n) if 0 < n && n as usize <= turns.len() => {
            py::get(&turns[n as usize - 1], "at").clone()
        }
        _ => Value::Null,
    }
}

/// What the stories' thread keeps from one run to the next.
#[derive(Default)]
struct Own {
    cuts: Cuts,
    /// (sid -> when its story was last tried)
    tried: HashMap<String, f64>,
    /// ((sid, the first piece of a batch) -> how often reading it failed)
    failed: HashMap<(String, usize), u32>,
}

pub struct Stories {
    world: World,
    model: Arc<dyn Model>,
    file: PathBuf,
    data: RwLock<Arc<Obj>>,
    asked: Mutex<Vec<String>>,
    busy: Mutex<Option<String>>,
    error: Mutex<String>,
    own: Mutex<Own>,
}

/// `s[k]` of a session, as text.
fn s_str(s: &Obj, k: &str) -> String {
    py::py_str(at(s, k))
}

impl Stories {
    pub fn new(world: World, model: Arc<dyn Model>) -> Stories {
        let file = world.cache.join("stories.json");
        Stories {
            data: RwLock::new(Arc::new(read_obj(&file))),
            asked: Mutex::new(Vec::new()),
            busy: Mutex::new(None),
            error: Mutex::new(String::new()),
            own: Mutex::new(Own::default()),
            world,
            model,
            file,
        }
    }

    fn data_of(&self, sid: &str) -> Obj {
        self.data
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(sid)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default()
    }

    /// A piece's mark: what it said, hashed (a piece read anew under the same mark is not read again).
    pub fn key(seg: &Seg) -> String {
        let text = py::dumps(&json!([seg.at, seg.ask, seg.reply]), false);
        let hex: String = Sha1::digest(text.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        hex[..12].to_string()
    }

    /// The pieces of its conversation the story does not have yet (or has an older reading of); None without one.
    pub fn todo(&self, s: &Obj) -> anyhow::Result<Option<(Vec<Seg>, usize)>> {
        let Some(path) = transcript_of(s) else {
            return Ok(None);
        };
        let sid = s_str(s, "id");
        let mut segs = lock(&self.own)
            .cuts
            .of(&path)
            .map_err(|e| io_raise(&e, Some(&path)))?;
        if at(s, "state") == "working" && !self.is_asked(&sid) {
            segs.pop(); // (the turn under way: read once it ends)
        }
        let cur = self.data_of(&sid);
        let turns = each(at(&cur, "turns"))?;
        let mut i = turns.len();
        for (j, t) in turns.iter().enumerate() {
            if j >= segs.len() || py::item(t, "k")? != &json!(Self::key(&segs[j])) {
                i = j;
                break;
            }
        }
        Ok(Some((segs, i)))
    }

    pub fn due(&self, s: &Obj) -> anyhow::Result<bool> {
        let sid = s_str(s, "id");
        let asked = self.is_asked(&sid);
        let over = matches!(at(s, "state").as_str(), Some("gone" | "ended"));
        if py::truthy(at(s, "starting")) || (!asked && (py::truthy(at(s, "stale")) || over)) {
            return Ok(false);
        }
        let tried = lock(&self.own).tried.get(&sid).copied().unwrap_or(0.0);
        if !asked && self.world.now() - tried < 60.0 {
            return Ok(false); // (at most a run a minute for one session: a failing model is not hammered)
        }
        let Some((segs, i)) = self.todo(s)? else {
            lock(&self.asked).retain(|x| *x != sid); // (nothing to read: no conversation file)
            return Ok(false);
        };
        let cur = self.data_of(&sid);
        let turns = py::or(at(&cur, "turns"), json!([]));
        Ok(i < segs.len()
            || py::num0(at(&cur, "merged")) < py::pylen(&turns) as f64
            || self.is_asked(&sid))
    }

    /// A session's story brought up to date: a few batches of pieces read, then what was settled merged by topic.
    pub fn make(&self, s: &Obj) -> anyhow::Result<()> {
        let sid = s_str(s, "id");
        lock(&self.own).tried.insert(sid.clone(), self.world.now());
        let t = self.todo(s)?;
        lock(&self.asked).retain(|x| *x != sid);
        let Some((segs, i)) = t else {
            return Ok(());
        };
        let cur = self.data_of(&sid);
        let mut turns: Vec<Value> = each(at(&cur, "turns"))?.into_iter().take(i).collect();
        let mut topics: Value = py::or(at(&cur, "topics"), json!([]));
        let mut merged = (py::int(at(&cur, "merged")).max(0) as usize).min(i);
        *lock(&self.busy) = Some(sid.clone());
        let went = self.read(s, &sid, &cur, &segs, &mut turns, &mut topics, &mut merged);
        match went {
            Ok(()) => lock(&self.error).clear(),
            Err(e) => {
                *lock(&self.error) = described(&e);
                if !turns.is_empty() {
                    // (what got read before the failure stays)
                    let row = self.row(&cur, s, &turns, &topics, merged, segs.len());
                    self.put(&sid, row);
                }
            }
        }
        *lock(&self.busy) = None;
        let week = self.world.now() - 7.0 * DAY;
        let all = {
            let mut data = self.data.write().unwrap_or_else(|e| e.into_inner());
            let kept: Obj = data
                .iter()
                .filter(|(_, v)| py::num0(py::get(v, "at")) > week)
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            *data = Arc::new(kept);
            data.clone()
        };
        makedirs(&self.world.cache)?;
        write_json(&self.file, &Value::Object((*all).clone()))
    }

    /// `{**cur, 'name': …, 'turns': …, 'topics': …, 'merged': …, 'at': …, 'left': …}`
    fn row(
        &self,
        cur: &Obj,
        s: &Obj,
        turns: &[Value],
        topics: &Value,
        merged: usize,
        nsegs: usize,
    ) -> Obj {
        let mut row = cur.clone();
        row.insert("name".into(), at(s, "name").clone());
        row.insert("turns".into(), json!(turns));
        row.insert("topics".into(), topics.clone());
        row.insert("merged".into(), json!(merged));
        row.insert("at".into(), json!(self.world.now()));
        row.insert("left".into(), json!(nsegs as i64 - turns.len() as i64));
        row
    }

    fn put(&self, sid: &str, row: Obj) {
        let mut data = self.data.write().unwrap_or_else(|e| e.into_inner());
        Arc::make_mut(&mut data).insert(sid.to_string(), Value::Object(row));
    }

    /// The model asked, a few batches of pieces and then the topics (the `try` of `make`).
    #[allow(clippy::too_many_arguments)]
    fn read(
        &self,
        s: &Obj,
        sid: &str,
        cur: &Obj,
        segs: &[Seg],
        turns: &mut Vec<Value>,
        topics: &mut Value,
        merged: &mut usize,
    ) -> anyhow::Result<()> {
        // (a few batches a run: a long conversation is caught up over several runs)
        for _ in 0..3 {
            let (mut batch, mut size): (Vec<(usize, String)>, usize) = (Vec::new(), 0);
            for (n, g) in segs.iter().enumerate().skip(turns.len()) {
                let asks: Vec<String> = g
                    .ask
                    .iter()
                    .take(4)
                    .enumerate()
                    .map(|(j, a)| {
                        format!(
                            "{}：{}",
                            if j == 0 { "他说" } else { "中途" },
                            py_slice(a, 0, 600)
                        )
                    })
                    .collect();
                let reply = py_slice(&g.reply, 0, 1500);
                let text = format!(
                    "【第 {} 段】\n{}\nagent 最后说：{}",
                    n + 1,
                    asks.join("\n"),
                    if reply.is_empty() {
                        "（还没有）"
                    } else {
                        reply
                    }
                );
                if !batch.is_empty() && (size + py_len(&text) > 14000 || batch.len() == 10) {
                    break;
                }
                size += py_len(&text);
                batch.push((n, text));
            }
            if batch.is_empty() {
                break;
            }
            let at_ = (sid.to_string(), batch[0].0);
            let mut got: HashMap<i64, Value> = HashMap::new();
            let prompt = py::format(
                super::prompts::TURNS,
                &[
                    ("kind", &s_str(s, "kind")),
                    ("name", &s_str(s, "name")),
                    ("cwd", &py::py_str(&py::or(at(s, "cwd"), "?"))),
                    (
                        "segs",
                        &batch
                            .iter()
                            .map(|(_, x)| x.as_str())
                            .collect::<Vec<_>>()
                            .join("\n\n"),
                    ),
                ],
            );
            let asked = (|| -> anyhow::Result<()> {
                let out = self.model.ask(&prompt, "summary", &Ask::default())?;
                let r = answer_of(&out)?;
                for r in each(py::get(&r, "turns"))? {
                    if r.is_object() && py::isdigit(&py::py_str(py::get(&r, "n"))) {
                        let n = match py::get(&r, "n") {
                            Value::String(t) => py::int_str(t)?,
                            v => py::int(v),
                        };
                        got.insert(n, r);
                    }
                }
                Ok(())
            })();
            if let Err(e) = asked {
                let mut own = lock(&self.own);
                let n = own.failed.entry(at_).or_insert(0);
                *n += 1;
                if *n < 3 {
                    return Err(e);
                }
                // (the third time on the same turns: they go in with your words alone, and it moves on)
                lock(&self.error).clear();
            }
            for (n, _) in &batch {
                let r = got
                    .get(&(*n as i64 + 1))
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let g = &segs[*n];
                let lst = |k: &str, w: usize| -> anyhow::Result<Vec<String>> {
                    Ok(each(py::get(&r, k))?
                        .iter()
                        .filter(|x| x.is_string())
                        .map(|x| one_line(x, w))
                        .filter(|x| !x.is_empty())
                        .take(3)
                        .collect())
                };
                let first = json!(g.ask.first().cloned().unwrap_or_default());
                let (done, out) = (lst("done", 120)?, lst("out", 200)?);
                let mut decided = Vec::new();
                for d in each(py::get(&r, "decided"))? {
                    if !d.is_object() || one_line(py::get(&d, "what"), 100).is_empty() {
                        continue;
                    }
                    let by = if py::get(&d, "by") == "user" {
                        "user"
                    } else {
                        "agent"
                    };
                    decided.push(json!({
                        "what": one_line(py::get(&d, "what"), 100), "by": by, "why": one_line(py::get(&d, "why"), 120),
                    }));
                }
                decided.truncate(3);
                let ask = one_line(py::get(&r, "ask"), 80);
                turns.push(json!({
                    "k": Self::key(g), "at": g.at, "words": one_line(&first, 300), "more": g.ask.len() as i64 - 1,
                    "ask": if ask.is_empty() { one_line(&first, 80) } else { ask },
                    "done": done, "out": out, "decided": decided,
                }));
            }
            let row = self.row(cur, s, turns, topics, *merged, segs.len());
            self.put(sid, row);
        }
        let mut decs: Vec<(usize, Value)> = Vec::new();
        for (n, t) in turns.iter().enumerate().skip(*merged) {
            for d in each(py::item(t, "decided")?)? {
                decs.push((n + 1, d));
            }
        }
        // (merged by topic, sixty at a time over what is there)
        while !decs.is_empty() {
            let rest = decs.split_off(decs.len().min(60));
            let part = std::mem::replace(&mut decs, rest);
            let mut lines = Vec::new();
            for (n, d) in &part {
                lines.push(format!(
                    "{n}｜{}｜{}｜{}",
                    if py::item(d, "by")? == "user" {
                        "他"
                    } else {
                        "agent"
                    },
                    py::py_str(py::item(d, "what")?),
                    py::py_str(py::item(d, "why")?),
                ));
            }
            let known = if py::truthy(topics) {
                py::dumps(topics, false)
            } else {
                "（还没有）".to_string()
            };
            let prompt = py::format(
                super::prompts::TOPICS,
                &[
                    ("cap", "24"),
                    ("topics", &known),
                    ("decs", &lines.join("\n")),
                ],
            );
            let out = self.model.ask(&prompt, "summary", &Ask::default())?;
            let got = each(py::get(&answer_of(&out)?, "topics"))?;
            let mut made = Vec::new();
            for x in got {
                if !x.is_object() || one_line(py::get(&x, "now"), 120).is_empty() {
                    continue;
                }
                let n = py::get(&x, "n");
                let n = if py::isdigit(&py::py_str(n)) {
                    let k = match n {
                        Value::String(t) => py::int_str(t)?,
                        v => py::int(v),
                    };
                    if 0 < k && k as usize <= turns.len() {
                        json!(k)
                    } else {
                        Value::Null
                    }
                } else {
                    Value::Null
                };
                let mut was = Vec::new();
                for w in each(py::get(&x, "was"))? {
                    if w.is_string() && !one_line(&w, 120).is_empty() {
                        was.push(one_line(&w, 120));
                    }
                }
                was.truncate(6);
                made.push(json!({
                    "topic": one_line(py::get(&x, "topic"), 24), "now": one_line(py::get(&x, "now"), 120),
                    "by": if py::get(&x, "by") == "user" { "user" } else { "agent" }, "n": n,
                    "why": one_line(py::get(&x, "why"), 140), "was": was,
                }));
            }
            made.truncate(24);
            *topics = Value::Array(made);
            *merged = part.last().map_or(*merged, |(n, _)| *n);
        }
        *merged = turns.len();
        let row = self.row(cur, s, turns, topics, *merged, segs.len());
        self.put(sid, row);
        Ok(())
    }

    /// A session's story as the page shows it: `{turns, topics, at, left, busy, asked}`.
    pub fn view(&self, sid: &str) -> Obj {
        let cur = self.data_of(sid);
        let turns = py::items(&py::or(at(&cur, "turns"), json!([])));
        let shown: Vec<Value> = turns
            .iter()
            .map(|t| {
                let mut o = Obj::new();
                for k in ["at", "words", "more", "ask", "done", "decided", "out"] {
                    o.insert(k.into(), py::get(t, k).clone());
                }
                Value::Object(o)
            })
            .collect();
        let topics: Vec<Value> = py::items(&py::or(at(&cur, "topics"), json!([])))
            .into_iter()
            .map(|x| {
                let mut o = x.as_object().cloned().unwrap_or_default();
                o.insert("at".into(), turn_at(&turns, py::get(&x, "n")));
                Value::Object(o)
            })
            .collect();
        let busy = lock(&self.busy).as_deref() == Some(sid);
        let left = cur.get("left").cloned().unwrap_or(json!(0));
        let mut o = Obj::new();
        o.insert("turns".into(), Value::Array(shown));
        o.insert("topics".into(), Value::Array(topics));
        o.insert("at".into(), at(&cur, "at").clone());
        o.insert("left".into(), left);
        o.insert("busy".into(), json!(busy));
        o.insert("asked".into(), json!(self.is_asked(sid)));
        o
    }

    /// The latest word on each topic, across the sessions: for the project pages and the workspace feeds.
    pub fn latest(&self, n: usize) -> Vec<Obj> {
        let data = self.data.read().unwrap_or_else(|e| e.into_inner()).clone();
        let mut out: Vec<Obj> = Vec::new();
        for (sid, cur) in data.iter() {
            let turns = py::items(&py::or(py::get(cur, "turns"), json!([])));
            for x in py::items(&py::or(py::get(cur, "topics"), json!([]))) {
                let at_ = turn_at(&turns, py::get(&x, "n"));
                let at_ = py::or(&at_, py::get(cur, "at").clone());
                let row = json!({
                    "sid": sid, "name": py::get(cur, "name"), "topic": py::get(&x, "topic"), "what": py::get(&x, "now"),
                    "by": py::get(&x, "by"), "at": at_,
                });
                if let Value::Object(row) = row {
                    out.push(row);
                }
            }
        }
        out.sort_by(|a, b| py::num0(at(b, "at")).total_cmp(&py::num0(at(a, "at"))));
        out.truncate(n);
        out
    }

    /// The story of a session is asked for (`self.asked.add(sid)`).
    pub fn ask(&self, sid: &str) {
        let mut asked = lock(&self.asked);
        if !asked.iter().any(|x| x == sid) {
            asked.push(sid.to_string());
        }
    }

    pub fn is_asked(&self, sid: &str) -> bool {
        lock(&self.asked).iter().any(|x| x == sid)
    }

    pub fn has(&self, sid: &str) -> bool {
        self.data
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(sid)
    }

    /// What the last story failed with, or ''.
    pub fn error(&self) -> String {
        lock(&self.error).clone()
    }
}

impl api::Stories for Stories {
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

    fn asked_add(&self, sid: &str) {
        self.ask(sid);
    }

    fn busy(&self) -> Option<String> {
        lock(&self.busy).clone()
    }

    fn latest(&self, n: usize) -> Vec<Obj> {
        Stories::latest(self, n)
    }

    fn view(&self, sid: &str) -> Obj {
        Stories::view(self, sid)
    }
}
