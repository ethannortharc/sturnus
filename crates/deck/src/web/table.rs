//! The tables the plugins put their routes and actions on, and how a request finds its way through them.
//! (`Handler.do_GET`, `Handler._post`: the order of the Python's `if` chain is kept by each route's `order`.)

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use serde_json::{Map, Value, json};
use sturnus_base::{Lang, with_lang};

use super::answer::Answer;
use super::gate::{Came, Refused, gate, signed};
use super::req::Req;
use crate::access::{Access, DAY};
use crate::tailnet::Tailnet;

/// What a route is handed besides the request: who came in, and the tables' own things.
pub struct Asked<'a> {
    pub req: &'a Req,
    pub came: &'a Came,
    /// The request's body read as JSON (`{}` when it is none, or no JSON).
    pub body: &'a Value,
}

pub type Route = Arc<dyn Fn(&Asked) -> Answer + Send + Sync>;

/// What an action answers: a line to show (and to note), or data for the page.
pub enum Reply {
    Msg(String),
    Data(Map<String, Value>),
}

pub type Action = Arc<dyn Fn(&Asked) -> anyhow::Result<(bool, Reply)> + Send + Sync>;
/// Whether a token names a job an agent is doing for the deck now.
pub type AgentJob = Arc<dyn Fn(&str) -> bool + Send + Sync>;
/// Told of what happens, as the page's line of events shows it (`Deck.note`).
pub type Note = Arc<dyn Fn(&str, bool) + Send + Sync>;

/// What of the tables is a built-in plugin's: its id, its routes (the method, the path) and its actions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Beside {
    pub id: String,
    pub routes: Vec<(&'static str, &'static str)>,
    pub actions: Vec<&'static str>,
}

struct Entry {
    id: u64,
    order: u32,
    method: &'static str,
    prefix: String,
    /// The path itself and nothing longer (the Python's `==` or `in (…)`), not every path that begins so.
    exact: bool,
    route: Route,
}

/// The web side of a running deck: the gate's needs, the page's folder, and the tables.
pub struct Web {
    pub access: Arc<Access>,
    pub tailnet: Arc<dyn Tailnet>,
    /// The folder the page's files are in.
    pub web: PathBuf,
    routes: RwLock<Vec<Entry>>,
    actions: RwLock<HashMap<String, (u64, Action)>>,
    /// Whether a token names a job an agent is doing for the deck now.
    agent_job: RwLock<AgentJob>,
    /// Told of what happens, as the page's line of events shows it (`Deck.note`).
    note: RwLock<Note>,
    /// The routes and actions on the tables that are a built-in plugin's (`beside`).
    besides: RwLock<Vec<Beside>>,
    next: AtomicU64,
}

/// A route as the tables hold it: its method, its path or prefix, whether it is the path exactly, its place in the
/// chain.
pub type Listed = (&'static str, String, bool, u32);

impl Web {
    pub fn new(access: Arc<Access>, tailnet: Arc<dyn Tailnet>, web: PathBuf) -> Web {
        Web {
            access,
            tailnet,
            web,
            routes: RwLock::default(),
            actions: RwLock::default(),
            agent_job: RwLock::new(Arc::new(|_| false)),
            note: RwLock::new(Arc::new(|_, _| {})),
            besides: RwLock::default(),
            next: AtomicU64::new(1),
        }
    }

    /// A route for the paths that begin with `prefix`. Among the routes of a method the one of the lowest `order`
    /// whose prefix fits is taken: `order` is the place the Python's chain gives it. What comes back takes it off.
    pub fn route(&self, order: u32, method: &'static str, prefix: &str, route: Route) -> u64 {
        self.put(order, method, prefix, false, route)
    }

    /// A route for one path exactly (without its query), where the Python's chain asks for the path with `==`: a
    /// longer path that begins the same goes on down the chain.
    pub fn route_exact(&self, order: u32, method: &'static str, path: &str, route: Route) -> u64 {
        self.put(order, method, path, true, route)
    }

    fn put(
        &self,
        order: u32,
        method: &'static str,
        prefix: &str,
        exact: bool,
        route: Route,
    ) -> u64 {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let mut routes = self.routes.write().unwrap_or_else(|e| e.into_inner());
        routes.push(Entry {
            id,
            order,
            method,
            prefix: prefix.to_string(),
            exact,
            route,
        });
        routes.sort_by_key(|e| e.order);
        id
    }

    /// An action of the page (`POST /api/<what>`). What comes back takes it off.
    pub fn action(&self, what: &str, action: Action) -> u64 {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        self.actions
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(what.to_string(), (id, action));
        id
    }

    /// What the tables hold now: each route (its method, its path or prefix, whether it is the path exactly, its
    /// place in the chain), and the actions' names in order.
    pub fn answered(&self) -> (Vec<Listed>, Vec<String>) {
        let routes = self
            .routes
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|e| (e.method, e.prefix.clone(), e.exact, e.order))
            .collect();
        let mut actions: Vec<String> = self
            .actions
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .cloned()
            .collect();
        actions.sort();
        (routes, actions)
    }

    /// Noted: the built-in plugin ID is loaded, and these routes (each a path exactly) and actions on the tables are
    /// its own. They are on none of the deck's lists (`api::GET`, `api::ACTIONS`), and `sturnus check` asks that
    /// each is answered while the note stands.
    pub fn beside(
        &self,
        id: &str,
        routes: &[(&'static str, &'static str)],
        actions: &[&'static str],
    ) {
        let mut besides = self.besides.write().unwrap_or_else(|e| e.into_inner());
        besides.retain(|b| b.id != id);
        besides.push(Beside {
            id: id.to_string(),
            routes: routes.to_vec(),
            actions: actions.to_vec(),
        });
    }

    /// The note of the built-in plugin ID taken away: it is unloaded.
    pub fn beside_drop(&self, id: &str) {
        self.besides
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|b| b.id != id);
    }

    /// The built-in plugins loaded now, with what of the tables is theirs.
    pub fn besides(&self) -> Vec<Beside> {
        self.besides
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Take a route or an action off the tables.
    pub fn remove(&self, id: u64) {
        self.routes
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|e| e.id != id);
        self.actions
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|_, (i, _)| *i != id);
    }

    pub fn set_agent_job(&self, f: AgentJob) {
        *self.agent_job.write().unwrap_or_else(|e| e.into_inner()) = f;
    }

    pub fn set_note(&self, f: Note) {
        *self.note.write().unwrap_or_else(|e| e.into_inner()) = f;
    }

    pub fn note(&self, text: &str, ok: bool) {
        let f = self.note.read().unwrap_or_else(|e| e.into_inner()).clone();
        f(text, ok);
    }

    fn find(&self, method: &str, path: &str) -> Option<Route> {
        let bare = path.split('?').next().unwrap_or("");
        let fits = |e: &&Entry| {
            e.method == method
                && if e.exact {
                    bare == e.prefix
                } else {
                    path.starts_with(&e.prefix)
                }
        };
        self.routes
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(fits)
            .map(|e| e.route.clone())
    }

    /// One request answered: let in or turned away, then handed to its route or action. The request's language (the
    /// page sends it) holds while it is handled.
    pub fn handle(&self, req: &Req) -> Answer {
        let lang = if req.header("X-Lang") == Some("en") {
            Lang::En
        } else {
            Lang::Zh
        };
        with_lang(Some(lang), || match req.method.as_str() {
            "GET" => self.get(req),
            "POST" => self.post(req),
            _ => Answer::empty(501),
        })
    }

    fn let_in(&self, req: &Req) -> Result<Came, Answer> {
        let job = self
            .agent_job
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        gate(req, &self.access, self.tailnet.as_ref(), &|tok| job(tok))
            .map_err(|no: Refused| no.answer(req, &self.web))
    }

    fn get(&self, req: &Req) -> Answer {
        let came = match self.let_in(req) {
            Ok(came) => came,
            Err(answer) => return answer,
        };
        let body = Value::Null;
        if let Some(route) = self.find("GET", &req.path) {
            return route(&Asked {
                req,
                came: &came,
                body: &body,
            });
        }
        // (anything else is one of the page's files; the page itself for its own address)
        let bare = req.bare();
        let name = if bare == "/" {
            "index.html"
        } else {
            bare.trim_start_matches('/')
        };
        Answer::file(req, &self.web, name)
    }

    fn post(&self, req: &Req) -> Answer {
        let came = match self.let_in(req) {
            Ok(came) => came,
            Err(answer) => return answer,
        };
        // (only this page: a cross-site form cannot set this header)
        if req.header("X-Deck") != Some("1") {
            return Answer::json(req, &json!({"ok": false, "msg": "forbidden"}), 403);
        }
        // (everything below goes by the path without its query: the gate let it in by that path, and a query such
        // as "/api/login?/say" must not reach another action than the one let in)
        let bare = req.action_path();
        let body: Value = serde_json::from_slice(&req.body)
            .ok()
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}));
        let asked = Asked {
            req,
            came: &came,
            body: &body,
        };
        if let Some(route) = self.find("POST", bare) {
            return route(&asked);
        }
        if !bare.starts_with("/api/") || bare.matches('/').count() != 2 {
            return Answer::json(req, &json!({"ok": false, "msg": "not found"}), 404);
        }
        let what = bare.rsplit('/').next().unwrap_or("");
        // (plain http on the tailnet is WireGuard's; a Secure cookie needs https)
        let secure = if came.https { "; Secure" } else { "" };
        if what == "login" {
            let token = body
                .get("token")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let (sid, msg) = self.access.login(&token, &came.via);
            let Some(sid) = sid else {
                return Answer::json(req, &json!({"ok": false, "msg": msg}), 401);
            };
            let (zh, en) = (
                format!("新登录：{}", came.via),
                format!("New sign-in: {}", came.via),
            );
            self.note(sturnus_base::tx(&zh, &en), true);
            let cookie = format!(
                "deck={sid}; HttpOnly; SameSite=Strict; Path=/; Max-Age={}{secure}",
                (30.0 * DAY) as i64
            );
            return Answer::json_with(req, &json!({"ok": true}), 200, &[cookie], None);
        }
        let action = self
            .actions
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(what)
            .map(|(_, a)| a.clone());
        let Some(action) = action else {
            // (the Python's `act` answers a name it does not know so, naming it)
            let (zh, en) = (
                format!("不认识的操作 {what}"),
                format!("Unknown action {what}"),
            );
            let msg = sturnus_base::tx(&zh, &en).to_string();
            self.note(&msg, false);
            return Answer::json(req, &json!({"ok": false, "msg": msg}), 200);
        };
        let (ok, reply) = match action(&asked) {
            Ok(done) => done,
            // (`except Exception as e: ok, msg = False, repr(e)`, 8528)
            Err(e) => (false, Reply::Msg(crate::util::repr_of(&e))),
        };
        match reply {
            // (an answer with data, not a line to show)
            Reply::Data(data) => {
                let mut out = Map::new();
                out.insert("ok".into(), json!(ok));
                out.extend(data);
                Answer::json(req, &Value::Object(out), 200)
            }
            Reply::Msg(msg) => {
                self.note(&msg, ok);
                Answer::json(req, &json!({"ok": ok, "msg": msg}), 200)
            }
        }
    }

    /// The sign-in a request carries, for a route that needs to know which browser asks.
    pub fn signed(&self, req: &Req) -> Option<String> {
        signed(req, &self.access)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tailnet::NoTailnet;
    use std::sync::Mutex;

    const ME: (&str, &str) = ("Host", "127.0.0.1:7788");

    fn web() -> (tempfile::TempDir, Web) {
        let dir = tempfile::tempdir().unwrap();
        let page = dir.path().join("web");
        std::fs::create_dir_all(&page).unwrap();
        std::fs::write(page.join("index.html"), "<title>Sturnus</title>").unwrap();
        std::fs::write(page.join("login.html"), "<title>sign in</title>").unwrap();
        let access = Arc::new(Access::open(&dir.path().join("access.json")).unwrap());
        (dir, Web::new(access, Arc::new(NoTailnet), page))
    }

    fn body_of(a: &Answer) -> Value {
        serde_json::from_slice(&a.body).unwrap()
    }

    #[test]
    fn a_request_finds_its_route_by_the_order_of_the_chain() {
        let (_d, web) = web();
        let sid = web.access.login(&web.access.token(), "browser").0.unwrap();
        let cookie = format!("deck={sid}");
        let get = |path: &str| {
            web.handle(&Req::new(
                "GET",
                path,
                "127.0.0.1",
                &[ME, ("Cookie", &cookie)],
            ))
        };
        web.route(
            20,
            "GET",
            "/api/app",
            Arc::new(|a| Answer::json(a.req, &json!({"which": "app"}), 200)),
        );
        let first = web.route(
            10,
            "GET",
            "/api/app/state",
            Arc::new(|a| Answer::json(a.req, &json!({"which": "app state"}), 200)),
        );
        assert_eq!(
            body_of(&get("/api/app/state?since=1"))["which"],
            "app state"
        );
        assert_eq!(body_of(&get("/api/app/session"))["which"], "app");
        web.remove(first);
        assert_eq!(body_of(&get("/api/app/state"))["which"], "app");
        // (what is no route is one of the page's files; the page itself at its own address)
        assert_eq!(get("/").body, b"<title>Sturnus</title>");
        assert_eq!(get("/index.html").body, b"<title>Sturnus</title>");
        assert_eq!(get("/nothing.js").status, 404);
        assert_eq!(get("/../access.json").status, 404);
        // (not signed in: the sign-in page in the page's place, and the rest refused)
        let anon = |path: &str| web.handle(&Req::new("GET", path, "127.0.0.1", &[ME]));
        assert_eq!(anon("/").body, b"<title>sign in</title>");
        assert_eq!(
            (
                anon("/api/app/state").status,
                body_of(&anon("/api/app/state"))["login"].clone()
            ),
            (401, json!(true))
        );
    }

    #[test]
    fn an_action_is_the_page_s_to_ask_and_answers_a_line_or_data() {
        let (_d, web) = web();
        let noted: Arc<Mutex<Vec<(String, bool)>>> = Arc::default();
        let n = noted.clone();
        web.set_note(Arc::new(move |text, ok| {
            n.lock().unwrap().push((text.to_string(), ok))
        }));
        let post = |path: &str, body: &str, more: &[(&str, &str)]| {
            let mut h = vec![ME];
            h.extend_from_slice(more);
            let mut req = Req::new("POST", path, "127.0.0.1", &h);
            req.body = body.as_bytes().to_vec();
            web.handle(&req)
        };
        // (signing in: the token once, then a cookie)
        let wrong = post("/api/login", r#"{"token": "nope"}"#, &[("X-Deck", "1")]);
        assert_eq!(
            (wrong.status, body_of(&wrong)["msg"].clone()),
            (401, json!("令牌不对"))
        );
        let token = web.access.token();
        let ok = post(
            "/api/login",
            &format!(r#"{{"token": " {token} "}}"#),
            &[("X-Deck", "1")],
        );
        let cookie = ok
            .header("Set-Cookie")
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();
        assert!(
            ok.header("Set-Cookie")
                .unwrap()
                .ends_with("; HttpOnly; SameSite=Strict; Path=/; Max-Age=2592000")
        );
        assert_eq!(
            noted.lock().unwrap().last().unwrap(),
            &("新登录：本机".to_string(), true)
        );
        let signed: Vec<(&str, &str)> = vec![("X-Deck", "1"), ("Cookie", &cookie)];
        web.action(
            "say",
            Arc::new(|a| Ok((true, Reply::Msg(format!("said {}", a.body["text"]))))),
        );
        web.action(
            "ask",
            Arc::new(|_| {
                Ok((
                    true,
                    Reply::Data(
                        json!({"kind": "ask", "ask": "a-1"})
                            .as_object()
                            .unwrap()
                            .clone(),
                    ),
                ))
            }),
        );
        web.action("bad", Arc::new(|_| anyhow::bail!("it broke")));
        assert_eq!(
            body_of(&post("/api/say", r#"{"text": "hi"}"#, &signed)),
            json!({"ok": true, "msg": "said \"hi\""})
        );
        assert_eq!(
            body_of(&post("/api/ask", "{}", &signed)),
            json!({"ok": true, "kind": "ask", "ask": "a-1"})
        );
        assert_eq!(
            body_of(&post("/api/bad", "not json", &signed)),
            json!({"ok": false, "msg": "Exception('it broke')"})
        );
        assert_eq!(
            noted
                .lock()
                .unwrap()
                .iter()
                .map(|x| x.1)
                .collect::<Vec<_>>(),
            [true, true, false]
        );
        // (a post without the page's header is refused even when signed in)
        assert_eq!(post("/api/say", "{}", &[("Cookie", &cookie)]).status, 403);
        // (only one word after /api/; a query reaches no other action than the one let in)
        assert_eq!(post("/api/x/say", "{}", &signed).status, 404);
        assert_eq!(post("/say", "{}", &signed).status, 404);
        assert_eq!(
            post(
                "/api/login?/say",
                r#"{"id": "x", "text": "hi"}"#,
                &[("X-Deck", "1")]
            )
            .status,
            401
        );
        assert_eq!(
            post(
                "/api/login#/say",
                r#"{"id": "x", "text": "hi"}"#,
                &[("X-Deck", "1")]
            )
            .status,
            401
        );
        assert_eq!(
            post("/api/say", r#"{"text": "hi"}"#, &[("X-Deck", "1")]).status,
            401
        );
        // (a route of its own for a posted path comes before the actions)
        web.route(
            5,
            "POST",
            "/api/app/pair",
            Arc::new(|a| Answer::json(a.req, &json!({"paired": a.body["code"]}), 200)),
        );
        assert_eq!(
            body_of(&post(
                "/api/app/pair",
                r#"{"code": "ABCD"}"#,
                &[("X-Deck", "1")]
            )),
            json!({"paired": "ABCD"})
        );
        // (a route for one path exactly: a longer path that begins the same goes on down the chain; and a name no
        // action has is said to be unknown, by its name)
        web.route_exact(
            6,
            "POST",
            "/api/stt",
            Arc::new(|a| Answer::json(a.req, &json!({"heard": true}), 200)),
        );
        assert_eq!(
            body_of(&post("/api/stt?x=1", "{}", &signed)),
            json!({"heard": true})
        );
        assert_eq!(
            body_of(&post("/api/sttx", "{}", &signed)),
            json!({"ok": false, "msg": "不认识的操作 sttx"})
        );
        assert_eq!(post("/api/stt/x", "{}", &signed).status, 404);
        assert_eq!(
            web.handle(&Req::new("PUT", "/api/say", "127.0.0.1", &[ME]))
                .status,
            501
        );
    }

    #[test]
    fn the_request_s_language_holds_while_it_is_handled() {
        let (_d, web) = web();
        let ask = |lang: &[(&str, &str)]| {
            let mut h = vec![ME];
            h.extend_from_slice(lang);
            body_of(&web.handle(&Req::new("GET", "/api/state", "127.0.0.1", &h)))["msg"].clone()
        };
        assert_eq!(
            (ask(&[]), ask(&[("X-Lang", "en")])),
            (json!("要先登录"), json!("Sign in first"))
        );
    }
}
