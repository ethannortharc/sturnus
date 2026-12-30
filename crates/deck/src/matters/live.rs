//! How the sessions stand as the matters are told, the tasks, words sent to a matter, and the pages sessions show.
//! (`matters_live` 5151, `matters_tasks` 5170, `show_page` 5380, `matter_say` 5416, `matter_session` 5450, `shown`
//! 5461, `reads` 5468. `matters_live` words a prompt by `phone_said` and `phone_question`, which are the phone's
//! file's, as in the Python.)

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use sturnus_base::{py, py_len, py_slice, tx};
use sturnus_matters::Matters;

use super::{Desk, data, dict, lock, r_obj, said, stripped, with};
use crate::api::{Done, Obj};
use crate::config::model_for;
use crate::phone::{phone_question, phone_said};
use crate::util::{busy_back, needs_person, record_trouble};
use crate::web::Reply;

impl Desk {
    /// How each session that lasts stands now, as the matters are told: at a prompt of its own (with what it asks),
    /// working, replied and not read, idle, or stopped; and a line on what it is doing.
    pub fn matters_live(&self) -> Obj {
        let everyone = self.sessions.everyone();
        let mut rows: HashMap<&str, &Obj> = HashMap::new();
        for s in everyone.iter() {
            if let Some(id) = py::at(s, "id").as_str() {
                rows.insert(id, s);
            }
        }
        let mut out = Obj::new();
        for (kid, k) in self.kept.kept().iter() {
            let empty = Obj::new();
            let k = k.as_object().unwrap_or(&empty);
            let live = py::at(k, "live");
            let mut l = if py::truthy(live) {
                live.as_str().and_then(|id| rows.get(id).copied())
            } else {
                None
            };
            if l.is_some_and(|l| matches!(py::at(l, "state").as_str(), Some("gone" | "ended"))) {
                l = None;
            }
            let st = match l {
                Some(l) if needs_person(l) => "prompt",
                Some(l) if py::at(l, "state") == "working" => "working",
                _ if py::truthy(py::at(k, "unseen")) => "unseen",
                // (its turn over and read, and what it started goes on)
                Some(l) if busy_back(l) => "working",
                Some(_) => "idle",
                None => "stopped",
            };
            let mut ask = Value::String(String::new());
            if let (Some(l), "prompt") = (l, st) {
                let a = Some(py::at(l, "asking"))
                    .filter(|a| a.is_object())
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let tool = py::or_ref(
                    py::or_ref(py::get(&a, "tool"), py::at(l, "tool")),
                    &Value::Null,
                )
                .clone();
                let tool = if py::truthy(&tool) { tool } else { json!("") };
                let inp = py::or(py::get(&a, "input"), json!({}));
                let q = if tool == "AskUserQuestion" {
                    phone_question(&inp)
                } else {
                    None
                };
                ask = if let Some((question, _)) = q {
                    json!(question)
                } else if tool == "ExitPlanMode" {
                    let plan = if inp.is_object() {
                        py::text(py::get(&inp, "plan"))
                    } else {
                        String::new()
                    };
                    json!(py_slice(&plan, 0, 300))
                } else if py::truthy(py::get(&a, "tool")) {
                    json!(phone_said(&tool, &inp))
                } else {
                    py::or(py::at(l, "waiting_for"), tool)
                };
            }
            let lv = l.cloned().unwrap_or_default();
            let line = py::or(py::or_ref(py::at(&lv, "summary"), py::at(k, "note")), "");
            let at = py::max(&py::or(py::at(k, "at"), 0), &py::or(py::at(&lv, "at"), 0));
            let live = match l {
                Some(l) => py::at(l, "id").clone(),
                None => Value::Null,
            };
            let mut one = dict(&[
                ("st", json!(st)),
                ("line", line),
                ("at", at),
                ("ask", py::or(&ask, "")),
                ("replied", py::at(k, "replied").clone()),
                ("live", live),
            ]);
            // (a window in which nothing was said is in no list, a project's neither)
            if py::truthy(py::at(k, "unsaid")) {
                one.insert("unsaid".into(), true.into());
            }
            // (`working` by what it started alone: its turn is over, and it takes words)
            if st == "working" && l.is_some_and(busy_back) {
                one.insert("back".into(), true.into());
            }
            out.insert(kid.clone(), Value::Object(one));
        }
        out
    }

    /// Every task there is, the done and the put-away too (a matter's way is made of them): read at most every five
    /// seconds.
    pub fn matters_tasks(&self) -> Arc<Vec<Value>> {
        let (at, got) = lock(&self.tasks_got).clone();
        if self.now() - at <= 5.0 {
            return got;
        }
        let got = match (self.world.tasks_query)() {
            Ok(ts) => Arc::new(ts),
            Err(e) if record_trouble(&e) => got,
            // (what is no error of the record or the system: the Python's goes up to its caller, and the tasks are read
            // again at the next asking. Here what was read last is given, and the same holds)
            Err(e) => {
                tracing::warn!("the tasks could not be read: {e:#}");
                return got;
            }
        };
        *lock(&self.tasks_got) = (self.now(), got.clone());
        got
    }

    /// Words for a matter: they go to the session that works on it. The one at work or idle in a terminal gets them
    /// as typed; with none running, the one that worked on it last and whose folder is still there goes on with them;
    /// with none at all, a new one begins in the matter's folder. One sending at a time, and by where every word said
    /// up to this moment went: words typed into a session cannot be taken back.
    pub fn matter_say(&self, mid: &str, text: &Value, exact: bool) -> anyhow::Result<Done> {
        self.matter_say_as(mid, text, exact, None)
    }

    /// `matter_say`, of words COMPOSED says Sturnus composed (the bot's draft, `deck_said::Offer`): written down as
    /// such where they go in, as a running session's typed words (its `say`) or a session's first words.
    pub fn matter_say_as(
        &self,
        mid: &str,
        text: &Value,
        exact: bool,
        composed: Option<&crate::deck_said::Offer>,
    ) -> anyhow::Result<Done> {
        let text = stripped(text)?;
        // (a session's first words, gone in: written down by what Sturnus composed of them)
        let first_words = |kid: &Value, at_: f64| {
            if let (Some(o), Some(kid)) = (composed, kid.as_str()) {
                crate::deck_said::record_offered(&self.book, o, kid, &text, at_);
            }
        };
        if text.is_empty() {
            return Ok(said(false, tx("先写要说的话", "Write what to say first")));
        }
        // (held from reading where the words would go until they have gone: two requests must not both find no
        // session running and start two. Nothing the calls below make takes it again)
        let _one = super::lock(&self.matter_lock);
        let live = self.matters_live();
        let lv = Value::Object(live.clone());
        let Some(v) = self
            .matters
            .view(mid, &lv, &[], Some(self.now()), true)?
            .filter(py::truthy)
        else {
            return Ok(said(false, tx("没有这件事", "No such matter")));
        };
        if exact && py::get(&v, "id") != mid {
            // (EXACT: for this very matter. One merged into another meanwhile is not that one any more)
            return Ok(said(
                false,
                tx(
                    "这件事刚被并进了别的事，这次没有发：到那件事里再发",
                    "This matter was merged into another just now: nothing was sent. Send it from there",
                ),
            ));
        }
        let ss = unarchived(&v);
        let live_of = |x: &Obj| -> Value {
            let kid = py::at(x, "kept");
            kid.as_str()
                .and_then(|k| live.get(k))
                .map(|l| py::get(l, "live").clone())
                .unwrap_or(Value::Null)
        };
        let at_prompt = ss.iter().find(|x| py::at(x, "st") == "prompt");
        let run = ss.iter().find(|x| {
            matches!(
                py::at(x, "st").as_str(),
                Some("working" | "idle" | "unseen")
            ) && py::truthy(&live_of(x))
        });
        if let Some(run) = run {
            let mut b = Obj::new();
            b.insert("id".into(), live_of(run));
            b.insert("text".into(), json!(text));
            if let Some(o) = composed {
                b.insert(crate::sessions::SAID_KEY.into(), o.to_json());
            }
            let (ok, r) = self.sessions.say(&b)?;
            return Ok(if ok {
                (
                    true,
                    Reply::Data(with(
                        r_obj(&r),
                        &[
                            ("kept", py::at(run, "kept").clone()),
                            ("session", py::at(run, "title").clone()),
                        ],
                    )),
                )
            } else {
                (false, r)
            });
        }
        if let Some(x) = at_prompt {
            let title = py::py_str(py::at(x, "title"));
            return Ok(data(
                false,
                json!({
                    "msg": tx(
                        &format!("「{title}」停在一个提示上，先回答它"),
                        &format!("“{title}” is stopped at a prompt: answer it first"),
                    ),
                    "kept": py::at(x, "kept"),
                }),
            ));
        }
        // (a stopped one goes on where it worked: one whose folder is gone, a worktree merged and cleared, cannot; nor
        // can one of Cursor's)
        let there = |kid: &Value| {
            let k = kid
                .as_str()
                .and_then(|kid| self.kept.kept_of(kid))
                .unwrap_or_default();
            let folder = py::or_ref(
                py::or_ref(py::at(&k, "wt"), py::at(&k, "folder")),
                &Value::Null,
            );
            py::at(&k, "kind") != crate::kept::CURSOR && py::isdir(&py::text(folder))
        };
        let last = ss
            .iter()
            .find(|x| py::at(x, "st") == "stopped" && there(py::at(x, "kept")));
        if let Some(last) = last {
            let kid = py::py_str(py::at(last, "kept"));
            let sent_at = sturnus_base::now();
            let (ok, r) = self.kept.launch(&kid, &text, "", "", false)?;
            if ok {
                first_words(py::at(last, "kept"), sent_at);
            }
            return Ok(if ok {
                (
                    true,
                    Reply::Data(with(
                        r_obj(&r),
                        &[
                            ("kept", py::at(last, "kept").clone()),
                            ("session", py::at(last, "title").clone()),
                            ("how", json!("start")),
                        ],
                    )),
                )
            } else {
                (false, r)
            });
        }
        let folder = py::get(&v, "folder");
        if py::truthy(folder) && py::isdir(&py::py_str(folder)) {
            let b = dict(&[
                ("kind", py::or(&self.cfg.get("new_kind"), "claude")),
                ("cwd", folder.clone()),
                ("prompt", json!(text)),
            ]);
            let sent_at = sturnus_base::now();
            let (ok, r) = self.kept.new_session(&b)?;
            if ok {
                first_words(py::at(&r_obj(&r), "kept"), sent_at);
            }
            return Ok(if ok {
                (
                    true,
                    Reply::Data(with(r_obj(&r), &[("how", json!("start"))])),
                )
            } else {
                (false, r)
            });
        }
        Ok(said(
            false,
            tx(
                "这件事还没有能接着做的会话，也没有文件夹：先在一个文件夹里开一条会话",
                "This matter has no session that can go on and no folder: start a session in a folder first",
            ),
        ))
    }

    /// The session of a matter that is shown when the person asks for it: the one their words for the matter would go
    /// to (one running, in a terminal or not), else one stopped at a prompt, else the one that worked on it last. Its
    /// record's id, or '' for a matter that has none.
    pub fn matter_session(&self, mid: &str) -> anyhow::Result<Value> {
        let live = self.matters_live();
        let v = self.matters.view(
            mid,
            &Value::Object(live.clone()),
            &[],
            Some(self.now()),
            true,
        )?;
        let ss = v.as_ref().map(unarchived).unwrap_or_default();
        let running = |x: &&Obj| {
            matches!(
                py::at(x, "st").as_str(),
                Some("working" | "idle" | "unseen")
            ) && py::at(x, "kept")
                .as_str()
                .and_then(|k| live.get(k))
                .is_some_and(|l| py::truthy(py::get(l, "live")))
        };
        let pick = ss
            .iter()
            .find(running)
            .or_else(|| ss.iter().find(|x| py::at(x, "st") == "prompt"))
            .or_else(|| ss.first());
        Ok(pick.map_or_else(|| json!(""), |x| py::at(x, "kept").clone()))
    }

    /// What the page is told to show. The sessions' card of one matter names the session that is that matter's.
    pub fn shown(
        &self,
        card: &Value,
        span: &Value,
        matter: &Value,
        page: Option<Value>,
        why: &Value,
    ) -> anyhow::Result<Obj> {
        let mut out = dict(&[
            ("kind", json!("show")),
            ("card", card.clone()),
            ("span", span.clone()),
            ("matter", matter.clone()),
        ]);
        if let Some(page) = page {
            out.insert("page".into(), page);
        }
        out.insert("why".into(), why.clone());
        if card == "sessions" && py::truthy(matter) {
            out.insert("kept".into(), self.matter_session(&py::py_str(matter))?);
        }
        Ok(out)
    }

    /// Whether the model of a role may be given the person's words and the record to read: only one that runs with no
    /// tools (Claude Code as it is called here, or a plain model address). Pi and Codex come with a shell.
    pub fn reads(&self, role: &str) -> bool {
        let m = model_for(&self.cfg.all(), role).unwrap_or_default();
        matches!(py::at(&m, "source").as_str(), Some("claude" | "api"))
    }

    /// A web page a session wants in front of the person (`amail show`): kept as a page of the matter it belongs to,
    /// and told to the bot's page, which puts it on the desk as a card. The matter: the one named; else the repository
    /// of the folder the session stood in, the one that has this address (or one beside it) already, or where the
    /// session's last words went; never one the person put away. With none found, the page is shown all the same, as
    /// nobody's. A session adds pages and moves its own: what the person gave a matter it does not change
    /// (`Matters.product_set`). What was noted of it, or None for what is no address to show (not http or https, or
    /// this deck itself). Every text of it is kept as text that can be sent: what cannot be written is left out.
    pub fn show_page(
        &self,
        r: &Obj,
        ss: Option<&Obj>,
        now: Option<f64>,
    ) -> anyhow::Result<Option<Obj>> {
        let m = &self.matters;
        let now = now.filter(|t| *t != 0.0).unwrap_or_else(|| self.now());
        let text = |v: &Value, most: usize| -> String {
            let s = v.as_str().unwrap_or("");
            let kept: String = s
                .chars()
                .filter(|ch| *ch as u32 >= 32 && *ch as u32 != 127)
                .collect();
            py_slice(&kept, 0, most).to_string()
        };
        let (url, name, frm) = (
            Matters::web_address(py::at(r, "url")),
            Matters::page_name(py::at(r, "name")),
            text(py::at(r, "from"), 80),
        );
        let (Some(url), Some(name)) = (url.filter(|u| !u.is_empty()), name) else {
            return Ok(None);
        };
        if py_len(&url) > 1992 || self.pages.is_deck(&url) {
            return Ok(None);
        }
        let netloc = |u: &str| -> anyhow::Result<String> {
            py::urlsplit(u)
                .map(|s| py::lower(&s.netloc))
                .map_err(|e| py::raise("ValueError", e))
        };
        let (u_netloc, rows) = (netloc(&url)?, m.rows()?);
        let s = ss
            .and_then(|ss| ss.get(&frm))
            .filter(|s| py::truthy(s))
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let there = |mid: &str| {
            !mid.is_empty()
                && rows
                    .get(mid)
                    .is_some_and(|row| !py::truthy(py::get(row, "hidden")))
        };
        let mut mid = if py::truthy(py::at(r, "for")) {
            m.named(&text(py::at(r, "for"), 80), Some(&rows))?
                .unwrap_or_default()
        } else {
            String::new()
        };
        if !there(&mid) {
            // (the repository of the folder the session stood in: before an address seen before, as a port is used by
            // one thing, then by another)
            let cwd = Some(text(py::at(r, "cwd"), 4096))
                .filter(|c| !c.is_empty())
                .unwrap_or_else(|| text(py::at(&s, "cwd"), 4096));
            mid = match m.roots.project(&cwd) {
                Some(root) if !root.is_empty() => m.real(&rows, &Matters::mid("repo", &root)),
                _ => String::new(),
            };
        }
        if !there(&mid) {
            // (a page some matter has already, or one beside it: the same host and port)
            let pages = m.book.read(|c| {
                sturnus_store::dicts(
                    c,
                    "SELECT matter, url FROM pages ORDER BY (url = ?) DESC, at DESC",
                    [&url],
                )
            })?;
            let mut had = Vec::new();
            for x in &pages {
                let xu = py::text(py::at(x, "url"));
                // (an address urlsplit refuses, as only a record changed by hand holds, is beside nothing. Fixed in
                // 0.45.1: it raised ValueError, and no page could be shown while it was there)
                if xu == url || netloc(&xu).is_ok_and(|n| n == u_netloc) {
                    had.push(py::py_str(py::at(x, "matter")));
                }
            }
            mid = had
                .iter()
                .map(|h| m.real(&rows, h))
                .find(|h| there(h))
                .unwrap_or_default();
        }
        if !there(&mid) {
            let sid = py::at(&s, "id");
            let kid = if py::truthy(sid) {
                self.kept
                    .kept()
                    .iter()
                    .find(|(_, k)| py::eq(py::get(k, "live"), sid))
                    .map(|(kid, _)| kid.clone())
                    .unwrap_or_default()
            } else {
                String::new()
            };
            mid = if kid.is_empty() {
                String::new()
            } else {
                m.of_kept(&kid)?
            };
        }
        let near = self.pages.is_near(&url);
        // (each at a moment of its own: the page tells those it has seen from those it has not by it. Held until the
        // page is among them, so that two shown at one moment are two moments)
        let mut shows = lock(&self.shows);
        let last = shows
            .iter()
            .filter_map(|x| py::num(py::at(x, "at")))
            .fold(None, |a: Option<f64>, t| Some(a.map_or(t, |a| a.max(t))))
            .unwrap_or(0.0);
        let now = now.max(last + 0.001);
        let by = if frm.is_empty() { "a session" } else { &frm };
        let kept_it = there(&mid)
            && m.product_set(&mid, &json!(url), &json!(name), None, by, Some(now), !near)?;
        let mut name = json!(name);
        if kept_it {
            // (the name the page has now: one it had already, or one of its own beside the person's)
            if let Some(p) = m.product(&mid)?.as_ref().and_then(|p| {
                py::get(p, "pages")
                    .as_array()
                    .and_then(|ps| ps.iter().find(|x| py::get(x, "url") == url.as_str()))
                    .map(|x| py::get(x, "name").clone())
            }) {
                name = p;
            }
        }
        let id: String = Sha1::digest(format!("{}\x1f{url}", py::float_repr(now)).as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let ev = dict(&[
            ("id", json!(format!("w-{}", &id[..10]))),
            ("at", json!(now)),
            ("url", json!(url)),
            ("name", name),
            ("matter", json!(if kept_it { mid.as_str() } else { "" })),
            ("from", json!(frm)),
            ("title", json!(text(py::at(&s, "title"), 80))),
            ("near", json!(near)),
        ]);
        let mut kept: Vec<Obj> = shows
            .iter()
            .filter(|x| {
                py::at(x, "url") != url.as_str()
                    && now - py::num(py::at(x, "at")).unwrap_or(0.0) < 43200.0
            })
            .cloned()
            .collect();
        let cut = kept.len().saturating_sub(11);
        kept.drain(..cut);
        kept.push(ev.clone());
        *shows = kept;
        Ok(Some(ev))
    }
}

/// `[x for x in v['sessions'] if not x['archived']]`
fn unarchived(v: &Value) -> Vec<Obj> {
    py::get(v, "sessions")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .filter(|x| !py::truthy(py::at(x, "archived")))
        .cloned()
        .collect()
}
