//! What the plugin answers (`GET /api/todo`: the list; `?rev=` only whether it is still what the page has; `?brief=ID`
//! what a session is told of a task), what it is told (`POST /api/todo`), and the part as a built-in plugin.
//!
//! **An act is done once, and no older one after a newer.** A page that gets no answer asks again, and what it asked first
//! may still be on its way: so a page marks what it asks with its own mark (`from`) and a number that goes up (`n`). The
//! same number again is the same act: it is answered as it was, not done again. A lower one than the page's last for that
//! task is not done at all (`old`); its words, whose it is and the rest are counted each for itself.
//!
//! **A tick has a mark of its own** (`tick`), since the person thinks better of it while it is on its way, there and back:
//! what becomes of a mark is final (`Todo::tick`). A page takes back by their marks the ticks it asked for (`ticks`), and says
//! of a new one which of them it stands for (`instead`).

use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Map, Value, json};
use sturnus_base::{now, py, tx};
use sturnus_deck::api::{self, Done, Obj};
use sturnus_deck::deck_said::{Kind, Offer};
use sturnus_deck::part;
use sturnus_deck::web::{Answer, Asked, Reply, Web};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_store::Book;

use super::store::Task;
use super::{Around, Clock, No, Noted, Place, Seen, TODO, Todo, no};

/// Where the part's route stands among the routes (after the tools', 223).
const ORDER: u32 = 224;

/// The `do` words of the action.
pub const DOS: [&str; 11] = [
    "add", "set", "done", "undone", "skip", "later", "back", "give", "take", "delete", "restore",
];

impl Todo {
    /// `GET /api/todo`.
    pub fn answer(&self, a: &Asked) -> Answer {
        if let Some(id) = a.req.query("brief") {
            return match self.brief_of(&id) {
                Ok(mut v) => {
                    v["ok"] = json!(true);
                    Answer::json(a.req, &v, 200)
                }
                // (a refusal is an answer: the page says it)
                Err(n) => Answer::json(a.req, &json!({"ok": false, "msg": n.said()}), 200),
            };
        }
        if a.req.query("rev").is_some_and(|r| r == self.rev()) {
            let same = json!({"ok": true, "same": true, "now": self.now()});
            return Answer::json(a.req, &same, 200);
        }
        match self.view() {
            Ok(v) => Answer::json(a.req, &v, 200),
            Err(e) => {
                tracing::warn!("todo: the list could not be read: {e:#}");
                Answer::json(a.req, &json!({"ok": false}), 500)
            }
        }
    }

    /// `POST /api/todo`: what the person does, once each and in the order the page asked for it. The list as it is then
    /// comes with the answer, also with a refusal: what was refused is most often no longer as the page has it.
    pub fn act(&self, a: &Asked) -> anyhow::Result<Done> {
        let empty = Map::new();
        let b = a.body.as_object().unwrap_or(&empty);
        let word = |k: &str| b.get(k).and_then(Value::as_str).unwrap_or("");
        let (id, from) = (word("id"), word("from"));
        let n = b.get("n").and_then(Value::as_u64);
        let n = n.filter(|n| *n > 0 && !from.is_empty() && from.len() <= 40 && id.len() <= 40);
        let _turn = self.turn(id);
        // (its words, whose it is and what else is asked of it do not wait for each other: a page that is closed sends them
        // at once, and the later one may be here first; one that was put on another day meanwhile is given all the same)
        let what = word("do");
        let of = match what {
            "set" if crate::only_words(b) => format!("{id} words"),
            "give" | "take" => format!("{id} who"),
            _ => id.to_string(),
        };
        let last = n.and_then(|_| self.with(|l| l.asked_last(from, &of)));
        let got = match (n, last) {
            (Some(n), Some((last, _))) if n < last => Ok(json!({"id": id, "old": true})),
            (Some(n), Some((last, Some(did)))) if n == last => Ok(did),
            _ => {
                let got = self.asked_of(b);
                if let Some(n) = n {
                    self.with(|l| l.keep_asked(from, &of, n, got.as_ref().ok().cloned()));
                }
                got
            }
        };
        // (the list could not be read just now: what was done is done, and the page asks again by itself)
        let view = self.view().unwrap_or(Value::Null);
        let (ok, mut v) = match got {
            Ok(v) => (true, v),
            Err(n) => (false, json!({"msg": n.said()})),
        };
        v["view"] = view;
        let v = v.as_object().cloned().unwrap_or_default();
        Ok((ok, Reply::Data(v)))
    }

    /// One act, done.
    fn asked_of(&self, b: &Map<String, Value>) -> Result<Value, No> {
        let word = |k: &str| b.get(k).and_then(Value::as_str).unwrap_or("");
        let (id, seen) = (word("id"), Seen::of(b));
        let one = |t: Task| json!({"id": t.id});
        match word("do") {
            "add" => self.add(b, "").map(one),
            "set" => self.set(id, b).map(one),
            "done" => match marks(b, "tick").first() {
                Some(m) => {
                    let did = self.tick(id, &seen, m, &marks(b, "instead"))?;
                    Ok(did.map_or(json!({"id": id, "off": true}), one))
                }
                None => self.done_for(id, &seen, "").map(one),
            },
            "undone" if b.contains_key("ticks") => {
                let was = self.untick(id, &marks(b, "ticks"))?;
                Ok(was.map_or(json!({"id": id, "none": true}), one))
            }
            "undone" => self.undone(id, &seen).map(one),
            "skip" => self.skip(id, &seen).map(one),
            "later" => {
                let ids: Vec<String> = b
                    .get("ids")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .take(500)
                    .collect();
                self.later(&ids).map(|was| json!({"was": was}))
            }
            "back" => {
                let was = b.get("was").and_then(Value::as_array);
                self.back(was.map_or(&[], |v| &v[..v.len().min(500)]))
                    .map(|n| json!({"n": n}))
            }
            "give" => {
                let tell = b.get("tell") == Some(&Value::Bool(true));
                self.give(id, word("kept"), tell, &seen).map(one)
            }
            "take" => self.take(id, &seen).map(one),
            "delete" => self.delete(id, &seen).map(one),
            "restore" => self.restore(id).map(one),
            _ => Err(no("不知道要做什么", "Unknown action")),
        }
    }
}

/// The marks of ticks that K of B names, one or several: none that is no mark of a page's.
fn marks<'a>(b: &'a Map<String, Value>, k: &str) -> Vec<&'a str> {
    let v = match b.get(k) {
        Some(Value::Array(v)) => &v[..v.len().min(50)],
        Some(v) => std::slice::from_ref(v),
        None => &[],
    };
    let words = v.iter().filter_map(Value::as_str);
    words.filter(|m| (1..=40).contains(&m.len())).collect()
}

// ---------- what the list needs of the deck: the deck's own ----------

pub struct Real {
    pub matters: Arc<dyn api::Matters>,
    pub sessions: Arc<dyn api::Sessions>,
}

impl Real {
    /// The session IS says it is, as it runs: what a task is sent to, and who says that there is something to look at of
    /// it, are found in the same way. (A run another session started is listed with that one's id, and one that is over
    /// with its own: neither is the one meant. One its agent has registered comes before a terminal alone, and that before
    /// one whose agent is still to begin.)
    fn running(&self, is: impl Fn(&Obj) -> bool) -> Option<Obj> {
        let all = self.sessions.everyone();
        let run = all.iter().filter(|s| {
            is(s)
                && !s.get("parent_id").is_some_and(py::truthy)
                && !matches!(word(s, "state").as_str(), "gone" | "ended")
        });
        let is = |s: &Obj, k: &str| s.get(k).is_some_and(py::truthy);
        run.min_by_key(|s| (is(s, "starting"), is(s, "unknown")))
            .cloned()
    }

    /// The matters as the desk has them, those put away or made one with another marked.
    fn shown(&self) -> Vec<(Place, bool)> {
        let rec = self.matters.record();
        rec._titles_now()
            .unwrap_or_default()
            .iter()
            .map(|m| {
                let key = py::text(py::get(m, "key"));
                let repo = py::get(m, "kind") == "repo" && key.starts_with('/');
                let away = py::truthy(py::get(m, "hidden")) || py::truthy(py::get(m, "into_"));
                let place = Place {
                    id: py::text(py::get(m, "id")),
                    name: py::text(&py::or(py::get(m, "title"), py::basename(&key))),
                    folder: if repo { key } else { String::new() },
                };
                (place, away)
            })
            .collect()
    }
}

fn word(s: &Obj, k: &str) -> String {
    py::text(s.get(k).unwrap_or(&Value::Null))
}

impl Around for Real {
    fn places(&self) -> Vec<Place> {
        self.shown()
            .into_iter()
            .filter(|(p, away)| !away && !p.folder.is_empty())
            .map(|(p, _)| p)
            .collect()
    }

    fn place(&self, id: &str) -> Option<Place> {
        if id.is_empty() {
            return None;
        }
        let rec = self.matters.record();
        let real = rec.real(&rec.rows().ok()?, id);
        self.shown()
            .into_iter()
            .map(|(p, _)| p)
            .find(|p| p.id == real)
    }

    fn place_of_folder(&self, folder: &str) -> Option<Place> {
        let rec = self.matters.record();
        let root = rec.roots.project(folder).filter(|r| !r.is_empty())?;
        self.place(&sturnus_matters::Matters::mid("repo", &root))
    }

    fn kept_of(&self, name: &str) -> Option<String> {
        let known = |s: &Obj| !s.get("unknown").is_some_and(py::truthy);
        let s = self.running(|s| known(s) && !name.is_empty() && word(s, "name") == name)?;
        let kept = Some(word(&s, "kept")).filter(|k| !k.is_empty())?;
        // (one conversation gone on with in two windows: it is the one of them that words for it are sent to)
        let one = self.running(|s| word(s, "kept") == kept)?;
        (one.get("id") == s.get("id")).then_some(kept)
    }

    fn say(&self, kept: &str, text: &str, by_deck: bool) -> Result<(), String> {
        let Some(s) = self.running(|s| word(s, "kept") == kept) else {
            return Err(tx(
                "这条会话现在没在运行：先让它继续，再交给它",
                "That session is not running now: go on with it first, then give it the task",
            )
            .to_string());
        };
        // (what stands in its terminal is the person's setup command, or an agent that has not begun)
        if s.get("starting").is_some_and(py::truthy) {
            return Err(tx(
                "这条会话还在启动：等它起来，再交给它",
                "That session is still starting: give it the task once it is up",
            )
            .to_string());
        }
        let mut b = Obj::new();
        b.insert("id".into(), s.get("id").cloned().unwrap_or(Value::Null));
        b.insert("text".into(), json!(text));
        if by_deck && let Some(o) = Offer::of(Kind::Task, text, now()) {
            b.insert(sturnus_deck::sessions::SAID_KEY.into(), o.to_json());
        }
        let said = |r: Reply| match r {
            Reply::Msg(m) => m,
            Reply::Data(d) => d
                .get("msg")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        };
        match self.sessions.say(&b) {
            Ok((true, _)) => Ok(()),
            Ok((false, r)) => Err(said(r)),
            Err(e) => Err(py::head(&format!("{e:#}"), 200).to_string()),
        }
    }

    fn noted(&self, id: &str) -> Option<Noted> {
        let t = sturnus_mail::tasks::task_get(id).ok()?;
        let word = |k: &str| {
            t.get(k)
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string()
        };
        let note: Vec<String> = [word("now"), word("next")]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect();
        // (a project's scope is a key made of its folder; a workspace's is none of the desk's projects)
        let scope = word("scope");
        let rec = self.matters.record();
        let rows = rec.rows().unwrap_or_default();
        let mut repos = rows.iter().filter(|(_, m)| py::get(m, "kind") == "repo");
        let of = repos.find(|(_, m)| (rec.key_of)(&py::text(py::get(m, "key"))) == scope);
        let matter = of
            .and_then(|(id, _)| self.place(id))
            .map(|p| p.id)
            .unwrap_or_default();
        Some(Noted {
            title: word("title"),
            note: note.join("\n"),
            matter,
        })
    }
}

// ---------- the part as a plugin ----------

/// What the plugin is made with beside what the kernel gives it: the deck's clock (a test gives its own).
pub struct Parts {
    pub clock: Clock,
}

impl Parts {
    pub fn real() -> Parts {
        Parts {
            clock: Arc::new(now),
        }
    }
}

/// The plugin as the deck's built-in plugins are described (`sturnus_deck::builtins`).
pub fn builtin() -> sturnus_deck::builtins::Builtin {
    sturnus_deck::builtins::Builtin {
        id: TODO,
        name: ("任务", "Tasks"),
        about: (
            "你自己的任务清单：今天、这周、以后要做的事，不一定和代码有关；能交给 agent 的，从这里交出去，做好了你来勾。\
             总览、项目页和桌面上也看得到。关掉后，「任务」回到只有 agent 自己记的那一页，你的清单留着。",
            "Your own list: what is to be done today, this week and later, of a project or not. What an agent can do is \
             given to one from here, and you tick it off. It shows on the overview, on a project’s page and on the desk \
             too. Switched off, “Tasks” is the page of what agents noted alone; your list is kept.",
        ),
        routes: &[("GET", "/api/todo")],
        actions: &[TODO],
        views: &[],
        dos: &DOS,
        files: &[
            ("todo.css", include_str!("../web/todo.css")),
            ("todo.js", include_str!("../web/todo.js")),
        ],
        blurb: super::cli::BLURB,
        help: super::cli::HELP,
        usual_on: true,
        plugin: Box::new(|| plugin(Parts::real())),
        off: None,
    }
}

/// The part, with its route, its action and its loop.
pub fn plugin(parts: Parts) -> Rc<dyn Plugin> {
    let needs = Inject::new([api::STORE, api::WEB, api::SESSIONS, api::MATTERS]);
    plugin_fn(TODO, needs, move |ctx, _| {
        let book = ctx.get::<Book>(api::STORE)?;
        let web = ctx.get::<Web>(api::WEB)?;
        let sessions = ctx.get::<Arc<dyn api::Sessions>>(api::SESSIONS)?;
        let matters = ctx.get::<Arc<dyn api::Matters>>(api::MATTERS)?;
        let around = Real {
            matters: (*matters).clone(),
            sessions: (*sessions).clone(),
        };
        let todo = Todo::new(book, parts.clock.clone(), Arc::new(around))?;
        let t = todo.clone();
        part::route_exact(
            ctx,
            &web,
            ORDER,
            "GET",
            "/api/todo",
            Arc::new(move |a| t.answer(a)),
        )?;
        let t = todo.clone();
        part::action(ctx, &web, TODO, Arc::new(move |a| t.act(a)))?;
        part::looping(ctx, "todo-asked", move || todo.asked_pass())?;
        Ok(())
    })
}
