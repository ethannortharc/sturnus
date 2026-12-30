//! The sessions' routes (`Handler.do_GET`, 8237: `/api/term`, `/api/state`, `/api/screen`, `/api/board`), the
//! terminal in the browser (`Handler.term`, 8198), what runs in a session's background (`/api/back`, new in 0.56.0), and
//! the part's plugin.

use std::io::{Cursor, Read};
use std::rc::Rc;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use regex::Regex;
use serde_json::{Value, json};
use sturnus_base::{py, tx};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_store::Book;
use sturnus_terms::{Loc, Room, Terms, bridge};
use sturnus_transcripts::{Left, left_running};

use super::world::loc_of;
use super::{Hub, ME_NAME, With, at};
use crate::api::{self, Obj, Sessions};
use crate::config::Config;
use crate::part;
use crate::util::transcript_of;
use crate::web::{Answer, Asked, Reply, Web, gate};

static TMUX_PANE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\A%\d+\z").unwrap());
static ZELLIJ_PANE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\A\d+\z").unwrap());

/// What a route answers when what it stands on fails (the Python's handler ends the connection with nothing said;
/// here the page is told).
fn failed(a: &Asked, e: &anyhow::Error) -> Answer {
    Answer::json(
        a.req,
        &json!({"ok": false, "msg": crate::util::repr_of(e)}),
        500,
    )
}

impl Hub {
    /// The agent's terminal in the browser: a websocket to a client of its group run in a pseudo-terminal.
    fn term(&self, a: &Asked) -> Answer {
        let req = a.req;
        let arg = |k: &str| req.query(k).unwrap_or_default();
        let loc = if !arg("id").is_empty() {
            self.find(&arg("id")).as_ref().and_then(loc_of)
        } else {
            // (a group, at a pane of it or wherever it stands)
            let g = arg("group");
            let state = self.state();
            let z = at(&state, "groups")
                .get(&g)
                .and_then(Value::as_object)
                .filter(|z| !z.is_empty());
            z.map(|z| {
                let tmux = at(z, "mux") == "tmux";
                let pane = Some(arg("pane")).filter(|p| {
                    if tmux {
                        TMUX_PANE.is_match(p)
                    } else {
                        ZELLIJ_PANE.is_match(p)
                    }
                });
                Loc {
                    mux: py::py_str(at(z, "mux")),
                    session: g.clone(),
                    pane: pane.unwrap_or_default(),
                    sock: Some(at(z, "sock")).filter(|s| !s.is_null()).map(py::py_str),
                }
            })
        };
        // (only the deck's own page opens a terminal: the browser says where the asking comes from, and it must be
        // this very address, to the port)
        let key = req.header("Sec-WebSocket-Key").unwrap_or("");
        if req.header("Upgrade").unwrap_or("").to_lowercase() != "websocket"
            || key.is_empty()
            || req.header("Origin").unwrap_or("").is_empty()
            || !gate::own_origin(req)
        {
            return Answer::json(req, &json!({"ok": false, "msg": "forbidden"}), 403);
        }
        let Some(loc) = loc else {
            return Answer::json(
                req,
                &json!({"ok": false, "msg": tx("不在 Zellij 或 tmux 里", "Not in Zellij or tmux")}),
                404,
            );
        };
        let room = if loc.mux == "zellij" {
            self.terms.zellij_room(&loc.session, "client")
        } else {
            None
        };
        let (cols, rows) = (
            bridge::size(req.query("cols").as_deref(), 120),
            bridge::size(req.query("rows").as_deref(), 36),
        );
        let terms = self.terms.clone();
        let accept = bridge::accept_key(key);
        Answer::upgrade(
            &[
                ("Upgrade", "websocket"),
                ("Connection", "Upgrade"),
                ("Sec-WebSocket-Accept", &accept),
            ],
            move |conn, ahead| serve_term(&terms, conn, ahead, &loc, room.as_ref(), cols, rows),
        )
    }

    /// (asked for every two seconds: 'not changed' when nothing but its time is new)
    fn state_answer(&self, a: &Asked) -> Answer {
        let (state, encoded) = {
            let shown = self.shown.lock().unwrap();
            (shown.state.clone(), shown.encoded.clone())
        };
        encoded
            .get_or_init(|| crate::web::answer::JsonSnapshot::new(&state, "at"))
            .answer(a.req, &[])
    }

    /// (a pane as it looks now, read only: the phone's terminal tab)
    fn screen(&self, a: &Asked) -> Answer {
        let s = self.find(&a.req.query("id").unwrap_or_default());
        let Some(loc) = s.as_ref().and_then(loc_of).filter(|l| !l.pane.is_empty()) else {
            let msg = tx(
                "它不在 Zellij 或 tmux 的窗格里",
                "It is in no Zellij or tmux pane",
            );
            return Answer::json(a.req, &json!({"ok": false, "msg": msg}), 404);
        };
        let (ok, text, cols) = self.terms.pane_screen(&loc);
        let mut v = json!({"ok": ok, "text": py::tail(&text, 200_000), "cols": cols});
        if !ok {
            v["msg"] = tx("读不到它的窗格", "Its pane could not be read").into();
        }
        Answer::json(a.req, &v, 200)
    }

    /// (what runs in a session's background, beyond the state's: `back::answer`)
    fn back(&self, a: &Asked) -> Answer {
        let Some(s) = self.find(&a.req.query("id").unwrap_or_default()) else {
            let msg = tx("没有这个会话", "No such session");
            return Answer::json(a.req, &json!({"ok": false, "msg": msg}), 404);
        };
        let left = match at(&s, "kind") == "claude" {
            true => transcript_of(&s)
                .filter(|p| !p.is_empty())
                .map(|p| left_running(&p))
                .unwrap_or_default(),
            false => Left::default(),
        };
        let job = a.req.query("job").unwrap_or_default();
        Answer::json(a.req, &super::back::answer(&s, &left, &job), 200)
    }

    /// (a channel: its posts, discussions, who is on it)
    fn board(&self, a: &Asked) -> anyhow::Result<Value> {
        let (key, topic) = (
            a.req.query("key").unwrap_or_default(),
            a.req.query("topic").unwrap_or_default(),
        );
        let Some(meta) = sturnus_mail::channels()?
            .get(&key)
            .filter(|m| py::truthy(m))
            .cloned()
        else {
            return Ok(json!({"meta": null, "posts": [], "topics": [], "members": []}));
        };
        let ts = sturnus_mail::topics(&key)?;
        let posts = match sturnus_mail::topic_get(&key, &topic).filter(|t| !t.is_empty()) {
            Some(tp) => sturnus_mail::topic_posts(&key, &tp)?,
            None => sturnus_mail::posts(&key, 0.0, None, Some(400))?,
        };
        let mut topics = Vec::new();
        for mut t in ts {
            // (only read: fixed in 0.45.1, as the state's view of the channels)
            let n = sturnus_mail::topic_count(&key, &t)?;
            t.insert("n".into(), n.into());
            topics.push(Value::Object(t));
        }
        let members: Vec<String> = sturnus_mail::members(&key)?
            .into_iter()
            .filter(|m| m != ME_NAME)
            .collect();
        Ok(json!({"meta": meta, "posts": posts, "topics": topics, "members": members}))
    }
}

/// The connection of a terminal let in, from the 101 on.
fn serve_term(
    terms: &Arc<Terms>,
    mut conn: std::net::TcpStream,
    ahead: Vec<u8>,
    loc: &Loc,
    room: Option<&Room>,
    cols: u16,
    rows: u16,
) {
    let Ok(reading) = conn.try_clone() else {
        return;
    };
    let mut rfile = Cursor::new(ahead).chain(reading);
    let wait = |conn: &std::net::TcpStream, secs: u64| {
        let _ = conn.set_read_timeout(Some(Duration::from_secs(secs)));
        let _ = conn.set_write_timeout(Some(Duration::from_secs(secs)));
    };
    if let Some(room) = room.filter(|r| !r.ok) {
        // (one more client would take the server down: the page says why, from close code 4001)
        let _ = bridge::ws_send(&mut conn, bridge::CLOSE, &bridge::room_close(room));
        // (then wait for the browser's own close: closing on frames it already sent would reset the connection, and
        // the close frame could be lost with it)
        wait(&conn, 1);
        while let Ok(Some((op, _))) = bridge::ws_read(&mut rfile) {
            if op == bridge::CLOSE {
                break;
            }
        }
        return;
    }
    // (a terminal waits for keys as long as it is open; still a limit, so the wait is poll's: see Handler)
    wait(&conn, bridge::TERM_WAIT);
    bridge::term_bridge(terms, rfile, conn, loc, cols, rows);
}

/// This part's actions (`api::ACTIONS`).
pub const ACTS: [&str; 13] = [
    "say",
    "attribute",
    "board_post",
    "board_seen",
    "topic_new",
    "topic_close",
    "jump",
    "send",
    "rename",
    "stop",
    "unlock",
    "titles",
    "go_on",
];

impl Hub {
    /// One of this part's actions, as the page asks for it (`Deck.act(what, body)`, 4540, for those of `ACTS`).
    pub fn act(self: &Arc<Self>, what: &str, b: &Obj) -> anyhow::Result<(bool, Reply)> {
        match what {
            "say" => self.act_say(b),
            "attribute" => self.act_attribute(b),
            "board_post" | "board_seen" | "topic_new" | "topic_close" => {
                self.board_act(what, &py::text(at(b, "key")), b)
            }
            "jump" => self.act_jump(b),
            "send" => self.act_send(b),
            "rename" => self.act_rename(b),
            "stop" => self.act_stop(b),
            "unlock" => self.act_unlock(b),
            "titles" => self.act_titles(b),
            "go_on" => self.act_go_on(b),
            _ => Ok((
                false,
                Reply::Msg(
                    tx(
                        &format!("不认识的操作 {what}"),
                        &format!("Unknown action {what}"),
                    )
                    .to_string(),
                ),
            )),
        }
    }
}

/// How the workspaces and projects are made from the settings.
pub type MakeProjects = Box<dyn Fn(&Arc<Config>) -> Arc<dyn api::Projects>>;

/// What the plugin is given besides the services: how the workspaces and projects are made (a part of this one, 3391),
/// and how amail is run as a program (`[sys.executable, APP/amail]`).
pub struct Parts {
    pub projects: MakeProjects,
    pub terms: Arc<Terms>,
    pub amail: Vec<String>,
}

impl Parts {
    /// What the part is made with on this machine: the workspaces and projects, the terminals (the settings read from
    /// their file at each asking; the Zellij plugin at its one path for every version, as Zellij's grant is by path),
    /// and amail run as this program by its other name.
    pub fn real() -> Parts {
        let exe = std::env::current_exe()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|_| "sturnus".into());
        Parts {
            projects: Box::new(|cfg| {
                Arc::new(crate::projects::Projects::new(cfg.clone())) as Arc<dyn api::Projects>
            }),
            terms: Arc::new(sturnus_terms::setup(
                Arc::new(crate::config::config),
                sturnus_base::paths::cache(),
                sturnus_base::paths::user(".local/share/sturnus/zellij-jump.wasm"),
                crate::VERSION,
            )),
            amail: vec![exe, "amail".into()],
        }
    }
}

/// The sessions' part: the hub provided as `sessions`, its routes and actions, the collect every two seconds.
pub fn plugin(parts: Parts) -> Rc<dyn Plugin> {
    plugin_fn(
        api::SESSIONS,
        Inject::new(api::needs(api::SESSIONS).iter().copied()),
        move |ctx, _| {
            let cfg = ctx.get::<Config>(api::CONFIG)?;
            let book = ctx.get::<Book>(api::STORE)?;
            let web = ctx.get::<Web>(api::WEB)?;
            let accounts = ctx.get::<Arc<dyn api::Accounts>>(api::ACCOUNTS)?;
            // (what the projects and the views remember is kept in the cache folder)
            py::makedirs(&sturnus_base::paths::cache(), 0o777)?;
            let hub = Arc::new(Hub::new(With {
                projects: (parts.projects)(&cfg),
                cfg,
                terms: parts.terms.clone(),
                book,
                accounts: (*accounts).clone(),
                amail: parts.amail.clone(),
            }));
            ctx.provide(api::SESSIONS, Arc::new(hub.clone() as Arc<dyn Sessions>))?;
            // (the parts above this one, taken as they load)
            api::late(ctx, api::SPACES, &hub.spaces)?;
            api::late(ctx, api::KEPT, &hub.kept)?;
            api::late(ctx, api::TASKS, &hub.tasks)?;
            api::late(ctx, api::SUMMARIES, &hub.summaries)?;
            api::late(ctx, api::QUEUE, &hub.queue)?;
            api::late(ctx, api::PLANS, &hub.plans)?;
            api::late(ctx, api::MATTERS, &hub.matters)?;
            api::late(ctx, api::MIND, &hub.mind)?;
            api::late(ctx, api::PACKAGE, &hub.packs)?;
            // (what the web side has to say goes on the page's line of events; taken back when this part goes)
            let h = hub.clone();
            web.set_note(Arc::new(move |text, ok| h.note(text, ok)));
            let w = web.clone();
            ctx.defer(move || w.set_note(Arc::new(|_, _| {})))?;

            let h = hub.clone();
            part::route(
                ctx,
                &web,
                10,
                "GET",
                "/api/term",
                Arc::new(move |a| h.term(a)),
            )?;
            let h = hub.clone();
            part::route(
                ctx,
                &web,
                20,
                "GET",
                "/api/state",
                Arc::new(move |a| h.state_answer(a)),
            )?;
            let h = hub.clone();
            part::route(
                ctx,
                &web,
                30,
                "GET",
                "/api/screen",
                Arc::new(move |a| h.screen(a)),
            )?;
            let h = hub.clone();
            part::route(
                ctx,
                &web,
                70,
                "GET",
                "/api/board",
                Arc::new(move |a| match h.board(a) {
                    Ok(v) => Answer::json(a.req, &v, 200),
                    Err(e) => failed(a, &e),
                }),
            )?;
            let h = hub.clone();
            part::route_exact(
                ctx,
                &web,
                75,
                "GET",
                "/api/back",
                Arc::new(move |a| h.back(a)),
            )?;

            for what in ACTS {
                let h = hub.clone();
                let act = move |a: &Asked| {
                    let b = a.body.as_object().cloned().unwrap_or_default();
                    h.act(what, &b)
                };
                part::action(ctx, &web, what, Arc::new(act))?;
            }

            let h = hub.clone();
            part::looping(ctx, "collect", move || h.step())?;
            // (the repositories' git facts, read beside the collect: `Projects.facts_loop`, given the deck)
            let h = hub.clone();
            part::looping(ctx, "facts", move || {
                let (all, shown) = (h.all(), h.projects_shown());
                h.projects
                    .facts_loop(&all, shown.as_ref(), &|text, ok| h.note(text, ok))
            })?;
            // (what the service's own work costs, for whoever looks for what it is busy with)
            part::looping(ctx, "pace", || {
                let file = sturnus_base::paths::tasks_db().with_file_name("pace.json");
                if let Err(e) = sturnus_base::pace::keep(&file) {
                    tracing::warn!("what the work costs could not be written: {e}");
                }
                60.0
            })?;
            Ok(())
        },
    )
}
