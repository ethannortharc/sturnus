//! What the plugin answers (`GET /api/tools`: the tools, `?look=1` from the page they are looked at on; `?id=` one of
//! them, whole; `?links=1` how the agents have the services of the projects' material), what it is told
//! (`POST /api/tools`: whose a tool is; that the connections are looked at now), and the part as a built-in plugin.

use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Map, Value, json};
use sturnus_base::tx;
use sturnus_deck::api;
use sturnus_deck::config::Config;
use sturnus_deck::part;
use sturnus_deck::prefs;
use sturnus_deck::web::{Answer, Reply, Web};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_store::Book;

use super::list::Places;
use super::{Ask, Clock, TOOLS, Tools, links};

/// Where the part's route stands among the routes (after the machine's, 222).
const ORDER: u32 = 223;

/// What the part is made with beside what the kernel gives it: the deck's clock, where the agents keep their tools, and
/// how Claude Code is asked how its connections stand.
#[derive(Clone)]
pub struct Parts {
    pub clock: Clock,
    pub places: Places,
    pub ask: Ask,
}

impl Parts {
    /// On this machine.
    pub fn real() -> Parts {
        Parts {
            clock: Arc::new(sturnus_base::now),
            places: Places::real(),
            ask: Arc::new(links::ask),
        }
    }
}

/// The plugin as the deck's built-in plugins are described (`sturnus_deck::builtins`).
pub fn builtin() -> sturnus_deck::builtins::Builtin {
    sturnus_deck::builtins::Builtin {
        id: TOOLS,
        name: ("工具", "Tools"),
        about: (
            "「会话」那一侧顶上的「工具」，和桌面上能调出的「工具」卡：这台机器上的 agent 连着哪些服务，能用哪些技能、\
             插件和脚本，怎么用，最近谁用过，要哪把密钥，会不会动到外面。只读说明文件和会话记录；开着这一页时，每十分钟\
             最多问一次 Claude Code 它的连接还通不通。登录和密钥从不打开，密钥只显示名字和位置。",
            "“Tools”, at the top of the sessions’ side, and a card on the desk: which services the agents of this \
             machine are connected to, which skills, plugins and scripts they can use, how, who used them lately, \
             which key each needs and what it does outside. Only their descriptions and the record of the \
             conversations are read; while the page is open, Claude Code is asked at most every ten minutes whether \
             its connections answer. No sign-in and no key is opened: of a key the page has the name and the place.",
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
    let needs = Inject::new([api::STORE, api::WEB, api::CONFIG]);
    plugin_fn(TOOLS, needs, move |ctx, _| {
        let book = ctx.get::<Book>(api::STORE)?;
        let web = ctx.get::<Web>(api::WEB)?;
        let cfg = ctx.get::<Config>(api::CONFIG)?;
        let part = Tools::new(book, parts.clock.clone(), parts.places.clone()).asking(
            parts.ask.clone(),
            Arc::new(move || prefs::services(&cfg.all())),
        );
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
                    None if a.req.query("links").is_some() => Ok(Some(t.reach())),
                    None => {
                        if a.req.query("look").is_some() {
                            t.look(false);
                        }
                        t.view().map(Some)
                    }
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
                if a.body.get("look") == Some(&Value::Bool(true)) {
                    part.look(true);
                    return Ok((true, Reply::Data(Map::new())));
                }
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
