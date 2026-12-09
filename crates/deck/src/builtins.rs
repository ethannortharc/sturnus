//! Built-in plugins: features that come with the program and stand beside the deck's parts.
//!
//! A part is the deck itself: the lists of `api` name its routes and actions, and a deck short of one is not whole.
//! A built-in plugin is something the deck can be without: a crate of its own that the parts know nothing of, loaded
//! on the kernel like any plugin, which brings its record, its routes and actions, its loop, and the files of its
//! page (carried in the program). The person switches it on and off where the add-ons are listed (设置 → 插件; the
//! settings' `plugins.<id>.on`, on unless it says otherwise), with the deck running: switched off, its routes and
//! actions are taken off the tables, its loops end, and the page no longer loads its files.
//!
//! What this part does for them (`plugin`): loads those that are on, and loads and unloads on the person's switch;
//! says to the page which there are and which files to load (`GET /api/plugins`), and gives the files
//! (`GET /plug/<id>/<file>`, only of a plugin that is on); and notes on the web's tables which routes and actions
//! are a plugin's (`Web::beside`), so that `sturnus check` knows them for what they are. What a plugin has to say to
//! a session as it begins (`Builtin::blurb`) is the program's to add where the session is greeted, for the plugins
//! the settings have on (`is_on`).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use serde_json::{Map, Value, json};
use sturnus_base::{py, tx};
use sturnus_kernel::{Context, Fiber, Inject, Plugin, plugin_fn};

use crate::api::{self, Done};
use crate::config::Config;
use crate::part;
use crate::web::{Answer, Asked, Reply, Web};

/// Where this part's routes stand among the routes (after every part's).
const ORDER: u32 = 220;

/// A built-in plugin, as its crate describes it.
pub struct Builtin {
    /// Its id: one word of lower-case letters, digits and `-`. The name its settings and its files are under.
    pub id: &'static str,
    /// Its name and a line on it, in Chinese and in English.
    pub name: (&'static str, &'static str),
    pub about: (&'static str, &'static str),
    /// The routes it answers, each a path exactly: (the method, the path).
    pub routes: &'static [(&'static str, &'static str)],
    /// The actions it answers (`POST /api/<name>`).
    pub actions: &'static [&'static str],
    /// The files of its page, carried in the program: (the name, what is in it). Those ending `.css` are loaded as
    /// styles and those ending `.js` as scripts, in this order, after the page's own.
    pub files: &'static [(&'static str, &'static str)],
    /// What a session is told of it as it begins (a line or two of plain text; '' for nothing).
    pub blurb: &'static str,
    /// The commands it brings to `amail`, as lines of `amail help` ('' for none).
    pub help: &'static str,
    /// The plugin itself, made anew each time it is loaded.
    pub plugin: Box<dyn Fn() -> Rc<dyn Plugin>>,
    /// Told when the person switches it off, before it is unloaded (not when the deck ends): where it lets go of
    /// what a plugin that is off should not leave behind.
    pub off: Option<Box<dyn Fn()>>,
}

/// What of a built-in plugin the routes need (all of it but the plugin itself, which stays on the kernel's thread).
struct Meta {
    id: &'static str,
    name: (&'static str, &'static str),
    about: (&'static str, &'static str),
    files: &'static [(&'static str, &'static str)],
}

/// Whether ID may be a built-in plugin's id.
fn an_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Whether the settings have the plugin ID on: on unless `plugins.<id>.on` is there and says otherwise.
pub fn is_on(config: &Config, id: &str) -> bool {
    match config.get("plugins").get(id).and_then(|p| p.get("on")) {
        Some(on) => py::truthy(on),
        None => true,
    }
}

/// The part's own state, shared with its routes.
struct State {
    metas: Vec<Meta>,
    config: Arc<Config>,
    on: Mutex<HashMap<&'static str, bool>>,
    /// To the kernel's thread, where plugins are loaded and unloaded: (the plugin, whether it is to be on).
    switch: tokio::sync::mpsc::UnboundedSender<(&'static str, bool)>,
}

impl State {
    fn on(&self, id: &str) -> bool {
        self.on
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .copied()
            .unwrap_or(false)
    }

    /// `GET /api/plugins`: the built-in plugins, and for those that are on the files the page loads.
    fn list(&self, a: &Asked) -> Answer {
        let plugins: Vec<Value> = self
            .metas
            .iter()
            .map(|m| {
                let on = self.on(m.id);
                let files = |end: &str| -> Vec<String> {
                    m.files
                        .iter()
                        .filter(|(name, _)| on && name.ends_with(end))
                        .map(|(name, _)| format!("/plug/{}/{name}", m.id))
                        .collect()
                };
                json!({"id": m.id, "name": tx(m.name.0, m.name.1), "about": tx(m.about.0, m.about.1), "on": on,
                       "styles": files(".css"), "scripts": files(".js")})
            })
            .collect();
        Answer::json(a.req, &json!({"ok": true, "plugins": plugins}), 200)
    }

    /// `GET /plug/<id>/<file>`: a file of the page of a plugin that is on.
    fn file(&self, a: &Asked) -> Answer {
        let found = a
            .req
            .bare()
            .strip_prefix("/plug/")
            .and_then(|rest| rest.split_once('/'))
            .and_then(|(id, name)| {
                let m = self.metas.iter().find(|m| m.id == id && self.on(id))?;
                m.files.iter().find(|(n, _)| *n == name)
            });
        match found {
            Some((name, text)) => Answer::carried(a.req, name, text.as_bytes()),
            None => Answer::empty(404),
        }
    }

    /// The action `plugin`: `{id, on}`, the person's switch. Saved first; the plugin is loaded or unloaded a moment
    /// after.
    fn act(&self, a: &Asked) -> anyhow::Result<Done> {
        let id = a.body.get("id").and_then(Value::as_str).unwrap_or("");
        let Some(m) = self.metas.iter().find(|m| m.id == id) else {
            return Ok((
                false,
                Reply::Msg(tx("没有这个内置插件", "No such built-in plugin").to_string()),
            ));
        };
        let on = py::truthy(a.body.get("on").unwrap_or(&Value::Null));
        let mut plugins = match self.config.get("plugins") {
            Value::Object(p) => p,
            _ => Map::new(),
        };
        let mut mine = match plugins.get(m.id) {
            Some(Value::Object(p)) => p.clone(),
            _ => Map::new(),
        };
        mine.insert("on".into(), json!(on));
        plugins.insert(m.id.into(), Value::Object(mine));
        let mut patch = Map::new();
        patch.insert("plugins".into(), Value::Object(plugins));
        self.config.set_saved(patch)?;
        self.on
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(m.id, on);
        let _ = self.switch.send((m.id, on));
        let (zh, en) = if on {
            (
                format!("「{}」已打开", m.name.0),
                format!("“{}” is on", m.name.1),
            )
        } else {
            (
                format!("「{}」已关闭", m.name.0),
                format!("“{}” is off", m.name.1),
            )
        };
        Ok((true, Reply::Msg(tx(&zh, &en).to_string())))
    }
}

/// The plugins that are loaded, on the kernel's thread.
struct Loaded {
    ctx: Context,
    web: Arc<Web>,
    list: Vec<Builtin>,
    fibers: RefCell<HashMap<&'static str, Fiber>>,
    /// The deck's beginning (`begin::Begin`) has been heard, or there was none to wait for.
    begun: Rc<Cell<bool>>,
}

impl Loaded {
    fn load(&self, id: &str) {
        let Some(b) = self.list.iter().find(|b| b.id == id) else {
            return;
        };
        if self.fibers.borrow().contains_key(b.id) {
            return;
        }
        // (a plugin is loaded as this part was: held until the deck begins, quietly in a deck that only checks itself.
        // One loaded after the beginning has nothing left to wait for: held, its loops would never start.)
        let mut config = self.ctx.fiber().config();
        if self.begun.get()
            && let Some(o) = config.as_object_mut()
        {
            o.remove("held");
        }
        match self.ctx.plugin(&(b.plugin)(), config) {
            Ok(fiber) => {
                self.web.beside(b.id, b.routes, b.actions);
                self.fibers.borrow_mut().insert(b.id, fiber);
            }
            Err(e) => tracing::error!("the plugin {} could not be loaded: {e}", b.id),
        }
    }

    async fn unload(&self, id: &str) {
        let fiber = self.fibers.borrow_mut().remove(id);
        if let Some(fiber) = fiber {
            let off = self.list.iter().find(|b| b.id == id);
            if let Some(off) = off.and_then(|b| b.off.as_ref()) {
                off();
            }
            fiber.dispose().await;
            self.web.beside_drop(id);
        }
    }
}

/// The built-in plugins LIST, as a part of the deck: provided as `builtins`, with its routes, its action, and those
/// of the plugins that are on loaded under it.
pub fn plugin(list: Vec<Builtin>) -> Rc<dyn Plugin> {
    let list = RefCell::new(Some(list));
    plugin_fn(
        api::BUILTINS,
        Inject::new(api::needs(api::BUILTINS).iter().copied()),
        move |ctx, _| {
            let list = list.borrow_mut().take().unwrap_or_default();
            for b in &list {
                anyhow::ensure!(
                    an_id(b.id),
                    "a built-in plugin's id is one word: {:?}",
                    b.id
                );
            }
            let config = ctx.get::<Config>(api::CONFIG)?;
            let web = ctx.get::<Web>(api::WEB)?;
            let (switch, mut switched) = tokio::sync::mpsc::unbounded_channel();
            let state = Arc::new(State {
                metas: list
                    .iter()
                    .map(|b| Meta {
                        id: b.id,
                        name: b.name,
                        about: b.about,
                        files: b.files,
                    })
                    .collect(),
                on: Mutex::new(list.iter().map(|b| (b.id, is_on(&config, b.id))).collect()),
                config,
                switch,
            });
            let s = state.clone();
            part::route_exact(
                ctx,
                &web,
                ORDER,
                "GET",
                "/api/plugins",
                Arc::new(move |a| s.list(a)),
            )?;
            let s = state.clone();
            part::route(
                ctx,
                &web,
                ORDER + 10,
                "GET",
                "/plug/",
                Arc::new(move |a| s.file(a)),
            )?;
            let s = state.clone();
            part::action(ctx, &web, "plugin", Arc::new(move |a| s.act(a)))?;

            let begun = Rc::new(Cell::new(!crate::begin::is_held(ctx)));
            if !begun.get() {
                let heard = begun.clone();
                ctx.listen::<crate::begin::Begin>(move |_| heard.set(true))?;
            }
            let loaded = Rc::new(Loaded {
                ctx: ctx.clone(),
                web: web.clone(),
                list,
                fibers: RefCell::default(),
                begun,
            });
            for b in &loaded.list {
                if state.on(b.id) {
                    loaded.load(b.id);
                }
            }
            // (when this part goes, its plugins go with it, being loaded under it: what they left for sessions is
            // taken away, and the tables' notes of them)
            let l = loaded.clone();
            ctx.defer(move || {
                for (id, _) in l.fibers.borrow_mut().drain() {
                    l.web.beside_drop(id);
                }
            })?;
            let l = loaded.clone();
            ctx.spawn_local(async move {
                while let Some((id, on)) = switched.recv().await {
                    if on {
                        l.load(id);
                    } else {
                        l.unload(id).await;
                    }
                }
            })?;
            Ok(())
        },
    )
}
