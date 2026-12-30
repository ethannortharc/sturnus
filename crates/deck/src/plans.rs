//! `plans`: what runs by the clock, and the add-ons. (`sturnus`: the class `Deck`'s `plan_act` 6572, `plan_run` 6596,
//! `plan_loop` 6612 and `addons_tell` 6641, with `REST_EVERY` and `PLAN_REST` 1066; the add-ons, `AD.Addons` 3369, and
//! their loop, 8551; in `Deck.act`: `plan` 4695, `addon` 4831.)
//!
//! The record (`sturnus_store::Book`) keeps what is set to run by the clock; a run is a new session, started through
//! the sessions that last (`api::Kept::new_session`). What it needs of the world comes in through `With`: the clock,
//! and where the add-ons are and what they are given of the deck (`sturnus_addons::Setup`).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, Weak};

use serde_json::{Map, Value};
use sturnus_addons::{Addons, Setup};
use sturnus_base::{py, tx};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_store::{Book, No};

use crate::api::{self, Done, Obj};
use crate::part;
use crate::sessions::{at, has, text_at};
use crate::util::{repr_of, tilde};
use crate::web::{Asked, Reply, Web};

/// A number of seconds from the environment, as `float(os.environ.get(NAME) or DEFAULT)` reads it. (What `float()`
/// cannot read stops the Python at its start; here it is the usual number.)
fn secs_of(name: &str, default: f64) -> f64 {
    std::env::var(name)
        .ok()
        .filter(|v| !v.is_empty())
        .and_then(|v| py::float_of(&v))
        .unwrap_or(default)
}

/// (seconds between looks for sessions that have rested long enough)
pub static REST_EVERY: LazyLock<f64> = LazyLock::new(|| secs_of("STURNUS_REST_EVERY", 600.0));
/// (seconds a session the clock started rests before its terminal is stopped)
pub static PLAN_REST: LazyLock<f64> = LazyLock::new(|| secs_of("STURNUS_PLAN_REST", 1800.0));

/// The clock (`time.time()`).
pub type Clock = Arc<dyn Fn() -> f64 + Send + Sync>;

/// What the part is made with: the record, the parts below it, the world.
pub struct With {
    pub book: Arc<Book>,
    pub sessions: Arc<dyn api::Sessions>,
    pub kept: Arc<dyn api::Kept>,
    /// Where the add-ons are, and what they are given of the deck (`AD.setup(A, tx, config, save_config, SHARE)`).
    pub addons: Arc<Setup>,
    pub clock: Clock,
}

/// What runs by the clock, and the add-ons.
pub struct Plans {
    book: Arc<Book>,
    sessions: Arc<dyn api::Sessions>,
    kept: Arc<dyn api::Kept>,
    clock: Clock,
    /// `self.addons`: the add-ons on this machine.
    pub addons: Arc<Addons>,
    /// (`plan_loop`'s `rested`: when sessions were last looked at for rest; none before its first pass)
    rested: Mutex<Option<f64>>,
}

/// `str(b.get(k) or '')`
fn word(b: &Obj, k: &str) -> String {
    py::py_str(&py::or(at(b, k), ""))
}

fn says(ok: bool, zh: &str, en: &str) -> Done {
    (ok, Reply::Msg(tx(zh, en).to_string()))
}

/// The page shows how the add-ons stand at once, not at the next collect.
fn tell_page(sessions: &dyn api::Sessions, addons: &Addons) {
    let view = addons.view();
    let mut keys = Obj::new();
    keys.insert("addons".into(), Value::Array(view));
    sessions.state_put(keys);
    sessions.changed_notify();
}

impl Plans {
    /// The part, with the add-ons read from their folders (`AD.Addons(self.note, self.addons_tell, lang_now)`): what
    /// they say goes on the page's line of events, and they tell the page how they stand.
    pub fn new(with: With) -> anyhow::Result<Plans> {
        // (the add-ons tell the page by this part, which holds them: they are had here once they are made)
        let made: Arc<OnceLock<Weak<Addons>>> = Arc::new(OnceLock::new());
        let (cell, sessions) = (made.clone(), with.sessions.clone());
        let tell = Arc::new(move || {
            if let Some(a) = cell.get().and_then(Weak::upgrade) {
                tell_page(&*sessions, &a);
            }
        });
        let sessions = with.sessions.clone();
        let note = Arc::new(move |text: &str, ok: bool| sessions.note(text, ok));
        let addons = Addons::new(
            with.addons,
            Some(note),
            Some(tell),
            Some(Arc::new(sturnus_base::lang::lang_now)),
        )?;
        let _ = made.set(Arc::downgrade(&addons));
        Ok(Plans {
            book: with.book,
            sessions: with.sessions,
            kept: with.kept,
            clock: with.clock,
            addons,
            rested: Mutex::new(None),
        })
    }

    /// The person's word on what runs by the clock: one more, switched on or off, run now, deleted.
    pub fn plan_act(&self, b: &Obj) -> anyhow::Result<Done> {
        let what = at(b, "do");
        let mut pid = word(b, "id");
        let mut did = || -> anyhow::Result<Option<Done>> {
            match what.as_str().unwrap_or("") {
                "add" => {
                    // (fixed in 0.45.1: no folder is no folder, not the deck's own working folder, which
                    // `realpath('')` gives: `/` for the service)
                    let given = py::strip(&word(b, "folder")).to_string();
                    let folder = if given.is_empty() {
                        given
                    } else {
                        py::realpath(&py::expanduser(&given))
                    };
                    if folder.is_empty() || !py::isdir(&folder) {
                        let gone = tilde(&folder);
                        return Ok(Some(says(
                            false,
                            &format!("没有这个目录：{gone}"),
                            &format!("No such folder: {gone}"),
                        )));
                    }
                    // (an agent named by anything but its name is none: refused as the record refuses one)
                    let kind = at(b, "kind").as_str().unwrap_or("");
                    let space = word(b, "space");
                    pid = self.book.plan_add(
                        &word(b, "title"),
                        &word(b, "prompt"),
                        kind,
                        &folder,
                        &word(b, "every"),
                        Some(space.as_str()).filter(|s| !s.is_empty()),
                        None,
                    )?;
                }
                "set" => {
                    // (fixed in 0.45.1: the record refuses a plan that is gone with the code of one with no name; it
                    // is said gone, as one run now is)
                    if let Err(e) = self
                        .book
                        .plan_set(&pid, Some(py::truthy(at(b, "on"))), None)
                    {
                        if e.downcast_ref::<No>().is_some_and(|no| no.code() == "plan") {
                            return Ok(Some(says(false, "没有这一项了", "That one is gone")));
                        }
                        return Err(e);
                    }
                }
                "delete" => self.book.plan_drop(&pid)?,
                "run" => {
                    let p = self
                        .book
                        .plans()?
                        .into_iter()
                        .find(|x| at(x, "id").as_str() == Some(pid.as_str()));
                    return Ok(Some(match p {
                        Some(p) => self.plan_run(&p, false)?,
                        None => says(false, "没有这一项了", "That one is gone"),
                    }));
                }
                _ => {
                    let what = py::py_str(what);
                    return Ok(Some(says(
                        false,
                        &format!("不认识的操作 {what}"),
                        &format!("Unknown action {what}"),
                    )));
                }
            }
            Ok(None)
        };
        match did() {
            Ok(Some(done)) => return Ok(done),
            Ok(None) => {}
            Err(e) => {
                let Some(no) = e.downcast_ref::<No>() else {
                    return Err(e);
                };
                return Ok(match no.code() {
                    "plan" => says(
                        false,
                        "要有名字，和要做的事",
                        "It needs a name, and what to do",
                    ),
                    "every" => says(
                        false,
                        "选一个 agent，和什么时候做",
                        "Pick an agent, and when",
                    ),
                    _ => (false, Reply::Msg(no.to_string())),
                });
            }
        }
        self.plans_shown()?;
        let mut out = Obj::new();
        out.insert("id".into(), pid.into());
        Ok((true, Reply::Data(out)))
    }

    /// The page's list of what runs by the clock, as the record has it now (`self.state['plans'] = self.book.plans()`).
    fn plans_shown(&self) -> anyhow::Result<()> {
        let plans: Vec<Value> = self.book.plans()?.into_iter().map(Value::Object).collect();
        let mut keys = Obj::new();
        keys.insert("plans".into(), Value::Array(plans));
        self.sessions.state_put(keys);
        Ok(())
    }

    /// One run of something set by the clock: a new session with what it says, in its folder.
    pub fn plan_run(&self, p: &Obj, due: bool) -> anyhow::Result<Done> {
        let title = py::py_str(at(p, "title"));
        let t = py::localtime((self.clock)());
        let mut b = Obj::new();
        b.insert("kind".into(), at(p, "kind").clone());
        b.insert("cwd".into(), at(p, "folder").clone());
        b.insert("prompt".into(), at(p, "prompt").clone());
        b.insert("space".into(), py::or(at(p, "space"), ""));
        b.insert(
            "title".into(),
            format!(
                "{title} · {:02}-{:02} {:02}:{:02}",
                t.mon, t.mday, t.hour, t.min
            )
            .into(),
        );
        let (ok, r) = match self.kept.new_session(&b) {
            // (fixed in 0.45.1: a session said started in words, not as data, is a run that failed, said as the
            // others are; the Python raised AttributeError after the run was noted)
            Ok((ok, r)) => (ok && matches!(r, Reply::Data(_)), r),
            Err(e) => (false, Reply::Msg(repr_of(&e))),
        };
        // (run or not, its next time is set: one that fails is not tried again every half minute)
        let kid = match (&r, ok) {
            (Reply::Data(d), true) => d.get("kept").and_then(Value::as_str).map(String::from),
            _ => None,
        };
        self.book
            .plan_ran(&py::py_str(at(p, "id")), kid.as_deref(), None, due)?;
        if let Some(kid) = &kid {
            // (the runs are kept for a while and go with their plan; that these words were the clock's is told by this)
            let words = py::text(at(p, "prompt"));
            crate::deck_said::record(
                &self.book,
                crate::deck_said::Kind::Clock,
                kid,
                &words,
                (self.clock)(),
            );
        }
        if !ok {
            let said = match &r {
                Reply::Msg(m) => m.clone(),
                Reply::Data(d) => py::py_str(&Value::Object(d.clone())),
            };
            self.sessions.note(
                tx(
                    &format!("定时的「{title}」没开起来：{said}"),
                    &format!("“{title}”, set by the clock, could not be started: {said}"),
                ),
                false,
            );
        }
        self.plans_shown()?;
        let d = match r {
            Reply::Data(d) if ok => d,
            r => return Ok((false, r)),
        };
        let mut out = Obj::new();
        out.insert("kept".into(), d.get("kept").cloned().unwrap_or(Value::Null));
        out.insert("msg".into(), d.get("msg").cloned().unwrap_or(Value::Null));
        Ok((true, Reply::Data(out)))
    }

    /// One pass of `plan_loop` at NOW: what is set by the clock is started when its time comes (one that came due while
    /// the deck was down: once, late). A session the clock started is stopped once it has rested half an hour
    /// (PLAN_REST), while nobody but the clock has said anything in it: it is still there to read and go on with. One
    /// the person has spoken in, or pinned, is theirs to stop. (The first pass also looks at the sessions for rest a
    /// minute later than it, not at once.) And at every pass, a setup command run before an agent past its bound is
    /// ended (`kept::setup`, new with it), whatever came of the look for rest before it; what fails there holds up no
    /// plan. What fails here is the loop's to say: the first that failed (the look for rest, which holds up the plans,
    /// as it always did; else the setups; else the plans).
    pub fn plan_pass(&self, now: f64) -> anyhow::Result<()> {
        let every = *REST_EVERY;
        let rest = {
            let mut rested = self.rested.lock().unwrap_or_else(|e| e.into_inner());
            // (the first look a minute after the deck is up)
            let was = *rested.get_or_insert(now - every + every.min(60.0));
            let due = now - was >= every;
            if due {
                *rested = Some(now);
            }
            due
        };
        let rested = if rest {
            self.kept.rest_pass(Some(now)).map(drop)
        } else {
            Ok(())
        };
        // (a setup command run past its bound is ended at every pass, whatever came of the look for rest)
        let setups = self.kept.setups_pass(now).map(drop);
        rested?;
        let planned = self.plans_due(now);
        setups.and(planned)
    }

    /// The rest of `plan_pass` at NOW, after its looks at the sessions: what is due by the clock started, and the
    /// sessions it started that have rested long enough stopped.
    fn plans_due(&self, now: f64) -> anyhow::Result<()> {
        for p in self.book.plans()? {
            let next = at(&p, "next");
            if has(&p, "live") && py::truthy(next) && py::num0(next) <= now {
                // (one that fails does not hold the others up)
                let start = || -> anyhow::Result<()> {
                    if self.book.plan_claim(
                        &py::py_str(at(&p, "id")),
                        py::num0(next),
                        &py::py_str(at(&p, "every")),
                        now.max(sturnus_base::now()),
                    )? {
                        // The clock has already advanced. A change during startup must survive.
                        self.plan_run(&p, false)?;
                    }
                    Ok(())
                };
                if let Err(e) = start() {
                    let (title, e) = (py::py_str(at(&p, "title")), repr_of(&e));
                    self.sessions.note(
                        tx(
                            &format!("定时的「{title}」出错：{e}"),
                            &format!("“{title}”, set by the clock, failed: {e}"),
                        ),
                        false,
                    );
                }
            }
        }
        let mine = self.book.plan_kept(now - 3.0 * 86400.0)?;
        if mine.is_empty() {
            return Ok(());
        }
        for s in self.sessions.everyone().iter() {
            let k = at(s, "kept")
                .as_str()
                .filter(|kid| mine.contains(*kid))
                .and_then(|kid| self.kept.kept_of(kid))
                .filter(|k| !k.is_empty());
            let Some(k) = k else { continue };
            let pinned = k
                .get("pinned")
                .ok_or_else(|| py::raise("KeyError", "'pinned'"))?;
            let since = if has(s, "since") {
                py::num0(at(s, "since"))
            } else {
                now
            };
            if !py::truthy(pinned)
                && py::eq(at(&k, "live"), at(s, "id"))
                && text_at(s, "state") == "idle"
                && !has(s, "starting")
                // (something it started goes on, and would end with it)
                && !has(s, "jobs")
                && !crate::util::busy_back(s)
                && now - since > *PLAN_REST
                && self.book.asks(text_at(&k, "id"))? <= 1
                && !self.kept.runs_now(s)
            {
                self.kept.stop(s, Some(text_at(&k, "id")), "stopped")?;
            }
        }
        Ok(())
    }

    /// `plan_loop` once: a pass at the clock's now, what failed in it said on the page; then the seconds to rest.
    pub fn plan_loop(&self) -> f64 {
        if let Err(e) = self.plan_pass((self.clock)()) {
            let e = repr_of(&e);
            self.sessions.note(
                tx(
                    &format!("定时任务出错：{e}"),
                    &format!("The clock failed: {e}"),
                ),
                false,
            );
        }
        REST_EVERY.min(30.0)
    }

    /// The page shows how the add-ons stand at once, not at the next collect.
    pub fn addons_tell(&self) {
        tell_page(&*self.sessions, &self.addons);
    }

    /// The add-ons' loop once (`Addons.loop`): what the hooks left and what is due by the clock handed to each, what
    /// failed said on the page; then the seconds to rest.
    pub fn addons_step(&self) -> f64 {
        let failed = match catch_unwind(AssertUnwindSafe(|| self.addons.step())) {
            Ok(Ok(_)) => None,
            Ok(Err(e)) => Some(sturnus_addons::err_repr(&e)),
            Err(p) => {
                let text = p
                    .downcast_ref::<&str>()
                    .map(|s| s.to_string())
                    .or_else(|| p.downcast_ref::<String>().cloned())
                    .unwrap_or_default();
                Some(format!("panic({})", py::repr_str(&text)))
            }
        };
        if let Some(e) = failed {
            self.sessions.note(
                tx(&format!("插件出错：{e}"), &format!("Add-ons failed: {e}")),
                false,
            );
        }
        *sturnus_addons::TICK
    }

    /// One of this part's actions (`Deck.act`, by the lines `api::ACTIONS` gives).
    pub fn act(&self, what: &str, b: &Obj) -> anyhow::Result<Done> {
        match what {
            // (what is set to be done again and again by the clock)
            "plan" => self.plan_act(b),
            // (an add-on: looked at again, switched, given its settings, or one of its tasks run now)
            "addon" => {
                let r = self.addons.act(&Value::Object(b.clone()));
                self.addons_tell();
                let (ok, said) = r?;
                Ok((ok, Reply::Msg(said)))
            }
            other => Err(py::raise("KeyError", py::repr_str(other))),
        }
    }
}

impl api::Plans for Plans {
    fn addons_view(&self) -> Vec<Value> {
        self.addons.view()
    }
}

/// The actions this part answers.
pub const ACTS: [&str; 2] = ["plan", "addon"];

/// What the part is made with, beside what the kernel gives it.
pub struct Parts {
    pub clock: Clock,
    /// Where Sturnus keeps what it has of its own (`SHARE`): the add-ons live under it, unless `STURNUS_ADDONS` names
    /// another folder.
    pub share: PathBuf,
}

impl Parts {
    /// On this machine: its clock, and `~/.local/share/sturnus`.
    pub fn real() -> Parts {
        Parts {
            clock: Arc::new(sturnus_base::now),
            share: sturnus_base::paths::user(".local/share/sturnus"),
        }
    }
}

/// What the add-ons are given of the deck (`AD.setup(A, tx, config, lambda patch: save_config(patch), SHARE)`): amail's
/// mailbox, the words in the request's language, the settings as the file has them, saved a part at a time.
pub fn addons_setup(share: &std::path::Path) -> Arc<Setup> {
    sturnus_addons::setup(
        sturnus_mail::home(),
        Arc::new(|zh: &str, en: &str| tx(zh, en).to_string()),
        Arc::new(crate::config::config),
        Arc::new(|patch: Map<String, Value>| {
            crate::config::save_config(&patch).map_err(anyhow::Error::from)
        }),
        share,
    )
}

/// What runs by the clock and the add-ons, provided as `plans` (`Arc<dyn api::Plans>`), with the actions `plan` and
/// `addon`, the clock's loop and the add-ons' loop.
pub fn plugin(parts: Parts) -> Rc<dyn Plugin> {
    plugin_fn(
        api::PLANS,
        Inject::new(api::needs(api::PLANS).iter().copied()),
        move |ctx, _| {
            let book = ctx.get::<Book>(api::STORE)?;
            let web = ctx.get::<Web>(api::WEB)?;
            let sessions = ctx.get::<Arc<dyn api::Sessions>>(api::SESSIONS)?;
            let kept = ctx.get::<Arc<dyn api::Kept>>(api::KEPT)?;
            let plans = Arc::new(Plans::new(With {
                book,
                sessions: (*sessions).clone(),
                kept: (*kept).clone(),
                addons: addons_setup(&parts.share),
                clock: parts.clock.clone(),
            })?);
            ctx.provide(api::PLANS, Arc::new(plans.clone() as Arc<dyn api::Plans>))?;

            for what in ACTS {
                let p = plans.clone();
                let act =
                    move |a: &Asked| p.act(what, &a.body.as_object().cloned().unwrap_or_default());
                part::action(ctx, &web, what, Arc::new(act))?;
            }

            // (`plan_loop`: twenty seconds after the start, then every half minute; the add-ons' loop: fifteen, then
            // every few seconds)
            let (p, begun) = (plans.clone(), AtomicBool::new(false));
            part::looping(ctx, "plans", move || {
                if begun.swap(true, Ordering::Relaxed) {
                    p.plan_loop()
                } else {
                    20.0
                }
            })?;
            let (p, begun) = (plans.clone(), AtomicBool::new(false));
            part::looping(ctx, "addons", move || {
                if begun.swap(true, Ordering::Relaxed) {
                    p.addons_step()
                } else {
                    15.0
                }
            })?;
            Ok(())
        },
    )
}
