//! What the companion plugin answers (`GET /api/companion`: where the companion lives and the key its window is opened
//! with), what it does (`POST /api/companion`: `set`, `drop`), and the part as a plugin. Both only for a browser signed
//! in: a phone's key is let in by the deck's gate, and is not let in here.

use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Map, Value, json};
use sturnus_base::tx;
use sturnus_deck::api::{self, Done};
use sturnus_deck::part;
use sturnus_deck::web::{Answer, Asked, Reply, Req, Web};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_publish::secrets::{self, Secrets};

use super::{COMPANION, Clock, Companion, Pasted, WINDOW, host_of, pasted};

/// Where the part's route stands among the routes (after the news', 219).
const ORDER: u32 = 221;

/// The `do` words the plugin's action takes (`Companion::act`), as it dispatches them (`Builtin::dos`; a test holds
/// the two together).
pub const DOS: &[&str] = &["set", "drop"];

fn said(ok: bool, zh: &str, en: &str) -> anyhow::Result<Done> {
    Ok((ok, Reply::Msg(tx(zh, en).to_string())))
}

/// Whether HOST is the name the deck is opened at in REQ (whatever the port).
fn the_deck_s_own(req: &Req, host: &str) -> bool {
    let at = req.header("Host").unwrap_or("");
    let name = at.rsplit_once(':').map_or(at, |(n, port)| {
        if port.bytes().all(|b| b.is_ascii_digit()) {
            n
        } else {
            at
        }
    });
    name.trim_end_matches('.').eq_ignore_ascii_case(host)
}

impl Companion {
    /// `GET /api/companion`: `{home, key}`, both '' where none is kept (or what is kept is none, `pasted`); an error
    /// where it cannot be read, for the page to ask again. The key goes to the page of a browser signed in, which opens
    /// the window with it; to nobody else.
    pub fn answer(&self, web: &Web, a: &Asked) -> Answer {
        if web.signed(a.req).is_none() {
            return Answer::json(a.req, &json!({"ok": false, "msg": "forbidden"}), 403);
        }
        let kept = match self.secrets.place.read(WINDOW) {
            Ok(w) => w.and_then(|w| pasted(&w).ok()),
            Err(_) => {
                let msg = tx("没有读到设置", "The setting could not be read");
                return Answer::json(a.req, &json!({"ok": false, "msg": msg}), 500);
            }
        };
        let mut out = Self::data(kept.as_ref(), None);
        out.insert("ok".into(), json!(true));
        Answer::json(a.req, &Value::Object(out), 200)
    }

    /// Where it lives and its key, as the page is told of them, with SAID where something was done.
    fn data(p: Option<&Pasted>, said: Option<&str>) -> Map<String, Value> {
        let mut out = Map::new();
        out.insert("home".into(), json!(p.map_or("", |p| &p.home)));
        out.insert("key".into(), json!(p.map_or("", |p| &p.key)));
        if let Some(s) = said {
            out.insert("msg".into(), json!(s));
        }
        out
    }

    /// `POST /api/companion`, the person's, signed in: `{do: "set", line}` (what they pasted, `pasted`), `{do: "drop"}`.
    /// What was done is answered with what stands now, so that the page need not ask again.
    pub fn act(&self, web: &Web, a: &Asked) -> anyhow::Result<Done> {
        if web.signed(a.req).is_none() {
            return said(
                false,
                "伙伴小窗只能在登录了的浏览器里设置",
                "The companion window is set only in a signed-in browser",
            );
        }
        let word = |k: &str| a.body.get(k).and_then(Value::as_str).unwrap_or("").trim();
        match word("do") {
            "set" => self.set(a.req, word("line")),
            "drop" => self.drop_it(),
            _ => said(false, "不认识的操作", "Unknown action"),
        }
    }

    /// What was pasted, kept in the place of what was there: judged first, all of it, then written at once. Where it
    /// cannot be written, what was there stands.
    fn set(&self, req: &Req, line: &str) -> anyhow::Result<Done> {
        let p = match pasted(line) {
            Ok(p) => p,
            Err((zh, en)) => return said(false, zh, en),
        };
        if the_deck_s_own(req, host_of(&p.home)) {
            return said(
                false,
                "它和 Sturnus 在同一个域名上：放进来会收到 Sturnus 的登录信息，所以不能放",
                "It lives at Sturnus's own name: a window from there would be sent Sturnus's sign-in, so it cannot be shown here",
            );
        }
        if let Err(why) = self.secrets.set(WINDOW, &p.window(), (self.clock)()) {
            return Ok((false, Reply::Msg(why)));
        }
        let msg = tx("保存了", "Saved");
        Ok((true, Reply::Data(Self::data(Some(&p), Some(msg)))))
    }

    /// Forgotten.
    fn drop_it(&self) -> anyhow::Result<Done> {
        if let Err(why) = Secrets::drop(&self.secrets, WINDOW) {
            return Ok((false, Reply::Msg(why)));
        }
        let msg = tx(
            "拿掉了，钥匙也从这台机器上删了",
            "Taken away, and its key removed from this machine",
        );
        Ok((true, Reply::Data(Self::data(None, Some(msg)))))
    }
}

// ---------- the part as a plugin ----------

/// What the part is made with beside what the kernel gives it: the deck's clock, and where the secrets are (none:
/// beside the settings, `sturnus_publish::secrets::folder`).
pub struct Parts {
    pub clock: Clock,
    pub secrets: Option<std::path::PathBuf>,
}

impl Parts {
    /// On this machine.
    pub fn real() -> Parts {
        Parts {
            clock: Arc::new(sturnus_base::now),
            secrets: None,
        }
    }
}

/// The plugin as the deck's built-in plugins are described (`sturnus_deck::builtins`). It begins off.
pub fn builtin() -> sturnus_deck::builtins::Builtin {
    sturnus_deck::builtins::Builtin {
        id: COMPANION,
        name: ("伙伴小窗", "Companion window"),
        about: (
            "在页面右下角放你自己的伙伴的小窗，点它就能聊天，也可以收起来。它在一个单独的框里，看不到 Sturnus 的内容，也碰不到终端。手机上和终端页面里不显示。",
            "Puts a small window of your own companion in the bottom right corner: press it to talk, or tuck it away. It runs in a frame of its own, sees nothing of Sturnus and cannot reach a terminal. Not shown on a phone or on a terminal's page.",
        ),
        routes: &[("GET", "/api/companion")],
        actions: &[COMPANION],
        views: &[],
        dos: DOS,
        files: &[
            ("companion.css", include_str!("../web/companion.css")),
            ("companion.js", include_str!("../web/companion.js")),
        ],
        blurb: "",
        help: "",
        usual_on: false,
        plugin: Box::new(|| plugin(Parts::real())),
        off: None,
    }
}

/// The part, provided as `companion` (`Arc<Companion>`), with its route and its action.
pub fn plugin(parts: Parts) -> Rc<dyn Plugin> {
    plugin_fn(COMPANION, Inject::new([api::WEB]), move |ctx, _| {
        let web = ctx.get::<Web>(api::WEB)?;
        let c = Companion {
            secrets: Arc::new(Secrets::files(
                parts.secrets.clone().unwrap_or_else(secrets::folder),
            )),
            clock: parts.clock.clone(),
        };
        ctx.provide(COMPANION, Arc::new(c.clone()))?;
        let (q, w) = (c.clone(), web.clone());
        part::route_exact(
            ctx,
            &web,
            ORDER,
            "GET",
            "/api/companion",
            Arc::new(move |a| q.answer(&w, a)),
        )?;
        let w = web.clone();
        part::action(ctx, &web, COMPANION, Arc::new(move |a| c.act(&w, a)))?;
        Ok(())
    })
}
