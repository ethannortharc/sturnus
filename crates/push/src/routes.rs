//! What the push plugin answers (`GET /api/push`: the settings as the page shows them, and the last push), what it
//! does (`POST /api/push`: `set`, `token_drop`, `test`), and the part as a plugin. Every one of them only for a browser
//! signed in: a phone's key is let in by the deck's gate, and is not let in here.

use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Map, Value, json};
use sturnus_base::lang::lang_now;
use sturnus_base::tx;
use sturnus_deck::api::{self, Done};
use sturnus_deck::config::Config;
use sturnus_deck::part;
use sturnus_deck::web::{Answer, Asked, Reply, Web};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_publish::secrets::{self, Secrets};
use sturnus_store::Book;

use super::send::{self, Form};
use super::{
    Clock, EVERY, PUSH, Push, Settings, TOKEN, WAIT, clock_text, held, minutes, store, switch,
};

/// Where the part's route stands among the routes (after the overlap plugin's, 217).
const ORDER: u32 = 218;

/// The `do` words the plugin's action takes (`Push::act`), as it dispatches them (`Builtin::dos`; a test holds the
/// two together).
pub const DOS: &[&str] = &["set", "token_drop", "test"];

fn said(ok: bool, zh: &str, en: &str) -> anyhow::Result<Done> {
    Ok((ok, Reply::Msg(tx(zh, en).to_string())))
}

impl Push {
    /// Whether the request in A comes from a browser signed in (not a phone's key, not this machine unsigned).
    fn signed(web: &Web, a: &Asked) -> bool {
        web.signed(a.req).is_some()
    }

    /// `GET /api/push`: the settings as the page shows them (never the token: only whether one is kept), the
    /// address a push leads to when the settings name none (looked up only while pushes carry a link), and what
    /// became of the last push or test.
    pub fn answer(&self, web: &Web, a: &Asked) -> Answer {
        if !Self::signed(web, a) {
            return Answer::json(a.req, &json!({"ok": false, "msg": "forbidden"}), 403);
        }
        let cfg = self.cfg.all();
        let p = cfg.get(PUSH).cloned().unwrap_or(Value::Null);
        let set = Settings::of(&p);
        let word = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let usual = if set.links {
            send::deck_address(&sturnus_deck::tailnet::phone_url(
                &cfg,
                self.tailnet.as_ref(),
            ))
            .unwrap_or_default()
        } else {
            String::new()
        };
        let last = match store::meta(&self.book, "last") {
            Ok(Some(mut l)) => {
                // (the reason in the language of the page that asks)
                let why = l["why"]
                    .as_array()
                    .map(|w| {
                        let s = |i: usize| w.get(i).and_then(Value::as_str).unwrap_or("");
                        tx(s(0), s(1)).to_string()
                    })
                    .map_or(Value::Null, Value::from);
                l["why"] = why;
                l
            }
            _ => Value::Null,
        };
        let (from, to) = set.quiet.map_or((String::new(), String::new()), |(a, b)| {
            (clock_text(a), clock_text(b))
        });
        Answer::json(
            a.req,
            &json!({
                "ok": true, "url": word("url"), "on": !set.url.is_empty(), "form": set.form.word(),
                "names": set.names, "links": set.links, "link": word("link"), "link_usual": usual,
                "quiet_from": from, "quiet_to": to,
                "token": self.secrets.has(TOKEN), "token_name": TOKEN,
                "last": last, "sending": self.sending.load(std::sync::atomic::Ordering::SeqCst),
                "wait": WAIT, "every": EVERY,
            }),
            200,
        )
    }

    /// `POST /api/push`, the person's, signed in: `{do: "set", url, form, names, links, link, quiet_from, quiet_to,
    /// token}` (the token only when one was typed: none keeps the one kept, while the address stays where it was),
    /// `{do: "token_drop"}`, `{do: "test"}`.
    pub fn act(&self, web: &Web, a: &Asked) -> anyhow::Result<Done> {
        if !Self::signed(web, a) {
            return said(
                false,
                "推送的设置只能在登录了的浏览器里改",
                "Push settings are changed only in a signed-in browser",
            );
        }
        let empty = Map::new();
        let b = a.body.as_object().unwrap_or(&empty);
        let word = |k: &str| {
            b.get(k)
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string()
        };
        match word("do").as_str() {
            "set" => {
                let _one = held(&self.saving);
                self.set(b)
            }
            "token_drop" => {
                let _one = held(&self.saving);
                match Secrets::drop(&self.secrets, TOKEN) {
                    Ok(_) => said(true, "令牌删掉了", "The token is taken away"),
                    Err(why) => Ok((false, Reply::Msg(why))),
                }
            }
            "test" => match self.test() {
                Ok(()) => said(
                    true,
                    "测试推送发出去了，结果马上显示在这里",
                    "A test push is on its way; what became of it shows here in a moment",
                ),
                Err((zh, en)) => said(false, zh, en),
            },
            _ => said(false, "不认识的操作", "Unknown action"),
        }
    }

    /// The settings B saved, all of them judged first; the token kept when one was typed. A token belongs to the
    /// address it was set for: when the address goes to another scheme, host or port (or is taken away) and no new
    /// token comes with it, the one kept is dropped, and the answer says so. The language the push is written in is
    /// that of the page that saved them.
    fn set(&self, b: &Map<String, Value>) -> anyhow::Result<Done> {
        let word = |k: &str| {
            b.get(k)
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string()
        };
        let url = word("url");
        let url = if url.is_empty() {
            url
        } else {
            match send::destination(&url) {
                Ok(u) => u,
                Err((zh, en)) => return said(false, zh, en),
            }
        };
        let form = word("form");
        let Some(form) = Form::of(if form.is_empty() { "ntfy" } else { &form }) else {
            return said(
                false,
                "格式只有 ntfy 和 json 两种",
                "The form is ntfy or json",
            );
        };
        let link = word("link");
        let link = if link.is_empty() {
            link
        } else {
            match send::deck_address(&link) {
                Ok(l) => l,
                Err((zh, en)) => return said(false, zh, en),
            }
        };
        let (from, to) = (word("quiet_from"), word("quiet_to"));
        match (minutes(&from), minutes(&to)) {
            _ if from.is_empty() && to.is_empty() => {}
            (Some(x), Some(y)) if x != y => {}
            (Some(_), Some(_)) => {
                return said(
                    false,
                    "安静时段的开始和结束不能是同一个时间",
                    "The quiet hours cannot begin and end at the same time",
                );
            }
            _ => {
                return said(
                    false,
                    "安静时段要写开始和结束两个时间，比如 22:00 和 07:00",
                    "The quiet hours need a beginning and an end, such as 22:00 and 07:00",
                );
            }
        }
        let body = Value::Object(b.clone());
        let (names, links) = (switch(&body, "names", true), switch(&body, "links", false));
        let token = b.get("token").and_then(Value::as_str).unwrap_or("");
        let typed = !token.trim().is_empty();
        // (where pushes went until now, as the settings hold it)
        let was = Settings::of(&self.cfg.get(PUSH)).url;
        let place = |u: &str| {
            send::read(u).map(|r| {
                let (https, host, port) = r.place();
                (https, host.to_string(), port)
            })
        };
        let moved = !was.is_empty() && place(&was) != place(&url);
        // (the order of the three writes: the token kept for an address pushes no longer go to is dropped first, the
        // settings are saved, a token typed is kept last. Whichever of them fails, no token stands beside an address
        // it was not set for: at worst an address stands without its token, and its pushes are refused there)
        if typed && let Err(why) = sturnus_publish::secrets::judged(TOKEN, token) {
            return Ok((false, Reply::Msg(why)));
        }
        let had = moved && self.secrets.has(TOKEN);
        let dropped = had && !typed;
        if had && let Err(why) = Secrets::drop(&self.secrets, TOKEN) {
            return Ok((false, Reply::Msg(why)));
        }
        let lang = if lang_now() == sturnus_base::Lang::En {
            "en"
        } else {
            "zh"
        };
        let mut patch = Map::new();
        patch.insert(
            PUSH.into(),
            json!({"url": url, "form": form.word(), "names": names, "links": links, "link": link,
                   "quiet_from": from, "quiet_to": to, "lang": lang}),
        );
        // (a write that fails says what stands now, not only that it failed)
        if let Err(e) = self.cfg.set_saved(patch) {
            if !had {
                return Err(e.into());
            }
            let (zh, en) = (
                format!(
                    "设置没能保存（{e}），地址还是原来的；原来的令牌已经删掉了，要继续用请重新填"
                ),
                format!(
                    "The settings could not be saved ({e}) and the address stands as it was; the token kept for it was already removed: enter it again to go on using it"
                ),
            );
            return Ok((false, Reply::Msg(tx(&zh, &en).to_string())));
        }
        if typed && let Err(why) = self.secrets.set(TOKEN, token, self.now()) {
            let (zh, en) = (
                format!("设置保存了，但令牌没能存下（{why}）：现在这个地址没有令牌"),
                format!(
                    "The settings were saved, but the token could not be kept ({why}): the address now has no token"
                ),
            );
            return Ok((false, Reply::Msg(tx(&zh, &en).to_string())));
        }
        let (zh, en) = if url.is_empty() {
            (
                "保存了。没有推送地址，什么都不会发",
                "Saved. With no address, nothing is sent",
            )
        } else {
            ("推送设置保存了", "Push settings saved")
        };
        if dropped {
            let (zh, en) = (
                format!("{zh}。地址换了，原来的令牌是给旧地址的，已经删掉：要的话填上新地址的令牌"),
                format!(
                    "{en}. The address changed, so the token kept for the old one was removed: enter the new one's token if it wants one"
                ),
            );
            return Ok((true, Reply::Msg(tx(&zh, &en).to_string())));
        }
        said(true, zh, en)
    }
}

// ---------- the part as a plugin ----------

/// What the part is made with beside what the kernel gives it: the deck's clock, and where the secrets are (none:
/// beside the settings, `sturnus_publish::secrets::folder`).
pub struct Parts {
    pub clock: Clock,
    pub secrets: Option<std::path::PathBuf>,
    /// How long a try is given and the pause before the second (none: `TRY_FOR`, `AGAIN_AFTER`).
    pub try_for: Option<std::time::Duration>,
    pub again_after: Option<std::time::Duration>,
}

impl Parts {
    /// On this machine.
    pub fn real() -> Parts {
        Parts {
            clock: Arc::new(sturnus_base::now),
            secrets: None,
            try_for: None,
            again_after: None,
        }
    }
}

/// The plugin as the deck's built-in plugins are described (`sturnus_deck::builtins`).
pub fn builtin() -> sturnus_deck::builtins::Builtin {
    // (the part as last loaded: what the person's switch-off is said to)
    let last: Rc<std::cell::RefCell<Option<Push>>> = Rc::default();
    let (made, off) = (last.clone(), last);
    sturnus_deck::builtins::Builtin {
        id: PUSH,
        name: ("推送到手机", "Push to the phone"),
        about: (
            "有会话停下来等你回答、20 秒后还在等时，往你设的地址（比如自己的 ntfy）发一条很短的推送：会话的名字和它在等你（要的话再带一个链接），不带提示的内容。每个提示只推一次，一分钟最多一条。不设地址就什么都不发。",
            "When a session has stopped for your answer and still waits 20 seconds later, sends one short push to an address you set (your own ntfy, say): the session's name and that it waits (and a link, if you switch it on); nothing of the prompt. Once for a prompt, one a minute at most. With no address set, nothing is sent.",
        ),
        routes: &[("GET", "/api/push")],
        actions: &["push"],
        views: &[],
        dos: DOS,
        files: &[
            ("push.css", include_str!("../web/push.css")),
            ("push.js", include_str!("../web/push.js")),
        ],
        blurb: "",
        help: "",
        usual_on: true,
        plugin: Box::new(move || {
            let made = made.clone();
            plugin_made(Parts::real(), move |p| *made.borrow_mut() = Some(p.clone()))
        }),
        off: Some(Box::new(move || {
            if let Some(p) = off.borrow_mut().take() {
                p.off.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        })),
    }
}

/// The part, provided as `push` (`Arc<Push>`), with its route, its action and its loop. Its tables are made in the
/// record as it loads.
pub fn plugin(parts: Parts) -> Rc<dyn Plugin> {
    plugin_made(parts, |_| {})
}

/// `plugin`, with MADE told of the part each time the plugin loads.
pub fn plugin_made(parts: Parts, made: impl Fn(&Push) + 'static) -> Rc<dyn Plugin> {
    plugin_fn(
        PUSH,
        Inject::new([api::CONFIG, api::STORE, api::WEB, api::SESSIONS]),
        move |ctx, _| {
            let book = ctx.get::<Book>(api::STORE)?;
            let web = ctx.get::<Web>(api::WEB)?;
            let cfg = ctx.get::<Config>(api::CONFIG)?;
            let sessions = ctx.get::<Arc<dyn api::Sessions>>(api::SESSIONS)?;
            let s = (*sessions).clone();
            let mut p = Push::new(
                book,
                parts.clock.clone(),
                cfg,
                Arc::new(move || (s.everyone(), s.state())),
                web.tailnet.clone(),
                Secrets::files(parts.secrets.clone().unwrap_or_else(secrets::folder)),
            )?;
            if let Some(t) = parts.try_for {
                p.try_for = t;
            }
            if let Some(t) = parts.again_after {
                p.again_after = t;
            }
            // (a push the deck ended in the middle of, said as not sent)
            if let Err(e) = p.note_interrupted() {
                tracing::warn!(
                    "push: what a deck that ended left being sent could not be noted: {e:#}"
                );
            }
            made(&p);
            ctx.provide(PUSH, Arc::new(p.clone()))?;
            let (q, w) = (p.clone(), web.clone());
            part::route_exact(
                ctx,
                &web,
                ORDER,
                "GET",
                "/api/push",
                Arc::new(move |a| q.answer(&w, a)),
            )?;
            let (q, w) = (p.clone(), web.clone());
            part::action(ctx, &web, PUSH, Arc::new(move |a| q.act(&w, a)))?;
            let q = p.clone();
            part::looping(ctx, "push", move || q.pass())?;
            Ok(())
        },
    )
}
