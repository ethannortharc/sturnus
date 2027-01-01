//! The tables the plugins put their routes and actions on, and how a request finds its way through them.
//! (`Handler.do_GET`, `Handler._post`: the order of the Python's `if` chain is kept by each route's `order`.)

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use serde_json::{Map, Value, json};
use sturnus_base::{Lang, pace, tx, with_lang};

use super::answer::Answer;
use super::gate::{Came, Refused, forgets, gate, signed, who};
use super::once::Once;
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
/// Told that something of the deck was used: (its kind, its name). Names only, never what was sent (`Web::count`).
pub type Counter = Arc<dyn Fn(&str, &str) + Send + Sync>;
/// This deck's https address on the tailnet: none while it has none, '' while it has one that cannot be named now
/// (`tailnet::https_url`).
pub type Https = Arc<dyn Fn() -> Option<String> + Send + Sync>;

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
    /// What was posted lately, by the id the page gave it (`once.rs`).
    once: Once,
    /// Whoever counts what is used (`counter`), each by the id that takes it off.
    counters: RwLock<Vec<(u64, Counter)>>,
    /// This deck's https address on the tailnet, while it has one (`moved`).
    https: RwLock<Https>,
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
            once: Once::default(),
            counters: RwLock::default(),
            https: RwLock::new(Arc::new(|| None)),
            next: AtomicU64::new(1),
        }
    }

    /// Whoever knows this deck's https address on the tailnet, or that it has none, says so when asked.
    pub fn https_by(&self, says: Https) {
        *self.https.write().unwrap_or_else(|e| e.into_inner()) = says;
    }

    /// This deck's https address on the tailnet as it is now (`Https`).
    pub fn https_now(&self) -> Option<String> {
        let says = self.https.read().unwrap_or_else(|e| e.into_inner()).clone();
        says()
    }

    /// What the person's own device is answered that came over the tailnet by plain http while there is an https
    /// address: a page is sent on to it, and anything else told where it is. Nothing of the deck goes out in the plain,
    /// a sign-in is not taken there either. (WireGuard has it sealed between the two machines, and on each of them it
    /// could be read off Tailscale's own interface.) Not kept by the browser: without https the plain one is back.
    fn moved(&self, req: &Req) -> Option<Answer> {
        if ["127.0.0.1", "::1"].contains(&req.peer.as_str()) {
            return None;
        }
        let https = self.https_now()?;
        // (anyone else is turned away here, and learns no address. Not left to `gate` after this: it asks anew who it is,
        // and a moment later the tailnet may know what it did not now, which would let this one in, in the plain)
        if who(req, self.tailnet.as_ref()).is_none() {
            return Some(Refused::Forbidden.answer(req, &self.web));
        }
        if req.method == "GET" && !req.bare().starts_with("/api/") && !https.is_empty() {
            // (its path is the browser's own words: one that begins with two slashes would name another host)
            let to = format!("{https}/{}", req.path.trim_start_matches('/'));
            return Some(Answer::empty(307).also("Location", &to).unkept());
        }
        let msg = if https.is_empty() {
            tx(
                "明文地址已停用，https 地址暂时查不到（Tailscale 没有回应）",
                "The plain address is off, and the https one is not known now (Tailscale does not answer)",
            )
            .to_string()
        } else {
            tx("明文地址已停用，请改用 ", "The plain address is off: use ").to_string() + &https
        };
        // (not 401: a page still open here would load itself anew at once, and what is typed in it be gone, as it is kept by
        // address. `app.js` says it, and goes on by itself once nothing is unsent)
        Some(Answer::json(
            req,
            &json!({"ok": false, "msg": msg, "https": https}),
            421,
        ))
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

    /// A counter of what is used: told (kind, name) of what `count` is told, from now on. The tables tell it of each
    /// action on them that the page makes (`action`, and `action/do` with the body's `do` when that is a word of a
    /// name's shape, else `action/other`) and each posted route (by the word after `/api/` of the route as it was put
    /// on the tables), by name alone: nothing else of a body. Most actions never read `do`, so the word is the
    /// caller's: a counter keeps `action/do` only when the pair is on a fixed table of its own (the usage plugin's:
    /// every `do` the page sends to each action, and what each built-in plugin declares its action takes). What comes
    /// back takes it off (`remove`).
    pub fn counter(&self, c: Counter) -> u64 {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        self.counters
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .push((id, c));
        id
    }

    /// KIND NAME was used: whoever counts is told (nothing, when nobody does). NAME is a name of the deck's own
    /// things, never anything a person or an agent wrote.
    pub fn count(&self, kind: &str, name: &str) {
        let counters: Vec<Counter> = self
            .counters
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|(_, c)| c.clone())
            .collect();
        for c in counters {
            c(kind, name);
        }
    }

    fn counting(&self) -> bool {
        !self
            .counters
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .is_empty()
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
        self.counters
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|(i, _)| *i != id);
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

    /// The route for PATH, with the path or prefix it was put on the tables with.
    fn find_put(&self, method: &str, path: &str) -> Option<(Route, String)> {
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
            .map(|e| (e.route.clone(), e.prefix.clone()))
    }

    /// One request answered: let in or turned away, then handed to its route or action. The request's language (the
    /// page sends it) holds while it is handled.
    pub fn handle(&self, req: &Req) -> Answer {
        let lang = if req.header("X-Lang") == Some("en") {
            Lang::En
        } else {
            Lang::Zh
        };
        let _at = pace::on("requests");
        with_lang(Some(lang), || {
            match (self.moved(req), req.method.as_str()) {
                (Some(moved), _) => moved,
                (None, "GET") => self.get(req),
                (None, "POST") => self.post(req),
                _ => Answer::empty(501),
            }
        })
    }

    fn let_in(&self, req: &Req) -> Result<Came, Answer> {
        let job = self
            .agent_job
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        gate(req, &self.access, self.tailnet.as_ref(), &|tok| job(tok)).map_err(|no: Refused| {
            match no {
                // (the sign-in page, to a browser that was taken out or was here for one time: with it, forget. Its
                // script does it too: over plain http a browser does not follow the header)
                Refused::LoginPage if forgets(req, &self.access) => {
                    Answer::page_told(req, &self.web, "login.html", &[("forget", "1")]).forgetting()
                }
                // (and what such a browser asks for from a page that is still open)
                _ if forgets(req, &self.access) => no.answer(req, &self.web).forgetting(),
                _ => no.answer(req, &self.web),
            }
        })
    }

    fn get(&self, req: &Req) -> Answer {
        let came = match self.let_in(req) {
            Ok(came) => came,
            Err(answer) => return answer,
        };
        let body = Value::Null;
        if let Some((route, put)) = self.find_put("GET", &req.path) {
            let _at = pace::on(format!("GET {put}"));
            let answer = route(&Asked {
                req,
                came: &came,
                body: &body,
            });
            if answer.takeover.is_some() {
                return answer.watched(self.standing(req));
            }
            // (which run of the service answers: the ids of what the page posts are of it. And as whom the browser is
            // signed in: a page that is still open from another sign-in of the same browser is to be loaded anew)
            if put == "/api/state" {
                let sid = self.signed(req);
                let who = sid.as_deref().map(Access::key);
                let answer = answer
                    .also("X-Run", self.once.run())
                    .also("X-In", who.as_deref().map_or("", Access::mark));
                // (gone over to "this time only" in another of its tabs: a page that did not hear of it is to know)
                return if sid.is_some_and(|sid| self.access.brief(&sid)) {
                    answer.also("X-Brief", "1")
                } else {
                    answer
                };
            }
            // (what never changes and is nobody's own, a newsletter's picture, is kept where the person is at home)
            let keeps = || {
                let said = answer.header("Cache-Control").unwrap_or("");
                said.contains("immutable")
                    && !self.signed(req).is_some_and(|s| self.access.brief(&s))
            };
            return if !put.starts_with("/api/") || keeps() {
                answer
            } else {
                answer.unkept()
            };
        }
        // (anything else is one of the page's files; the page itself for its own address)
        let bare = req.bare();
        let name = if bare == "/" {
            "index.html"
        } else {
            bare.trim_start_matches('/')
        };
        if name == "index.html"
            && let Some(sid) = self.signed(req).filter(|sid| self.access.brief(sid))
        {
            // (left by its address, `/?leave=` and the mark of its sign-in, `X-In`: a page nobody was at goes there, so that
            // it is out as soon as the deck hears of it, by a reload too, and nothing more is shown until then. Its cookie
            // goes with it, whether or not the disk could be written)
            let key = Access::key(&sid);
            if let Some((_, its)) = req.path.split_once("?leave")
                && its.strip_prefix('=') == Some(Access::mark(&key))
            {
                self.access.drop_key(&key);
                return Answer::page_told(req, &self.web, "login.html", &[("forget", "1")])
                    .also("Set-Cookie", &cookie_gone(came.https))
                    .forgetting();
            }
            // (that it is gone with the browser's last window, as the page says, is the cookie's to do. One made so since
            // it signed in has a cookie for thirty days until it is given this one, and the answer that did may not have
            // got there)
            return Answer::page_told(
                req,
                &self.web,
                "index.html",
                &[("brief", "1"), ("as", Access::mark(&key))],
            )
            .also("Set-Cookie", &cookie_brief(&sid, came.https));
        }
        Answer::file(req, &self.web, name)
    }

    /// Whether what let REQ in still holds, asked again later: a browser's sign-in, or a phone's key.
    fn standing(&self, req: &Req) -> impl Fn() -> bool + Send + 'static {
        let access = self.access.clone();
        let sid = self.signed(req);
        let key = req
            .header("Authorization")
            .and_then(|a| a.strip_prefix("Bearer "))
            .map(|k| k.trim().to_string());
        move || match (&sid, &key) {
            (Some(sid), _) => access.holds(sid),
            (None, Some(key)) => access.device(key).is_some(),
            (None, None) => false,
        }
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
        // (a line that was cut: the page sends the same again under the same id, and it is done once)
        match req.header("X-Once") {
            Some(id) => {
                let of = self.signed(req).unwrap_or_default();
                let of = format!("{} {}", Access::key(&of), req.action_path());
                let again = req.header("X-Again");
                self.once
                    .by_id(req, &of, id, again, || self.posted(req, &came))
            }
            None => self.posted(req, &came),
        }
    }

    fn posted(&self, req: &Req, came: &Came) -> Answer {
        // (everything below goes by the path without its query: the gate let it in by that path, and a query such
        // as "/api/login?/say" must not reach another action than the one let in)
        let bare = req.action_path();
        let body: Value = serde_json::from_slice(&req.body)
            .ok()
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}));
        let asked = Asked {
            req,
            came,
            body: &body,
        };
        if let Some((route, put)) = self.find_put("POST", bare) {
            if self.counting() {
                self.count("action", &posted_name(&put));
            }
            let _at = pace::on(format!("POST {put}"));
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
            // (for this time only: the browser is somebody else's, and is to keep nothing. Not said: by what was typed)
            let brief = body.get("brief").and_then(Value::as_bool);
            let (sid, msg) = self.access.sign_in(&token, &came.via, brief);
            let Some(sid) = sid else {
                return Answer::json(req, &json!({"ok": false, "msg": msg}), 401);
            };
            let brief = self.access.brief(&sid);
            // (`via` is how the request came, and a name the gate compares: only its wording here is English)
            let via_en = if came.via == "本机" {
                "this machine".to_string()
            } else {
                came.via.replace('（', " (").replace('）', ")")
            };
            let (zh, en) = (
                format!("新登录：{}", came.via),
                format!("New sign-in: {via_en}"),
            );
            self.note(sturnus_base::tx(&zh, &en), true);
            if brief {
                // (gone with the browser's last window; the deck ends it by itself too: `Access::over`. What the
                // browser had kept from before goes now)
                let cookie = cookie_brief(&sid, came.https);
                let out = json!({"ok": true, "brief": true});
                return Answer::json_with(req, &out, 200, &[cookie], None).forgetting();
            }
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
        let at = pace::on(format!("POST /api/{what}"));
        let (ok, reply) = match action(&asked) {
            Ok(done) => done,
            // (`except Exception as e: ok, msg = False, repr(e)`, 8528)
            Err(e) => (false, Reply::Msg(crate::util::repr_of(&e))),
        };
        drop(at);
        // (an action on the tables, by its name and the word its body says to do: whoever counts keeps the word only
        // when it is on a table of its own)
        if self.counting() {
            self.count("action", &action_name(what, &body));
        }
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

/// The cookie of a sign-in for this time only: gone with the browser's last window. (Plain http on the tailnet is
/// WireGuard's; a Secure cookie needs https.)
pub fn cookie_brief(sid: &str, https: bool) -> String {
    let secure = if https { "; Secure" } else { "" };
    format!("deck={sid}; HttpOnly; SameSite=Strict; Path=/{secure}")
}

/// What takes the cookie of a sign-in out of the browser.
pub fn cookie_gone(https: bool) -> String {
    let secure = if https { "; Secure" } else { "" };
    format!("deck=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0{secure}")
}

/// Whether S may be a counted name's word: lower-case letters, digits and `_`, 1 to 40 of them.
pub fn a_counted_word(s: &str) -> bool {
    (1..=40).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// An action as it is told to a counter: its name, and `/` and the body's `do` when it has one (`other` for a `do`
/// that is no such word). Nothing else of the body. The word is the caller's (an action that never reads `do` answers
/// whatever it says): a counter keeps it only when the pair is on a fixed table of its own (`Web::counter`).
fn action_name(what: &str, body: &Value) -> String {
    let what = if a_counted_word(what) { what } else { "other" };
    match body.get("do") {
        None | Some(Value::Null) => what.to_string(),
        Some(Value::String(d)) if a_counted_word(d) => format!("{what}/{d}"),
        Some(_) => format!("{what}/other"),
    }
}

/// A posted route as it is counted: the word after `/api/` of the path or prefix it was put on the tables with (`other`
/// for anything else).
fn posted_name(bare: &str) -> String {
    let word = bare
        .strip_prefix("/api/")
        .map(|r| r.split('/').next().unwrap_or(""))
        .unwrap_or("");
    if a_counted_word(word) {
        word.to_string()
    } else {
        "other".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tailnet::NoTailnet;
    use std::sync::Mutex;

    const ME: (&str, &str) = ("Host", "127.0.0.1:7788");

    /// A tailnet of one owner: the phone at `.9` is theirs, the box at `.8` another's that was shared in.
    struct Net;

    impl Tailnet for Net {
        fn this(&self) -> (Option<String>, Option<String>) {
            (
                Some("box.example-net.ts.net".into()),
                Some("me@example.invalid".into()),
            )
        }
        fn ips(&self) -> Vec<String> {
            vec!["100.64.0.7".into()]
        }
        fn login(&self, ip: &str) -> Option<(Option<String>, Option<String>)> {
            match ip {
                "100.64.0.9" | "fd7a:115c:a1e0::9" => {
                    Some((Some("me@example.invalid".into()), Some("phone".into())))
                }
                "100.64.0.8" => Some((Some("other@example.invalid".into()), Some("theirs".into()))),
                _ => None,
            }
        }
    }

    /// With an https address, the plain one on the tailnet leads there and gives nothing else: no page, no answer of the
    /// deck's, no sign-in, whatever the request carries. This machine itself, what `tailscale serve` hands on and a
    /// deck with no https go on as before, and a device that is not the owner's learns no address.
    #[test]
    fn the_plain_address_only_leads_to_the_https_one() {
        const SAFE: &str = "https://box.example-net.ts.net:7443";
        let (_dir, mut web) = web();
        web.tailnet = Arc::new(Net);
        web.route_exact(
            1,
            "GET",
            "/api/state",
            Arc::new(|a| Answer::json(a.req, &json!({"ok": 1}), 200)),
        );
        let sid = web.access.login(&web.access.token(), "browser").0.unwrap();
        let cookie = format!("deck={sid}");
        let ask = |web: &Web, method: &str, path: &str, peer: &str, host: &str| {
            web.handle(&Req::new(
                method,
                path,
                peer,
                &[("Host", host), ("Cookie", &cookie), ("X-Deck", "1")],
            ))
        };
        let (phone, plain) = ("100.64.0.9", "100.64.0.7:7788");
        // (no https: the plain address is the way in)
        assert_eq!(ask(&web, "GET", "/", phone, plain).status, 200);
        assert_eq!(ask(&web, "GET", "/api/state", phone, plain).status, 200);
        web.https_by(Arc::new(|| Some(SAFE.into())));
        for (path, to) in [
            ("/", "/"),
            ("/?s=claude-1&tab=a%20b", "/?s=claude-1&tab=a%20b"),
            ("/style.css", "/style.css"),
            // (never another host's)
            ("//elsewhere.example/x", "/elsewhere.example/x"),
        ] {
            for host in [plain, "box:7788", "box.example-net.ts.net:7788"] {
                let a = ask(&web, "GET", path, phone, host);
                assert_eq!(
                    (a.status, a.header("Location")),
                    (307, Some(format!("{SAFE}{to}").as_str()))
                );
                assert!(a.body.is_empty() && a.header("Cache-Control") == Some("no-store"));
            }
        }
        for (method, path) in [
            ("GET", "/api/state"),
            ("POST", "/api/login"),
            ("POST", "/api/act"),
            ("HEAD", "/"),
        ] {
            let a = ask(&web, method, path, phone, plain);
            let said: Value = serde_json::from_slice(&a.body).unwrap();
            assert_eq!(
                (a.status, &said["ok"], &said["https"]),
                (421, &json!(false), &json!(SAFE)),
                "{path}"
            );
            assert!(
                said["msg"].as_str().unwrap().contains(SAFE) && a.header("Set-Cookie").is_none()
            );
        }
        // (a socket, a phone's key, what only `tailscale serve` says, the machine's other kind of address: no way past it)
        let taken = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let seen = taken.clone();
        web.route(
            1,
            "GET",
            "/api/term",
            Arc::new(move |a| {
                seen.fetch_add(1, Ordering::SeqCst);
                Answer::json(a.req, &json!({}), 200)
            }),
        );
        let key = web
            .access
            .pair(&web.access.pair_code().unwrap(), "phone", "tailnet")
            .0
            .unwrap();
        let bearer = format!("Bearer {key}");
        let more: [&[(&str, &str)]; 4] = [
            &[
                ("Upgrade", "websocket"),
                ("Connection", "Upgrade"),
                ("Origin", "http://box:7788"),
            ],
            &[("Authorization", &bearer)],
            &[
                ("X-Forwarded-Proto", "https"),
                ("X-Forwarded-For", "127.0.0.1"),
                ("Tailscale-User-Login", "me@example.invalid"),
            ],
            &[],
        ];
        for peer in [phone, "fd7a:115c:a1e0::9"] {
            for extra in more {
                let said = [&[("Host", "box:7788"), ("Cookie", cookie.as_str())], extra].concat();
                for method in ["GET", "POST", "OPTIONS"] {
                    let a = web.handle(&Req::new(method, "/api/term?s=1", peer, &said));
                    assert!(
                        a.status == 421 && a.takeover.is_none(),
                        "{peer} {method} {extra:?}"
                    );
                }
            }
        }
        assert_eq!(taken.load(Ordering::SeqCst), 0);
        // (its name not to be had for the moment: not open in the plain for that while)
        web.https_by(Arc::new(|| Some(String::new())));
        let a = ask(&web, "GET", "/", phone, plain);
        assert!(a.status == 421 && a.header("Location").is_none());
        web.https_by(Arc::new(|| Some(SAFE.into())));
        // (another's device, or a name that is not this machine's: turned away as ever, and told no address)
        for (peer, host) in [
            ("100.64.0.8", plain),
            ("100.64.0.6", plain),
            (phone, "rebound.example:7788"),
        ] {
            let a = ask(&web, "GET", "/", peer, host);
            assert_eq!(a.status, 403);
            assert!(
                a.header("Location").is_none()
                    && !String::from_utf8_lossy(&a.body).contains("7443")
            );
        }
        // (whose it is not known at the first asking, and known at the next: turned away, not let in past this)
        struct Late(std::sync::atomic::AtomicUsize);
        impl Tailnet for Late {
            fn this(&self) -> (Option<String>, Option<String>) {
                Net.this()
            }
            fn ips(&self) -> Vec<String> {
                Net.ips()
            }
            fn login(&self, ip: &str) -> Option<(Option<String>, Option<String>)> {
                (self.0.fetch_add(1, Ordering::SeqCst) > 0)
                    .then(|| Net.login(ip))
                    .flatten()
            }
        }
        let was = web.tailnet.clone();
        for (method, path) in [("GET", "/api/state"), ("GET", "/"), ("POST", "/api/login")] {
            web.tailnet = Arc::new(Late(Default::default()));
            let a = ask(&web, method, path, phone, plain);
            assert!(
                a.status == 403 && a.header("Set-Cookie").is_none(),
                "{method} {path}"
            );
        }
        web.tailnet = was;
        // (this machine itself, and what came by https)
        assert_eq!(
            ask(&web, "GET", "/api/state", "127.0.0.1", ME.1).status,
            200
        );
        let served = [
            ("Host", "box.example-net.ts.net:7443"),
            ("X-Forwarded-For", phone),
            ("X-Forwarded-Proto", "https"),
            ("Tailscale-User-Login", "me@example.invalid"),
            ("Cookie", cookie.as_str()),
        ];
        assert_eq!(
            web.handle(&Req::new("GET", "/api/state", "127.0.0.1", &served))
                .status,
            200
        );
    }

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

    /// A posted request of a browser, with more headers.
    fn posting(path: &str, cookie: &str, more: &[(&str, &str)], body: Value) -> Req {
        let mut h = vec![ME, ("X-Deck", "1"), ("Cookie", cookie)];
        h.extend_from_slice(more);
        let mut req = Req::new("POST", path, "127.0.0.1", &h);
        req.body = body.to_string().into_bytes();
        req
    }

    #[test]
    fn a_browser_here_for_one_time_is_told_to_keep_nothing() {
        const FORGET: Option<&str> = Some("\"cache\", \"storage\"");
        let (dir, web) = web();
        std::fs::write(
            dir.path().join("web/index.html"),
            include_str!("../../../../web/index.html"),
        )
        .unwrap();
        let sign_in = |body: Value| {
            let a = web.handle(&posting("/api/login", "", &[], body));
            assert_eq!(body_of(&a)["ok"], json!(true));
            let cookie = a.header("Set-Cookie").unwrap().to_string();
            let forget = a.header("Clear-Site-Data").map(str::to_string);
            (cookie, forget)
        };
        let page = |cookie: &str| {
            let sent = cookie.split(';').next().unwrap();
            let h = [ME, ("Cookie", sent), ("If-None-Match", "\"x\"")];
            web.handle(&Req::new("GET", "/", "127.0.0.1", &h))
        };
        let token = web.access.token();
        let (usual, forget) = sign_in(json!({"token": token}));
        assert!(usual.contains("; Max-Age=2592000") && forget.is_none());
        let (once, forget) = sign_in(json!({"token": token, "brief": true}));
        assert!(
            once.ends_with("; HttpOnly; SameSite=Strict; Path=/") && forget.as_deref() == FORGET
        );
        // (the page knows it before any of its scripts runs, and is not kept)
        let has = |a: &Answer| String::from_utf8_lossy(&a.body).contains("<html data-brief=\"1\" ");
        let a = page(&once);
        assert!(
            has(&a) && a.header("Cache-Control") == Some("no-store") && a.header("ETag").is_none()
        );
        let a = page(&usual);
        assert!(!has(&a) && a.header("Cache-Control") == Some("no-cache"));
        // (taken out by another browser: the sign-in page comes with the word to forget; a stranger's does not)
        let sid = once
            .strip_prefix("deck=")
            .unwrap()
            .split(';')
            .next()
            .unwrap();
        web.access.drop_key(&Access::key(sid));
        let a = page(&once);
        assert!(a.body == b"<title>sign in</title>" && a.header("Clear-Site-Data") == FORGET);
        assert_eq!(page("deck=other").header("Clear-Site-Data"), None);
        // (and so does the answer to a page that is still open there)
        let state = |cookie: &str| {
            let sent = cookie.split(';').next().unwrap();
            let h = [ME, ("Cookie", sent)];
            web.handle(&Req::new("GET", "/api/state", "127.0.0.1", &h))
        };
        let a = state(&once);
        assert!(a.status == 401 && a.header("Clear-Site-Data") == FORGET);
        assert_eq!(state("deck=other").header("Clear-Site-Data"), None);
        // (a code is for a computer that is not the person's: for this time only, unless it is said to be for longer;
        // the token is for longer)
        let coded = |body: Value| {
            let mut body = body;
            let code = web.access.once_code().unwrap();
            body["token"] = json!(format!("{}\u{2013}{}", &code[..4], &code[4..]));
            sign_in(body).0.contains("Max-Age")
        };
        assert_eq!(
            [
                coded(json!({})),
                coded(json!({"brief": true})),
                coded(json!({"brief": false}))
            ],
            [false, false, true]
        );
        // (left by its address: out at once, and told to forget. An ordinary sign-in is not left so)
        let key = |cookie: &str| Access::key(&cookie.split(';').next().unwrap()["deck=".len()..]);
        let leave_as = |cookie: &str, its: &str| {
            let sent = cookie.split(';').next().unwrap();
            let h = [ME, ("Cookie", sent)];
            web.handle(&Req::new("GET", &format!("/?leave={its}"), "127.0.0.1", &h))
        };
        let leave = |cookie: &str| leave_as(cookie, &key(cookie)[..12]);
        let (once, _) = sign_in(json!({"token": token, "brief": true}));
        let a = leave(&once);
        assert!(a.header("Set-Cookie").unwrap().contains("Max-Age=0"));
        assert!(a.body == b"<title>sign in</title>" && a.header("Clear-Site-Data") == FORGET);
        assert_eq!(state(&once).status, 401);
        assert!(leave(&usual).header("Clear-Site-Data").is_none());
        // (a page of an earlier sign-in of this browser ends its own, and not the one that came after it)
        let (later, _) = sign_in(json!({"token": token, "brief": true}));
        let a = leave_as(&later, &key(&once)[..12]);
        assert!(
            a.header("Clear-Site-Data").is_none()
                && web.access.holds(later[5..].split(';').next().unwrap())
        );
        // (nor does one that does not say which it is of; and the page has its own mark from the start)
        let a = leave_as(&later, "");
        assert!(a.header("Clear-Site-Data").is_none());
        let page = String::from_utf8(a.body).unwrap();
        assert!(
            page.contains(&format!("data-as=\"{}\"", &key(&later)[..12])),
            "{page}"
        );
        // (each sign-in has a mark of its own, by which a page from another one is known)
        web.route(
            1,
            "GET",
            "/api/state",
            Arc::new(|a| Answer::json(a.req, &json!({}), 200)),
        );
        let (again, _) = sign_in(json!({"token": token}));
        let mark = |cookie: &str| state(cookie).header("X-In").unwrap().to_string();
        assert!(mark(&usual).len() == 12 && mark(&usual) == mark(&usual));
        assert_ne!(mark(&usual), mark(&again));
        // (gone over to "this time only", the mark is the same: a page of it that did not hear of that is told here)
        let brief = |cookie: &str| state(cookie).header("X-Brief").is_some();
        assert!(!brief(&usual));
        let sid = usual.split_once("deck=").unwrap().1;
        let sid = sid.split(';').next().unwrap();
        assert!(web.access.make_brief(&Access::key(sid)));
        assert!(brief(&usual) && !brief(&again));
        // (and its page has the cookie that goes with the last window, whatever became of the answer that gave it first)
        let gives = |cookie: &str| {
            let h = [ME, ("Cookie", cookie.split(';').next().unwrap())];
            let a = web.handle(&Req::new("GET", "/", "127.0.0.1", &h));
            a.header("Set-Cookie").map(str::to_string)
        };
        let it = format!("deck={sid}; HttpOnly; SameSite=Strict; Path=/");
        assert_eq!(gives(&usual).as_deref(), Some(it.as_str()));
        assert_eq!(gives(&again), None);
    }

    #[test]
    fn what_is_the_person_s_is_left_out_of_the_browser_s_disk() {
        let (_d, web) = web();
        let sid = web.access.login(&web.access.token(), "browser").0.unwrap();
        for (path, said) in [
            ("/api/a", "private, max-age=9"),
            ("/api/b", "no-cache"),
            ("/c", "private"),
            ("/api/d", "private, max-age=9, immutable"),
        ] {
            let route: Route = Arc::new(move |a| {
                let mut out = Answer::empty(200).also("Cache-Control", said);
                out.body = a.req.path.clone().into_bytes();
                out
            });
            web.route(1, "GET", path, route);
        }
        let by = |sid: &str, path: &str| {
            let cookie = format!("deck={sid}");
            let h = [ME, ("Cookie", cookie.as_str())];
            let a = web.handle(&Req::new("GET", path, "127.0.0.1", &h));
            let all: Vec<String> = a
                .headers
                .iter()
                .filter(|(k, _)| k == "Cache-Control")
                .map(|(_, v)| v.clone())
                .collect();
            all
        };
        let get = |path: &str| by(&sid, path);
        assert_eq!(get("/api/a"), ["no-store"]);
        // (one of the program's own files, asked about each time)
        assert_eq!(get("/api/b"), ["no-cache"]);
        assert_eq!(get("/c"), ["private"]);
        // (nobody's own, as a newsletter's picture: kept, but not on somebody else's computer)
        assert_eq!(get("/api/d"), ["private, max-age=9, immutable"]);
        let token = web.access.token();
        let once = web.access.sign_in(&token, "browser", Some(true)).0.unwrap();
        assert_eq!(by(&once, "/api/d"), ["no-store"]);
    }

    #[test]
    fn what_is_sent_again_under_its_id_is_done_once() {
        let (_d, web) = web();
        let sid = web.access.login(&web.access.token(), "browser").0.unwrap();
        let cookie = format!("deck={sid}");
        let done = Arc::new(AtomicU64::new(0));
        let n = done.clone();
        web.action(
            "say",
            Arc::new(move |_| {
                std::thread::sleep(std::time::Duration::from_millis(150));
                let n = n.fetch_add(1, Ordering::SeqCst) + 1;
                Ok((true, Reply::Msg(format!("done {n}"))))
            }),
        );
        web.route(
            1,
            "GET",
            "/api/state",
            Arc::new(|a| Answer::json(a.req, &json!({}), 200)),
        );
        let h = [ME, ("Cookie", cookie.as_str())];
        let state = web.handle(&Req::new("GET", "/api/state", "127.0.0.1", &h));
        let run = state.header("X-Run").unwrap().to_string();
        let say = |id: &str, again: bool| {
            let mut more = vec![("X-Once", id)];
            if again {
                more.push(("X-Again", "1"));
            }
            body_of(&web.handle(&posting("/api/say", &cookie, &more, json!({}))))
        };
        // (the second comes while the first is at it: it waits, and has the same answer; so has one after both)
        let id = format!("{run}.{}", "a".repeat(32));
        let both = std::thread::scope(|s| {
            let first = s.spawn(|| say(&id, false));
            std::thread::sleep(std::time::Duration::from_millis(50));
            (say(&id, true), first.join().unwrap())
        });
        assert_eq!(both.0, json!({"ok": true, "msg": "done 1"}));
        assert_eq!(both.1, both.0);
        assert_eq!(say(&id, true), both.0);
        // (one that never came is done when it is sent again; another action under the same id is another)
        assert_eq!(
            say(&format!("{run}.{}", "b".repeat(32)), true)["msg"],
            "done 2"
        );
        // (of another run of the service: sent the first time it is done, sent again nobody knows)
        let other = format!("another-run.{}", "c".repeat(32));
        assert_eq!(say(&other, true)["unsure"], json!(true));
        assert_eq!(done.load(Ordering::SeqCst), 2);
        assert_eq!(say(&other, false)["msg"], "done 3");
        assert_eq!(say(&other, true)["msg"], "done 3");
        // (the page did something else since: what was done gets its answer; what never came is not done, nor when it
        // comes after all)
        let of = |id: &str, more: &[(&str, &str)], body: Value| {
            let more: Vec<_> = [("X-Once", id)].iter().chain(more).copied().collect();
            body_of(&web.handle(&posting("/api/say", &cookie, &more, body)))
        };
        let look = [("X-Again", "look")];
        assert_eq!(of(&id, &look, json!({})), both.0);
        let late = format!("{run}.{}", "d".repeat(32));
        assert_eq!(of(&late, &look, json!({}))["left"], json!(true));
        assert_eq!(of(&late, &[], json!({}))["left"], json!(true));
        // (other words under the id of these, or the same to another address: neither said nor told that they were)
        assert_eq!(of(&id, &[], json!({"text": "zq"}))["left"], json!(true));
        let elsewhere = web.handle(&posting(
            "/api/say?to=zq",
            &cookie,
            &[("X-Once", &id)],
            json!({}),
        ));
        assert_eq!(body_of(&elsewhere)["left"], json!(true));
        assert_eq!(done.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn what_was_done_and_cannot_be_told_again_is_not_done_again() {
        let (_d, web) = web();
        let sid = web.access.login(&web.access.token(), "browser").0.unwrap();
        let cookie = format!("deck={sid}");
        let done = Arc::new(AtomicU64::new(0));
        let n = done.clone();
        web.action(
            "say",
            Arc::new(move |a| {
                n.fetch_add(1, Ordering::SeqCst);
                if a.body["fail"] == json!(true) {
                    std::thread::sleep(std::time::Duration::from_millis(150));
                    panic!("made up");
                }
                let long = a.body["long"].as_u64().unwrap_or(0) as usize;
                Ok((true, Reply::Msg("z".repeat(long << 20))))
            }),
        );
        web.route(
            1,
            "GET",
            "/api/state",
            Arc::new(|a| Answer::json(a.req, &json!({}), 200)),
        );
        let h = [ME, ("Cookie", cookie.as_str())];
        let state = web.handle(&Req::new("GET", "/api/state", "127.0.0.1", &h));
        let run = state.header("X-Run").unwrap().to_string();
        let say = |c: &str, again: bool, body: &Value| {
            let id = format!("{run}.{}", c.repeat(32));
            let mut more = vec![("X-Once", id.as_str())];
            if again {
                more.push(("X-Again", "1"));
            }
            body_of(&web.handle(&posting("/api/say", &cookie, &more, body.clone())))
        };
        // (larger than all the room there is: done, and nobody can say more)
        let huge = json!({"long": 9});
        assert_eq!(say("a", false, &huge)["ok"], json!(true));
        assert_eq!(say("a", true, &huge)["unsure"], json!(true));
        // (two that have no room together: the older loses its answer, the newer keeps it)
        let large = json!({"long": 5});
        for c in ["b", "c"] {
            assert_eq!(say(c, false, &large)["ok"], json!(true));
        }
        assert_eq!(say("b", true, &large)["unsure"], json!(true));
        assert_eq!(say("c", true, &large)["ok"], json!(true));
        assert_eq!(done.load(Ordering::SeqCst), 3);
        // (one that broke off in the middle: who waits for it is told at once that nobody knows)
        let fail = json!({"fail": true});
        std::thread::scope(|s| {
            let first = s.spawn(|| {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| say("e", false, &fail)))
            });
            std::thread::sleep(std::time::Duration::from_millis(50));
            assert_eq!(say("e", true, &fail)["unsure"], json!(true));
            assert!(first.join().unwrap().is_err());
        });
        assert_eq!(done.load(Ordering::SeqCst), 4);
    }

    #[test]
    fn whoever_counts_is_told_each_action_by_its_name_and_nothing_of_its_body() {
        let (_d, web) = web();
        let sid = web.access.login(&web.access.token(), "browser").0.unwrap();
        let cookie = format!("deck={sid}");
        let post = |path: &str, body: &str, deck: bool| {
            let mut h = vec![ME, ("Cookie", cookie.as_str())];
            if deck {
                h.push(("X-Deck", "1"));
            }
            let mut req = Req::new("POST", path, "127.0.0.1", &h);
            req.body = body.as_bytes().to_vec();
            web.handle(&req)
        };
        web.action("say", Arc::new(|_| Ok((true, Reply::Msg("said".into())))));
        web.route_exact(
            10,
            "POST",
            "/api/stt",
            Arc::new(|a| Answer::json(a.req, &json!({"ok": true}), 200)),
        );
        // (nobody counts: nothing is told, and nothing breaks)
        assert_eq!(post("/api/say", "{}", true).status, 200);
        let told: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
        let t = told.clone();
        let id = web.counter(Arc::new(move |kind, name| {
            t.lock().unwrap().push((kind.into(), name.into()))
        }));
        post(
            "/api/say",
            r#"{"do": "add", "text": "<b>secret words</b>"}"#,
            true,
        );
        post("/api/say", r#"{"text": "no do"}"#, true);
        post("/api/say", r#"{"do": "<img src=x>/../etc"}"#, true);
        post("/api/say", r#"{"do": 7}"#, true);
        post("/api/say", r#"{"do": "x"}"#, false); // (refused at the gate: not counted)
        post("/api/nothing", r#"{"do": "add"}"#, true); // (no such action: not counted)
        post("/api/stt?lang=<x>", "", true);
        let got = told.lock().unwrap().clone();
        assert_eq!(
            got,
            [
                ("action", "say/add"),
                ("action", "say"),
                ("action", "say/other"),
                ("action", "say/other"),
                ("action", "stt"),
            ]
            .map(|(k, n)| (k.to_string(), n.to_string()))
        );
        assert!(!format!("{got:?}").contains("secret"));
        web.remove(id);
        post("/api/say", r#"{"do": "add"}"#, true);
        assert_eq!(told.lock().unwrap().len(), 5);
        assert!(
            a_counted_word("say_to") && !a_counted_word("") && !a_counted_word(&"a".repeat(41))
        );
        assert!(!a_counted_word("Say") && !a_counted_word("a-b") && !a_counted_word("a/b"));
    }

    /// An action is told to a counter after it answered, with the `do` its body says whatever the answer: the tables
    /// cannot tell a word the action did from one it never read (most never read `do`), so the counter keeps the pair
    /// only when it is on a table of its own (the usage plugin's `names::ACTIONS`).
    #[test]
    fn an_action_is_told_after_it_answered_with_the_do_its_body_says() {
        let (_d, web) = web();
        let sid = web.access.login(&web.access.token(), "browser").0.unwrap();
        let cookie = format!("deck={sid}");
        let post = |path: &str, body: &str| {
            let mut req = Req::new(
                "POST",
                path,
                "127.0.0.1",
                &[ME, ("Cookie", cookie.as_str()), ("X-Deck", "1")],
            );
            req.body = body.as_bytes().to_vec();
            web.handle(&req)
        };
        let told: Arc<Mutex<Vec<String>>> = Arc::default();
        let t = told.clone();
        web.counter(Arc::new(move |_, name| t.lock().unwrap().push(name.into())));
        // (the action looks at the counts as it answers: nothing is told before it has answered)
        let seen: Arc<Mutex<Vec<usize>>> = Arc::default();
        let (t, s) = (told.clone(), seen.clone());
        web.action(
            "matter",
            Arc::new(move |a| {
                s.lock().unwrap().push(t.lock().unwrap().len());
                match a.body.get("do").and_then(Value::as_str) {
                    Some("tell") => Ok((true, Reply::Msg("told".into()))),
                    Some("boom") => anyhow::bail!("it broke"),
                    _ => Ok((false, Reply::Msg("unknown".into()))),
                }
            }),
        );
        for body in [
            r#"{"do": "tell", "text": "words"}"#,
            r#"{"do": "acme_merger_with_bigco_q3"}"#,
            r#"{"do": "boom"}"#,
            r#"{"text": "no do"}"#,
        ] {
            assert_eq!(post("/api/matter", body).status, 200);
        }
        assert_eq!(
            *told.lock().unwrap(),
            [
                "matter/tell",
                "matter/acme_merger_with_bigco_q3",
                "matter/boom",
                "matter"
            ]
        );
        assert_eq!(*seen.lock().unwrap(), [0, 1, 2, 3]);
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
    fn a_sign_in_from_an_english_page_is_noted_in_english() {
        let (_d, web) = web();
        let noted: Arc<Mutex<Vec<(String, bool)>>> = Arc::default();
        let n = noted.clone();
        web.set_note(Arc::new(move |text, ok| {
            n.lock().unwrap().push((text.to_string(), ok))
        }));
        let mut req = Req::new(
            "POST",
            "/api/login",
            "127.0.0.1",
            &[ME, ("X-Deck", "1"), ("X-Lang", "en")],
        );
        req.body = format!(r#"{{"token": "{}"}}"#, web.access.token()).into_bytes();
        assert_eq!(web.handle(&req).status, 200);
        assert_eq!(
            *noted.lock().unwrap(),
            [("New sign-in: this machine".to_string(), true)]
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
