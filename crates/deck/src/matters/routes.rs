//! The matters' routes and the part as a plugin. (`Handler.do_GET` 8300 to 8361: `/api/desk`, `/api/matter` with
//! `/part`, `/turn`, `/commit`, `/api/words`, `/api/model`, `/api/ask`, `/api/mem`, `/api/sync`, `/api/team`,
//! `/api/product`, `/api/web`; the action `matter`, 4681.)

use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Value, json};
use sturnus_base::{paths, py, py_slice};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_matters::Remembered;
use sturnus_store::Book;
use sturnus_store::py::described;
use sturnus_teams::{LIVE, guess_check};

use super::{Desk, With, World, dict, sqlite_error};
use crate::api::{self, Obj};
use crate::config::Config;
use crate::pages::deck_origins;
use crate::part;
use crate::web::{Answer, Asked, Web};

/// The paths the matters' route is asked by (`self.path.startswith((…))`).
pub const PATHS: [&str; 10] = [
    "/api/desk",
    "/api/matter",
    "/api/words",
    "/api/model",
    "/api/ask",
    "/api/mem",
    "/api/sync",
    "/api/team",
    "/api/product",
    "/api/web",
];

/// Every workflow of every layer, for the page of them (new: no branch of the Python's): its path, exactly, and its
/// place in the chain of GETs (`api::GET`).
pub const FLOWS: &str = "/api/flows";
pub const FLOWS_ORDER: u32 = 240;

/// `urlparse(path).path`: without the fragment, the query, and the parameters of its last segment (`;…`).
fn url_path(raw: &str) -> String {
    match py::urlparse_with(raw, "") {
        Ok(parts) => parts[2].clone(),
        Err(_) => raw.split(['?', '#']).next().unwrap_or("").to_string(),
    }
}

/// `int(q[k]) if re.fullmatch(r'\d{1,9}', q.get(k) or '') else None`
fn num(q: &Option<String>) -> Option<i64> {
    let s = q.as_deref().unwrap_or("");
    let n = s.chars().count();
    if (1..=9).contains(&n) && s.chars().all(py::isdecimal) {
        py::int_str(s).ok()
    } else {
        None
    }
}

/// `float(s) if re.fullmatch(r'\d{1,12}(\.\d+)?', s) else None`
fn time_of(q: &Option<String>) -> Option<f64> {
    let s = q.as_deref().unwrap_or("");
    let (whole, part) = match s.split_once('.') {
        Some((w, p)) => (w, Some(p)),
        None => (s, None),
    };
    let digits = |t: &str| t.chars().all(py::isdecimal);
    let n = whole.chars().count();
    let fits =
        (1..=12).contains(&n) && digits(whole) && part.is_none_or(|p| !p.is_empty() && digits(p));
    if fits { py::float_of(s) } else { None }
}

impl Desk {
    /// The matters: how things stand, one opened, a thread pulled further. What the route answers: the view, None (no
    /// such thing: 404), or the error of the record.
    fn view_of(
        &self,
        path: &str,
        a: &Asked,
        live: &Value,
        tasks: &[Value],
    ) -> anyhow::Result<Option<Value>> {
        let m = &self.matters;
        let q = |k: &str| a.req.query(k);
        let qs = |k: &str| q(k).unwrap_or_default();
        let now = Some(self.now());
        Ok(match path {
            "/api/desk" => {
                let mut out = if qs("said") == "1" {
                    m.desk_said(live, tasks, now)?
                } else {
                    m.desk(live, tasks, now)?
                };
                // (the teams under way: what the page shows as going on)
                let rows = m.rows()?;
                let t = self.now();
                // (the pages sessions asked to have shown: the page puts those it has not yet seen on the desk)
                let shows: Vec<Value> = self
                    .shows_now()
                    .into_iter()
                    .filter(|x| t - py::num(py::at(x, "at")).unwrap_or(0.0) < 43200.0)
                    .map(Value::Object)
                    .collect();
                let mut teams = Vec::new();
                for j in self.teams.jobs(None, None)? {
                    if LIVE.contains(&py::at(&j, "state").as_str().unwrap_or("")) {
                        let goal = py::text(py::at(&j, "goal"));
                        teams.push(Value::Object(dict(&[
                            ("id", py::at(&j, "id").clone()),
                            (
                                "matter",
                                json!(m.real(&rows, &py::text(py::at(&j, "matter")))),
                            ),
                            ("goal", json!(py_slice(&goal, 0, 300))),
                            ("state", py::at(&j, "state").clone()),
                            ("np", py::at(&j, "np").clone()),
                            ("nm", py::at(&j, "nm").clone()),
                            ("made", py::at(&j, "made").clone()),
                        ])));
                        // (a team a session started says so, with the name it gave: new in 0.49)
                        if let (Some(Value::Object(o)), Some(by)) = (
                            teams.last_mut(),
                            j.get("started_by").filter(|b| b.is_string()),
                        ) {
                            o.insert("by".into(), by.clone());
                        }
                    }
                }
                if let Some(o) = out.as_object_mut() {
                    o.insert("shows".into(), json!(shows));
                    o.insert("teams".into(), json!(teams));
                }
                Some(out)
            }
            "/api/matter" => m.view(&qs("id"), live, tasks, now, false)?,
            "/api/matter/part" => m.part(&qs("id"), &qs("p"), tasks, now)?,
            "/api/matter/turn" => match (num(&q("seg")), num(&q("n"))) {
                (Some(seg), Some(n)) => m.turn(&qs("kept"), seg, n, 400)?,
                _ => None,
            },
            "/api/matter/commit" => m.commit(&qs("id"), &qs("h"))?,
            "/api/words" => {
                let since = time_of(&q("since")).unwrap_or(0.0);
                let until = time_of(&q("until"));
                let matter = q("matter");
                let limit = num(&q("limit"))
                    .filter(|n| *n != 0)
                    .unwrap_or(200)
                    .min(1000);
                let words = m.words(since, until, matter.as_deref(), limit, None, Some(live))?;
                let shown: Vec<Value> = m
                    .asks(since, Some("show"), 1000)?
                    .iter()
                    .map(|a| {
                        json!({"show": py::get(a, "id"), "text": py::get(a, "text"), "at": py::get(a, "at"),
                               "matter": py::get(a, "matter"), "card": py::get(a, "why")})
                    })
                    .collect();
                let ideas = m.ideas(None, 200)?;
                let mut asks = m.asks(since, Some("ask"), 1000)?;
                asks.extend(
                    m.asks(0.0, Some("say"), 100)?
                        .into_iter()
                        .filter(|a| py::get(a, "state") == "judged"),
                );
                let work = m.asks(since, Some("work"), 1000)?;
                let unsaid: Vec<Value> = m
                    .asks(since, Some("say"), 1000)?
                    .into_iter()
                    .filter(|a| py::get(a, "state") == "dropped")
                    .collect();
                let matters: Vec<Value> = m
                    ._titles_now()?
                    .iter()
                    .map(|x| {
                        let title = py::or(
                            py::get(x, "title"),
                            py::basename(&py::text(py::get(x, "key"))),
                        );
                        json!({"id": py::get(x, "id"), "title": title, "into": py::get(x, "into_"),
                               "hidden": py::truthy(py::get(x, "hidden"))})
                    })
                    .collect();
                Some(
                    json!({"words": words, "shown": shown, "ideas": ideas, "asks": asks, "work": work,
                            "unsaid": unsaid, "matters": matters}),
                )
            }
            // (a matter's product: the page it is, and what was remarked on it)
            "/api/product" => m.product(&qs("id"))?,
            // (one team's job: its pieces, its log; or with a matter, the teams of it)
            "/api/team" => {
                let id = qs("id");
                if !id.is_empty() {
                    self.team_view(&id)?
                } else {
                    let rows = m.rows()?;
                    let mid = m.real(&rows, &qs("matter"));
                    match rows.get(&mid) {
                        Some(row) => {
                            let teams: Vec<Value> = self
                                .teams
                                .jobs(None, None)?
                                .into_iter()
                                .filter(|j| m.real(&rows, &py::text(py::at(j, "matter"))) == mid)
                                .take(20)
                                .map(Value::Object)
                                .collect();
                            // (the repository's own check, offered)
                            let check = if py::get(row, "kind") == "repo" {
                                guess_check(&py::text(py::get(row, "key")))
                            } else {
                                String::new()
                            };
                            let mut out = json!({"teams": teams, "workflows": self.teams.workflows(), "flows": self.team_workflows(row), "check": check});
                            // (`flows`, new in 0.45.2: each workflow as the form shows it, a project's own among
                            // them; `workflows` stays the Python's list of names. `draft`, new in 0.49: the team a
                            // session asked for with the project's own workflow, waiting for the person, when one
                            // does)
                            if let Some(d) = self.teams.draft_open(&mid)? {
                                out["draft"] = Value::Object(d);
                            }
                            Some(out)
                        }
                        None => None,
                    }
                }
            }
            "/api/sync" => m.sync(&qs("id"), live, tasks, now, &json!(qs("check")))?,
            "/api/mem" => Some(self.remembered_of(tasks)?),
            "/api/ask" => m.ask(&qs("id"))?,
            // (a page the person wants shown inside: whether it is there, and lets itself be shown inside another page)
            "/api/web" => {
                let (url, from) = (qs("url"), qs("from"));
                let way = self.pages.web_way(&url, &from)?;
                // (a page the deck may pass on: also whether it lets the deck in by any address of the deck's)
                let owns = if way.is_empty() {
                    vec![]
                } else {
                    let port = py::int(&py::or(&self.cfg.get("port"), 0));
                    let https = match self.cfg.all().get("https_port") {
                        Some(v) => py::int(v),
                        None => 7443,
                    };
                    let (name, _) = self.tailnet.this();
                    deck_origins(port, https, name.as_deref(), &self.tailnet.ips())
                };
                let mut out = (self.world.probe)(&url, &from, true, &owns);
                if py::at(&out, "why") == "cert" && !way.is_empty() {
                    // (a page of here with a certificate of its own making: the deck can pass it on, and says whether
                    // it answers and lets itself be shown)
                    out = (self.world.probe)(&url, &from, false, &owns);
                    out.insert("cert".into(), json!("own"));
                }
                out.extend(way);
                Some(Value::Object(out))
            }
            "/api/model" => Some(m.model(tasks)?),
            _ => None,
        })
    }

    /// `GET /api/flows`: every workflow of every layer (`flows_all`); 503 when the record of matters cannot be read.
    pub fn flows_answer(&self, a: &Asked) -> Answer {
        match self.flows_all() {
            Ok(v) => Answer::json(a.req, &v, 200),
            Err(e) if sqlite_error(&e) => Answer::json(
                a.req,
                &json!({"error": py_slice(&described(&e), 0, 200)}),
                503,
            ),
            Err(e) => Answer::json(
                a.req,
                &json!({"ok": false, "msg": crate::util::repr_of(&e)}),
                500,
            ),
        }
    }

    /// The matters' route: the view asked for, 404 for none, 503 when the record cannot be read.
    pub fn answer(&self, a: &Asked) -> Answer {
        let req = a.req;
        let path = url_path(&req.path);
        let (live, tasks) = (Value::Object(self.matters_live()), self.matters_tasks());
        match self.view_of(&path, a, &live, &tasks) {
            Err(e) if sqlite_error(&e) => Answer::json(
                req,
                &json!({"error": py_slice(&described(&e), 0, 200)}),
                503,
            ),
            // (what is no error of the record: the Python's handler ends the connection; here it is said)
            Err(e) => Answer::json(
                req,
                &json!({"ok": false, "msg": crate::util::repr_of(&e)}),
                500,
            ),
            // (asked for every few seconds: 'not changed' when nothing but the deck's clock is new)
            Ok(Some(Value::Object(out))) if path == "/api/desk" => {
                Answer::json_apart(req, &out, "now")
            }
            Ok(Some(out)) => Answer::json(req, &out, 200),
            Ok(None) => Answer::json(req, &json!({"error": "none"}), 404),
        }
    }
}

/// What the part is made with, beside what the kernel gives it: the world, and the folder the program ships the teams'
/// workflows and skills in (`teams/` under it).
pub struct Parts {
    pub world: World,
    pub here: String,
}

impl Parts {
    /// On this machine.
    pub fn real() -> Parts {
        Parts {
            world: World::real(),
            here: crate::app_dir().to_string_lossy().into_owned(),
        }
    }
}

/// The matters' side, provided as `matters` (`Arc<dyn api::Matters>`), with its routes and its action; the bot taken
/// late.
pub fn plugin(parts: Parts) -> Rc<dyn Plugin> {
    plugin_fn(
        api::MATTERS,
        Inject::new(api::needs(api::MATTERS).iter().copied()),
        move |ctx, _| {
            let cfg = ctx.get::<Config>(api::CONFIG)?;
            let model = ctx.get::<Arc<dyn api::Model>>(api::MODELS)?;
            let book = ctx.get::<Book>(api::STORE)?;
            let web = ctx.get::<Web>(api::WEB)?;
            let sessions = ctx.get::<Arc<dyn api::Sessions>>(api::SESSIONS)?;
            let pages = ctx.get::<Arc<dyn api::Pages>>(api::PAGES)?;
            let tasks = ctx.get::<Arc<dyn api::Tasks>>(api::TASKS)?;
            let kept = ctx.get::<Arc<dyn api::Kept>>(api::KEPT)?;
            // (a team's job keeps its files beside the record; the person's own workflows and skills beside the
            // settings)
            let teams_home = py::pjoin(&py::dirname(&book.path.to_string_lossy()), "teams");
            let teams_own = py::pjoin(&py::dirname(&paths::conf().to_string_lossy()), "teams");
            let desk = Desk::new(With {
                cfg,
                model: (*model).clone(),
                book,
                sessions: (*sessions).clone(),
                pages: (*pages).clone(),
                tasks: (*tasks).clone(),
                kept: (*kept).clone(),
                tailnet: web.tailnet.clone(),
                matters: None,
                remembered: Remembered::new(None, None),
                teams_home,
                teams_own,
                teams_here: parts.here.clone(),
                world: parts.world.clone(),
            })?;
            ctx.provide(
                api::MATTERS,
                Arc::new(desk.clone() as Arc<dyn api::Matters>),
            )?;
            // (the bot, above this part: taken as it loads; and the matters' pages and files)
            api::late(ctx, api::BOT, &desk.bot)?;
            api::late(ctx, api::FILES, &desk.files)?;
            // (the overview's switches, which a team a session asks for obeys)
            api::late(ctx, api::PACKAGE, &desk.packs)?;
            for path in PATHS {
                let d = desk.clone();
                part::route(ctx, &web, 100, "GET", path, Arc::new(move |a| d.answer(a)))?;
            }
            let d = desk.clone();
            part::route_exact(
                ctx,
                &web,
                FLOWS_ORDER,
                "GET",
                FLOWS,
                Arc::new(move |a| d.flows_answer(a)),
            )?;
            let d = desk.clone();
            let act = move |a: &Asked| {
                let b: Obj = a.body.as_object().cloned().unwrap_or_default();
                d.matter_act(&b)
            };
            part::action(ctx, &web, "matter", Arc::new(act))?;
            // (the questions of `amail team …`, left in the mail home: answered at once, apart from everything else)
            let d = desk.clone();
            part::looping(ctx, "team-asked", move || d.team_asked_pass())?;
            // (the questions of `amail session …` and `amail pass`, apart from the teams'; and the starts among them in a
            // loop of their own: one makes a worktree and opens a terminal, and nothing else waits behind it)
            let d = desk.clone();
            part::looping(ctx, "session-asked", move || d.session_asked_pass())?;
            let d = desk.clone();
            part::looping(ctx, "session-starts", move || d.session_starts_pass())?;
            Ok(())
        },
    )
}
