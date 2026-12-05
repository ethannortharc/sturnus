//! The phone's routes (`Handler.do_GET` 8253 to 8272: `/api/app/state`, `/api/app/session`, `/api/phone/summary`,
//! `/api/phone/inbox`; `Handler._post` 8489 to 8500: `/api/phone/actions/…`, `/api/app/pair`), and the part's plugin.

use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Value, json};
use sturnus_base::{py, tx};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_store::Book;

use super::{Now, PhoneSide, With, phone_now};
use crate::access::Access;
use crate::api::{self, Phone};
use crate::part;
use crate::web::{Answer, Asked, Web};

/// What a route answers when what it stands on fails (the Python's handler ends the connection with nothing said;
/// here the phone is told).
fn failed(a: &Asked, e: &anyhow::Error) -> Answer {
    Answer::json(
        a.req,
        &json!({"ok": false, "msg": crate::util::repr_of(e)}),
        500,
    )
}

/// `int(wait) if wait.isdigit() else 0`: the seconds a phone is ready to wait, as many as it says (25 at most are
/// waited); 0 for what is no number.
fn seconds(wait: &str) -> f64 {
    if !py::isdigit(wait) {
        return 0.0;
    }
    // (digits of any script, as `int()` reads them; a superscript is a digit to `isdigit` and none to `int`: the
    // Python raises there)
    wait.chars()
        .try_fold(0.0_f64, |n, c| {
            py::decimal(c).map(|d| n * 10.0 + f64::from(d))
        })
        .unwrap_or(0.0)
}

impl PhoneSide {
    /// (the Sturnus phone app: news from this machine, as soon as there is some)
    fn state_route(&self, a: &Asked) -> Answer {
        let wait = a.req.query("wait").unwrap_or_else(|| "0".into());
        let after = a.req.query("after").unwrap_or_default();
        let v = self.app_state(&after, seconds(&wait));
        Answer::json(a.req, &Value::Object(v), 200)
    }

    /// (one session's page on the phone: its asks, report, tasks, sub-agents, messages)
    fn session_route(&self, a: &Asked) -> Answer {
        // (a session that lasts: by its own id, running or not)
        let kid = a.req.query("kept").unwrap_or_default();
        let v = if kid.is_empty() {
            self.app_session(&a.req.query("id").unwrap_or_default())
        } else {
            match self.app_kept_page(&kid) {
                Ok(v) => v,
                Err(e) => return failed(a, &e),
            }
        };
        match v {
            Some(v) => Answer::json(a.req, &Value::Object(v), 200),
            None => Answer::json(
                a.req,
                &json!({"ok": false, "msg": tx("这个会话已经不在了", "That session is gone")}),
                404,
            ),
        }
    }

    /// (Columba, the iPhone app)
    fn view_route(&self, a: &Asked) -> Answer {
        let what = a.req.bare().rsplit('/').next().unwrap_or("");
        Answer::json(a.req, &self.phone_view(what), 200)
    }

    /// (an answer from a phone app, to the item it showed)
    fn answer_route(&self, a: &Asked) -> Answer {
        let iid = a.req.action_path().rsplit('/').next().unwrap_or("");
        let (choice, text) = (
            py::text(py::get(a.body, "choice")),
            py::text(py::get(a.body, "text")),
        );
        let (code, msg) = match self.phone_answer(iid, &choice, &text) {
            Ok(answered) => answered,
            Err(e) => return failed(a, &e),
        };
        if code == 200 {
            let msg = py::py_str(&msg);
            self.sessions.note(
                tx(&format!("手机上：{msg}"), &format!("From the phone: {msg}")),
                true,
            );
        }
        Answer::json(a.req, &json!({"ok": code == 200, "msg": msg}), code)
    }

    /// (a phone with a pairing code: its own key from now on)
    fn pair_route(&self, a: &Asked) -> Answer {
        let (code, device) = (
            py::text(py::get(a.body, "code")),
            py::text(py::get(a.body, "device")),
        );
        let (key, msg) = self.access.pair(&code, &device, &a.came.via);
        let Some(key) = key else {
            return Answer::json(a.req, &json!({"ok": false, "msg": msg}), 401);
        };
        let (device, via) = (
            py::py_str(&py::or(py::get(a.body, "device"), "iPhone")),
            &a.came.via,
        );
        self.sessions.note(
            tx(
                &format!("手机 App 配对了：{device}（{via}）"),
                &format!("Phone app paired: {device} ({via})"),
            ),
            true,
        );
        Answer::json(
            a.req,
            &json!({"ok": true, "key": key, "machine": self.machine()}),
            200,
        )
    }
}

/// What the plugin is given besides the services: how a session's records are read this moment (`phone_now`).
pub struct Parts {
    pub now: Now,
}

impl Parts {
    /// On this machine: Claude Code's registry and amail's board as they are.
    pub fn real() -> Parts {
        Parts {
            now: Arc::new(phone_now),
        }
    }
}

/// The phone's side, provided as `phone` (`Arc<dyn api::Phone>`), with its routes.
pub fn plugin(parts: Parts) -> Rc<dyn Plugin> {
    plugin_fn(
        api::PHONE,
        Inject::new(api::needs(api::PHONE).iter().copied()),
        move |ctx, _| {
            let book = ctx.get::<Book>(api::STORE)?;
            let access = ctx.get::<Access>(api::ACCESS)?;
            let web = ctx.get::<Web>(api::WEB)?;
            let sessions = ctx.get::<Arc<dyn api::Sessions>>(api::SESSIONS)?;
            let summaries = ctx.get::<Arc<dyn api::Summaries>>(api::SUMMARIES)?;
            let tasks = ctx.get::<Arc<dyn api::Tasks>>(api::TASKS)?;
            let kept = ctx.get::<Arc<dyn api::Kept>>(api::KEPT)?;
            let side = Arc::new(PhoneSide::new(With {
                book,
                access,
                // (one knowledge of the tailnet: the web side's)
                tailnet: web.tailnet.clone(),
                sessions: (*sessions).clone(),
                summaries: (*summaries).clone(),
                tasks: (*tasks).clone(),
                kept: (*kept).clone(),
                now: parts.now.clone(),
                version: crate::VERSION.to_string(),
            }));
            ctx.provide(api::PHONE, Arc::new(side.clone() as Arc<dyn Phone>))?;

            let p = side.clone();
            part::route(
                ctx,
                &web,
                40,
                "GET",
                "/api/app/state",
                Arc::new(move |a| p.state_route(a)),
            )?;
            let p = side.clone();
            part::route(
                ctx,
                &web,
                50,
                "GET",
                "/api/app/session",
                Arc::new(move |a| p.session_route(a)),
            )?;
            for path in ["/api/phone/summary", "/api/phone/inbox"] {
                let p = side.clone();
                part::route_exact(
                    ctx,
                    &web,
                    60,
                    "GET",
                    path,
                    Arc::new(move |a| p.view_route(a)),
                )?;
            }
            let p = side.clone();
            part::route(
                ctx,
                &web,
                30,
                "POST",
                "/api/phone/actions/",
                Arc::new(move |a| p.answer_route(a)),
            )?;
            let p = side.clone();
            part::route_exact(
                ctx,
                &web,
                40,
                "POST",
                "/api/app/pair",
                Arc::new(move |a| p.pair_route(a)),
            )?;
            Ok(())
        },
    )
}
