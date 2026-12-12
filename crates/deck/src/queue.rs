//! `queue`: things to hand a session once it is free, checked by the assistant first. (`sturnus`: the class `Deck`'s
//! `qsave` (4875), `queue_act` (4878), `find_name`'s callers, `deliver`, `free`, `queue_loop`, `queue_pass` (4942); the
//! action `queue` (4715); the prompt `CHECK` (2858).)
//!
//! What waits is kept in `<cache>/queue.json` (the last 300 of it) and shown on the page. The Python keeps it in a list
//! its threads share with no lock of their own; here it is under a lock held only while it is read or changed, never
//! while a model is asked or a session typed into: a change made meanwhile by the person is found again by the item's
//! place and its id.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Value, json};
use sturnus_base::py::{self, raise, truthy};
use sturnus_base::{now, paths, py_slice, tx};
use sturnus_kernel::{Inject, Plugin, plugin_fn};

use crate::api::{self, Done, Obj};
use crate::config::Config;
use crate::deck_said::{self, Kind, Offer, normalized};
use crate::part;
use crate::sessions::ME_NAME;
use crate::tasks::{BRACED, at, key, repr_err, stripped};
use crate::util::ago_text;
use crate::web::{Reply, Web};

pub const CHECK: &str = r#"你是一位开发者的助手，替他管一个「排队」：他先写下要交给某个 AI 编码会话的事，等会话空闲了再发。现在{when}。
请判断这件事现在还该不该发、发给谁。只输出一行 JSON：{{"verdict": "send|hold|drop", "to": "会话名", "reason": "不超过 40 字", "text": "要发的话"}}
- send：还需要、而且现在适合交给它；text 是要发的话（可以在原话上补上必要的上下文，但别改意思）。
- hold：先别发（比如它其实还没做完手上的事、要等别的会话的结果），说清在等什么。
- drop：已经不需要了（已经做过、被别的决定取代、不再适用），说清为什么。
- to：{to_rule}

排队的事（{queued}写的）：
{text}

候选会话（名字 · 状态 · 在做的事 · 进展）：
{candidates}

最近的决定：
{decisions}
"#;

/// (at most this many are kept in the file)
pub const KEEP: usize = 300;

/// The key of a queued item that says what Sturnus composed of its words (`deck_said::Offer::to_json`): given by the
/// part that queued them (`sessions`' say, for words of the assistant's draft, a task's brief, a team's instruction, the
/// bot's draft), never by what the page sends. Its words are written down as such when they are typed in.
pub const OFFER_KEY: &str = "offer";

fn obj(v: Value) -> Obj {
    match v {
        Value::Object(o) => o,
        _ => Obj::new(),
    }
}

/// `v.strip()`: AttributeError for what is no text.
fn strip_value(v: &Value) -> anyhow::Result<String> {
    match v {
        Value::String(s) => Ok(py::strip(s).to_string()),
        other => Err(raise(
            "AttributeError",
            format!("'{}' object has no attribute 'strip'", py::py_type(other)),
        )),
    }
}

/// `x[:n]` of a text.
fn cut(s: &str, n: usize) -> String {
    py_slice(s, 0, n).to_string()
}

/// `os.urandom(5).hex()`.
fn new_id() -> String {
    let mut b = [0u8; 5];
    getrandom::fill(&mut b).expect("the system's random bytes");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// A session free to be handed something: idle, waiting on nobody, known, and not quiet for a day.
pub fn free(s: &Obj) -> bool {
    at(s, "state") == "idle"
        && !truthy(at(s, "needs_you"))
        && !matches!(at(s, "status").as_str(), Some("waiting_user" | "blocked"))
        && !truthy(at(s, "unknown"))
        && !truthy(at(s, "stale"))
}

/// `find_name(v)` of a value that is to be a name: one that is no text finds none.
fn named(sessions: &dyn api::Sessions, v: &Value) -> Option<Obj> {
    v.as_str().and_then(|n| sessions.find_name(n))
}

/// What the part is made with: the settings, the models, the parts below it.
pub struct With {
    pub cfg: Arc<Config>,
    pub model: Arc<dyn api::Model>,
    pub sessions: Arc<dyn api::Sessions>,
    pub summaries: Arc<dyn api::Summaries>,
    /// (what is handed over is typed into the session's pane through it)
    pub kept: Arc<dyn api::Kept>,
    /// (the sessions' record: where what Sturnus composed of the words it types in is written down, `deck_said`)
    pub book: Arc<sturnus_store::Book>,
}

pub struct Queue {
    pub cfg: Arc<Config>,
    pub model: Arc<dyn api::Model>,
    pub sessions: Arc<dyn api::Sessions>,
    pub summaries: Arc<dyn api::Summaries>,
    pub kept: Arc<dyn api::Kept>,
    pub book: Arc<sturnus_store::Book>,
    /// `<cache>/queue.json`
    pub qfile: PathBuf,
    /// What waits, the oldest first: the last 300, as the file keeps them. (Fixed in 0.45.1: the Python kept all of a
    /// run's in memory.)
    queue: Mutex<Vec<Obj>>,
    /// Held for the whole of a pass: when one begins, no check is under way.
    pass: Mutex<()>,
    manual: crate::util::InFlight,
    /// Whether this deck has made a pass yet.
    passed: std::sync::atomic::AtomicBool,
}

impl Queue {
    /// The queue as the file left it (`A.get(self.qfile, []) or []`; what is in it and no dict is left out; the last 300
    /// of a longer one).
    pub fn new(with: With) -> Queue {
        let qfile = paths::cache().join("queue.json");
        let read = py::read_text(&qfile.to_string_lossy())
            .ok()
            .and_then(|t| py::loads(&t).ok());
        let mut queue: Vec<Obj> = match read {
            Some(Value::Array(items)) => items
                .into_iter()
                .filter_map(|x| match x {
                    Value::Object(o) => Some(o),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        Self::keep_last(&mut queue);
        Queue {
            cfg: with.cfg,
            model: with.model,
            sessions: with.sessions,
            summaries: with.summaries,
            kept: with.kept,
            book: with.book,
            qfile,
            queue: Mutex::new(queue),
            pass: Mutex::new(()),
            manual: Default::default(),
            passed: std::sync::atomic::AtomicBool::new(false),
        }
    }

    fn held(&self) -> MutexGuard<'_, Vec<Obj>> {
        self.queue.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Whether an item still waits: to be looked at, to be sent, or for the person.
    pub(crate) fn pending(x: &Obj) -> bool {
        matches!(
            at(x, "status").as_str(),
            Some("waiting" | "checking" | "held" | "ready")
        )
    }

    /// Q cut to the 300 it keeps: of what is over (sent, dropped) the oldest go first. What still waits is never let
    /// go (`add` takes no more once 300 wait). (Fixed in 0.45.1, found by the review of the fix round: the cut took
    /// the oldest whatever it was.)
    fn keep_last(q: &mut Vec<Obj>) {
        let mut over = q.len().saturating_sub(KEEP);
        q.retain(|x| {
            let goes = over > 0 && !Self::pending(x);
            if goes {
                over -= 1;
            }
            !goes
        });
    }

    /// The last 300 written to the file (`A.put(self.qfile, self.queue[-300:])`), with the queue held, and what the file
    /// does not keep let go here too.
    fn save(&self, q: &mut Vec<Obj>) -> std::io::Result<()> {
        Self::keep_last(q);
        sturnus_mail::put(&self.qfile, &json!(q), None)
    }

    /// `qsave`.
    pub fn qsave(&self) -> std::io::Result<()> {
        let mut q = self.held();
        self.save(&mut q)
    }

    /// The item the pass or an action took at place I with id ID, as the list holds it now: there, else the first of
    /// that id; None once it is off the list.
    fn find(q: &[Obj], i: usize, id: &Value) -> Option<usize> {
        if q.get(i).is_some_and(|x| py::eq(at(x, "id"), id)) {
            return Some(i);
        }
        q.iter().position(|x| py::eq(at(x, "id"), id))
    }

    /// A failed write must leave the old queue in memory, including any entries trimmed by save.
    fn commit(&self, q: &mut Vec<Obj>, mut next: Vec<Obj>) -> std::io::Result<()> {
        self.save(&mut next)?;
        *q = next;
        Ok(())
    }

    /// Commit only while this is the very item that was examined. In particular, a manual
    /// delivery may take over during a model call, but cannot take over once sending started.
    fn change(&self, i: usize, item: &Obj, fields: Obj) -> std::io::Result<bool> {
        let mut q = self.held();
        let Some(j) = Self::find(&q, i, at(item, "id")).filter(|&j| q[j] == *item) else {
            return Ok(false);
        };
        let mut next = q.clone();
        next[j].extend(fields);
        if at(&next[j], "status") != "waiting" && at(&next[j], "status") != "checking" {
            next[j].shift_remove("retry");
        }
        self.commit(&mut q, next)?;
        Ok(true)
    }

    /// Count from the response, even when the request itself took minutes.
    fn retry_later(&self, i: usize, item: &Obj, note: &str) -> std::io::Result<bool> {
        let retry = (py::num0(at(item, "retry")) * 2.0).clamp(30.0, 600.0);
        self.change(
            i,
            item,
            obj(json!({
                "status":"waiting", "note":note, "checked":now(), "retry":retry
            })),
        )
    }

    /// Once claimed, no other action can edit this entry until the result is recorded.
    /// If delivery or the final write is interrupted, leave the durable mark for recovery.
    fn sending(&self, i: usize, item: &Obj, t: &Obj) -> std::io::Result<bool> {
        if !Self::pending(item) || truthy(at(item, "sending")) {
            return Ok(false);
        }
        self.change(
            i,
            item,
            obj(json!({"status":"checking", "sending":{"to":at(t,"name"), "at":now()}})),
        )
    }

    fn finish(&self, i: usize, id: &Value, fields: Obj) -> std::io::Result<()> {
        let mut q = self.held();
        if let Some(j) = Self::find(&q, i, id) {
            let mut next = q.clone();
            next[j].extend(fields);
            next[j].shift_remove("sending");
            next[j].shift_remove("retry");
            self.commit(&mut q, next)?;
        }
        Ok(())
    }

    /// Hand a session the text: into its terminal when it is in a pane, else into its amail box.
    pub fn deliver(&self, s: &Obj, text: &str) -> anyhow::Result<(bool, String)> {
        self.deliver_how(s, text).map(|(ok, msg, _)| (ok, msg))
    }

    /// `deliver`, and whether the text was typed in (a turn of the session's conversation, as mail is not).
    fn deliver_how(&self, s: &Obj, text: &str) -> anyhow::Result<(bool, String, bool)> {
        if truthy(at(s, "loc")) {
            let (ok, msg) = self.kept.type_in(Some(s), text, true);
            if ok {
                return Ok((true, msg, true));
            }
        }
        let name = py::py_str(at(s, "name"));
        let sent = sturnus_mail::send(ME_NAME, &name, text, None, false)?;
        Ok(if sent.is_empty() {
            (false, tx("发不出去", "Could not send").into(), false)
        } else {
            (
                true,
                tx(
                    &format!("放进了 {name} 的信箱"),
                    &format!("Put in the mailbox of {name}"),
                )
                .into(),
                false,
            )
        })
    }

    /// What Sturnus composed of TEXT, typed into the session T for the queued ITEM at AT, written down (`deck_said`):
    /// the person's words as the check changed them (OWN: what they queued); else what the item carries of the words
    /// it was queued with (`OFFER_KEY`), judged anew (the person may have changed them on the queue since). Nothing of
    /// the person's own words.
    fn said_down(&self, item: &Obj, t: &Obj, text: &str, own: Option<&str>, at_: f64) {
        let kept = deck_said::kept_of(t);
        if let Some(own) = own
            && normalized(text) != normalized(own)
        {
            // (the check changed the person's words: what went is not theirs alone, though the session takes it as
            // theirs)
            deck_said::record(&self.book, Kind::Queue, &kept, text, at_);
        } else if let Some(o) = item.get(OFFER_KEY).and_then(Offer::of_json) {
            deck_said::record_offered(&self.book, &o, &kept, text, at_);
        }
    }

    /// One pass of the loop: every eight seconds, what waits is looked at; what is said of a pass that failed goes on
    /// the page's events. The seconds to rest before the next.
    pub fn queue_loop(&self) -> f64 {
        if let Err(e) = self.queue_pass() {
            let e = repr_err(&e);
            self.sessions.note(
                tx(
                    &format!("排队处理出错：{e}"),
                    &format!("Queue pass failed: {e}"),
                ),
                false,
            );
        }
        8.0
    }

    /// What waits, looked at once: an item for a session that has gone is held; the person's own words go as they are
    /// once their session stops; a reminder is made ready; the rest is checked by the assistant, who sends it, holds
    /// it back with its reason, or drops it.
    pub fn queue_pass(&self) -> anyhow::Result<()> {
        let _pass = self.pass.lock().unwrap_or_else(|e| e.into_inner());
        // (an item still `checking` when a pass begins was left so by a deck that stopped mid-check, or by a pass that
        // failed there. After a stop it waits again and is looked at now. After a failure it is held, as one the
        // assistant held back is: looked at again in ten minutes, not at every pass, since what failed once on what
        // the item holds fails again. Fixed in 0.45.1: the Python left it `checking` for good)
        let now_ = now();
        let first = !self.passed.swap(true, std::sync::atomic::Ordering::SeqCst);
        {
            let mut q = self.held();
            let mut next = Vec::new();
            for (i, row) in q.iter().enumerate() {
                if at(row, "status") != "checking"
                    || self
                        .manual
                        .contains(at(row, "id").as_str().unwrap_or_default())
                {
                    continue;
                }
                if next.is_empty() {
                    next = q.clone();
                }
                let x = &mut next[i];
                if truthy(at(x, "sending")) {
                    // (it was being sent: its words may have arrived, and are not sent again from here. It is the
                    // person's to send again, as a reminder that is ready is. Found by the review of the fix round)
                    let to = py::get(at(x, "sending"), "to").clone();
                    let name = py::py_str(&to);
                    x.insert("status".into(), "ready".into());
                    x.insert("ready_to".into(), to);
                    x.shift_remove("sending");
                    x.insert("checked".into(), json!(now_));
                    x.insert(
                        "note".into(),
                        tx(
                            &format!("发给 {name} 时中断了：它可能已经收到。先看一眼，没收到再发"),
                            &format!("Sending this to {name} was cut short: it may have arrived. Look first; send it again if it did not"),
                        )
                        .into(),
                    );
                } else if first {
                    x.insert("status".into(), "waiting".into());
                } else {
                    x.insert("status".into(), "held".into());
                    x.insert("checked".into(), json!(now_));
                    x.insert(
                        "note".into(),
                        tx(
                            "上次检查中途出错，十分钟后再试",
                            "Its last check failed partway; it will be tried again in ten minutes",
                        )
                        .into(),
                    );
                }
            }
            if !next.is_empty() {
                self.commit(&mut q, next)?;
            }
        }
        let state = self.sessions.state();
        let sessions: Vec<Obj> = at(&state, "sessions")
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_object().cloned())
            .collect();
        // (`for item in self.queue`: by place, the list's length asked anew at each step, as a list's own iterator does)
        let mut i = 0;
        loop {
            let Some(item) = self.held().get(i).cloned() else {
                break;
            };
            let here = i;
            i += 1;
            let id = at(&item, "id").clone();
            let status = key(&item, "status")?;
            if !matches!(status.as_str(), Some("waiting" | "held")) {
                continue;
            }
            if status == "waiting"
                && let Some(delay) = item.get("retry")
                && now() < py::num0(at(&item, "checked")) + py::num0(delay)
            {
                continue;
            }
            if status == "held" {
                let checked = match item.get("checked") {
                    None => 0.0,
                    Some(c) => py::num(c).ok_or_else(|| {
                        raise(
                            "TypeError",
                            format!(
                                "unsupported operand type(s) for -: 'float' and '{}'",
                                py::py_type(c)
                            ),
                        )
                    })?,
                };
                if now_ - checked < 600.0 {
                    continue;
                }
            }
            let to = key(&item, "to")?.clone();
            let cands: Vec<Obj> = if truthy(&to) {
                let Some(t) = named(self.sessions.as_ref(), &to) else {
                    let to = py::py_str(&to);
                    self.change(
                        here,
                        &item,
                        obj(json!({
                            "status": "held",
                            "note": tx(&format!("{to} 不在了：换一个会话，或删掉"), &format!("{to} is gone: pick another session, or delete it")),
                            "checked": now_,
                        })),
                    )?;
                    continue;
                };
                if key(&item, "mode")? == "plain" {
                    // (the person's own words, held while it worked: as they are, once it stops)
                    if matches!(at(&t, "state").as_str(), Some("idle" | "waiting"))
                        && !truthy(at(&t, "prompting"))
                        && !truthy(at(&t, "unknown"))
                    {
                        let text = py::py_str(key(&item, "text")?);
                        if !self.sending(here, &item, &t)? {
                            continue;
                        }
                        let sent_at = now();
                        let (ok, msg, typed) = self.deliver_how(&t, &text)?;
                        if ok && typed {
                            self.said_down(&item, &t, &text, None, sent_at);
                        }
                        let note = if ok {
                            tx(
                                "它这一轮做完了，原话发出",
                                "It finished its turn; your words were sent",
                            )
                            .to_string()
                        } else {
                            cut(
                                tx(&format!("没发出去：{msg}"), &format!("Not sent: {msg}")),
                                200,
                            )
                        };
                        self.finish(
                            here,
                            &id,
                            obj(json!({
                                "status": if ok { "sent" } else { "held" },
                                "sent_to": if ok { at(&t, "name").clone() } else { Value::Null },
                                "sent_at": if ok { json!(now_) } else { Value::Null },
                                "checked": now_,
                                "note": note,
                            })),
                        )?;
                    }
                    continue;
                }
                if free(&t) { vec![t] } else { Vec::new() }
            } else {
                let group = key(&item, "group")?;
                sessions
                    .iter()
                    .filter(|x| {
                        free(x)
                            && (!truthy(group)
                                || py::eq(
                                    py::get(py::or_ref(at(x, "loc"), &json!({})), "session"),
                                    group,
                                ))
                    })
                    .cloned()
                    .collect()
            };
            if cands.is_empty() {
                continue;
            }
            if key(&item, "mode")? == "remind" {
                let first = py::py_str(at(&cands[0], "name"));
                self.change(
                    here,
                    &item,
                    obj(json!({
                        "status": "ready",
                        "note": tx(&format!("{first} 空了，可以发了"), &format!("{first} is free; ready to send")),
                        "ready_to": at(&cands[0], "name"),
                    })),
                )?;
                continue;
            }
            if !self.change(here, &item, obj(json!({"status": "checking"})))? {
                continue;
            }
            let mut item = item;
            item.insert("status".into(), "checking".into());
            let decisions = self.summaries.sums().decisions();
            let mut decs = Vec::new();
            for d in &decisions[decisions.len().saturating_sub(12)..] {
                // (one lacking what it decided or who: passed over. Fixed in 0.45.1: KeyError in the Python, with the
                // item saved `checking` just before)
                let (Some(what), Some(name)) = (d.get("what"), d.get("name")) else {
                    continue;
                };
                decs.push(format!("- {}（{}）", py::py_str(what), py::py_str(name)));
            }
            let decs = if decs.is_empty() {
                "（没有）".to_string()
            } else {
                decs.join("\n")
            };
            let mut lines = Vec::new();
            for x in cands.iter().take(8) {
                lines.push(format!(
                    "- {} · 空闲 · {} · {}",
                    py::py_str(key(x, "name")?),
                    py::text(at(x, "title")),
                    py::text(at(x, "summary"))
                ));
            }
            let created = key(&item, "created")?;
            let queued = ago_text(py::num(created).ok_or_else(|| {
                raise(
                    "TypeError",
                    format!(
                        "unsupported operand type(s) for -: 'float' and '{}'",
                        py::py_type(created)
                    ),
                )
            })?);
            let to_rule = if truthy(&to) {
                format!("只能是 {}", py::py_str(&to))
            } else {
                "从候选里挑最合适的一个".to_string()
            };
            let t = py::localtime(now());
            let when = format!("{:02}-{:02} {:02}:{:02}", t.mon, t.mday, t.hour, t.min);
            let prompt = py::format(
                CHECK,
                &[
                    ("when", &when),
                    ("queued", &queued),
                    ("text", &py::py_str(key(&item, "text")?)),
                    ("candidates", &lines.join("\n")),
                    ("decisions", &decs),
                    ("to_rule", &to_rule),
                ],
            );
            let asked = self
                .model
                .ask(&prompt, "assist", &api::Ask::default())
                .and_then(|out| match BRACED.find(&out) {
                    // (its first whole object with a key: fixed in 0.45.1, see `BRACED`)
                    Some(m) => py::loads_answer(m.as_str()),
                    None => Ok(json!({})),
                });
            let r = match asked {
                Ok(r) => r,
                Err(e) => {
                    let e = py::str_of(&e);
                    let note = cut(
                        tx(
                            &format!("助手没回上来，稍后再试：{e}"),
                            &format!("The assistant did not answer; will try again later: {e}"),
                        ),
                        160,
                    );
                    self.retry_later(here, &item, &note)?;
                    continue;
                }
            };
            let verdict = py::get(&r, "verdict");
            let reason = cut(&py::text(py::get(&r, "reason")), 160);
            let mut fields = obj(json!({"checked": now_}));
            let mut went = false;
            if verdict == "drop" {
                fields.insert("status".into(), "dropped".into());
                fields.insert(
                    "note".into(),
                    tx(
                        &format!("助手觉得不用发了：{reason}"),
                        &format!("The assistant thinks it need not be sent: {reason}"),
                    )
                    .into(),
                );
            } else if verdict == "send" {
                // Match the name in the prompt to an immutable identity, then read its current
                // destination. Changes to the summary do not change who was selected.
                let selected = py::or_ref(&to, py::get(&r, "to"));
                let mut matches = cands.iter().take(8).filter(|s| at(s, "name") == selected);
                let chosen = if !truthy(selected) && cands.len() == 1 {
                    cands.first()
                } else {
                    matches.next().filter(|_| matches.next().is_none())
                };
                let Some(old) = chosen else {
                    self.change(here, &item, obj(json!({
                        "status":"held", "checked":now(),
                        "note":tx("助手没有选出唯一的目标，请手动选择会话，或等十分钟再检查",
                            "The assistant did not pick a unique session. Pick one or wait ten minutes for another check.")
                    })))?;
                    continue;
                };
                let Some(t) = at(old, "id")
                    .as_str()
                    .and_then(|id| self.sessions.find(id))
                    .filter(|fresh| {
                        free(fresh)
                            && !truthy(at(fresh, "prompting"))
                            && at(fresh, "name") == at(old, "name")
                            && at(fresh, "loc") == at(old, "loc")
                    })
                else {
                    self.retry_later(
                        here,
                        &item,
                        tx(
                            "目标会话已变化，稍后再检查",
                            "The target changed. Checking again later.",
                        ),
                    )?;
                    continue;
                };
                let said = py::str_or(&[py::get(&r, "text"), key(&item, "text")?]);
                let own = py::py_str(key(&item, "text")?);
                let text = match py::strip(&said) {
                    "" => own.clone(),
                    s => s.to_string(),
                };
                if !self.sending(here, &item, &t)? {
                    continue;
                }
                let sent_at = now();
                let (ok, msg, typed) = self.deliver_how(&t, &text)?;
                if ok && typed {
                    self.said_down(&item, &t, &text, Some(&own), sent_at);
                }
                went = true;
                let name = at(&t, "name").clone();
                let note = if ok {
                    tx(
                        &format!("助手确认后发出：{reason}"),
                        &format!("Sent after the assistant checked: {reason}"),
                    )
                    .to_string()
                } else {
                    tx(&format!("没发出去：{msg}"), &format!("Not sent: {msg}")).to_string()
                };
                fields = obj(json!({
                    "checked": now_,
                    "status": if ok { "sent" } else { "held" },
                    "sent_to": if ok { name.clone() } else { Value::Null },
                    "sent_at": if ok { json!(now_) } else { Value::Null },
                    "sent_text": if ok { json!(text) } else { Value::Null },
                    "note": cut(&note, 200),
                }));
                if ok {
                    let name = py::py_str(&name);
                    self.sessions.note(
                        tx(
                            &format!("排队的事发给了 {name}"),
                            &format!("Queued item sent to {name}"),
                        ),
                        true,
                    );
                }
            } else {
                fields.insert("status".into(), "held".into());
                fields.insert(
                    "note".into(),
                    tx(
                        &format!("助手建议先等：{reason}"),
                        &format!("The assistant suggests waiting: {reason}"),
                    )
                    .into(),
                );
            }
            if went {
                // (its words went, or were tried: what came of it is written whatever the item has become since)
                self.finish(here, &id, fields)?;
            } else {
                self.change(here, &item, fields)?;
            }
        }
        Ok(())
    }

    /// One of the person's words on the queue, as the page sends it (the action `queue`).
    fn act(&self, b: &Obj) -> anyhow::Result<Done> {
        self.act_as(b, false)
    }

    /// `act`, from a part (`queue_act`) when PART: an item it adds may carry what Sturnus composed of its words
    /// (`OFFER_KEY`), which the page's own action never gives.
    fn act_as(&self, b: &Obj, part: bool) -> anyhow::Result<Done> {
        let msg = |ok: bool, text: &str| -> anyhow::Result<Done> {
            Ok((ok, Reply::Msg(text.to_string())))
        };
        let what = at(b, "do");
        // Session replies held until idle must keep the same text as immediate delivery.
        let reply = part && what == "add" && at(b, "mode") == "plain";
        if !reply
            && matches!(what.as_str(), Some("add" | "edit"))
            && at(b, "text")
                .as_str()
                .is_some_and(|s| py::strip(s).chars().count() > 4000)
        {
            return msg(
                false,
                tx(
                    "排队内容最多 4000 个字符，请缩短后再试",
                    "Queued text is limited to 4,000 characters. Shorten it and try again.",
                ),
            );
        }
        if what == "add" {
            let text = stripped(b, "text")?;
            if text.is_empty() {
                return msg(false, tx("写下要做的事", "Write what to do first"));
            }
            let (to, group) = (stripped(b, "to")?, stripped(b, "group")?);
            let mode = at(b, "mode")
                .as_str()
                .filter(|m| matches!(*m, "remind" | "plain"))
                .unwrap_or("auto");
            let mut item = obj(json!({
                "id": new_id(), "text": text, "to": to, "group": group, "mode": mode,
                "status": "waiting", "created": now(), "note": "",
            }));
            if let Some(o) = at(b, OFFER_KEY).as_object().filter(|_| part) {
                let o = Offer::of_json(&Value::Object(o.clone()));
                item.extend(o.map(|o| (OFFER_KEY.to_string(), o.to_json())));
            }
            {
                let mut q = self.held();
                if q.iter().filter(|x| Self::pending(x)).count() >= KEEP {
                    // (what waits is never let go to make room: see `keep_last`)
                    return msg(
                        false,
                        tx(
                            &format!("排着的事已经有 {KEEP} 件了：先发掉或删掉一些"),
                            &format!("{KEEP} items are waiting already: send or delete some first"),
                        ),
                    );
                }
                let mut next = q.clone();
                next.push(item);
                self.commit(&mut q, next)?;
            }
            if mode == "plain" {
                return msg(
                    true,
                    tx(
                        &format!("{to} 正在做事：等它这一轮做完，把你的原话发给它"),
                        &format!(
                            "{to} is working: your words will be sent when it finishes this turn"
                        ),
                    ),
                );
            }
            let place = if to.is_empty() {
                let (zh, en) = if group.is_empty() {
                    (String::new(), String::new())
                } else {
                    (format!("{group} 组里"), format!(" in group {group}"))
                };
                tx(
                    &format!("等{zh}有会话空闲"),
                    &format!("wait for a free session{en}"),
                )
                .to_string()
            } else {
                tx(
                    &format!("等 {to} 空闲"),
                    &format!("wait for {to} to be free"),
                )
                .to_string()
            };
            let auto = mode == "auto";
            return msg(
                true,
                tx(
                    &(format!("排上了：{place}，")
                        + if auto {
                            "到时先由助手确认再发"
                        } else {
                            "到时提醒你"
                        }),
                    &(format!("Queued: {place}; ")
                        + if auto {
                            "the assistant checks it before sending"
                        } else {
                            "you will be reminded then"
                        }),
                ),
            );
        }
        let id = at(b, "id").clone();
        let (i, item) = {
            let q = self.held();
            let mut found = None;
            for (i, x) in q.iter().enumerate() {
                if py::eq(key(x, "id")?, &id) {
                    found = Some((i, x.clone()));
                    break;
                }
            }
            match found {
                Some(f) => f,
                None => return msg(false, tx("找不到这件排队的事", "Queued item not found")),
            }
        };
        let what = what.as_str().unwrap_or("");
        let mut sent_to = py::py_str(at(&item, "sent_to"));
        match what {
            "delete" | "drop" | "restore" | "edit" => {
                let mut q = self.held();
                let mut next = q.clone();
                {
                    let Some(j) = Self::find(&next, i, &id) else {
                        return msg(false, tx("找不到这件排队的事", "Queued item not found"));
                    };
                    if truthy(at(&next[j], "sending"))
                        || (what != "delete" && at(&next[j], "status") == "sent")
                    {
                        return msg(false, tx("已发出或正在发送", "Already sent or sending"));
                    }
                    if what == "delete" {
                        next.remove(j);
                        self.commit(&mut q, next)?;
                        return msg(true, tx("删掉了", "Deleted"));
                    }
                    let x = &mut next[j];
                    x.shift_remove("retry");
                    match what {
                        "drop" => {
                            let note = py::or(at(x, "note"), tx("你取消了", "You dropped it"));
                            x.insert("status".into(), "dropped".into());
                            x.insert("note".into(), note);
                        }
                        "restore" => {
                            x.extend(obj(json!({"status": "waiting", "note": "", "checked": 0})));
                        }
                        _ => {
                            // (`(b.get('text') or item['text']).strip()`)
                            let text = if truthy(at(b, "text")) {
                                stripped(b, "text")?
                            } else {
                                strip_value(key(x, "text")?)?
                            };
                            if at(x, "status") == "checking" {
                                x.insert("status".into(), "waiting".into());
                            }
                            x.insert("text".into(), text.into());
                            if b.contains_key("to") {
                                x.insert("to".into(), stripped(b, "to")?.into());
                            }
                        }
                    }
                }
                self.commit(&mut q, next)?;
            }
            "send" => {
                let name = py::or_ref(
                    at(b, "to"),
                    py::or_ref(at(&item, "to"), at(&item, "ready_to")),
                );
                let Some(s) = named(self.sessions.as_ref(), name) else {
                    return msg(
                        false,
                        tx("先选一个要发给的会话", "Pick a session to send to first"),
                    );
                };
                let text = at(&item, "text").as_str().unwrap_or("").to_string();
                let manual = self.manual.reserve(id.as_str().unwrap_or_default());
                if manual.is_none() || !self.sending(i, &item, &s)? {
                    return msg(
                        false,
                        tx(
                            "排队状态已变化，请刷新后查看",
                            "Queue item changed. Refresh to check its status.",
                        ),
                    );
                }
                let sent_at = now();
                let (ok, said, typed) = self.deliver_how(&s, &text)?;
                if !ok {
                    self.finish(
                        i,
                        &id,
                        obj(json!({"status":"ready","ready_to":name, "note":said})),
                    )?;
                    return msg(false, &said);
                }
                if typed {
                    self.said_down(&item, &s, &text, None, sent_at);
                }
                sent_to = py::py_str(at(&s, "name"));
                self.finish(
                    i,
                    &id,
                    obj(json!({
                        "status": "sent", "sent_to": at(&s, "name"), "sent_at": now(),
                        "note": tx("你手动发出", "Sent by you"),
                    })),
                )?;
            }
            _ => return msg(false, tx("不认识的操作", "Unknown action")),
        }
        let (zh, en) = match what {
            "delete" => ("删掉了".to_string(), "Deleted".to_string()),
            "drop" => ("不发了".into(), "Dropped".into()),
            "restore" => ("重新排上了".into(), "Queued again".into()),
            "edit" => ("改好了".into(), "Changed".into()),
            _ => (format!("发给了 {sent_to}"), format!("Sent to {sent_to}")),
        };
        msg(true, tx(&zh, &en))
    }
}

impl api::Queue for Queue {
    fn queue_act(&self, b: &Obj) -> anyhow::Result<Done> {
        self.act_as(b, true)
    }

    fn queue(&self) -> Vec<Obj> {
        self.held().clone()
    }
}

/// The queue's part: provided as `queue`, its action on the web side, its pass every eight seconds.
pub fn plugin() -> Rc<dyn Plugin> {
    plugin_fn(
        api::QUEUE,
        Inject::new(api::needs(api::QUEUE).iter().copied()),
        |ctx, _| {
            let cfg = ctx.get::<Config>(api::CONFIG)?;
            let model = ctx.get::<Arc<dyn api::Model>>(api::MODELS)?;
            let web = ctx.get::<Web>(api::WEB)?;
            let sessions = ctx.get::<Arc<dyn api::Sessions>>(api::SESSIONS)?;
            let summaries = ctx.get::<Arc<dyn api::Summaries>>(api::SUMMARIES)?;
            let kept = ctx.get::<Arc<dyn api::Kept>>(api::KEPT)?;
            let book = ctx.get::<sturnus_store::Book>(api::STORE)?;
            let queue = Arc::new(Queue::new(With {
                cfg,
                model: (*model).clone(),
                sessions: (*sessions).clone(),
                summaries: (*summaries).clone(),
                kept: (*kept).clone(),
                book,
            }));
            ctx.provide(api::QUEUE, Arc::new(queue.clone() as Arc<dyn api::Queue>))?;
            let q = queue.clone();
            part::action(
                ctx,
                &web,
                "queue",
                Arc::new(move |a| {
                    let b = a.body.as_object().cloned().unwrap_or_default();
                    // (what the Python's handler says of what `queue_act` raises: `ok, msg = False, repr(e)`)
                    Ok(q.act(&b)
                        .unwrap_or_else(|e| (false, Reply::Msg(repr_err(&e)))))
                }),
            )?;
            let q = queue.clone();
            part::looping(ctx, "queue", move || q.queue_loop())?;
            Ok(())
        },
    )
}
