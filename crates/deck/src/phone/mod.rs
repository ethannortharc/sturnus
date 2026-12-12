//! `phone`: the phone's side. (`sturnus` 6967 to 7422: what waits on the person and the answers a phone may give
//! (Columba: `phone_said`, `phone_question`, `phone_keys_reach`, `phone_items`, `phone_summary`, `phone_view`,
//! `phone_prompt`, `phone_now`, `phone_answer`), and the Sturnus phone app's view of this machine (`app_attention`,
//! `app_standing`, `app_title`, `app_view`, `no_stir`, `app_lasting`, `app_places`, `app_session`, `app_kept_page`,
//! `app_state`); the routes `/api/app/state`, `/api/app/session`, `/api/phone/summary`, `/api/phone/inbox`, and the
//! posted `/api/phone/actions/…` and `/api/app/pair` of `Handler`.)
//!
//! The Python's functions take the deck as their first argument; here they are methods of `PhoneSide`, which holds the
//! parts they read (the sessions' state, the summaries' stories, the tasks, the sessions that last, the record) and
//! what it needs of the world: what Claude Code's registry and amail's board say this moment (`phone_now`), the
//! tailnet's name for this machine, the program's version. The functions that take no deck are free functions here
//! too.

mod app;
mod items;
mod routes;

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use serde_json::Value;
use sturnus_base::{now, py, tx};
use sturnus_store::{Book, No};

use crate::access::Access;
use crate::api::{self, Obj};
use crate::sessions::{at, has, text_at};
use crate::tailnet::Tailnet;
use crate::util::at_menu;
use crate::web::Reply;

pub use app::{
    APP_KEPT, APP_PROJECTS, APP_WORKS, app_attention, app_lasting, app_places, app_standing,
    app_title, no_stir,
};
pub use items::{
    PHONE_HIDDEN, phone_field, phone_items, phone_keys_reach, phone_question, phone_said,
    phone_summary,
};
pub use routes::{Parts, plugin};

static EMPTY: LazyLock<Obj> = LazyLock::new(Obj::new);

/// `(v or {})` of what is to be a dict: the dict, or an empty one for anything else.
pub(crate) fn obj_of(v: &Value) -> &Obj {
    v.as_object().unwrap_or(&EMPTY)
}

/// `for x in v or []`: the items of a list, or none.
pub(crate) fn list_of(v: &Value) -> &[Value] {
    match v {
        Value::Array(a) => a,
        _ => &[],
    }
}

/// What Claude Code's registry and amail's board say of a session this moment: (its entry in the registry, for Claude
/// Code's own; its entry on the board, or `{}`).
pub type Now = Arc<dyn Fn(&Obj) -> anyhow::Result<(Option<Obj>, Obj)> + Send + Sync>;

/// "What Claude Code's registry and amail's board say of a session this moment, not at the last collect." (7365)
pub fn phone_now(s: &Obj) -> anyhow::Result<(Option<Obj>, Obj)> {
    let name = at(s, "name");
    let lines = if text_at(s, "kind") == "claude" {
        sturnus_mail::claude_sessions()
    } else {
        vec![]
    };
    let reg = lines.iter().find(|x| py::eq(at(x, "name"), name)).cloned();
    let board = sturnus_mail::board()?;
    let raw = name
        .as_str()
        .and_then(|n| board.get(n))
        .filter(|e| py::truthy(e))
        .and_then(Value::as_object)
        // (an entry under its name that tells of another live session's conversation is that session's: what it
        // asks is not this one's question, and an answer to it must not be typed into this one's pane)
        .filter(|e| {
            !reg.as_ref().is_some_and(|r| {
                at(e, "session") != at(r, "sessionId")
                    && sturnus_mail::of_another(e, py::int_of(at(r, "pid")), &lines)
            })
        })
        .cloned()
        .unwrap_or_default();
    Ok((reg, raw))
}

/// What the part is made with: the parts below it, and the world.
pub struct With {
    pub book: Arc<Book>,
    pub access: Arc<Access>,
    /// This machine on its tailnet (the web side's knowledge of it): its name is the machine's name on the phone.
    pub tailnet: Arc<dyn Tailnet>,
    pub sessions: Arc<dyn api::Sessions>,
    pub summaries: Arc<dyn api::Summaries>,
    pub tasks: Arc<dyn api::Tasks>,
    pub kept: Arc<dyn api::Kept>,
    /// `phone_now`.
    pub now: Now,
    /// The program's version, as the phone is told it (`VERSION`).
    pub version: String,
}

/// The phone's side.
pub struct PhoneSide {
    pub(crate) book: Arc<Book>,
    pub(crate) access: Arc<Access>,
    pub(crate) tailnet: Arc<dyn Tailnet>,
    pub(crate) sessions: Arc<dyn api::Sessions>,
    pub(crate) summaries: Arc<dyn api::Summaries>,
    pub(crate) tasks: Arc<dyn api::Tasks>,
    pub(crate) kept: Arc<dyn api::Kept>,
    now: Now,
    pub(crate) version: String,
    /// `PHONE_LOCK` (one answer at a time: two taps arriving together must not both type) over `PHONE_DONE` (item id →
    /// when it was answered: the state seen is up to a collect old, so a repeat is refused meanwhile). Held while an
    /// answer is typed or said, as the Python holds it: the parts it calls then (`kept`'s `type_in`, the sessions'
    /// `say`) never call back into an answer, and `phone_prompt`, which `kept` calls, does not take it.
    done: Mutex<HashMap<String, f64>>,
}

impl PhoneSide {
    pub fn new(with: With) -> PhoneSide {
        PhoneSide {
            book: with.book,
            access: with.access,
            tailnet: with.tailnet,
            sessions: with.sessions,
            summaries: with.summaries,
            tasks: with.tasks,
            kept: with.kept,
            now: with.now,
            version: with.version,
            done: Mutex::new(HashMap::new()),
        }
    }

    /// The sessions of the state and its groups (`list(deck.state['sessions']), dict(deck.state.get('groups') or {})`).
    fn sessions_and_groups(&self) -> (Vec<Value>, Obj) {
        let state = self.sessions.state();
        (
            list_of(at(&state, "sessions")).to_vec(),
            obj_of(at(&state, "groups")).clone(),
        )
    }

    /// A session's project's name, or '' (`(deck.projects.known.get(s.get('project')) or {}).get('name') or ''`).
    fn pname(&self, s: &Obj) -> String {
        let projects = self.sessions.projects();
        at(s, "project")
            .as_str()
            .and_then(|k| projects.known_of(k))
            .map(|p| py::text(at(&p, "name")))
            .unwrap_or_default()
    }

    /// What the phone's two first calls are given: the counts (`summary`), or what waits on the person (`inbox`). (7081;
    /// no docstring.)
    pub fn phone_view(&self, what: &str) -> Value {
        let (sessions, groups) = self.sessions_and_groups();
        let items = phone_items(&sessions, &|s| self.pname(s), &groups);
        if what == "summary" {
            return Value::Object(phone_summary(&sessions, &items));
        }
        let public: Vec<Value> = items
            .into_iter()
            .map(|mut i| {
                i.retain(|k, _| !PHONE_HIDDEN.contains(&k.as_str()));
                Value::Object(i)
            })
            .collect();
        serde_json::json!({ "items": public })
    }

    /// "The id of the prompt a session is stopped at, as a phone is shown it ('' at none), or '?' while its records
    /// this moment differ from the last look round (it is changing): keys from a phone go only to the prompt it saw."
    /// (7324)
    pub fn phone_prompt(&self, s: &Obj) -> String {
        // (the registry or the board that cannot be read just now: which prompt it is at cannot be told this moment, and
        // the keys go nowhere, as where the Python raises)
        let Ok((reg, raw)) = (self.now)(s) else {
            return "?".into();
        };
        let reg = reg.filter(|r| !r.is_empty());
        let waits = match &reg {
            Some(r) => at(r, "status") == "waiting",
            None => at(&raw, "state") == "waiting",
        };
        if !at_menu(s) {
            return if waits { "?" } else { "" }.into();
        }
        let asking = |o: &Obj| py::or(at(o, "asking"), serde_json::json!({}));
        if text_at(s, "kind") == "claude"
            && (!py::eq(&asking(&raw), &asking(s)) || (reg.is_some() && !waits))
        {
            return "?".into();
        }
        let (_, groups) = self.sessions_and_groups();
        phone_items(&[Value::Object(s.clone())], &|_| String::new(), &groups)
            .first()
            .map(|it| py::py_str(at(it, "id")))
            .unwrap_or_default()
    }

    /// "(http status, message): the person's answer from the phone, to the very item it showed." (7371) Err: what the
    /// record or a part below raised (the Python's handler ends the connection; the route says so).
    pub fn phone_answer(
        &self,
        iid: &str,
        choice: &str,
        text: &str,
    ) -> anyhow::Result<(u16, Value)> {
        let gone = tx(
            "这件事已经变了，刷新看看现在的样子",
            "This has changed; refresh to see where it stands",
        );
        let said = |code: u16, msg: &str| Ok((code, Value::String(msg.to_string())));
        let mut done = self.done.lock().unwrap_or_else(|e| e.into_inner());
        let now = now();
        done.retain(|_, at| now - *at <= 60.0);
        if done.contains_key(iid) {
            return said(
                409,
                tx("这件已经回答过了", "This has been answered already"),
            );
        }
        let (sessions, groups) = self.sessions_and_groups();
        let it = phone_items(&sessions, &|_| String::new(), &groups)
            .into_iter()
            .find(|i| at(i, "id") == iid);
        let Some(it) = it else {
            return said(409, gone);
        };
        let actions = list_of(at(&it, "actions"));
        if !actions
            .iter()
            .any(|a| a.get("id").and_then(Value::as_str) == Some(choice))
        {
            return said(400, tx("这里没有这个选项", "That is not a choice here"));
        }
        let Some(s) = at(&it, "session")
            .as_str()
            .and_then(|sid| self.sessions.find(sid))
            .filter(|s| !s.is_empty())
        else {
            return said(409, tx("这个会话已经不在了", "That session is gone"));
        };
        let (reg, raw) = (self.now)(&s)?;
        let reg = reg.filter(|r| !r.is_empty());
        let kind = text_at(&it, "kind");
        if kind == "permission" || kind == "question" {
            // (still at the same prompt this moment: Claude Code says it waits, and the prompt on record is this one)
            let asking = |o: &Obj| py::or(at(o, "asking"), serde_json::json!({}));
            if reg.as_ref().is_none_or(|r| at(r, "status") != "waiting")
                || at(&raw, "state") != "waiting"
                || !py::eq(&asking(&raw), &asking(&s))
            {
                return said(409, gone);
            }
            let keys = match choice {
                "allow" => "1".to_string(),
                "deny" => "\x1b".to_string(),
                _ => choice.chars().skip(1).collect(),
            };
            let (ok, msg) = self.kept.type_in(Some(&s), &keys, false);
            if !ok {
                return said(502, &msg);
            }
            done.insert(iid.to_string(), now);
            let words = match choice {
                "allow" => tx("已允许", "Allowed").to_string(),
                "deny" => tx("已拒绝", "Denied").to_string(),
                _ => {
                    let label = actions
                        .iter()
                        .filter_map(Value::as_object)
                        .find(|a| at(a, "id") == choice)
                        .map(|a| py::py_str(at(a, "label")))
                        .unwrap_or_default();
                    tx(&format!("已选「{label}」"), "Chosen").to_string()
                }
            };
            return said(200, &words);
        }
        if choice == "done" {
            // (read: it leaves the list, here and on the page)
            if !has(&s, "kept") {
                return said(409, gone);
            }
            // (a row gone from the record meanwhile: the thing has changed, as one no longer in the list has. Fixed in
            // 0.45.1: the phone got a 500 with the record's error)
            match self.book.set(
                &py::py_str(at(&s, "kept")),
                &serde_json::json!({"seen": true}),
            ) {
                Err(e) if e.downcast_ref::<No>().is_some() => return said(409, gone),
                r => r?,
            };
            self.kept.kept_refresh()?;
            done.insert(iid.to_string(), now);
            return said(200, tx("记下了：已读", "Marked as read"));
        }
        let text = py::strip(text);
        if text.is_empty() {
            return said(400, tx("先写要说的话", "Write what to say first"));
        }
        let waits = match &reg {
            Some(r) => at(r, "status") == "waiting",
            None => at(&raw, "state") == "waiting",
        };
        if waits {
            // (it has just stopped at a prompt: typed words and Enter would answer that. Claude Code's own registry says
            // so for a session it lists; amail's record stays 'waiting' after a deny by Esc, which ends no call)
            return said(
                409,
                tx(
                    "它刚停在一个提示上，先处理那个",
                    "It has just stopped at a prompt; answer that first",
                ),
            );
        }
        let mut b = Obj::new();
        b.insert("id".into(), at(&s, "id").clone());
        b.insert("text".into(), text.into());
        let (ok, reply) = self.sessions.say(&b)?;
        let msg = match reply {
            Reply::Msg(m) => Value::String(m),
            Reply::Data(d) => at(&d, "msg").clone(),
        };
        if ok {
            done.insert(iid.to_string(), now);
            if has(&s, "kept") {
                // (answered: read. The words went whatever the record says to it: a row gone from it, or one it cannot
                // write now, is no reason to tell the phone they did not. Fixed in 0.45.1: the phone got a 500)
                if let Err(e) = self.book.set(
                    &py::py_str(at(&s, "kept")),
                    &serde_json::json!({"seen": true}),
                ) && e.downcast_ref::<No>().is_none()
                {
                    tracing::warn!("a session answered from the phone was not marked read: {e}");
                }
            }
        }
        let msg = if py::truthy(&msg) {
            msg
        } else if ok {
            tx("发出去了", "Sent").into()
        } else {
            tx("没发出去", "Not sent").into()
        };
        Ok((if ok { 200 } else { 502 }, msg))
    }
}

impl api::Phone for PhoneSide {
    fn phone_prompt(&self, s: &Obj) -> String {
        PhoneSide::phone_prompt(self, s)
    }
}
