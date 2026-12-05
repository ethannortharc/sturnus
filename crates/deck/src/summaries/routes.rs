//! The part's routes (`Handler.do_GET`: `/api/story` 8284, `/api/review` 8290, `/api/digest` 8364; `Handler._post`:
//! `/api/stt` 8467), its actions, and its plugin.

use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Value, json};
use sturnus_base::{py, py_slice, tx};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_reviews as rv;
use sturnus_store::Book;

use super::hub::{Hub, With};
use super::voice::{voice_cfg, voice_label};
use super::{World, at, makedirs};
use crate::api::{self, Model, Obj, Sessions};
use crate::config::Config;
use crate::part;
use crate::web::{Answer, Asked, Web};

/// This part's actions (`api::ACTIONS`).
pub const ACTS: [&str; 11] = [
    "assistant",
    "recommend",
    "ask_done",
    "report",
    "summarize",
    "review",
    "models",
    "voice",
    "voice_test",
    "draft",
    "work_lang",
];

/// (bytes of a recording, at most)
const STT_MOST: usize = 25 * 1024 * 1024;

/// What a route answers when what it stands on fails (the Python's handler ends the connection with nothing said;
/// here the page is told).
fn failed(a: &Asked, e: &anyhow::Error) -> Answer {
    Answer::json(
        a.req,
        &json!({"ok": false, "msg": crate::util::repr_of(e)}),
        500,
    )
}

impl Hub {
    /// (a session's timeline and decisions by topic; asked for when it has none yet)
    pub fn story_answer(&self, a: &Asked) -> Answer {
        let sid = a.req.query("id").unwrap_or_default();
        if !self.stories.has(&sid) && self.sessions.find(&sid).is_some() {
            self.stories.ask(&sid);
        }
        Answer::json(a.req, &Value::Object(self.stories.view(&sid)), 200)
    }

    /// (a day's, week's, month's or year's report; written when it is opened and not there, or behind)
    pub fn review_answer(&self, a: &Asked) -> Answer {
        let span = a.req.query("span").unwrap_or_else(|| "day".into());
        let mut key = a.req.query("key").unwrap_or_default();
        if !rv::SPANS.contains(&span.as_str()) {
            return Answer::json(a.req, &json!({"error": "span"}), 400);
        }
        if rv::days(&span, &key).is_none() {
            key = rv::key_at(&span, self.world.now());
        }
        // (opened: asked for. Switched off, only nothing is written unasked)
        let viewed = self
            .reviews
            .open(&span, &key)
            .and_then(|()| self.reviews.view(&span, &key));
        match viewed {
            Ok(v) => Answer::json(a.req, &v, 200),
            Err(e) => failed(a, &e),
        }
    }

    /// (a workspace's dashboard is open: its overview is kept up to date meanwhile)
    pub fn digest_answer(&self, a: &Asked) -> Answer {
        let key = a.req.query("ws").unwrap_or_default();
        let state = self.sessions.state();
        if py::items(at(&state, "workspaces"))
            .iter()
            .any(|w| py::get(w, "key") == key.as_str())
        {
            self.digests.want(&key);
        }
        Answer::json(a.req, &json!({"ok": true}), 200)
    }

    /// (a recording, as it is: to text)
    pub fn stt_answer(&self, a: &Asked) -> Answer {
        let n: i64 = a
            .req
            .header("Content-Length")
            .and_then(|n| py::int_str(n).ok())
            .unwrap_or(0);
        let v = voice_cfg(&self.cfg.all());
        let say = |msg: String| Answer::json(a.req, &json!({"ok": false, "msg": msg}), 200);
        if !py::truthy(at(&v, "on")) {
            return say(tx(
                "语音输入没开：设置 → 语音输入",
                "Voice input is off: Settings → Voice input",
            )
            .into());
        }
        if !(0 < n && n as usize <= STT_MOST) {
            return say(if n != 0 {
                tx(
                    "录音太长了（最多 25 MB）",
                    "The recording is too long (25 MB at most)",
                )
                .into()
            } else {
                tx("没录到声音", "No sound recorded").into()
            });
        }
        let body = &a.req.body;
        let audio = &body[..body.len().min(n as usize)];
        let ctype = a
            .req
            .header("Content-Type")
            .filter(|c| !c.is_empty())
            .unwrap_or("audio/webm");
        let key = self.voice.voice_key(&py::py_str(at(&v, "provider")));
        let heard = self
            .voice
            .transcribe(audio, ctype, &v, &key)
            .and_then(|t| match t {
                Value::String(t) => Ok(py::strip(&t).to_string()),
                other => Err(py::raise(
                    "AttributeError",
                    format!("'{}' object has no attribute 'strip'", py::py_type(&other)),
                )),
            });
        match heard {
            Ok(text) => Answer::json(
                a.req,
                &json!({"ok": true, "via": voice_label(&v), "text": text}),
                200,
            ),
            Err(e) => {
                let e = py::str_of(&e);
                let said = tx(
                    &format!("没转成文字：{e}"),
                    &format!("Could not turn it into text: {e}"),
                )
                .to_string();
                say(py_slice(&said, 0, 300).to_string())
            }
        }
    }
}

impl api::Summaries for Hub {
    fn model_from(&self, b: &Obj) -> anyhow::Result<(String, Obj, Option<String>)> {
        Hub::model_from(self, b)
    }

    fn models_view(&self) -> Obj {
        Hub::models_view(self)
    }

    fn review_cfg(&self) -> Obj {
        Hub::review_cfg(self)
    }

    fn voice_view(&self) -> Obj {
        Hub::voice_view(self)
    }

    fn sums(&self) -> Arc<dyn api::Sums> {
        self.sums.clone()
    }

    fn reports(&self) -> Arc<dyn api::Reports> {
        self.reports.clone()
    }

    fn stories(&self) -> Arc<dyn api::Stories> {
        self.stories.clone()
    }

    fn digests(&self) -> Arc<dyn api::Digests> {
        self.digests.clone()
    }

    fn reviews_brief(&self) -> Value {
        self.reviews.brief(true)
    }
}

/// The part: the hub provided as `summaries`, its routes and actions, the summaries' loop. Made on this machine's
/// world when it loads.
pub fn plugin() -> Rc<dyn Plugin> {
    plugin_in(Rc::new(World::real))
}

/// The part made on a world of the caller's (a test's), made anew each time it loads.
pub fn plugin_in(world: Rc<dyn Fn() -> World>) -> Rc<dyn Plugin> {
    plugin_fn(
        api::SUMMARIES,
        Inject::new(api::needs(api::SUMMARIES).iter().copied()),
        move |ctx, _| {
            let cfg = ctx.get::<Config>(api::CONFIG)?;
            let model = ctx.get::<Arc<dyn Model>>(api::MODELS)?;
            let book = ctx.get::<Book>(api::STORE)?;
            let web = ctx.get::<Web>(api::WEB)?;
            let sessions = ctx.get::<Arc<dyn Sessions>>(api::SESSIONS)?;
            let world = world();
            // (before anything keeps a file there)
            makedirs(&world.cache)?;
            let hub = Arc::new(Hub::new(With {
                cfg,
                model: (*model).clone(),
                book,
                sessions: (*sessions).clone(),
                world,
            })?);
            ctx.provide(
                api::SUMMARIES,
                Arc::new(hub.clone() as Arc<dyn api::Summaries>),
            )?;
            // (the parts above this one, taken as they load)
            api::late(ctx, api::MIND, &hub.mind)?;
            api::late(ctx, api::TASKS, &hub.tasks)?;
            api::late(ctx, api::QUEUE, &hub.queue)?;

            let h = hub.clone();
            part::route(
                ctx,
                &web,
                80,
                "GET",
                "/api/story",
                Arc::new(move |a| h.story_answer(a)),
            )?;
            let h = hub.clone();
            part::route(
                ctx,
                &web,
                90,
                "GET",
                "/api/review",
                Arc::new(move |a| h.review_answer(a)),
            )?;
            let h = hub.clone();
            part::route(
                ctx,
                &web,
                110,
                "GET",
                "/api/digest",
                Arc::new(move |a| h.digest_answer(a)),
            )?;
            let h = hub.clone();
            part::route_exact(
                ctx,
                &web,
                10,
                "POST",
                "/api/stt",
                Arc::new(move |a| h.stt_answer(a)),
            )?;
            for what in ACTS {
                let h = hub.clone();
                let act = move |a: &Asked| {
                    let b = a.body.as_object().cloned().unwrap_or_default();
                    h.act(what, &b)
                };
                part::action(ctx, &web, what, Arc::new(act))?;
            }

            let h = hub.clone();
            part::looping(ctx, "summarize", move || h.step())?;
            Ok(())
        },
    )
}
