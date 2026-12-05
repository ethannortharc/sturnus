//! The bot's part as a plugin: the gate told which tokens are jobs', the two posted routes an agent at a job asks
//! (`Handler._post` 8483), the action `models_test` (4795), and the shelf restored as the part loads and stopped
//! when it goes.

use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Value, json};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_store::Book;

use super::{Bot, With, World};
use crate::api::{self, Obj};
use crate::config::Config;
use crate::part;
use crate::web::{Answer, Asked, Web};

/// What the part is made with, beside what the kernel gives it: the world, and the command of the program that serves
/// an agent its job's tools.
pub struct Parts {
    pub world: World,
    pub here: Vec<String>,
}

impl Parts {
    /// On this machine: the program serving an agent its tools is this one, by its other name (`sturnus agent-mcp`).
    pub fn real() -> Parts {
        let exe = std::env::current_exe()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|_| "sturnus".into());
        Parts {
            world: World::real(),
            here: vec![exe, "agent-mcp".into()],
        }
    }
}

impl Bot {
    /// `/api/agent/tools` and `/api/agent/call`, let in by the gate by a job's token alone: that job's tools, and a
    /// call of one of them.
    pub fn agent(&self, a: &Asked) -> Answer {
        let tok = a.req.header("X-Sturnus-Agent").unwrap_or("");
        if a.req.action_path() == "/api/agent/tools" {
            let tools: Vec<Value> = self
                .agent_runs
                .tools(tok)
                .unwrap_or_default()
                .iter()
                .map(|t| t.spec())
                .collect();
            return Answer::json(a.req, &json!({"ok": true, "tools": tools}), 200);
        }
        let name = a.body.get("name").cloned().unwrap_or(Value::Null);
        let args = match a.body.get("args") {
            Some(Value::Object(o)) => Value::Object(o.clone()),
            _ => json!({}),
        };
        let (ok, text) = self.agent_runs.call(tok, &name, &args);
        Answer::json(a.req, &json!({"ok": ok, "text": text}), 200)
    }
}

/// The bot's part, provided as `bot` (`Arc<dyn api::Bot>`), with the gate's question, its two routes, its action and
/// the shelf.
pub fn plugin(parts: Parts) -> Rc<dyn Plugin> {
    plugin_fn(
        api::BOT,
        Inject::new(api::needs(api::BOT).iter().copied()),
        move |ctx, _| {
            let cfg = ctx.get::<Config>(api::CONFIG)?;
            let model = ctx.get::<Arc<dyn api::Model>>(api::MODELS)?;
            let book = ctx.get::<Book>(api::STORE)?;
            let web = ctx.get::<Web>(api::WEB)?;
            let sessions = ctx.get::<Arc<dyn api::Sessions>>(api::SESSIONS)?;
            let summaries = ctx.get::<Arc<dyn api::Summaries>>(api::SUMMARIES)?;
            let matters = ctx.get::<Arc<dyn api::Matters>>(api::MATTERS)?;
            let bot = Bot::new(With {
                cfg,
                model: (*model).clone(),
                book,
                sessions: (*sessions).clone(),
                summaries: (*summaries).clone(),
                matters: (*matters).clone(),
                world: parts.world.clone(),
                here: parts.here.clone(),
            });
            ctx.provide(api::BOT, Arc::new(bot.clone() as Arc<dyn api::Bot>))?;

            // (the gate: a token that names a job under way, and nothing once the part is gone)
            let runs = bot.agent_runs.clone();
            web.set_agent_job(Arc::new(move |tok| runs.tools(tok).is_some()));
            let w = web.clone();
            ctx.defer(move || w.set_agent_job(Arc::new(|_| false)))?;
            for path in ["/api/agent/tools", "/api/agent/call"] {
                let b = bot.clone();
                part::route_exact(ctx, &web, 20, "POST", path, Arc::new(move |a| b.agent(a)))?;
            }
            let b = bot.clone();
            let act = move |a: &Asked| {
                let body: Obj = a.body.as_object().cloned().unwrap_or_default();
                b.models_test(&body)
            };
            part::action(ctx, &web, "models_test", Arc::new(act))?;

            // (the shelf: the folders served before, served again as the part loads, on a thread of their own, as the
            // Python's deck begins it when it is made; a check binds no port. Every folder stops when the part goes)
            let shelf = bot.shelf.clone();
            ctx.defer(move || shelf.close())?;
            if !part::quiet(ctx) {
                let shelf = bot.shelf.clone();
                ctx.spawn(async move {
                    let _ = tokio::task::spawn_blocking(move || {
                        if let Err(e) = shelf.restore() {
                            tracing::warn!("the shelf could not be restored: {e:#}");
                        }
                    })
                    .await;
                })?;
            }
            Ok(())
        },
    )
}
