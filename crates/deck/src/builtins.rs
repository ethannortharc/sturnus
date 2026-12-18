//! Built-in plugins: features that come with the program and stand beside the deck's parts.
//!
//! A part is the deck itself: the lists of `api` name its routes and actions, and a deck short of one is not whole.
//! A built-in plugin is something the deck can be without: a crate of its own that the parts know nothing of, loaded
//! on the kernel like any plugin, which brings its record, its routes and actions, its loop, and the files of its
//! page (carried in the program). The person switches it on and off where the add-ons are listed (设置 → 插件; the
//! settings' `plugins.<id>.on`; where it says nothing, as the plugin says of itself, `Builtin::usual_on`: on for all but
//! a plugin that begins off, such as the news), with the deck running: switched off, its routes and
//! actions are taken off the tables, its loops end, and the page no longer loads its files. Only the person switches
//! one, in a browser signed in: a paired phone's key is let in by the deck's gate, and not to the switch (a key that
//! could switch the pushes to the phone off could silence them).
//!
//! What this part does for them (`plugin`): loads those that are on, and loads and unloads on the person's switch;
//! says to the page which there are and which files to load (`GET /api/plugins`), and gives the files
//! (`GET /plug/<id>/<file>`, only of a plugin that is on); notes on the web's tables which routes and actions are a
//! plugin's (`Web::beside`), so that `sturnus check` knows them for what they are; and tells each plugin it loads which
//! built-in plugins are registered, each with the views of its page, its actions and their `do` words (in its config:
//! `registered`), so that one may know the others' names without naming any. What a plugin has to say to a session as it begins (`Builtin::blurb`, a clause of
//! the start's sentence of triggers) and its commands (`Builtin::help`, its topic of `amail help`) are the program's to
//! add where the session is greeted and where amail is asked for help, for the plugins the settings have on (`is_on`).
//!
//! The same answer says what the program itself is made of, for the settings' 「程序和插件」: its version and its parts
//! (`PROGRAM`: every plugin of the kernel the deck is made of, `api::PARTS`, with a name and a line for the person,
//! and where a switch of its own is, when it has one). The parts are always on.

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
    /// The views of its page beside the one its id names, each one word (`[a-z0-9_-]`, 1 to 32): the page names a view
    /// of it `<id>/<view>` where it is counted (the usage plugin), and any other `<id>/other`.
    pub views: &'static [&'static str],
    /// The `do` words its actions take, as they dispatch them (`[a-z0-9_]`, 1 to 40): where what is used is counted
    /// (the usage plugin), `<action>/<do>` is kept for these and `<action>/other` for any other word a caller sent.
    /// A test in the plugin's own crate holds the list to what its action dispatches.
    pub dos: &'static [&'static str],
    /// The files of its page, carried in the program: (the name, what is in it). Those ending `.css` are loaded as
    /// styles and those ending `.js` as scripts, in this order, after the page's own.
    pub files: &'static [(&'static str, &'static str)],
    /// When a session should reach for it, as the session is told at its start while the plugin is on: a clause of
    /// the sentence of triggers (`WORD (CLAUSE)`, WORD its `amail` word), at most 160 characters and no sentence;
    /// how is said by `amail help WORD`. '' for nothing.
    pub blurb: &'static str,
    /// The commands it brings to `amail`, as lines of `amail help` ('' for none): its topic, `amail help WORD`.
    pub help: &'static str,
    /// Whether it is on where the settings say nothing of it (`is_on`): true for a plugin that is there from the
    /// start, false for one that waits until the person switches it on (the news: it spends the person's allowance
    /// and calls the web).
    pub usual_on: bool,
    /// The plugin itself, made anew each time it is loaded.
    pub plugin: Box<dyn Fn() -> Rc<dyn Plugin>>,
    /// Told when the person switches it off, before it is unloaded (not when the deck ends): where it lets go of
    /// what a plugin that is off should not leave behind.
    pub off: Option<Box<dyn Fn()>>,
}

impl Builtin {
    /// Whether the settings CONFIG have it on (`is_on`, by what it is where they say nothing).
    pub fn on_in(&self, config: &Config) -> bool {
        is_on(config, self.id, self.usual_on)
    }

    /// The word it brings to `amail` (`amail app …`), as the first line of its help names it: the name of its topic in
    /// `amail help` and of its clause at a session's start. None where it brings no command.
    pub fn word(&self) -> Option<&'static str> {
        let help: &'static str = self.help;
        help.trim_start()
            .strip_prefix("amail ")?
            .split_whitespace()
            .next()
    }
}

/// What of a built-in plugin the routes need (all of it but the plugin itself, which stays on the kernel's thread).
struct Meta {
    id: &'static str,
    name: (&'static str, &'static str),
    about: (&'static str, &'static str),
    files: &'static [(&'static str, &'static str)],
}

/// A part of the program as the settings list it: its id (`api::PARTS`), its name and a line on what it does for the
/// person (Chinese, English), and where a switch of its own is ('' none; `#/…` a page; `settings:<pane>` a pane of
/// the settings), with what that place is called.
pub struct Part {
    pub id: &'static str,
    pub name: (&'static str, &'static str),
    pub about: (&'static str, &'static str),
    pub switch: (&'static str, &'static str, &'static str),
}

const fn part(
    id: &'static str,
    name: (&'static str, &'static str),
    about: (&'static str, &'static str),
    switch: (&'static str, &'static str, &'static str),
) -> Part {
    Part {
        id,
        name,
        about,
        switch,
    }
}

/// No switch of its own.
const NONE: (&str, &str, &str) = ("", "", "");
/// The settings' 「助手与模型」, 「访问」.
const MODELS: (&str, &str, &str) = (
    "settings:models",
    "设置 → 助手与模型",
    "Settings → Assistant & models",
);
const ACCESS: (&str, &str, &str) = ("settings:access", "设置 → 访问", "Settings → Access");

/// The program's parts, in the order they load: one row for each of `api::PARTS` (a test holds the two together).
pub const PROGRAM: &[Part] = &[
    part(
        api::CONFIG,
        ("设置", "Settings"),
        ("读和保存这些设置。", "Reads and keeps these settings."),
        NONE,
    ),
    part(
        api::MODELS,
        ("模型", "Models"),
        (
            "把总结、简报、Bot 的活交给你选的 agent 或 API。",
            "Hands summaries, briefings and the bot's work to the agent or API you chose.",
        ),
        MODELS,
    ),
    part(
        api::STORE,
        ("记录", "The record"),
        (
            "会话、事、任务等等，存在这台机器上的一个数据库里。",
            "Sessions, matters, tasks and the rest, kept in one database on this machine.",
        ),
        NONE,
    ),
    part(
        api::ACCESS,
        ("登录", "Sign-in"),
        (
            "谁能打开这些页面：这台机器、配对的手机、tailnet 上的设备。",
            "Who may open these pages: this machine, paired phones, devices on the tailnet.",
        ),
        ACCESS,
    ),
    part(
        api::WEB,
        ("网页服务", "The web side"),
        (
            "这些页面本身：地址、页面文件、各部分的接口，和 tailnet 上的地址。",
            "These pages themselves: the address, the page's files, each part's routes, and the address on the tailnet.",
        ),
        NONE,
    ),
    part(
        api::ACCOUNTS,
        ("账号", "Accounts"),
        (
            "各 agent 登录的账号，和它们的用量上限用了多少；只读本机的文件。",
            "The accounts the agents are signed in to and how much of their limits is used, read from this machine's files.",
        ),
        NONE,
    ),
    part(
        api::PAGES,
        ("网页转发", "Pages passed on"),
        (
            "把这台机器上的网页转给手机和别的设备打开。",
            "Passes pages of this machine on to phones and other devices.",
        ),
        NONE,
    ),
    part(
        api::SESSIONS,
        ("会话", "Sessions"),
        (
            "每两秒看一次所有会话：在做什么、等不等你；终端和讨论区。",
            "Looks at every session every two seconds: what it does and whether it waits on you; terminals and channels.",
        ),
        NONE,
    ),
    part(
        api::SUMMARIES,
        ("总结和简报", "Summaries and briefings"),
        (
            "给会话写进展，写日报、周报、月报，把语音转成文字。",
            "Writes each session's progress and the reports of days, weeks and months, and turns speech into text.",
        ),
        (
            "settings:models",
            "设置 → 助手与模型：自动写简报",
            "Settings → Assistant & models: reports written by themselves",
        ),
    ),
    part(
        api::TASKS,
        ("任务", "Tasks"),
        (
            "每个项目在推进的事，比会话活得久。",
            "What each project is working through; tasks outlast sessions.",
        ),
        NONE,
    ),
    part(
        api::KEPT,
        ("留下的会话", "Kept sessions"),
        (
            "结束的会话也留着：可以再打开、接着做、搜索。",
            "Sessions that ended are kept: opened again, resumed, searched.",
        ),
        NONE,
    ),
    part(
        api::QUEUE,
        ("排队", "The queue"),
        (
            "等会话空了再发的话，助手先看一遍。",
            "Words to send once a session is free, looked over by the assistant first.",
        ),
        NONE,
    ),
    part(
        api::SPACES,
        ("工作区", "Workspaces"),
        (
            "按文件夹把会话归进工作区。",
            "Puts sessions into workspaces by their folders.",
        ),
        NONE,
    ),
    part(
        api::MATTERS,
        ("事和桌面", "Matters and the desk"),
        (
            "桌面、每件事的页面、看板、派一队、落实和对齐。",
            "The desk, each matter's page, the board, teams, what became of your words, and aligning.",
        ),
        NONE,
    ),
    part(
        api::PACKAGE,
        ("档案", "Packages"),
        (
            "每个项目的档案：它是什么、怎么搭的、在哪运行；总览列出所有项目。",
            "Each project's package: what it is, how it is built, where it runs; the overview lists every project.",
        ),
        (
            "#/over",
            "总览：档案的总开关",
            "Overview: the packages' switch",
        ),
    ),
    part(
        api::FILES,
        ("页面和文件", "Pages and files"),
        (
            "会话交给你看的文件和页面，按事放好。",
            "The files and pages sessions hand you, kept with their matters.",
        ),
        NONE,
    ),
    part(
        api::KNOW,
        ("学到的", "What was learned"),
        (
            "会话用 amail find 查以前做过的事，用 amail learn 给下一个会话留话。",
            "Sessions look up what was done with amail find, and leave notes for the next with amail learn.",
        ),
        NONE,
    ),
    part(
        api::BOT,
        ("Bot", "The bot"),
        (
            "读你在桌面上说的话，查过再决定打开什么、发给谁、怎么答。",
            "Reads what you say at the desk and looks things up before it decides what to open, where words go, how to answer.",
        ),
        MODELS,
    ),
    part(
        api::MIND,
        ("叫醒和来信", "Waking and mail"),
        (
            "会话之间的信，和什么时候叫醒一个会话。",
            "Mail between sessions, and when a session is woken for it.",
        ),
        NONE,
    ),
    part(
        api::PLANS,
        ("定时和自己装的插件", "By the clock, and add-ons"),
        (
            "按时做的事，和你自己装的插件（列在下面）。",
            "What runs by the clock, and the add-ons you installed (listed below).",
        ),
        NONE,
    ),
    part(
        api::PHONE,
        ("手机", "The phone"),
        (
            "手机页面和 iPhone 应用用到的部分。",
            "What the phone's pages and the iPhone app use.",
        ),
        NONE,
    ),
    part(
        api::BUILTINS,
        ("内置插件", "Built-in plugins"),
        (
            "下面这些内置插件的开关。",
            "The switches of the built-in plugins below.",
        ),
        NONE,
    ),
];

/// Whether ID may be a built-in plugin's id.
fn an_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Whether V may be a view of a built-in plugin's page.
fn a_view(v: &str) -> bool {
    (1..=32).contains(&v.len())
        && v.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// Whether W may be a `do` word of a built-in plugin's action, or its action's name: as the web's tables count them
/// (`web::table::a_counted_word`).
fn a_word(w: &str) -> bool {
    crate::web::table::a_counted_word(w)
}

/// Where in the config of a plugin it loads this part tells it the built-in plugins registered.
const REGISTERED: &str = "builtins";

/// A built-in plugin registered, as this part tells each plugin it loads (`registered`): its id, the views of its page
/// (`Builtin::views`), its actions and the `do` words they take (`Builtin::actions`, `Builtin::dos`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Registered {
    pub id: String,
    pub views: Vec<String>,
    pub actions: Vec<String>,
    pub dos: Vec<String>,
}

/// The built-in plugins registered, as this part tells each plugin it loads in its CONFIG. Nothing for a plugin loaded
/// otherwise; what is no such list is passed over, and a word of a list that is no such word (an action or a `do`
/// missing is none).
pub fn registered(config: &Value) -> Vec<Registered> {
    let Some(list) = config.get(REGISTERED).and_then(Value::as_array) else {
        return vec![];
    };
    let words = |b: &Value, key: &str, ok: fn(&str) -> bool| -> Vec<String> {
        b.get(key)
            .and_then(Value::as_array)
            .map(|l| {
                l.iter()
                    .filter_map(Value::as_str)
                    .filter(|w| ok(w))
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default()
    };
    list.iter()
        .filter_map(|b| {
            let id = b.get("id")?.as_str().filter(|id| an_id(id))?;
            b.get("views")?.as_array()?;
            Some(Registered {
                id: id.to_string(),
                views: words(b, "views", a_view),
                actions: words(b, "actions", a_word),
                dos: words(b, "dos", a_word),
            })
        })
        .collect()
}

/// Whether the settings have the plugin ID on: USUAL (what the plugin is where nothing is said, `Builtin::usual_on`)
/// unless `plugins.<id>.on` is there. It is read as the switch writes it, a JSON boolean: anything else that stands
/// there (a string "false" written by hand, which would read as true; a string "true", which would read as on for a
/// plugin that begins off) is off.
pub fn is_on(config: &Config, id: &str, usual: bool) -> bool {
    match config.get("plugins").get(id).and_then(|p| p.get("on")) {
        Some(on) => *on == Value::Bool(true),
        None => usual,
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
        let parts: Vec<Value> = PROGRAM
            .iter()
            .map(|p| {
                json!({"id": p.id, "name": tx(p.name.0, p.name.1), "about": tx(p.about.0, p.about.1),
                       "switch": p.switch.0, "switch_at": tx(p.switch.1, p.switch.2)})
            })
            .collect();
        Answer::json(
            a.req,
            &json!({"ok": true, "plugins": plugins, "version": crate::VERSION, "parts": parts}),
            200,
        )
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

    /// The action `plugin`: `{id, on}`, the person's switch, in a browser signed in (WEB's sign-in: not a phone's
    /// key). Saved first; the plugin is loaded or unloaded a moment after.
    fn act(&self, web: &Web, a: &Asked) -> anyhow::Result<Done> {
        if web.signed(a.req).is_none() {
            return Ok((
                false,
                Reply::Msg(
                    tx(
                        "内置插件只能在登录了的浏览器里打开和关闭",
                        "Built-in plugins are switched only in a signed-in browser",
                    )
                    .to_string(),
                ),
            ));
        }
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
    /// The built-in plugins registered, as each plugin loaded is told them (`registered`).
    registered: Value,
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
        let mut config = match self.ctx.fiber().config() {
            Value::Object(o) => o,
            _ => Map::new(),
        };
        if self.begun.get() {
            config.remove("held");
        }
        config.insert(REGISTERED.into(), self.registered.clone());
        let config = Value::Object(config);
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
                anyhow::ensure!(
                    b.views.iter().all(|v| a_view(v)),
                    "a view of a built-in plugin is one word: {:?}",
                    b.views
                );
                anyhow::ensure!(
                    b.dos.iter().all(|d| a_word(d)),
                    "a do of a built-in plugin's action is one word: {:?}",
                    b.dos
                );
            }
            let registered = json!(
                list.iter()
                    .map(|b| json!({"id": b.id, "views": b.views, "actions": b.actions, "dos": b.dos}))
                    .collect::<Vec<_>>()
            );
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
                on: Mutex::new(list.iter().map(|b| (b.id, b.on_in(&config))).collect()),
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
            let (s, w) = (state.clone(), web.clone());
            part::action(ctx, &web, "plugin", Arc::new(move |a| s.act(&w, a)))?;

            let begun = Rc::new(Cell::new(!crate::begin::is_held(ctx)));
            if !begun.get() {
                let heard = begun.clone();
                ctx.listen::<crate::begin::Begin>(move |_| heard.set(true))?;
            }
            let loaded = Rc::new(Loaded {
                ctx: ctx.clone(),
                web: web.clone(),
                list,
                registered,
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The settings' list of the program's parts holds every plugin of the kernel the deck is made of, each once, in
    /// the order they load, and nothing else: a new part with no row here fails this.
    #[test]
    fn the_program_s_list_holds_every_part_of_the_deck() {
        let listed: Vec<&str> = PROGRAM.iter().map(|p| p.id).collect();
        assert_eq!(
            listed,
            api::PARTS,
            "a part of the deck with no row in PROGRAM, or a row of none"
        );
        for p in PROGRAM {
            for t in [p.name.0, p.name.1, p.about.0, p.about.1] {
                assert!(
                    !t.trim().is_empty() && !t.contains(['<', '>', '"']),
                    "{}: {t:?}",
                    p.id
                );
            }
            let (to, zh, en) = p.switch;
            assert!(
                to.is_empty()
                    || (to.starts_with("#/") && to[2..].bytes().all(|b| b.is_ascii_lowercase()))
                    || to
                        .strip_prefix("settings:")
                        .is_some_and(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_lowercase())),
                "{}: {to:?}",
                p.id
            );
            assert_eq!(
                to.is_empty(),
                zh.is_empty() || en.is_empty(),
                "{}: where its switch is, unnamed",
                p.id
            );
        }
    }
}
