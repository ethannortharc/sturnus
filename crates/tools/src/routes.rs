//! What the plugin answers (`GET /api/tools`: the tools; `?id=` one of them, whole), what it is told (`POST /api/tools`:
//! whose a tool is), and the part as a built-in plugin.

use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Map, Value, json};
use sturnus_base::tx;
use sturnus_deck::api;
use sturnus_deck::part;
use sturnus_deck::web::{Answer, Reply, Web};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_store::Book;

use super::list::Places;
use super::{Clock, TOOLS, Tools};

/// Where the part's route stands among the routes (after the machine's, 222).
const ORDER: u32 = 223;

/// What the part is made with beside what the kernel gives it: the deck's clock, and where the agents keep their
/// tools.
#[derive(Clone)]
pub struct Parts {
    pub clock: Clock,
    pub places: Places,
}

impl Parts {
    /// On this machine.
    pub fn real() -> Parts {
        Parts {
            clock: Arc::new(sturnus_base::now),
            places: Places::real(),
        }
    }
}

/// The plugin as the deck's built-in plugins are described (`sturnus_deck::builtins`).
pub fn builtin() -> sturnus_deck::builtins::Builtin {
    sturnus_deck::builtins::Builtin {
        id: TOOLS,
        name: ("工具", "Tools"),
        about: (
            "「会话」那一侧顶上的「工具」，和桌面上能调出的「工具」卡：这台机器上的 agent 能用哪些技能、插件和脚本，\
             怎么用，最近谁用过，要哪把密钥，会不会动到外面。只读说明文件和会话记录；密钥只显示名字和位置，从不打开。",
            "“Tools”, at the top of the sessions’ side, and a card on the desk: which skills, plugins and scripts the \
             agents of this machine can use, how, who used them lately, which key each needs and what it does outside. \
             Only their descriptions and the record of the conversations are read; of a key the page has the name and \
             the place, and never opens it.",
        ),
        routes: &[("GET", "/api/tools")],
        actions: &[TOOLS],
        views: &[],
        dos: &[],
        files: &[
            ("tools.css", include_str!("../web/tools.css")),
            ("tools.js", include_str!("../web/tools.js")),
        ],
        blurb: "",
        help: "",
        usual_on: true,
        plugin: Box::new(|| plugin(Parts::real())),
        off: None,
    }
}

/// The part, with its route and its action.
pub fn plugin(parts: Parts) -> Rc<dyn Plugin> {
    plugin_fn(TOOLS, Inject::new([api::STORE, api::WEB]), move |ctx, _| {
        let book = ctx.get::<Book>(api::STORE)?;
        let web = ctx.get::<Web>(api::WEB)?;
        let part = Tools::new(book, parts.clock.clone(), parts.places.clone());
        let t = part.clone();
        part::route_exact(
            ctx,
            &web,
            ORDER,
            "GET",
            "/api/tools",
            Arc::new(move |a| {
                let got = match a.req.query("id") {
                    Some(id) => t.one(&id),
                    None => t.view().map(Some),
                };
                match got {
                    Ok(Some(v)) => Answer::json(a.req, &v, 200),
                    // (that there is none is an answer: the page tells it from one that did not come)
                    Ok(None) => Answer::json(a.req, &json!({"ok": true, "tool": null}), 200),
                    Err(e) => {
                        tracing::warn!("tools: they could not be read: {e:#}");
                        Answer::json(a.req, &json!({"ok": false}), 500)
                    }
                }
            }),
        )?;
        part::action(
            ctx,
            &web,
            TOOLS,
            Arc::new(move |a| {
                let id = a.body.get("id").and_then(Value::as_str).unwrap_or("");
                let done = match a.body.get("own").and_then(Value::as_bool) {
                    Some(own) => part.own(id, own)?,
                    None => false,
                };
                Ok(if done {
                    (true, Reply::Data(Map::new()))
                } else {
                    let msg = tx("没有这个工具", "There is no such tool");
                    (false, Reply::Msg(msg.to_string()))
                })
            }),
        )?;
        Ok(())
    })
}
