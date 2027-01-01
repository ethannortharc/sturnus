//! What passes between the deck's parts: one trait per part, the names the parts are provided under, what each needs,
//! and where the Python's chains of `if`s put the routes and actions. (`sturnus`: the class `Deck`, lines 3365 to
//! 6880, split by `docs/design/deck-map.json`; `docs/design/deck-api.md` lists what crosses between the parts, and
//! `docs/design/porting.md`, "The deck as plugins", says how the parts are plugins.)
//!
//! Nothing here does anything: it fixes the interfaces, so that the parts can be ported one by one by different hands
//! and still fit.
//!
//! **How a part is provided.** Each part's plugin makes its service and provides it under its name, held as the trait
//! object: `ctx.provide(api::KEPT, Arc::new(kept as Arc<dyn Kept>))`; a part that needs it says so in its `inject`
//! (`needs`) and gets it with `ctx.get::<Arc<dyn Kept>>(api::KEPT)`.
//!
//! **Calls against the load order.** The kernel loads a plugin only once what it injects is there, so what the parts
//! need of each other must have no cycle. The Python's calls have many (the collect pulls from nearly every part, and
//! every part notes on the sessions'): `needs` keeps the calls that go down the load order (`PARTS`), and a call that
//! goes up it is made through a part taken late: the lower part's plugin puts a fiber under its own that needs the
//! higher part (`late(ctx, api::KEPT, &slot)`), and the kernel runs it when that part is loaded and undoes it when
//! that part goes, or reloads. The slot (`Late`) is the lower part's own: the higher part knows nothing of who takes
//! it, so a new part can take any other late without that one being touched. `LATE` lists the calls made so. While
//! the slot is empty (at start, or while the higher part reloads) the lower part passes the call over, as if that
//! part had nothing to say.
//!
//! **Conventions.** A session, a record's row, a task, a request's body: `Obj` or `Value`, as the Python passes dicts.
//! Text is `&str` / `String`; a time is `f64`, seconds since the epoch. What the Python returns as `(ok, msg)`, `msg`
//! a line to show or a dict of data: `Done`. A method that can raise where its callers catch it (an action, whose
//! raise the web layer answers; a loop's step, whose raise is noted) gives back an `anyhow::Result`; a view that
//! cannot, a plain value. Big things read often (the state, the sessions, the reports) come back as `Arc` snapshots:
//! what comes back does not change; the part's next change makes a new one.
//!
//! **Not here.** `Deck.act` (4540) is no method: each part puts its own actions on `web::Web` (`ACTIONS`), and only
//! the one action another part calls (`say`) is on its part's trait. A method of `deck-api.md` that only `act` called
//! is a part's own once the action is its own: each trait says which those are. The tables of the report that came with
//! this file are kept here as `ACTIONS`, `GET`, `POST`, `needs`, `LATE`; the fields each part owns are in the first
//! lines of its trait.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};

use serde_json::{Map, Value};
use sturnus_kernel::{Context, Disposer, Fiber, Inject, KernelError};

use crate::web::Reply;

/// A dict of the Python's: a session, a record's row, a task, a request's body.
pub type Obj = Map<String, Value>;

/// What the Python returns as `(ok, msg)`: whether it went, and a line to show or data for the page.
pub type Done = (bool, Reply);

/// Each process the collect saw, by its pid: when it started (`born` in `Deck.collect`, 3437).
pub type Born = HashMap<i64, f64>;

/// The names pages of matters were given: `[(matter, [name, …])]`, in the order they were made (matters.py
/// `pages_of`; `sturnus_matters::Pages` there).
pub type PageNames = Vec<(String, Vec<String>)>;

/// A part higher in the load order, had while it is loaded: the slot a lower part keeps for it. (See "Calls against
/// the load order" above.)
pub struct Late<T: ?Sized>(RwLock<Option<Arc<T>>>);

impl<T: ?Sized> Late<T> {
    pub fn new() -> Arc<Late<T>> {
        Arc::new(Late(RwLock::new(None)))
    }

    /// The part, when it is loaded.
    pub fn get(&self) -> Option<Arc<T>> {
        self.0.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn set(&self, part: Option<Arc<T>>) {
        *self.0.write().unwrap_or_else(|e| e.into_inner()) = part;
    }
}

/// In a lower part's plugin: take the part provided as NAME late, into SLOT. A fiber under this plugin's that needs
/// that part: the kernel runs it once the part is loaded (filling the slot) and undoes it when the part goes or this
/// plugin does (emptying it), as often as that happens.
pub fn late<T: ?Sized + Send + Sync + 'static>(
    ctx: &Context,
    name: &'static str,
    slot: &Arc<Late<T>>,
) -> Result<Fiber, KernelError> {
    let slot = slot.clone();
    ctx.inject(Inject::new([name]), move |ctx| {
        let part = ctx.get::<Arc<T>>(name)?;
        slot.set(Some((*part).clone()));
        let slot = slot.clone();
        ctx.effect("late", move || {
            Ok(Some(Disposer::new(move || slot.set(None))))
        })?;
        Ok(())
    })
}

// ---------- the names the services are provided under ----------

pub const CONFIG: &str = "config";
pub const STORE: &str = "store";
pub const ACCESS: &str = "access";
pub const WEB: &str = "web";
/// A model asked for an answer (`Model`): what `ask_model` is, as a service.
pub const MODELS: &str = "models";
pub const SESSIONS: &str = "sessions";
pub const SUMMARIES: &str = "summaries";
pub const MIND: &str = "mind";
pub const TASKS: &str = "tasks";
pub const QUEUE: &str = "queue";
pub const SPACES: &str = "spaces";
pub const ACCOUNTS: &str = "accounts";
pub const KEPT: &str = "kept";
pub const MATTERS: &str = "matters";
pub const BOT: &str = "bot";
pub const PAGES: &str = "pages";
pub const PLANS: &str = "plans";
/// The phone's side: a part with routes of its own, of which one thing is asked (`Phone`).
pub const PHONE: &str = "phone";
/// A project's package (`package`): its record, what git says of it, its routes, its action, and its loop that keeps
/// packages current. A part of no Python; `mind` gives it the packages sessions hand in.
pub const PACKAGE: &str = "package";
/// A matter's pages and files (`files`): the files sessions hand in (`amail file`) and the person puts there, kept
/// beside the matter's pages, its routes, and the person's actions on both. A part of no Python; `mind` gives it what
/// sessions leave in the mail home, and `matters` its actions on `/api/matter`.
pub const FILES: &str = "files";
/// The built-in plugins (`builtins`): what comes with the program and stands beside the parts, each a crate of its
/// own, loaded and unloaded on the person's switch. A part of no Python.
pub const BUILTINS: &str = "builtins";
/// What was done, for the agents at work (`know`): one index over what the other parts keep of the agents' work, kept
/// by its own loop; the questions sessions ask of it (`amail find`, `amail open`) and the notes they leave for the
/// next session (`amail learn`), through the mail home; and the person's list of those notes, its route and action. A
/// part of no Python; nothing calls it.
pub const KNOW: &str = "know";

/// Every part and service, in an order they can be loaded in: each needs only those before it.
pub const PARTS: &[&str] = &[
    CONFIG, MODELS, STORE, ACCESS, WEB, ACCOUNTS, PAGES, SESSIONS, SUMMARIES, TASKS, KEPT, QUEUE,
    SPACES, MATTERS, PACKAGE, FILES, KNOW, BOT, MIND, PLANS, PHONE, BUILTINS,
];

/// What a part injects: the services it calls or whose state it reads, each loaded before it. (A call the other way
/// is made through `LATE`.)
pub fn needs(part: &str) -> &'static [&'static str] {
    match part {
        CONFIG | STORE => &[],
        MODELS => &[CONFIG],
        ACCESS => &[CONFIG],
        WEB => &[CONFIG, ACCESS],
        ACCOUNTS => &[STORE],
        PAGES => &[CONFIG, ACCESS, WEB],
        SESSIONS => &[CONFIG, STORE, WEB, ACCOUNTS],
        SUMMARIES => &[CONFIG, MODELS, STORE, WEB, SESSIONS],
        TASKS => &[CONFIG, MODELS, WEB, SESSIONS, SUMMARIES],
        KEPT => &[CONFIG, STORE, WEB, SESSIONS, ACCOUNTS, SUMMARIES, TASKS],
        QUEUE => &[CONFIG, MODELS, STORE, WEB, SESSIONS, SUMMARIES, KEPT],
        SPACES => &[STORE, WEB, SESSIONS, ACCOUNTS, KEPT],
        MATTERS => &[CONFIG, MODELS, STORE, WEB, SESSIONS, PAGES, TASKS, KEPT],
        BOT => &[CONFIG, MODELS, STORE, WEB, SESSIONS, SUMMARIES, MATTERS],
        MIND => &[
            CONFIG, MODELS, WEB, SESSIONS, SUMMARIES, KEPT, MATTERS, PACKAGE, FILES,
        ],
        PLANS => &[CONFIG, STORE, WEB, SESSIONS, KEPT],
        PHONE => &[STORE, ACCESS, WEB, SESSIONS, SUMMARIES, TASKS, KEPT],
        PACKAGE => &[CONFIG, MODELS, STORE, WEB, MATTERS],
        FILES => &[STORE, WEB, KEPT, MATTERS],
        KNOW => &[STORE, WEB, MATTERS],
        BUILTINS => &[CONFIG, WEB],
        _ => &[],
    }
}

/// The calls against the load order: (the lower part, the higher part it calls, what it calls of it). The lower part
/// takes the higher one late (`late`): it has it while it is loaded.
pub const LATE: &[(&str, &str, &[&str])] = &[
    (SESSIONS, SPACES, &["first_spaces", "new_spaces", "bind"]),
    (SESSIONS, KEPT, &["kept_view", "recover_view", "type_in"]),
    (SESSIONS, TASKS, &["tasks_tick"]),
    (
        SESSIONS,
        SUMMARIES,
        &[
            "models_view",
            "review_cfg",
            "voice_view",
            "sums",
            "reports",
            "stories",
            "digests",
            "reviews_brief",
        ],
    ),
    (SESSIONS, QUEUE, &["queue", "queue_act"]),
    (SESSIONS, PLANS, &["addons_view"]),
    (SESSIONS, MATTERS, &["teams_tick", "record"]),
    (SESSIONS, MIND, &["wake"]),
    (SUMMARIES, MIND, &["ws_group"]),
    (SUMMARIES, TASKS, &["scope_of", "tidy_tasks"]),
    (SUMMARIES, QUEUE, &["queue"]),
    (TASKS, MATTERS, &["matters_tasks_anew"]),
    (KEPT, PHONE, &["phone_prompt"]),
    (KEPT, MATTERS, &["record"]),
    (
        MATTERS,
        BOT,
        &["bot_read", "found_pages", "product_found", "steps_said"],
    ),
    (MATTERS, FILES, &["file_act"]),
    (MATTERS, PACKAGE, &["spend_why"]),
    (SESSIONS, PACKAGE, &["spend_why"]),
];

// ---------- where the Python's chains put the routes and actions ----------

/// A branch of the Python's chain of `if`s in `Handler.do_GET` or `Handler._post`: the order to give `web.route` (its
/// place in the chain), the path, the part that puts it on, whether the Python asks for the path exactly (`==` on the
/// path without its query) rather than as a beginning (`startswith`), and the line of `sturnus` it stands at.
///
/// An exact branch on a route that matches by beginning must do itself what the Python's chain does with a path it
/// does not take (see the report: for `/api/stt` that is the action of that name, unknown).
pub struct Place {
    pub order: u32,
    pub path: &'static str,
    pub part: &'static str,
    pub exact: bool,
    pub line: u32,
}

const fn at(order: u32, path: &'static str, part: &'static str, exact: bool, line: u32) -> Place {
    Place {
        order,
        path,
        part,
        exact,
        line,
    }
}

/// `Handler.do_GET` (8236), after the gate. What no branch takes is one of the page's files (`web`'s own).
pub const GET: &[Place] = &[
    at(10, "/api/term", SESSIONS, false, 8240),
    at(20, "/api/state", SESSIONS, false, 8242),
    at(30, "/api/screen", SESSIONS, false, 8245),
    at(40, "/api/app/state", PHONE, false, 8253),
    at(50, "/api/app/session", PHONE, false, 8262),
    at(60, "/api/phone/summary", PHONE, true, 8268),
    at(60, "/api/phone/inbox", PHONE, true, 8268),
    at(70, "/api/board", SESSIONS, false, 8274),
    // (no branch of the Python's: what runs in a session's background, for the page's tab 「后台」)
    at(75, "/api/back", SESSIONS, true, 8284),
    at(80, "/api/story", SUMMARIES, false, 8284),
    at(90, "/api/review", SUMMARIES, false, 8290),
    at(100, "/api/desk", MATTERS, false, 8300),
    at(100, "/api/matter", MATTERS, false, 8300),
    at(100, "/api/words", MATTERS, false, 8300),
    at(100, "/api/model", MATTERS, false, 8300),
    at(100, "/api/ask", MATTERS, false, 8300),
    at(100, "/api/mem", MATTERS, false, 8300),
    at(100, "/api/sync", MATTERS, false, 8300),
    at(100, "/api/team", MATTERS, false, 8300),
    at(100, "/api/product", MATTERS, false, 8300),
    at(100, "/api/web", MATTERS, false, 8300),
    at(110, "/api/digest", SUMMARIES, false, 8364),
    at(120, "/api/tasks", TASKS, false, 8370),
    at(130, "/api/task", TASKS, false, 8375),
    at(140, "/api/kept", KEPT, false, 8381),
    at(150, "/api/diff", KEPT, false, 8388),
    at(160, "/api/search", KEPT, false, 8396),
    at(170, "/api/pic?", KEPT, false, 8399),
    // (no branch of the Python's: a file named in a conversation, and one step of it as it was)
    at(172, "/api/shown", KEPT, true, 8399),
    at(173, "/api/step", KEPT, true, 8399),
    at(180, "/api/transcript", KEPT, false, 8420),
    // (no branch of the Python's: the page of the agents, and what each kind is given for new work)
    at(185, "/api/agents", KEPT, true, 8444),
    // (no branch of the Python's: the documents listed for a project)
    at(186, "/api/material", KEPT, true, 8444),
    // (no branch of the Python's: the person's rules for their agents, and what the agents' own files say)
    at(187, "/api/rules", KEPT, true, 8444),
    // (no branch of the Python's: after its chain, at the line where what no branch took goes to the page's files)
    at(190, "/api/pack", PACKAGE, true, 8444),
    at(190, "/api/packs", PACKAGE, true, 8444),
    at(190, "/api/overview", PACKAGE, true, 8444),
    at(200, "/api/files", FILES, true, 8444),
    at(200, "/api/file", FILES, true, 8444),
    at(210, "/api/know", KNOW, true, 8444),
    at(220, "/api/plugins", BUILTINS, true, 8444),
    at(230, "/plug/", BUILTINS, false, 8444),
    // (every workflow of every layer, for 情报 → 「工作流」: `matters::routes::FLOWS`)
    at(240, "/api/flows", MATTERS, true, 8444),
    // (the access check, and what the computer one sits at is looked over with: `web::check`)
    at(250, "/api/check", WEB, true, 8444),
    at(251, "/there.sh", WEB, true, 8444),
];

/// `Handler._post` (8460), after the gate and the page's header, on the path without its query. Then: a path that is
/// not `/api/<one word>` is not found, `login` is the web's (`Web::post`), and the rest are `ACTIONS`.
pub const POST: &[Place] = &[
    at(10, "/api/stt", SUMMARIES, true, 8467),
    at(20, "/api/agent/tools", BOT, true, 8483),
    at(20, "/api/agent/call", BOT, true, 8483),
    at(30, "/api/phone/actions/", PHONE, false, 8489),
    at(40, "/api/app/pair", PHONE, true, 8494),
    at(50, "/api/access", WEB, true, 8510),
    // (no branch of the Python's: a path of one word, which its chain gives to `act`, where it is an unknown action)
    at(60, "/api/file", FILES, true, 8510),
];

/// Every `what` of `Deck.act` (4540): the part that puts it on `web.action`, and the line of its branch.
pub const ACTIONS: &[(&str, &str, u32)] = &[
    ("task", TASKS, 4544),
    ("say", SESSIONS, 4556),
    ("attribute", SESSIONS, 4572),
    ("board_post", SESSIONS, 4581),
    ("board_seen", SESSIONS, 4581),
    ("topic_new", SESSIONS, 4581),
    ("topic_close", SESSIONS, 4581),
    ("jump", SESSIONS, 4583),
    ("wake", MIND, 4587),
    ("send", SESSIONS, 4600),
    ("rename", SESSIONS, 4610),
    ("dirs", KEPT, 4615),
    ("assistant", SUMMARIES, 4625),
    ("recommend", SUMMARIES, 4627),
    ("stop", SESSIONS, 4629),
    ("unlock", SESSIONS, 4641),
    ("ask_done", SUMMARIES, 4651),
    ("mail_read", MIND, 4653),
    ("mail_reply", MIND, 4653),
    ("report", SUMMARIES, 4668),
    ("summarize", SUMMARIES, 4674),
    ("kept", KEPT, 4679),
    ("matter", MATTERS, 4681),
    ("space", SPACES, 4683),
    ("resume", KEPT, 4685),
    ("handover", KEPT, 4687),
    ("recover", KEPT, 4693),
    ("plan", PLANS, 4695),
    ("terminal", KEPT, 4697),
    ("new", KEPT, 4713),
    ("agents", KEPT, 4713),
    ("rules", KEPT, 4713),
    ("material", KEPT, 4713),
    ("move", KEPT, 4713),
    ("queue", QUEUE, 4715),
    ("type", KEPT, 4717),
    ("review", SUMMARIES, 4723),
    ("models", SUMMARIES, 4744),
    ("voice", SUMMARIES, 4756),
    ("voice_test", SUMMARIES, 4762),
    ("models_test", BOT, 4795),
    ("draft", SUMMARIES, 4815),
    ("work_lang", SUMMARIES, 4826),
    ("addon", PLANS, 4831),
    ("titles", SESSIONS, 4836),
    // (no branch of the Python's: at the line where a name no branch took is said to be unknown)
    ("pack", PACKAGE, 4840),
    // (no branch of the Python's)
    ("plugin", BUILTINS, 4840),
    // (no branch of the Python's)
    ("know", KNOW, 4840),
    // (no branch of the Python's: going on after a usage limit, `sessions::go_on`)
    ("go_on", SESSIONS, 4840),
];

// ---------- the parts ----------

/// How a model is asked, beside the prompt and the kind of work (`ask_model`'s `m`, `key`, `timeout`, `search`).
#[derive(Clone, Debug, Default)]
pub struct Ask {
    /// The model to ask in place of the role's (`{source, model, url, key_env, key_of}`): one being tried on the
    /// settings page.
    pub m: Option<Obj>,
    /// Its key, when the page sent one (None: the one kept for the role, else the environment's).
    pub key: Option<String>,
    /// Seconds for the answer (None: the source's usual limit).
    pub timeout: Option<f64>,
    /// With the web search and nothing else: Claude Code's own models, and Codex's (run confined, as for `bare`).
    pub search: bool,
    /// For a prompt that holds text from outside (the web): asked only of a source that can do nothing on this
    /// machine: Claude Code's own models with no tools at all (and none of the person's settings), a model at an
    /// address, or Codex's command line run confined (a permission profile of its own sandbox under which it reads
    /// nothing of the person's, writes nothing and reaches no network; an answer in whose making it used a tool is
    /// thrown away). pi's command line keeps a shell that reads this machine's files, whatever the prompt says: it
    /// is refused (`Model::can_bare`).
    pub bare: bool,
}

/// `models`: a model asked for an answer, with no tools (`ask_model`, 2094). Every part that asks a model gets this
/// service (`ctx.get::<Arc<dyn Model>>(api::MODELS)`) and takes it through its constructor: the Python's tests put a
/// function of their own in `S.ask_model`'s place, and a test here gives its own `Model`. ROLE is a kind of work
/// (`config::ROLES`: summary, assist, report, …), which the settings give a model to.
pub trait Model: Send + Sync {
    /// The model's answer to PROMPT (the working language's note is added to it). Err: what the Python raises, by
    /// its name and words (`RuntimeError` with what the program said; urllib's errors for a model at an address).
    fn ask(&self, prompt: &str, role: &str, how: &Ask) -> anyhow::Result<String>;

    /// "Whether the model of a role can be given the web search and nothing else: Claude Code's own." (`can_search`,
    /// 2088)
    fn can_search(&self, role: &str) -> bool;

    /// Whether the model of a role can be asked `bare` (`Ask::bare`): Claude Code's own, a model at an address and
    /// Codex's (confined) can, pi's command line cannot. No, unless the model says so itself: text from outside is
    /// not given to a model nobody vouched for.
    fn can_bare(&self, _role: &str) -> bool {
        false
    }
}

/// `sessions`: the live sessions, collected every two seconds, and the state the page polls. Takes over `collect`,
/// `layout`, `boards_view`, `window`, `retitle`, `loop`, `publish`, `lock_issues`, `find`, `note`, `rename`, `_ask`,
/// `Projects`, `Talk`; the actions `say`, `attribute`, the channel's four, `jump`, `send`, `rename`, `stop`, `unlock`,
/// `titles`; the routes `/api/term`, `/api/state`, `/api/screen`, `/api/board`. Owns `everyone`, `all`, `state` (and
/// `lock`, which every accessor here takes), `changed`, `events`, `projects`, `talk`, `launched`, `pending`, `linking`,
/// `names`, `born_at`, `origins`, `titles`, `failed`, `_dirs`, `boards_at`, `teams_at`.
///
/// Not here, being this part's own: `_ask` (6860) and `rename` (6867), called only by its actions `send` and `rename`.
///
/// Taken late (`Late`, `late`): `spaces`: `first_spaces`, `new_spaces`, `bind` in the collect (3661); `tasks`:
/// `tasks_tick` in the collect (3690); `queue`: the queue in the state (3708), `queue_act` for `say`; `matters`: the
/// teams moved on after a good collect (`loop`, 3849); `kept`: `kept_view` and `recover_view` in the collect (3692,
/// 3699), `type_in` for `say`; `summaries`: what the models wrote, put in the state by the collect (3704 to 3721);
/// `plans`: the add-ons in the state (3716); `mind`: `wake` for `say`.
pub trait Sessions: Send + Sync {
    /// The session of that id among those the page shows (`state['sessions']`: not the ended ones `everyone` has
    /// too), or None. (4316; no docstring.) An id that is no string finds none: callers pass `body.get('id')` only
    /// when it is a string that is not empty (`act`, 4543).
    fn find(&self, sid: &str) -> Option<Obj>;

    /// The session of that name among those the page shows and the hooks have named (not `unknown`), or None; None
    /// for no name. (4919; no docstring.) Called by `queue`.
    fn find_name(&self, name: &str) -> Option<Obj>;

    /// A line for the page's events (the last 50, the newest first): what happened, and whether it went well. (3432;
    /// no docstring.) Called by most parts; `web` is given it too (`Web::set_note`).
    fn note(&self, text: &str, ok: bool);

    /// The person's words for a session, as the page's action `say` takes them: B is `{id, text, now}`. "Words for a
    /// session, as the person's: how they get there follows how it stands" (`act('say', …)`, 4556): typed into its
    /// pane or queued till it is free (`say_how`), mailed and woken when it is in no pane; refused when it has exited
    /// or sits at a prompt. Called by `matters` (`team_say` 3866, `matter_say` 5435), `tasks` (`task_act` 'give',
    /// 4531) and `phone` (`phone_answer`, 7415), as `self.act('say', {'id': …, 'text': …})`. A part that sends
    /// words Sturnus composed says so in B's `deck_said` (`sessions::SAID_KEY`: `deck_said::Offer::to_json`): they are
    /// written down as Sturnus's when they are typed in, or when the queue types them in.
    fn say(&self, b: &Obj) -> anyhow::Result<Done>;

    /// All the sessions of the last collect, the ended ones too ("the state holds those on the page"; 3384, set at
    /// 3697 under the lock). Read by `kept`, `tasks`, `summaries`, `matters`, `plans`.
    fn everyone(&self) -> Arc<Vec<Obj>>;

    /// The same sessions as `everyone`, as `self.all` has them (3686): set a moment earlier in each collect, before
    /// the state is put together; empty until the first collect (`getattr(self, 'all', [])`). Read by `summaries`
    /// (`assist` 3955, `recommend` 3989) and `mind` (`wake_how` 4036, `mind` 4137).
    fn all(&self) -> Arc<Vec<Obj>>;

    /// FIELDS laid over the session SID of the last collect, where `everyone` and the state's `sessions` have it: in
    /// the Python both hold the same dicts, so `kept_refresh` (6085), running `kept_view` over `self.everyone`,
    /// changes the page's rows too (their `unseen`, 6067).
    fn everyone_update(&self, sid: &str, fields: Obj);

    /// The state the page polls (`/api/state`; 3377, put together by each collect at 3698).
    fn state(&self) -> Arc<Obj>;

    /// One look at the machine (`Deck.collect`, 3435), which puts the state together anew. The part's own loop takes
    /// one every two seconds; from outside it is asked only where no loop goes: `sturnus check` (9334), which makes
    /// a deck, looks twice and says what it saw. A stand-in has nothing to look at.
    fn collect(&self) -> anyhow::Result<()> {
        Ok(())
    }

    /// Keys of the state set at once, under the lock (`with self.lock: self.state[k] = v`; porting.md's
    /// `sessions.publish(key, value)`): `tasks` (the action `task`, 4553), `voice` (the voice actions, 4760, 4793),
    /// `kept` and `spaces` (`kept_refresh`, 6090), `plans` (`plan_act` 6593, `plan_run` 6609), `addons`
    /// (`addons_tell`, 6645).
    fn state_put(&self, keys: Obj);

    /// Those waiting for news are told (`with self.changed: self.changed.notify_all()`; 3378: "told after every
    /// collect: the phone app's calls wait on it for news"). Also by `plans` (`addons_tell`, 6646).
    fn changed_notify(&self);

    /// Wait at most SECS for the next telling (`self.changed.wait(…)` in `app_state`, 7347: `phone`).
    fn changed_wait(&self, secs: f64);

    /// What was started from this page, until its session shows up (`self.launched[marker] = l`; 3383): `kept`'s
    /// `launch` (6567) and `started` (6786). L: `{kind, name, group, cwd, at, kept}`.
    fn launched_put(&self, marker: &str, l: Obj);

    /// Whether something started from this page for that session that lasts has not shown up yet
    /// (`any(l.get('kept') == kid for l in self.launched.values())`, `launch` 6559).
    fn launched_kept(&self, kid: &str) -> bool;

    /// What was started from this page for the session KID and has not shown up yet: its marks, with what `launched_put`
    /// was given of each. New after 0.62; none by default. Called by `kept` (`stop_kept`).
    fn launched_of(&self, kid: &str) -> Vec<(String, Obj)> {
        let _ = kid;
        vec![]
    }

    /// What was started from this page under MARKER is not awaited any more: it was stopped before it came up. Its card
    /// goes at once; the session may have been started again since, under another mark, and that stays. New after 0.62;
    /// nothing by default (a stand-in part shows no cards). Called by `kept` (`stop`, `stop_setup`, `setups_pass`).
    fn launched_over(&self, marker: &str) {
        let _ = marker;
    }

    /// The deck has ended the window that showed the Codex thread of the row ID: the thread, which Codex's shared
    /// service still tells of, runs no more until something stirs in it. New after 0.62; nothing by default. Called by
    /// `kept` (`stop`).
    fn window_ended(&self, id: &str) {
        let _ = id;
    }

    /// A Codex thread started from this page takes NAME once it shows up (`self.pending[marker] = name`, `started`
    /// 6785; 3382).
    fn pending_put(&self, marker: &str, name: &str);

    /// The task a session started from this page is for, until it is a session (`self.linking[marker] = l`, `started`
    /// 6788; 3385). L: `{task, loc, at}`.
    fn linking_put(&self, marker: &str, l: Obj);

    /// The workspaces and projects, as `Projects` knows them (3391).
    fn projects(&self) -> Arc<dyn Projects>;

    /// What the sessions said to each other (`self.talk.all()`, 2939; `talk` 3376: written by the collect, which
    /// scans Claude Code's files into it). Read by `summaries` (`assist`, 3972).
    fn talk_all(&self) -> Vec<Obj>;
}

/// `summaries`: what models wrote of the sessions, and the models themselves. Takes over `Summaries`, `Reports`,
/// `Cuts`, `Stories`, `Digests`, `summarize_loop`, `assist`, `recommend`, `report`, `review_cfg`, `review_step`,
/// `voice_view`, `models_view`, `model_from`; the actions `assistant`, `recommend`, `ask_done`, `report`, `summarize`,
/// `review`, `models`, `voice`, `voice_test`, `draft`, `work_lang`; the routes `/api/story`, `/api/review`,
/// `/api/digest` and the posted `/api/stt`. Owns `sums`, `reports`, `stories`, `digests`, `reviews`, `review_turn`,
/// `reviewed`.
///
/// Not here, being this part's own: `assist` (3950) and `recommend` (3986), called only by its actions.
///
/// Taken late (`Late`, `late`): `mind`: `ws_group` for `recommend` (4013); `queue`: what waits for a free session,
/// told to the assistant (`assist`, 3973); `tasks`: `scope_of` for `report` (4322), `tidy_tasks` when nothing else
/// waits (4288).
pub trait Summaries: Send + Sync {
    /// The model a role is to be set to, from what the page sent: (role, `{source, model, url, key_env}` as the source
    /// has them, the key typed or None when none was: "the masked one shown back is not a new key"). Err: why not, the
    /// line to show (the Python's `ValueError`, caught by its callers). (6837; no docstring.) Called by `bot` (the
    /// action `models_test`).
    fn model_from(&self, b: &Obj) -> anyhow::Result<(String, Obj, Option<String>)>;

    /// Each role's model as the page shows it: `{role: {source, model, url, key_env, sources, key (masked), label}}`.
    /// (6827; no docstring.) The state's `models` (3706).
    fn models_view(&self) -> Obj;

    /// How the reports of days, weeks, months and years are made: `{on, look, flows, per_day}`, the person's settings
    /// laid over the usual ones. (4293; no docstring.) The state's `review`, with `reviews_brief` (3707).
    fn review_cfg(&self) -> Obj;

    /// Voice input as the page shows it: its settings, each service's key masked, a label, the usual models. (6822; no
    /// docstring.) The state's `voice` (3704).
    fn voice_view(&self) -> Obj;

    /// What a model wrote of each session, its asks and decisions (`self.sums`, 3370).
    fn sums(&self) -> Arc<dyn Sums>;

    /// The sessions' reports (`self.reports`, 3371).
    fn reports(&self) -> Arc<dyn Reports>;

    /// The sessions' stories: their timelines and decisions by topic (`self.stories`, 3372).
    fn stories(&self) -> Arc<dyn Stories>;

    /// The workspaces' overviews (`self.digests`, 3373).
    fn digests(&self) -> Arc<dyn Digests>;

    /// "For the first page and the sidebar: the latest finished day and week in a line each, and what is being
    /// written" (`self.reviews.brief()`, review.py 678; `reviews` 3400). The state's `review` (3707).
    fn reviews_brief(&self) -> Value;
}

/// What `package` provides (`Arc<dyn api::Packs>`). Not in the Python: the part came after it.
pub trait Packs: Send + Sync {
    /// A project's package a session handed in (`amail pack FILE`): `{from, for, cwd, at, doc}`. Put on the matter of the
    /// repository its folder is in (`for`; none: `cwd`, where the session stood), as the action `pack` puts one by its
    /// path: checked first, and no matter is made for it. What the session is told of it, in English (it is an agent's
    /// to read): what changed, that nothing did, the checker's faults, or that the folder has no matter yet. Called by
    /// `mind` (its look at the mail home), which sends it and notes what this raises.
    fn hand_in(&self, r: &Obj) -> anyhow::Result<String>;

    /// Whether the deck may spend for the matter MID by itself just now, as the overview's switches say (new in 0.49):
    /// None when it may; else why not, a word: `off` (the person switched packages off: the master switch), `held`
    /// (the person holds this project). Asked of the settings and the record as they are at this moment. The counts of
    /// a day's own steps (`pack_per_day`, `pack_all_per_day`) are not said here: they are of how often packages are
    /// brought up to date, and a project worked on uses them up by the morning; what asks here has bounds of its own.
    /// Called by `matters` before a team a session asked for is started (`amail team start`), and one more session
    /// (`amail session start`), which takes this part late; while it is not loaded neither is started. And by
    /// `sessions` before a session is had to go on after a usage limit (`go_on`). A part that cannot ask says
    /// `unknown`.
    fn spend_why(&self, _mid: &str) -> anyhow::Result<Option<&'static str>> {
        Ok(Some("unknown"))
    }
}

/// What `files` provides (`Arc<dyn api::Files>`). Not in the Python: the part came after it.
pub trait Files: Send + Sync {
    /// The person's word on an item of a matter's pages and files, sent with the action `matter` (`file_name`,
    /// `file_pin`, `file_drop`, `file_back`, `file_move`, `file_ref`): `{ok, msg}` and the item as it now is where
    /// there is one. Called by `matters` (`matter_act`), which takes this part late; without it the six are unknown
    /// actions.
    fn file_act(&self, b: &Obj) -> anyhow::Result<Done>;

    /// The files sessions handed in (`amail file`) that lie in the mail home (`files/`), taken in: each kept with the
    /// matter it belongs to (listed in place when it lies in that matter's folder, else its copy kept), and everything
    /// of it taken out of the mail home whatever it held. A few at a look; the rest wait for the next. SS: the sessions
    /// by name (whose last words name a matter). What could not be kept, a line each in Chinese and in English, for
    /// the deck's notes. Called by `mind` (its look at the mail home).
    fn handed(&self, ss: &Obj) -> Vec<(String, String)>;
}

/// `mind`: waking sessions for their mail, calling them in to channels, watches, routed notes, the pages sessions ask
/// to have shown. Takes over `ws_group`, `notify`, `wake`, `wake_how`, `wake_for`, `call_in`, `mind_loop`, `mind`,
/// `watch`, `mail_of`, `route`; the actions `wake`, `mail_read`, `mail_reply`. Owns `chan_at`, `chan_seen`, `woke`,
/// `waking`, `prev`, `stopped`, `checked`, `lock_seen`, `pruned`.
///
/// Not here, being this part's own: `wake_how` (4031), called only by its action `wake`.
pub trait Mind: Send + Sync {
    /// An idle session is told it has mail or a call on a channel; whether it was. See `wake_how`. (4027) Called by
    /// `sessions` (`say`, 4570).
    fn wake(&self, name: &str, asked: bool) -> anyhow::Result<bool>;

    /// Where a project's new session goes: the group most of its workspace's sessions are in. (4017) PROJ: a project
    /// as `Projects` knows it, or None. Called by `summaries` (`recommend`, 4013).
    fn ws_group(&self, proj: Option<&Obj>) -> Option<String>;
}

/// `tasks`: the tasks as shown. Takes over `scope_name`, `scope_of`, `scope_at`, `task_shown`, `task_row`,
/// `tasks_sweep`, `tasks_tick`, `import_tasks`, `tidy_tasks`, `task_brief`, `task_view`, `tasks_find`, `task_act`; the
/// action `task`; the routes `/api/tasks`, `/api/task`. Owns `tasks_seen`, `tasks_kept`, `tidied`, `tasks_lock`,
/// `tasks_current`, `tasks_error`.
///
/// Not here, being this part's own: `task_act` (4492), called only by its action `task`.
///
/// Taken late (`Late`, `late`): `matters`: told to read the tasks anew after the person's change (the action `task`,
/// 4551).
pub trait Tasks: Send + Sync {
    /// Where the tasks of work in a folder are kept: as for `scope_of`. (4333) Called by `kept` (`new_session`,
    /// 6727) and `matters` (`matter_act` 'note_send', 5956).
    fn scope_at(&self, folder: &str) -> Option<(String, String)>;

    /// Where a session's tasks are kept: its project, else its workspace, as (key, name); None when it has neither.
    /// (4328) Called by `summaries` (`report`, 4322).
    fn scope_of(&self, s: &Obj) -> Option<(String, String)>;

    /// What a session is told when it is given a task: one line, typed as the person's. (4465) T: a task as amail
    /// keeps it. Called by `kept` (`new_session`, 6735).
    fn task_brief(&self, t: &Obj) -> String;

    /// Each collect, and after the person's changes: apply what sandboxes left, keep the store small, and the tasks as
    /// the page sees them. Whatever goes wrong here costs the page its update, never the collect, and it keeps the
    /// list it has. (4384) Called by `sessions` (the collect, 3690).
    fn tasks_tick(&self, sessions: &[Obj]) -> Vec<Obj>;

    /// When nothing else waits: a list that has changed, and has grown long enough to need it, gets looked over, at
    /// most every six hours: the same thing written twice is merged, what says it is finished is closed. (4440)
    /// Called by `summaries` (`summarize_loop`, 4288), which keeps what it raises as its error.
    fn tidy_tasks(&self) -> anyhow::Result<()>;

    /// The task each session is on, the one it touched last: `{session name: task id}` (`tasks_current`, 3387; set by
    /// `tasks_tick`). Read by `phone` (`app_view`, 7124).
    fn tasks_current(&self) -> Obj;
}

/// `queue`: what waits for a free session, checked by the assistant first. Takes over `qsave`, `queue_act`,
/// `deliver`, `free`, `queue_loop`, `queue_pass`; the action `queue`. Owns `queue`, `qfile`.
pub trait Queue: Send + Sync {
    /// What the person does with something waiting for a free session: added (for a session, a group, or the first
    /// that is free; to be checked by the assistant, a reminder, or the person's own words once it stops), deleted,
    /// dropped, queued again, changed, sent now. (4878; no docstring.) Called by `sessions` (`say`, 4566:
    /// `{do: 'add', text, to, mode: 'plain'}`, and `offer` when Sturnus composed the words: `queue::OFFER_KEY`).
    fn queue_act(&self, b: &Obj) -> anyhow::Result<Done>;

    /// What waits, the oldest first (`self.queue`, 3389; at most 300 kept). Read by `sessions` (the state's `queue`,
    /// 3708) and `summaries` (`assist`, 3973).
    fn queue(&self) -> Vec<Obj>;
}

/// `spaces`: workspaces. Takes over `first_spaces`, `new_spaces`, `space_off`, `bind`, `space_act`; the action `space`.
/// Owns `unplaced`, `wants`, `confs`.
///
/// Not here, being this part's own: `space_act` (6514), called only by its action `space`.
pub trait Spaces: Send + Sync {
    /// Once: the workspaces this deck used to find by itself (a folder of projects that sessions worked in) become the
    /// person's own, each with that one folder, under the key it had: its channel and its tasks stay its. (5005)
    fn first_spaces(&self) -> anyhow::Result<()>;

    /// A workspace for a folder of projects the person has begun to work in: a session of theirs runs there now, no
    /// workspace covers it, and it is plainly such a folder (one called "workspace", or one holding two git
    /// repositories or more). It gets that one folder, under the key the deck knows the folder by (its channel and its
    /// tasks are its). Not one a workspace's folder lies in or around, and not one the person has taken out since:
    /// that word stands. (5020)
    fn new_spaces(&self, sessions: &[Obj], now: f64) -> anyhow::Result<()>;

    /// Each row is told the session it is (`kept`); a run another session started is its starter's. A process is one
    /// session's while it shows one conversation at a time: Claude Code's own, a Codex window (the Codex
    /// daemon its hooks run in is every thread's, so it names none; a window those hooks have not named is known by its
    /// own process, so one this page started is its session's whatever the hooks say). (5051) Sets `proc`, `pid_at`,
    /// `acct`, `want`, `mark`, `kept` and, while a summary has none, `title` on the sessions.
    ///
    /// The collect (3660) calls these three in a row and notes an `sqlite3.Error` or `OSError` of theirs as "the
    /// record of sessions cannot be read or written just now", going on with the rest.
    fn bind(&self, sessions: &mut [Obj], born: &Born, now: f64) -> anyhow::Result<()>;
}

/// `accounts`: the agents' accounts, limits and costs. Takes over `accounts_view`, `agents_view`, `meta_of`. Owns
/// `accts`, `accts_at`, `acct_confs`, `latest`, `latest_at`, `metas`.
pub trait Accounts: Send + Sync {
    /// The accounts the agents here are signed in to, as their own files say: `{key: {kind, who, name, plan, limits:
    /// [{k, mins, pct, resets}], at: when the limits were said, src, latest: the agent's version as installed}}`; a
    /// Claude Code sign-in also says how its status line stands (tap: on, off, none), since its limits are heard only
    /// there, and what its sessions have cost (cost: `{today, week, month, at}`, see `claude_costs`). A Claude Code
    /// that runs by an API key has no sign-in to read: it is here once it has cost something (signed: False). Read
    /// anew every 15 seconds at most; what is installed, every half hour, off this thread. (5087) Called by `sessions`.
    fn accounts_view(&self, now: f64) -> Obj;

    /// The agents this deck can follow, and whether each is on this machine: `[{kind, name, here, version}]`. Its
    /// program found on the PATH is "here"; its version is what the program itself says (asked every half hour).
    /// (5119) Called by `sessions`.
    fn agents_view(&self) -> Vec<Obj>;

    /// The model a session runs on, with its effort and speed: read from the end of its conversation file when that
    /// has grown (every few seconds at most), and kept in the record, so a stopped session still says what it last ran
    /// on. (5124) K: the record's row; L: the session running it now, or None. What comes back is what the record
    /// kept (`json.loads` of its `meta`), so any JSON. Called by `kept` (`kept_view`, 6069).
    fn meta_of(&self, k: &Obj, l: Option<&Obj>, now: f64) -> Value;

    /// A Claude Code sign-in kept in another folder than the usual one: its account's key, and that folder
    /// (`self.acct_confs[acct] = conf`, `bind` 5069; 3421). Read by `accounts_view`.
    fn acct_confs_put(&self, acct: &str, conf: &str);

    /// The program of an agent of KIND on this machine, where it is (new after 0.53). Called by `kept`.
    fn program(&self, _kind: &str) -> Option<String> {
        None
    }

    /// Its version asked now, and kept as the one installed (new after 0.53: after an update). Called by `kept`.
    fn installed_now(&self, _kind: &str) -> String {
        String::new()
    }
}

/// `kept`: sessions that last. Takes over `kept_view`, `kept_refresh`, `kept_live`, `kept_page`, `keep_talk`,
/// `keep_whole`, `keep_again`, `keep_loop`, `handover`, `recover_view`, `recover`, `search`, `kept_items`, `kept_pic`,
/// `kept_said`, `kept_words`, `stop`, `rest_pass`, `take`, `kept_act`, `launch`, `new_session`, `started`, `type_in`,
/// `_jump_when_up`, `subs_out`, `index_loop`; the actions `kept`, `resume`, `handover`, `recover`, `terminal`, `new`,
/// `type`, `dirs`; the routes `/api/kept`, `/api/diff`, `/api/search`, `/api/pic?`, `/api/transcript`. Owns `kept`,
/// `items`, `keep_lock`, `recovered`.
///
/// Not here, being this part's own: `handover` (6217), `kept_act` (6456), `recover` (6273), called only by its
/// actions.
pub trait Kept: Send + Sync {
    /// The sessions that last as the page lists them, each with the row that runs it now: the pinned and the running
    /// ones, and the latest 120 of the rest (all of them, the archived too, are at /api/kept). And the workspaces, each
    /// with its folders, how many sessions it has, and the group most of its running ones are in. (6049) Returns (the
    /// list, the workspaces); sets `unseen` on the running rows of SESSIONS. Called by `sessions` (the collect, 3692,
    /// which keeps the state's last ones on an `sqlite3.Error` or `OSError`).
    fn kept_view(&self, sessions: &mut [Obj]) -> anyhow::Result<(Vec<Obj>, Vec<Obj>)>;

    /// On each of PROJECTS (the repositories and folders of the state, `layout`) the project the record has of it, only
    /// where there is one: `matter`, its id, `title`, and `merged` where it was made one with another, whose these then
    /// are. The page has one page for a project, whichever way it is come to.
    /// (New in 0.66.0.) A record that cannot say just now leaves them without it. Called by `sessions` (the collect).
    fn projects_view(&self, projects: &mut Obj) {
        let _ = projects;
    }

    /// The sessions the last restart of the machine ended, not gone on with since: offered once, to go on together.
    /// (6267) KEPT: the list `kept_view` gave; the ids. Called by `sessions` (3699).
    fn recover_view(&self, kept: &[Obj]) -> Vec<String>;

    /// The page's list, now: after the person's word, not at the next collect. (6085) Called by `spaces` (6553) and
    /// `phone` (7405).
    fn kept_refresh(&self) -> anyhow::Result<()>;

    /// Why something asked of the record cannot be, in the person's language. (6369, a static method) ARGS: the
    /// refusal's args (`K.No`, `sturnus_store::No::args`), its code first; an unknown code is said as the refusal is.
    /// Called by `spaces` (`space_act`, 6552).
    fn kept_words(&self, args: &[String]) -> String;

    /// A stopped session goes on in a new terminal; with KIND, another agent takes it on. Refused while one already
    /// runs for it: two processes on one conversation would both write it (FORCE: the caller has seen to that).
    /// (6556) Called by `matters` (`matter_say`, 5443).
    fn launch(
        &self,
        kid: &str,
        prompt: &str,
        group: &str,
        kind: &str,
        force: bool,
    ) -> anyhow::Result<Done>;

    /// A new agent in a terminal of its own at a folder, as a session that lasts: in the workspace named, else the one
    /// its folder is in. Its group (a Zellij or tmux session; made in the background when new) is the one named, else
    /// the one its workspace's sessions are in, as the way terminals are opened here has it. (6701) Called by
    /// `matters` (`team_start` 3858, `matter_say` 5446, `next_go` 5847) and `plans` (`plan_run`, 6600).
    fn new_session(&self, b: &Obj) -> anyhow::Result<Done>;

    /// `new_session`, with words MORE for the agent's command line, after the launch words the settings have and
    /// before what it is told (new in 0.45.2: a team's workflow says which model a step runs on and which tools it
    /// may use). Never filled from what a page sends. Kept with the session: gone on with later, it is started with
    /// them again. Called by `matters` (`team_start_how`).
    fn new_session_how(&self, b: &Obj, more: &[String]) -> anyhow::Result<Done> {
        let _ = more;
        self.new_session(b)
    }

    /// Sessions nobody has used for the days set (rest_days) have their terminals closed: an agent at rest still holds
    /// its memory and its pane. Only one at rest (idle, or waiting on the person for an answer in words) with no
    /// prompt open, that nobody is looking at, that is not pinned, whose process is the deck's to end and whose
    /// conversation is there to go on with. It stays in the list, stopped, and goes on in a new terminal when taken up
    /// again. Returns the sessions it closed. (6399) Called by `plans` (`plan_loop`, 6624).
    fn rest_pass(&self, now: Option<f64>) -> anyhow::Result<Vec<String>>;

    /// A session's agent ended, with what it started: its window's process (a Codex thread with no window of its own,
    /// the desktop app's, has none to end). Its terminal is marked over at once, for the reason given. A deck to try
    /// things on ends nothing: the sessions it shows may not be its own (one given a copy of the real mailbox lists the
    /// real sessions, and what rests long enough is stopped with nobody asking). (6378) Whether it was ended. Called
    /// by `matters` (`team_stop`, 3887) and `plans` (`plan_loop`, 6636).
    fn stop(&self, s: &Obj, kid: Option<&str>, why: &str) -> anyhow::Result<bool>;

    /// Whether a command runs under the agent of the session S at this moment, whatever the deck's last look saw. Asked
    /// right before a process is ended without the person's word.
    fn runs_now(&self, _s: &Obj) -> bool {
        false
    }

    /// Whether the session KID runs the person's setup command now, before its agent (`kept::setup`): no agent is in
    /// its terminal yet, and it is at work all the same. Never while its agent runs. New with the setup command (not in
    /// the Python); false by default (a stand-in part knows of none). Called by `matters` (`team_standing`).
    fn preparing(&self, kid: &str) -> bool {
        let _ = kid;
        false
    }

    /// The setup command of the session KID ended while it runs, with what it started, so that no agent starts after
    /// it; its terminal marked over for WHY, as `stop` marks one. None when none of it runs (none does while its agent
    /// runs: that one is `stop`'s, whatever this found); Some(false) in a deck to try things on, which ends nothing.
    /// New with the setup command; None by default. Called by `Keep::stop_kept`.
    fn stop_setup(&self, kid: &str, why: &str) -> anyhow::Result<Option<bool>> {
        let _ = (kid, why);
        Ok(None)
    }

    /// The session KID, which runs as S as far as the deck's last look saw, stopped for WHY, whatever of it runs: its
    /// setup command, its agent, or a start no look has seen yet (`kept::stop`). Whether anything was ended. New after
    /// 0.62; as `stop` ends S by default. Called by `kept` (the page's Stop and Archive) and `matters` (`team_stop`, a
    /// session stopped by a session).
    fn stop_kept(&self, kid: &str, s: Option<&Obj>, why: &str) -> anyhow::Result<bool> {
        s.map_or(Ok(false), |s| self.stop(s, Some(kid), why))
    }

    /// One pass of the deck's clock at NOW over the setup commands: one run past its bound is ended, and said
    /// (`kept::setup::MOST_SECONDS`). The sessions whose setup it ended. New with the setup command; none by default.
    /// Called by `plans` (`plan_pass`).
    fn setups_pass(&self, now: f64) -> anyhow::Result<Vec<String>> {
        let _ = now;
        Ok(vec![])
    }

    /// The version of the agent KIND's program as it is installed here, as it was last asked for; '' when it is not
    /// known (a stand-in part knows none). New after 0.59. Called by `matters` (a session a session starts on a model
    /// it names: `session_cli`).
    fn agent_version(&self, kind: &str) -> String {
        let _ = kind;
        String::new()
    }

    /// What a new session of KIND at the folder CWD, opened for the project MATTER, runs on when nothing is named for it:
    /// `{model, effort, …}`, '' where nothing says (`Keep::given_new`; a stand-in part knows none). New after 0.59.
    /// Called by `matters` (`session_cli`, as `agent_version`).
    fn given_new(&self, kind: &str, cwd: &str, matter: &str) -> Value {
        let _ = (kind, cwd, matter);
        Value::Null
    }

    /// Type into a session's pane as if at its keyboard (and press Enter). (6795) S: None when the session was not
    /// found (the action `type`). Called by `sessions` (`say`, 4566), `mind` (`wake_how`, 4059), `queue` (`deliver`,
    /// 4925) and `phone` (`phone_answer`, 7396).
    fn type_in(&self, s: Option<&Obj>, text: &str, enter: bool) -> (bool, String);

    /// Type into a session's pane on the deck's own, and press Enter only once the words are read back standing alone
    /// on a line of it (`sturnus_terms::Terms::type_seen`): what became of them. New in the Rust program; called by
    /// `sessions` (`go_on`: a session had to go on after a usage limit). A part that cannot look types nothing.
    fn type_seen(&self, s: &Obj, text: &str) -> sturnus_terms::Typed {
        let _ = (s, text);
        sturnus_terms::Typed::Unseen
    }

    /// One session that lasts for its page: `{ok: True, kept: its record, with the words each terminal still open
    /// shows, the session running it now (live) and its folder as shown}`; None when the record has none. (6097; no
    /// docstring.) Called by `phone` (`app_kept_page`, 7287).
    fn kept_page(&self, kid: &str) -> anyhow::Result<Option<Obj>>;

    /// The sessions that last as the page lists them, by id, as the last `kept_view` made them (`self.kept`, 3417).
    /// Read by `matters` (`matters_live` 5155, `show_page` 5404) and `phone`.
    fn kept(&self) -> Arc<Obj>;

    /// One of `kept`, or None (`self.kept.get(kid)`). Read by `matters` (`team_standing` 3872, `team_stop` 3884,
    /// `matter_say` 5440), `spaces` (`bind`, 5082), `plans` (`plan_loop`, 6633), `phone` (`app_kept_page`, 7301).
    fn kept_of(&self, kid: &str) -> Option<Obj>;
}

/// `matters`: the matters' side, and the teams on them. Takes over `matters_live`, `matters_tasks`, `matter_say`,
/// `matter_session`, `shown`, `reads`, `card_called`, `secretary_*`, `team_*`, `next_go`, `matter_act`, `show_page`;
/// the action `matter`; the routes `/api/desk`, `/api/matter`, `/api/words`, `/api/model`, `/api/ask`, `/api/mem`,
/// `/api/sync`, `/api/team`, `/api/product`, `/api/web`. Owns `matters` (`MT.Matters`), `remembered`, `teams`,
/// `matters_tasks_at`, `matters_tasks_got`, `matter_lock`, `shows`, `team_began`, `team_seen`.
///
/// Not here, being this part's own: `matter_act` (5888), called only by its action; `team_start` (3856), `team_say`
/// (3864), `team_standing` (3868), `team_stop` (3883), the four the deck gives `TM.Teams` (3415).
///
/// Taken late (`Late`, `late`): `bot`: `bot_read`, `steps_said`, `product_found` for `secretary_tell` (5700 to 5715),
/// `found_pages` and `product_found` for `matter_act` (5926, 5929). Without it, `secretary_tell` judges once, as when
/// the bot's look-up fails.
pub trait Matters: Send + Sync {
    /// How each session that lasts stands now, as the matters are told: at a prompt of its own (with what it asks),
    /// working, replied and not read, idle, or stopped; and a line on what it is doing. (5151) `{kept id: {st, line,
    /// at, ask, replied, live}}`. Called by `bot` (`look_matters` 5495, `look_matter` 5512).
    fn matters_live(&self) -> Obj;

    /// Every task there is, the done and the put-away too (a matter's way is made of them): read at most every five
    /// seconds. (5170) Called by `bot` (5495, 5512, 5567, 5572).
    fn matters_tasks(&self) -> Arc<Vec<Value>>;

    /// A web page a session wants in front of the person (`amail show`): kept as a page of the matter it belongs to,
    /// and told to the bot's page, which puts it on the desk as a card. The matter: the one named; else the repository
    /// of the folder the session stood in, the one that has this address (or one beside it) already, or where the
    /// session's last words went; never one the person put away. With none found, the page is shown all the same, as
    /// nobody's. A session adds pages and moves its own: what the person gave a matter it does not change
    /// (`Matters.product_set`). What was noted of it, or None for what is no address to show (not http or https, or
    /// this deck itself). Every text of it is kept as text that can be sent: what cannot be written is left out.
    /// (5380) SS: the sessions by name. Called by `mind` (`mind`, 4180), which notes what it raises.
    fn show_page(&self, r: &Obj, ss: Option<&Obj>, now: Option<f64>)
    -> anyhow::Result<Option<Obj>>;

    /// The record of matters (`self.matters = MT.Matters(…)`, 3401), shared with `bot`, which looks things up in it:
    /// the struct itself, whose methods the bot calls as they are.
    fn record(&self) -> Arc<sturnus_matters::Matters>;

    /// The page of what is remembered, as `bot`'s look-up and `/api/mem` read it: `M.remembered(self.matters_tasks(),
    /// self.remembered)` (5572, 8345; `remembered` 3412).
    fn remembered_view(&self) -> anyhow::Result<Value>;

    /// The teams under way moved on by what their sessions did since (`self.teams.tick()`, `teams` 3415). Called by
    /// `sessions` (`loop`, 3849: every few seconds, after a collect that went well), which notes what it raises.
    fn teams_tick(&self) -> anyhow::Result<()>;

    /// "And the matters read the tasks anew: not what they read a moment before the change" (`self.matters_tasks_at =
    /// 0`, 4551; `matters_tasks_at` 3402). Called by `tasks` (the action `task`).
    fn matters_tasks_anew(&self);
}

/// `bot`: jobs for agents with the deck's tools, and the look-up tools. Takes over `tools`, `run_job`, `look_*`,
/// `bot_read`, `found_pages`, `steps_said`, `product_found`; the action `models_test`; the posted routes
/// `/api/agent/tools`, `/api/agent/call` (and the gate's question whether a token is a job's: `Web::set_agent_job`).
/// Owns `agent_runs`, `shelf`.
///
/// Not here, being this part's own: `tools` (5475) and `run_job` (5481), called only by its action `models_test` and
/// by `bot_read`.
pub trait Bot: Send + Sync {
    /// What the person said at the line, read by the agent the bot is set to, after it looked things up with the
    /// deck's tools: (the judging as judge_read gives it, with a page's address and a note to the person; the calls it
    /// made). (5578) M: the model to use in place of the role's (`{source, model, url, …}`); KEY: its key. The calls
    /// as the agents' layer gives them (`{tool, args, out, …}`). Called by `matters` (`secretary_tell`, 5700).
    fn bot_read(
        &self,
        text: &str,
        m: Option<&Obj>,
        key: Option<&str>,
    ) -> anyhow::Result<(Obj, Vec<Value>)>;

    /// Where a matter's product can be seen, found with no model asked: servers running from its folder, pages built in
    /// it, addresses its files name that something listens at now. `[{url, what}]`, what runs first. (5588) Called by
    /// `matters` (`matter_act`, 5926, 5929).
    fn found_pages(&self, mid: &str) -> anyhow::Result<Vec<Obj>>;

    /// An address the bot found a matter's product at, kept among its pages as a session's page would be (by 'bot'):
    /// the name it is kept by, or None. A page built in the folder ("file:<path>") is served on this machine first,
    /// and kept by that address. (5622) Called by `matters` (`secretary_tell` 5715, `matter_act` 5929).
    fn product_found(&self, mid: &str, url: &str) -> anyhow::Result<Option<String>>;

    /// What the bot looked at, one short line each, as the person is shown it: the tool, and what it was asked of (a
    /// matter by its name). (5611) `[{tool, arg}]`. Called by `matters` (`secretary_tell`, 5701).
    fn steps_said(&self, steps: &[Value]) -> anyhow::Result<Vec<Obj>>;
}

/// `pages`: pages passed on and served. Takes over `is_deck`, `through_keep`, `ports_taken`, `through_open`,
/// `through_close`, `origin_of`, `web_way`, `web_relay`, `is_near`, `Through`, `through_loop`. Owns `relay_lock`,
/// `throughs`.
///
/// It needs `access` besides the settings: the pages it passes on are for the one signed in to the deck, and its
/// listener checks the deck's sign-in on every request (`Through.pass_on`: `self.signed()`, `ACCESS_.check`). And the
/// web side, for what it knows of the tailnet: one knowledge of it for both, asked of Tailscale once, as the Python has
/// one `_tailnet`.
pub trait Pages: Send + Sync {
    /// Whether an address is this deck's own, by any of its names: this machine (by name, or any address that is its
    /// own loopback), the address it listens on, its tailnet addresses and name; on its own port, or the tailnet's
    /// https. Such a page is never shown inside the deck: it could act as the person. (The deck also forbids being
    /// framed in every answer it gives: this is the first of two refusals.) (5180) Called by `matters` (`show_page`
    /// 5391, `matter_act` 5922).
    fn is_deck(&self, url: &str) -> bool;

    /// Whether an address is of this machine or of the network it stands in (what a session built and runs here):
    /// this machine by a name of its own, or an address that is no public one. What is out on the web is not, and
    /// neither is a name that only looks near: when in doubt, it is far. (5364) Called by `matters` (`show_page`,
    /// 5406).
    fn is_near(&self, url: &str) -> bool;

    /// A page of this machine or its network is passed on to the browser that reached the deck at ORIGIN, or no
    /// longer is. Never the deck itself; no more than a dozen. Tailscale is asked for something only where the deck is
    /// reached by https, which it makes: to stand in front of the one port more. Nothing of Tailscale's is taken for
    /// free unless it said so just now, and only what this deck asked of it is ever taken away again. (5316) Called by
    /// `matters` (`matter_act` 'relay', 5902).
    fn web_relay(&self, url: &str, on: bool, origin: &str) -> anyhow::Result<Done>;

    /// For a page the deck may pass on (see way_to: of this machine or its network), the address by which a browser
    /// that reached the deck at ORIGIN gets it; `{}` for any other address, and for the deck itself. `{through: that
    /// address, mine: whether this deck passes it on itself (else it is a way the person set up with tailscale
    /// serve)}`; or `{relay: 'can'}` when there is none yet and the deck may make one; or `{relay: 'no'}` (the browser
    /// came by an address the deck is not reached by). (5294) Called by `matters` (the route `/api/web`, 8349).
    fn web_way(&self, url: &str, origin: &str) -> anyhow::Result<Obj>;
}

/// `plans`: what runs by the clock, and the add-ons. Takes over `plan_act`, `plan_run`, `plan_loop`, `addons_tell`;
/// the actions `plan`, `addon`. Owns `addons` (`AD.Addons`).
///
/// Not here, being this part's own: `plan_act` (6572), called only by its action `plan`; `addons_tell` (6641), given
/// to `AD.Addons` (3369) and called by its action `addon`.
pub trait Plans: Send + Sync {
    /// "What the page shows of the add-ons" (`self.addons.view()`, addons.py 321; `addons` 3369). The state's
    /// `addons` (3716).
    fn addons_view(&self) -> Vec<Value>;
}

/// `phone`: the phone's side (`phone_*`, `app_*`, 7009 to 7430; the routes `/api/app/…`, `/api/phone/…`). One thing
/// is asked of it by a part below it: `kept`, for the keys a phone sends (the action `type`, 4718).
///
/// Taken late by `kept`: while the phone's part is not loaded, keys sent for a prompt (`seen` in the body) go
/// nowhere, as when the prompt has changed: there is nobody to say which prompt the session is at.
pub trait Phone: Send + Sync {
    /// "The id of the prompt a session is stopped at, as a phone is shown it ('' at none), or '?' while its records
    /// this moment differ from the last look round (it is changing): keys from a phone go only to the prompt it
    /// saw." (`phone_prompt`, 7324) Called by `kept` (the action `type`).
    fn phone_prompt(&self, s: &Obj) -> String;
}

// ---------- the objects a part shares ----------

/// The workspaces and projects (`class Projects`, 2989), `sessions`' own, used by `summaries`, `tasks`, `spaces`,
/// `kept` and `phone`.
pub trait Projects: Send + Sync {
    /// Every project known, by key (`self.known`, 2994: "project key -> {key, name, path, git, workspace}"). Read by
    /// `summaries` (`review_step`, 4306).
    fn known(&self) -> Obj;

    /// One project of `known`, or None (`self.known.get(key)`). Read by `summaries` (3991, 4268), `tasks` (4325),
    /// `phone` (7084, 7125).
    fn known_of(&self, key: &str) -> Option<Obj>;

    /// A workspace as amail's channel: `{key, name, path, kind: 'workspace'}`, or None. (3211; no docstring.) Read by
    /// `tasks` (`scope_name`, 4326).
    fn ws_channel(&self, wkey: &str) -> Option<Obj>;

    /// Where a folder is: `{project: {key, name, path, git, workspace} | None, work: worktree path, branch,
    /// workspace}`. (3043) Read by `tasks` (`scope_at`, 4335) and `spaces` (`new_spaces`, 5034).
    fn r#where(&self, p: &str) -> Obj;

    /// A session's project, work item and workspace, and how that was found: the person's word, the folder it was
    /// opened in, its folder now, its files. It stays in the workspace it was opened in, and on the project it was
    /// opened in, whatever folders it works in later; its work item follows it within that project. One opened in a
    /// workspace's own folder takes the project it works on there. True when the person's word or its opening folder
    /// placed it. (3143) Called by `tasks` (`import_tasks`, 4429).
    fn attribute(&self, s: &mut Obj) -> bool;

    /// The workspaces: the configured ones, those of the projects known, those found, and (after a restart) the
    /// remembered ones that are still there. (3203; no docstring.) Read by `spaces` (`first_spaces`, 5012).
    fn workspace_paths(&self) -> Vec<String>;

    /// Whether a folder holds two git repositories or more, right in it. (3035, a static method) Read by `spaces`
    /// (`new_spaces`, 5035).
    fn holds_projects(&self, p: &str) -> bool;

    /// Where folders are is looked at anew (`self.places.clear()`; `places` 2992: "folder -> (when, where it is)"):
    /// by `kept` once a worktree is merged and taken away (6504).
    fn places_clear(&self);

    // (what follows is read and called by `sessions` alone: the collect, `layout`, `publish`, the channel's actions
    // and `attribute`)

    /// "One opened outside any workspace, put in workspace WS (a folder) instead: its project kept if it is there."
    /// (3188) HOW is how that was found (`parent`, `group`).
    fn settle(&self, s: &mut Obj, ws: &str, how: &str);

    /// A workspace's folder by its key (`self.wpaths.get(wkey)`; `wpaths` 2997: "workspace key -> its folder").
    fn wpath(&self, wkey: &str) -> Option<String>;

    /// A project's git facts as last read (`self.facts.get(key)`; `facts` 2993: "project key -> its git facts
    /// (refreshed by facts_loop)"); null when none were read yet.
    fn facts_of(&self, key: &str) -> Value;

    /// The workspaces the settings name, each made whole (`configured`, 3003).
    fn configured(&self) -> Vec<String>;

    /// Whether a folder is among "every workspace a session has worked in: listed even when quiet" (`p in self.ever`,
    /// 2999).
    fn ever_has(&self, ws: &str) -> bool;

    /// "A workspace's projects: its git repositories (not worktrees of another) and plain folders, cached 5 min."
    /// (3215)
    fn projects_in(&self, ws: &str) -> Vec<Obj>;

    /// The person's word on which project a session works on: a project's key, `w:` and a workspace's key, or ""
    /// to go back to what was found (`set_manual`, 3196).
    fn set_manual(&self, sid: &str, value: &str);

    /// One pass of the loop that reads the repositories' git facts: "Git facts, the projects with sessions first,
    /// every half minute (one with nothing going on, every ten)." (`facts_loop`, 3266) ALL: every session of the last
    /// collect; SHOWN: the projects the page shows (None before the first collect: those with sessions); NOTE: how a
    /// failure is said on the page. Returns the seconds to rest before the next pass. Run by `sessions`, as the
    /// Python's start gives the loop the deck.
    fn facts_loop(
        &self,
        all: &[Obj],
        shown: Option<&HashSet<String>>,
        note: &dyn Fn(&str, bool),
    ) -> f64 {
        let _ = (all, shown, note);
        5.0
    }

    /// "A project as amail's channel (its key is the project's)": `{key, name, path, kind: 'project'}`, or None for
    /// no project. (3207)
    fn channel(&self, p: Option<&Obj>) -> Option<Obj> {
        let p = p?;
        let mut ch = Obj::new();
        for k in ["key", "name", "path"] {
            ch.insert(k.into(), p.get(k).cloned().unwrap_or(Value::Null));
        }
        ch.insert("kind".into(), "project".into());
        Some(ch)
    }
}

/// What a model wrote of each session (`class Summaries`, 2190), `summaries`' own, read by `sessions`, `tasks`,
/// `queue`.
pub trait Sums: Send + Sync {
    /// A session's summary, or None. (2202; no docstring.) Read by `sessions` (3626) and `tasks` (`import_tasks`,
    /// 4435: `self.sums.data.get(sid)`).
    fn get(&self, sid: &str) -> Option<Obj>;

    /// How many summaries are kept (`len(self.sums.data)`: the page's about, 3721).
    fn data_len(&self) -> usize;

    /// What a session asked of the person and is not done. (2259; no docstring.) Read by `sessions` (3632).
    fn open_asks(&self, sid: &str) -> Vec<Obj>;

    /// What the person ticked off of a session's asks since a time (its last summary's). (2295) Read by `sessions`
    /// (3633).
    fn ticked(&self, sid: &str, since: f64) -> Vec<Obj>;

    /// The decisions found in the sessions' words, the oldest first (`self.decisions`, 2195). Read by `sessions`
    /// (3706) and `queue` (`queue_pass`, 4974).
    fn decisions(&self) -> Arc<Vec<Obj>>;

    /// The session being summarized now, or None (`self.busy`). Read by `sessions` (3705).
    fn busy(&self) -> Option<String>;

    /// What the last pass failed with, or '' (`self.error`). Read by `sessions` (3705).
    fn error(&self) -> String;
}

/// The sessions' reports (`class Reports`, 2375), `summaries`' own, read by `sessions`, `tasks`, `mind`.
pub trait Reports: Send + Sync {
    /// Every report, by session id: `{name, kind, r, at, …}` (`self.data`, 2381). Read by `sessions` (`publish` 3935,
    /// the state 3710) and `tasks` (`import_tasks`, 4419).
    fn data(&self) -> Arc<Obj>;

    /// One of `data`, or None (`self.reports.data.get(sid)`). Read by `mind` (`watch`, 4223).
    fn get(&self, sid: &str) -> Option<Obj>;

    /// The sessions whose report the person asked for (`self.asked`). Read by `sessions` (3711).
    fn asked(&self) -> Vec<String>;

    /// The session whose report is being written now, or None (`self.busy`). Read by `sessions` (3711).
    fn busy(&self) -> Option<String>;
}

/// The sessions' stories (`class Stories`, 2594), `summaries`' own, read by `sessions`, `kept`, `phone`.
pub trait Stories: Send + Sync {
    /// Every story, by session id: `{name, turns, topics, at, left, …}` (`self.data`, 2601). Read by `sessions`
    /// (3713).
    fn data(&self) -> Arc<Obj>;

    /// One of `data`, or None (`self.stories.data.get(sid)`). Read by `kept` (`handover`, 6242) and `phone`
    /// (`app_kept_page`, 7299).
    fn get(&self, sid: &str) -> Option<Obj>;

    /// The sessions whose story the person asked for (`self.asked`). Read by `sessions` (3714).
    fn asked(&self) -> Vec<String>;

    /// The story of a session is asked for (`self.asked.add(sid)`): by `phone` (`app_kept_page`, 7300: "as /api/story:
    /// asking for one it lacks makes the deck build it").
    fn asked_add(&self, sid: &str);

    /// The session whose story is being written now, or None (`self.busy`). Read by `sessions` (3714).
    fn busy(&self) -> Option<String>;

    /// The latest word on each topic, across the sessions: for the project pages and the workspace feeds. (2706; N:
    /// 150 there.) Read by `sessions` (3712).
    fn latest(&self, n: usize) -> Vec<Obj>;

    /// A session's story as the page shows it: `{turns, topics, at, left, busy, asked}`. (2699; no docstring.) Read by
    /// `phone` (`app_kept_page`, 7304).
    fn view(&self, sid: &str) -> Obj;
}

/// The workspaces' overviews (`class Digests`, 2738), `summaries`' own, read by `sessions`.
pub trait Digests: Send + Sync {
    /// Each workspace's overview: `{key: {at, headline, items}}`. (2797; no docstring.) The state's `digests` (3715).
    fn view(&self) -> Obj;

    /// The workspace whose overview is being written now, or None (`self.busy`).
    fn busy(&self) -> Option<String>;

    /// What writing each workspace's overview last failed with: `{key: error}` (`self.errors`).
    fn errors(&self) -> Obj;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (an `Option<Arc<dyn T>>` of a trait that is not object-safe does not compile)
    fn none<T: ?Sized>() -> Option<Arc<T>> {
        None
    }

    #[test]
    fn every_trait_is_object_safe() {
        let parts = [
            none::<dyn Sessions>().is_none(),
            none::<dyn Summaries>().is_none(),
            none::<dyn Mind>().is_none(),
            none::<dyn Tasks>().is_none(),
            none::<dyn Queue>().is_none(),
            none::<dyn Spaces>().is_none(),
            none::<dyn Accounts>().is_none(),
            none::<dyn Kept>().is_none(),
            none::<dyn Matters>().is_none(),
            none::<dyn Bot>().is_none(),
            none::<dyn Pages>().is_none(),
            none::<dyn Plans>().is_none(),
            none::<dyn Phone>().is_none(),
        ];
        let shared = [
            none::<dyn Projects>().is_none(),
            none::<dyn Sums>().is_none(),
            none::<dyn Reports>().is_none(),
            none::<dyn Stories>().is_none(),
            none::<dyn Digests>().is_none(),
        ];
        assert!(parts.iter().chain(&shared).all(|&none| none));
    }

    /// (not run: that it compiles is the test. A part's service is provided as the trait object it is held by, and
    /// had back as that)
    #[allow(dead_code)]
    fn a_part_fits_the_kernel(
        ctx: &Context,
        kept: Arc<dyn Kept>,
    ) -> Result<Arc<Arc<dyn Kept>>, KernelError> {
        ctx.provide(KEPT, Arc::new(kept))?;
        ctx.get::<Arc<dyn Kept>>(KEPT)
    }

    /// Two parts that call each other, as `sessions` and `kept` do: the lower one is injected by the higher, and takes
    /// the higher one late.
    trait Low: Send + Sync {
        /// What the higher part says, when it is there.
        fn asks(&self) -> Option<String>;
        fn name(&self) -> &'static str;
    }
    trait High: Send + Sync {
        fn says(&self) -> String;
    }
    struct LowPart(Arc<Late<dyn High>>);
    impl Low for LowPart {
        fn asks(&self) -> Option<String> {
            self.0.get().map(|high| high.says())
        }
        fn name(&self) -> &'static str {
            "low"
        }
    }
    struct HighPart(Arc<dyn Low>, u32);
    impl High for HighPart {
        fn says(&self) -> String {
            // (it calls down, as the higher part may at any time)
            format!("high {} over {}", self.1, self.0.name())
        }
    }

    fn low_plugin(slot: Arc<Late<dyn High>>) -> std::rc::Rc<dyn sturnus_kernel::Plugin> {
        sturnus_kernel::plugin_fn("low", Inject::default(), move |ctx, _| {
            let part: Arc<dyn Low> = Arc::new(LowPart(slot.clone()));
            ctx.provide("low", Arc::new(part))?;
            late(ctx, "high", &slot)?;
            Ok(())
        })
    }

    fn high_plugin(nth: u32) -> std::rc::Rc<dyn sturnus_kernel::Plugin> {
        sturnus_kernel::plugin_fn("high", Inject::new(["low"]), move |ctx, _| {
            let low = ctx.get::<Arc<dyn Low>>("low")?;
            let part: Arc<dyn High> = Arc::new(HighPart((*low).clone(), nth));
            ctx.provide("high", Arc::new(part))?;
            Ok(())
        })
    }

    async fn quiet() {
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }
    }

    #[test]
    fn a_part_taken_late_is_had_while_it_is_loaded() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        rt.block_on(sturnus_kernel::run(|root| async move {
            let slot: Arc<Late<dyn High>> = Late::new();
            let low = root.plugin(&low_plugin(slot.clone()), Value::Null).unwrap();
            low.settled().await.unwrap();
            let asks = || (*root.get::<Arc<dyn Low>>("low").unwrap()).asks();
            // (the higher part is not there yet: the call is passed over)
            assert_eq!(asks(), None);
            let high = root.plugin(&high_plugin(1), Value::Null).unwrap();
            high.settled().await.unwrap();
            quiet().await;
            assert_eq!(asks().as_deref(), Some("high 1 over low"));
            // (it goes: the slot is emptied, the lower part stays)
            high.dispose().await;
            quiet().await;
            assert_eq!(asks(), None);
            assert!(root.has("low") && !root.has("high"));
            // (another comes in its place: that one is had)
            let high = root.plugin(&high_plugin(2), Value::Null).unwrap();
            high.settled().await.unwrap();
            quiet().await;
            assert_eq!(asks().as_deref(), Some("high 2 over low"));
            // (the lower part goes with the higher one loaded over it: both go, nothing waits for the other for ever,
            // and the slot is left empty)
            tokio::time::timeout(std::time::Duration::from_secs(5), low.dispose())
                .await
                .expect("the parts wait on each other");
            quiet().await;
            assert!(!root.has("low") && !root.has("high"));
            assert!(slot.get().is_none());
            let _ = high;
        }));
    }

    fn place(part: &str) -> usize {
        PARTS
            .iter()
            .position(|p| *p == part)
            .unwrap_or_else(|| panic!("{part} is in no place of PARTS"))
    }

    /// What PART needs, and what that needs, and so on.
    fn under(part: &str) -> HashSet<&'static str> {
        let mut seen = HashSet::new();
        let mut todo: Vec<&str> = needs(part).to_vec();
        while let Some(p) = todo.pop() {
            if seen.insert(p) {
                todo.extend(needs(p));
            }
        }
        seen
    }

    #[test]
    fn the_parts_load_in_their_order_and_need_no_cycle() {
        assert_eq!(PARTS.len(), PARTS.iter().collect::<HashSet<_>>().len());
        for part in PARTS {
            for need in needs(part) {
                assert!(
                    place(need) < place(part),
                    "{part} needs {need}, which is not loaded before it"
                );
            }
            assert!(
                !under(part).contains(part),
                "{part} needs itself, in the end"
            );
        }
        // (every part of the brief, and those beside them, is a part)
        for p in [
            SESSIONS, SUMMARIES, MIND, TASKS, QUEUE, SPACES, ACCOUNTS, KEPT, MATTERS, BOT, PAGES,
            PLANS, PHONE, PACKAGE, FILES, KNOW, BUILTINS,
        ] {
            place(p);
        }
        assert!(needs("no such part").is_empty());
    }

    #[test]
    fn a_late_call_goes_up_the_order_and_could_not_be_injected() {
        for (low, high, via) in LATE {
            assert!(
                place(low) < place(high),
                "{low} -> {high} goes down the order"
            );
            assert!(
                under(high).contains(low),
                "{high} does not need {low}: {low} could inject it"
            );
            assert!(!needs(low).contains(high));
            assert!(!via.is_empty());
        }
        let pairs: HashSet<_> = LATE.iter().map(|(l, h, _)| (*l, *h)).collect();
        assert_eq!(pairs.len(), LATE.len());
    }

    #[test]
    fn every_action_has_one_part_and_the_routes_keep_the_chain_s_order() {
        let whats: HashSet<_> = ACTIONS.iter().map(|(w, _, _)| *w).collect();
        assert_eq!((ACTIONS.len(), whats.len()), (49, 49));
        assert!(
            ACTIONS.windows(2).all(|w| w[0].2 <= w[1].2),
            "the actions go as act's chain does"
        );
        for (what, part, _) in ACTIONS {
            assert!(
                needs(part).contains(&WEB),
                "{part} puts on {what} but does not need web"
            );
        }
        for chain in [GET, POST] {
            assert!(
                chain
                    .windows(2)
                    .all(|w| w[0].order <= w[1].order && w[0].line <= w[1].line)
            );
            for p in chain {
                assert!(
                    p.part == WEB || needs(p.part).contains(&WEB),
                    "{} {}",
                    p.part,
                    p.path
                );
                // (a branch that comes later never has a path an earlier one would take first)
                for q in chain.iter().filter(|q| q.order < p.order && !q.exact) {
                    assert!(
                        !p.path.starts_with(q.path),
                        "{} is taken by {} first",
                        p.path,
                        q.path
                    );
                }
            }
        }
    }
}
