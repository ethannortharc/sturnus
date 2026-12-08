//! What a model wrote of each session: its title, a line on where it stands, what it waits on the person for; what it
//! asked of the person, kept until that is answered; the decisions found in its words. (`sturnus`: `PROMPT` 2152,
//! `asked_in` 2180, `NONE` 2187, `class Summaries` 2190.)

use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};

use regex::Regex;
use serde_json::{Value, json};
use sturnus_base::{py, py_slice, tx};

use super::{
    DAY, World, at, described, get_of, json_in, lock, makedirs, read_obj, read_rows, write_json,
};
use crate::api::{self, Ask, Model, Obj};
use crate::sessions::world::{alike, ask_key};
use crate::util::transcript_of;
use crate::web::Reply;

/// (a model that says "nothing needed" in words)
static NONE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\A(无需|不需要|暂无|没有需要|无$|无。|none|n/?a|nothing|no action)").unwrap()
});

/// Whether an ask's question is still there in an excerpt of the conversation: its quoted words; without any, it was
/// ticked off within the last few hours.
pub fn asked_in(a: &Obj, text: &str, now: f64) -> bool {
    let q = ask_key(&py::text(at(a, "quote")));
    let q = py_slice(&q, 0, 60);
    if q.is_empty() {
        now - py::num0(at(a, "done")) < 6.0 * 3600.0
    } else {
        ask_key(text).contains(q)
    }
}

/// What the summaries' thread and the person's ticks both change (the Python's `alock`).
struct Held {
    data: Obj,
    /// (what the sessions asked of the person, kept until it is answered)
    asks: Vec<Obj>,
}

pub struct Summaries {
    world: World,
    model: Arc<dyn Model>,
    file: PathBuf,
    dfile: PathBuf,
    afile: PathBuf,
    held: Mutex<Held>,
    decisions: Mutex<Arc<Vec<Obj>>>,
    error: Mutex<String>,
    busy: Mutex<Option<String>>,
}

/// `a['sid'] == sid`
fn of_sid(a: &Obj, sid: &str) -> bool {
    at(a, "sid").as_str() == Some(sid)
}

/// `a.get('by') == 'user'`
fn by_user(a: &Obj) -> bool {
    at(a, "by").as_str() == Some("user")
}

impl Summaries {
    pub fn new(world: World, model: Arc<dyn Model>) -> Summaries {
        let file = world.cache.join("summaries.json");
        let dfile = world.cache.join("decisions.json");
        let afile = world.cache.join("asks.json");
        Summaries {
            held: Mutex::new(Held {
                data: read_obj(&file),
                asks: read_rows(&afile),
            }),
            decisions: Mutex::new(Arc::new(read_rows(&dfile))),
            error: Mutex::new(String::new()),
            busy: Mutex::new(None),
            world,
            model,
            file,
            dfile,
            afile,
        }
    }

    /// Whether a session's summary is to be made anew: the basis it would be made on (its conversation file's time,
    /// else its last words), or None.
    pub fn due(&self, s: &Obj, cfg: &Value) -> Option<String> {
        let now = self.world.now();
        let state = at(s, "state").as_str().unwrap_or("");
        if matches!(state, "gone" | "ended") && now - py::num0(at(s, "at")) > 3600.0 {
            return None;
        }
        let path = transcript_of(s);
        let mtime = path.as_deref().and_then(|p| py::getmtime(p).ok());
        let basis = match mtime {
            Some(t) => format!("{t:.0}"),
            None => py_slice(&py::text(at(s, "said")), 0, 200).to_string(),
        };
        if basis.is_empty() {
            return None;
        }
        let cur = lock(&self.held).data.get(&py::py_str(at(s, "id"))).cloned();
        let cur = cur
            .as_ref()
            .and_then(Value::as_object)
            .filter(|c| !c.is_empty());
        // (one from before titles is made again once)
        if let Some(c) = cur
            && at(c, "basis").as_str() == Some(basis.as_str())
            && c.contains_key("title")
        {
            return None;
        }
        // (anew when it changed: at most every so often while it works, soon once it stops)
        let every = py::get(
            py::get(cfg, "summarizer"),
            if state == "working" {
                "every_working"
            } else {
                "every_other"
            },
        );
        let every = py::num(every).unwrap_or(if state == "working" { 90.0 } else { 20.0 });
        if let Some(c) = cur
            && now - py::num0(c.get("at").unwrap_or(&json!(0))) < every
        {
            return None;
        }
        Some(basis)
    }

    /// A session's summary made from the end of its conversation.
    pub fn make(&self, s: &Obj, basis: &str) {
        let sid = py::py_str(at(s, "id"));
        let path = transcript_of(s);
        let mut lines = path
            .as_deref()
            .map(|p| sturnus_transcripts::recent(p, 7000))
            .unwrap_or_default();
        if lines.is_empty() && py::truthy(at(s, "said")) {
            lines = vec![format!("助手: {}", py::py_str(at(s, "said")))];
        }
        if lines.is_empty() {
            // (nothing to read yet: noted, or it stays due and no other session, report or task list gets a turn)
            let now = self.world.now();
            let mut held = lock(&self.held);
            let e = held.data.entry(sid).or_insert_with(|| json!({"title": ""}));
            if !e.is_object() {
                *e = json!({});
            }
            if let Some(o) = e.as_object_mut() {
                o.insert("basis".into(), json!(basis));
                o.insert("at".into(), json!(now));
            }
            return;
        }
        let held = self.open_asks(&sid);
        let text = lines.join("\n");
        let done: Vec<Obj> = {
            let h = lock(&self.held);
            let mine: Vec<&Obj> = h
                .asks
                .iter()
                .filter(|a| of_sid(a, &sid) && by_user(a))
                .collect();
            mine[mine.len().saturating_sub(5)..]
                .iter()
                .map(|a| (*a).clone())
                .collect()
        };
        let held_text: Vec<String> = held
            .iter()
            .enumerate()
            .map(|(i, a)| format!("{}：{}", i + 1, py::py_str(at(a, "what"))))
            .collect();
        let done_text: Vec<String> = done
            .iter()
            .map(|a| format!("- {}", py::py_str(at(a, "what"))))
            .collect();
        let or_none = |v: Vec<String>| {
            if v.is_empty() {
                "（没有）".to_string()
            } else {
                v.join("\n")
            }
        };
        let cwd = py::or(at(s, "cwd"), "?");
        let prompt = py::format(
            super::prompts::PROMPT,
            &[
                ("kind", &py::py_str(at(s, "kind"))),
                ("name", &py::py_str(at(s, "name"))),
                ("cwd", &py::py_str(&cwd)),
                ("text", &text),
                ("held", &or_none(held_text)),
                ("done", &or_none(done_text)),
            ],
        );
        *lock(&self.busy) = Some(sid.clone());
        let went = self.read(s, &sid, basis, &prompt, held, &text);
        match went {
            Ok(()) => lock(&self.error).clear(),
            Err(e) => {
                *lock(&self.error) = described(&e);
                // (do not hammer a failing model)
                let now = self.world.now();
                let mut h = lock(&self.held);
                let e = h.data.entry(sid).or_insert_with(|| json!({}));
                if !e.is_object() {
                    *e = json!({});
                }
                if let Some(o) = e.as_object_mut() {
                    o.insert("at".into(), json!(now));
                }
            }
        }
        *lock(&self.busy) = None;
    }

    /// The model asked, and its answer kept (the `try` of `make`).
    fn read(
        &self,
        s: &Obj,
        sid: &str,
        basis: &str,
        prompt: &str,
        mut held: Vec<Obj>,
        text: &str,
    ) -> anyhow::Result<()> {
        let out = self.model.ask(prompt, "summary", &Ask::default())?;
        let Some(j) = json_in(&out) else {
            // (a model that wandered off, say into a tool call: the last summary stays)
            let said = py_slice(py::strip(&out), 0, 80);
            return Err(py::raise(
                "ValueError",
                tx(&format!("不是 JSON：{said}"), &format!("Not JSON: {said}")),
            ));
        };
        // (its first whole value with a key: fixed in 0.45.1, see `answer_of`)
        let r = py::loads_answer(j)?;
        let get = |k: &str| py::get(&r, k);
        let mut need = py::strip(&py::text(get("needs_you"))).to_string();
        let mut status = py::or(get("status"), "");
        if NONE.is_match(&need) {
            need.clear(); // (a model that says "nothing needed" in words)
        }
        {
            // (the person's ticks change the asks and this summary too)
            let mut h = lock(&self.held);
            let quote = py::text(get("ask_quote"));
            if !self.note_asks(
                &mut h,
                s,
                py_slice(&need, 0, 200),
                &quote,
                get("resolved"),
                &mut held,
                text,
            )? {
                // (what the person ticked off, read again)
                need.clear();
                if status == "waiting_user" {
                    status = json!("");
                }
            }
            let now = self.world.now();
            let row = json!({
                "title": py_slice(&py::text(get("title")), 0, 24),
                "summary": py_slice(&py::text(get("summary")), 0, 120),
                "status": status,
                "needs_you": py_slice(&need, 0, 200),
                "at": now,
                "basis": basis,
            });
            h.data.insert(sid.to_string(), row);
            makedirs(&self.world.cache)?;
            write_json(&self.file, &Value::Object(h.data.clone()))?;
        }
        let found = py::or(get("decisions"), json!([]));
        self.note_decisions(s, &found)
    }

    /// What a session asked of the person and is not done.
    pub fn open_asks(&self, sid: &str) -> Vec<Obj> {
        lock(&self.held)
            .asks
            .iter()
            .filter(|a| of_sid(a, sid) && !py::truthy(at(a, "done")))
            .cloned()
            .collect()
    }

    /// Keep each thing a session asks of the person until the person has answered it (as a later summary sees) or
    /// ticks it off: a session that works on scrolls its question out of the excerpt the summaries read. False when
    /// the need is one the person ticked off whose question is still there in the excerpt: no new ask. (Under alock.)
    ///
    /// (HELD are the asks open when the excerpt was read, as they were then; a change to one is made to it in the
    /// list by its id.)
    #[allow(clippy::too_many_arguments)]
    fn note_asks(
        &self,
        h: &mut Held,
        s: &Obj,
        need: &str,
        quote: &str,
        resolved: &Value,
        held: &mut [Obj],
        text: &str,
    ) -> anyhow::Result<bool> {
        let now = self.world.now();
        let (mut changed, mut stands) = (false, true);
        let sid = py::py_str(at(s, "id"));
        let update = |h: &mut Held, a: &Obj, fields: &[(&str, Value)]| {
            let id = at(a, "id");
            for x in h.asks.iter_mut().filter(|x| at(x, "id") == id) {
                for (k, v) in fields {
                    x.insert((*k).into(), v.clone());
                }
            }
        };
        if let Value::Array(resolved) = resolved {
            for i in resolved {
                // (an index in digits `int()` cannot read, '²' and the like, is passed over. Fixed in 0.45.1: the
                // Python raised ValueError here, inside the lock, and the whole summary was lost)
                let i = if py::isdigit(py::strip(&py::py_str(i))) {
                    match i {
                        Value::String(t) => py::int_str(t).unwrap_or(0),
                        v => py::int(v),
                    }
                } else {
                    0
                };
                if 1 <= i
                    && i as usize <= held.len()
                    && !py::truthy(at(&held[i as usize - 1], "done"))
                {
                    let fields = [("done", json!(now)), ("by", json!("seen"))];
                    let a = &mut held[i as usize - 1];
                    for (k, v) in &fields {
                        a.insert((*k).into(), v.clone());
                    }
                    let a = a.clone();
                    update(h, &a, &fields);
                    changed = true;
                }
            }
        }
        let same = if need.is_empty() {
            None
        } else {
            held.iter()
                .position(|a| !py::truthy(at(a, "done")) && alike(&py::text(at(a, "what")), need))
        };
        let seen = same.is_none()
            && !need.is_empty()
            && h.asks.iter().any(|a| {
                of_sid(a, &sid)
                    && by_user(a)
                    && py::truthy(at(a, "done"))
                    && asked_in(a, text, now)
                    && (alike(&py::text(at(a, "what")), need)
                        || (!quote.is_empty() && alike(&py::text(at(a, "quote")), quote)))
            });
        if let Some(i) = same.filter(|&i| !quote.is_empty() && !py::truthy(at(&held[i], "quote"))) {
            let q = json!(py_slice(py::strip(quote), 0, 400));
            held[i].insert("quote".into(), q.clone());
            let a = held[i].clone();
            update(h, &a, &[("quote", q)]);
            changed = true;
        } else if seen {
            stands = false;
        } else if !need.is_empty() && same.is_none() {
            let a = json!({
                "id": (self.world.token)(6), "sid": sid, "name": at(s, "name"), "what": need,
                "quote": py_slice(py::strip(quote), 0, 400), "at": now,
            });
            if let Value::Object(a) = a {
                h.asks.push(a);
            }
            changed = true;
        }
        if changed {
            self.save_asks(h)?;
        }
        Ok(stands)
    }

    /// Something a session asked of the person: handled (the action `ask_done`).
    pub fn ask_done(&self, aid: &str) -> anyhow::Result<api::Done> {
        let mut h = lock(&self.held);
        let Some(a) = h
            .asks
            .iter_mut()
            .find(|a| at(a, "id").as_str() == Some(aid) && !py::truthy(at(a, "done")))
        else {
            return Ok((
                false,
                Reply::Msg(tx("这件已经处理过了", "This one is already handled").into()),
            ));
        };
        a.insert("done".into(), json!(self.world.now()));
        a.insert("by".into(), json!("user"));
        self.save_asks(&mut h)?;
        Ok((true, Reply::Data(Obj::new())))
    }

    fn save_asks(&self, h: &mut Held) -> anyhow::Result<()> {
        let now = self.world.now();
        // (a week on, handled or not, it goes)
        let keep: Vec<Obj> = h
            .asks
            .iter()
            .filter(|a| now - py::num0(py::or_ref(at(a, "done"), at(a, "at"))) < 7.0 * DAY)
            .cloned()
            .collect();
        h.asks = keep[keep.len().saturating_sub(300)..].to_vec();
        makedirs(&self.world.cache)?;
        let all: Vec<Value> = h.asks.iter().cloned().map(Value::Object).collect();
        write_json(&self.afile, &Value::Array(all))
    }

    /// Keep each decision once (the same excerpt is read again on the next summary).
    fn note_decisions(&self, s: &Obj, found: &Value) -> anyhow::Result<()> {
        let key = |t: &str| ask_key(t);
        let sid = py::py_str(at(s, "id"));
        let mut all = (**lock(&self.decisions)).clone();
        let mut have: std::collections::HashSet<(String, String)> = all
            .iter()
            .map(|d| (py::py_str(at(d, "sid")), key(&py::py_str(at(d, "what")))))
            .collect();
        let mut added = false;
        for d in first(found, 6)? {
            let what = get_of(&d, "what")?;
            let what = py_slice(py::strip(&py::text(what)), 0, 80).to_string();
            if what.is_empty() || have.contains(&(sid.clone(), key(&what))) {
                continue;
            }
            let by = if get_of(&d, "by")? == "user" {
                "user"
            } else {
                "agent"
            };
            let row = json!({"sid": sid, "name": at(s, "name"), "what": what, "by": by, "at": self.world.now()});
            if let Value::Object(row) = row {
                all.push(row);
            }
            have.insert((sid.clone(), key(&what)));
            added = true;
        }
        if added {
            let all = all[all.len().saturating_sub(500)..].to_vec();
            let rows: Vec<Value> = all.iter().cloned().map(Value::Object).collect();
            *lock(&self.decisions) = Arc::new(all);
            write_json(&self.dfile, &Value::Array(rows))?;
        }
        Ok(())
    }

    /// The person asked for a session to be summarized again (`self.sums.data.pop(sid, None)`, the action
    /// `summarize`).
    pub fn forget(&self, sid: &str) {
        lock(&self.held).data.shift_remove(sid);
    }

    /// What the last pass failed with (`self.sums.error = …`: the summaries' loop keeps its own failures here).
    pub fn set_error(&self, e: String) {
        *lock(&self.error) = e;
    }

    /// Every summary, by session (`self.data`).
    pub fn data(&self) -> Obj {
        lock(&self.held).data.clone()
    }

    /// Every ask kept (`self.asks`).
    pub fn asks(&self) -> Vec<Obj> {
        lock(&self.held).asks.clone()
    }
}

/// `found[:6]` of what a model gave as its decisions: a list's first six, a string's first six letters; Python's
/// TypeError for a dict or a number.
fn first(found: &Value, n: usize) -> anyhow::Result<Vec<Value>> {
    match found {
        Value::Array(a) => Ok(a.iter().take(n).cloned().collect()),
        Value::String(s) => Ok(s.chars().take(n).map(|c| json!(c.to_string())).collect()),
        Value::Object(_) => Err(py::raise("TypeError", "unhashable type: 'slice'")),
        v => Err(py::raise(
            "TypeError",
            format!("'{}' object is not subscriptable", py::py_type(v)),
        )),
    }
}

impl api::Sums for Summaries {
    fn get(&self, sid: &str) -> Option<Obj> {
        lock(&self.held)
            .data
            .get(sid)
            .and_then(Value::as_object)
            .cloned()
    }

    fn data_len(&self) -> usize {
        lock(&self.held).data.len()
    }

    fn open_asks(&self, sid: &str) -> Vec<Obj> {
        Summaries::open_asks(self, sid)
    }

    fn ticked(&self, sid: &str, since: f64) -> Vec<Obj> {
        lock(&self.held)
            .asks
            .iter()
            .filter(|a| of_sid(a, sid) && by_user(a) && py::num0(at(a, "done")) > since)
            .cloned()
            .collect()
    }

    fn decisions(&self) -> Arc<Vec<Obj>> {
        lock(&self.decisions).clone()
    }

    fn busy(&self) -> Option<String> {
        lock(&self.busy).clone()
    }

    fn error(&self) -> String {
        lock(&self.error).clone()
    }
}
