//! `pages`: pages of this machine passed on to browsers elsewhere, how a page is reached, and which may be shown in a
//! frame. (`sturnus`: of `Deck`, `is_deck` 5180, `through_keep`, `ports_taken`, `through_open`, `through_close`,
//! `origin_of`, `web_way`, `web_relay`, `is_near` (to 5378), with `throughs` and `relay_lock`; outside it,
//! `http_json`, `frame_*`, `deck_origins`, `web_ask`, `web_probe` (1517 to 1670), `serve_https`, `serve_config`,
//! `serve_ways` (7693 to 7765), `near_ip`, `near_addrs`, `way_to`, `way_key`, `relays_read`, `relays_write`,
//! `front_off`, `relays_off` (7768 to 7876), `through_loop`, `ThroughServer`, `someone_at`, `through_connect`,
//! `Through` (8563 to 8815).)
//!
//! A page a session runs on this machine's loopback (http://127.0.0.1:3000) is that only to a browser on this
//! machine: to a browser elsewhere the same address is that other device. A page of the network this machine stands in
//! may not be reachable from there at all, a plain http one is refused inside a deck opened by https, and one with a
//! certificate of its own making is refused outright. For such a browser the deck passes the page on itself: beside
//! its own port it listens on one more for each such page, on the addresses it listens on itself, and hands what comes
//! in there to the page, for the one signed in to the deck and nobody else. A port of its own, and not a path under the
//! deck's own address: a page runs scripts, and one under the deck's address could act as the person; by another port
//! it is another site to the browser. Whoever reaches the deck by plain http reaches these ports the same way. Where
//! the deck is reached by https, the browser wants https for the page too, and https here is made by `tailscale
//! serve`: it is then asked to stand in front of that one port as well. Only what is of this machine or of its network
//! is passed on, and that is looked at again at every connection: what is out on the web, a browser reaches by itself.

pub mod frame;
pub mod http;
pub mod near;
pub mod probe;
pub mod serve;
pub mod through;
mod tls;

use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Value, json};
use sturnus_base::py::{self, Ip};
use sturnus_base::{now, tx};
use sturnus_kernel::{Inject, Plugin, plugin_fn};

use crate::access::Access;
use crate::api::{self, Done, Obj};
use crate::config::Config;
use crate::tailnet::{Tailnet, by_https};
use crate::web::Reply;

pub use crate::fetch::http_json;
pub use frame::{deck_origins, frame_ok, frame_passed, frame_source_ok};
pub use near::{
    Kept, Near, Resolve, To, near_addrs, near_ip, relays_path, relays_read, relays_write,
    system_resolve, way_key,
};
pub use probe::{WEB_SECONDS, web_ask, web_probe, web_probe_in};
pub use serve::{RealServe, Serve, Served, cfg_or, relays_off, serve_https, serve_ways};
pub use through::{
    Live, Slots, THROUGH_AT_ONCE, THROUGH_IDLE, THROUGH_TIMEOUT, THROUGH_WAIT, ThroughServer,
    ThroughTo, bound_at, own_only, someone_at, through_connect,
};

/// (a dozen pages passed on at most)
pub const RELAYS_MAX: usize = 12;

/// One page passed on (an entry of `throughs`): the port it is passed on by, the page, the https port Tailscale stands
/// on for it (0: none), when it was made (as it was written) and last used, its listeners by address, and what its
/// connections share.
pub struct Passed {
    pub q: u16,
    pub to: To,
    pub front: u16,
    pub made: Value,
    pub at: Arc<AtomicU64>,
    pub servers: Vec<(String, ThroughServer)>,
    pub slots: Arc<Slots>,
    pub live: Arc<Live>,
}

impl Passed {
    fn new(q: u16, to: To, front: u16, made: Value, at: f64) -> Passed {
        let used = Arc::new(AtomicU64::new(0));
        through::put_time(&used, at);
        Passed {
            q,
            to,
            front,
            made,
            at: used,
            servers: Vec::new(),
            slots: Slots::new(THROUGH_AT_ONCE),
            live: Arc::new(Live::default()),
        }
    }

    /// When it was last used, or made (`at or made or 0`).
    fn last(&self) -> f64 {
        let at = through::get_time(&self.at);
        if at != 0.0 { at } else { py::num0(&self.made) }
    }
}

/// The time limits of the connections passed on (`Through.timeout`, `THROUGH_WAIT`, `THROUGH_IDLE`): tests give
/// shorter ones.
#[derive(Clone, Copy, Debug)]
pub struct Times {
    pub timeout: f64,
    pub wait: f64,
    pub idle: f64,
}

impl Default for Times {
    fn default() -> Self {
        Times {
            timeout: THROUGH_TIMEOUT,
            wait: THROUGH_WAIT,
            idle: THROUGH_IDLE,
        }
    }
}

type Throughs = Vec<(String, Passed)>;

/// Why a page could not be given a port to be passed on by (`through_open_in`): each is said to the person as what
/// it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NotOpen {
    /// A dozen are passed on, and the one longest unused cannot make way: Tailscale stands in front of it and could
    /// not be asked to step back.
    Full,
    /// Its port is another program's by now, and Tailscale could not be asked to step back from the old one.
    Front,
    /// None of the ports tried is free.
    Port,
    /// A port was given, and the deck could not listen on it.
    Listen,
}

impl NotOpen {
    /// (Chinese, English)
    pub fn words(self) -> (String, String) {
        match self {
            NotOpen::Full => (
                format!(
                    "没有转成：已经转着 {RELAYS_MAX} 个页面，最久没用的那个现在停不掉（问不到 Tailscale）。先停掉一个用不着的，或者过一会儿再试"
                ),
                format!(
                    "Not passed on: {RELAYS_MAX} pages are passed on already, and the one longest unused could not be stopped just now (Tailscale could not be asked). Stop one that is not needed, or try again in a moment"
                ),
            ),
            NotOpen::Front => (
                "没有转成：这个页面原来用的端口被别的程序占了，要换一个，而现在问不到 Tailscale，换不了。过一会儿再试".into(),
                "Not passed on: the port this page was passed on by is another program's now; it needs another, and Tailscale could not be asked just now. Try again in a moment".into(),
            ),
            NotOpen::Port => (
                "没有转成：给它试的端口都被别的程序占着。过一会儿再试".into(),
                "Not passed on: every port tried for it is taken by another program. Try again in a moment".into(),
            ),
            NotOpen::Listen => (
                "没有转成：Sturnus 在给它的端口上没能听起来。过一会儿再试".into(),
                "Not passed on: Sturnus could not listen on the port it gave the page. Try again in a moment".into(),
            ),
        }
    }
}

/// The part: the pages passed on (`throughs`, under `relay_lock`), and what it asks of the world.
pub struct Pages {
    cfg: Arc<Config>,
    tailnet: Arc<dyn Tailnet>,
    served: Arc<Served>,
    near: Arc<Near>,
    access: Arc<Access>,
    relays: PathBuf,
    dry: bool,
    times: Times,
    throughs: Mutex<Throughs>,
    /// (the pages whose port was another program's at the last pass, with that port: `fronts_astray_off`)
    astray: Mutex<HashSet<(String, u16)>>,
}

/// What a page passed on is, as it can be looked at from outside: its port, its front, the addresses it is listened
/// on, its last use, how many connections are under way by it.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub q: u16,
    pub front: u16,
    pub servers: Vec<String>,
    pub at: f64,
    pub live: usize,
}

impl Pages {
    /// The settings CFG; the tailnet (this machine's name and addresses); what is asked of `tailscale serve`; how names
    /// are looked up; who is signed in; where the pages passed on are kept (RELAYS); whether this is a deck to try
    /// things on (DRY). The pages kept are passed on again from the start (`Deck.__init__`).
    #[allow(clippy::too_many_arguments)] // (what the part takes of the world, each its own)
    pub fn new(
        cfg: Arc<Config>,
        tailnet: Arc<dyn Tailnet>,
        served: Arc<Served>,
        near: Arc<Near>,
        access: Arc<Access>,
        relays: PathBuf,
        dry: bool,
        times: Times,
    ) -> Pages {
        let throughs = relays_read(&relays)
            .into_iter()
            .map(|(k, v)| {
                let at = py::num0(&v.made);
                (k, Passed::new(v.q, v.to, v.front, v.made, at))
            })
            .collect();
        Pages {
            cfg,
            tailnet,
            served,
            near,
            access,
            relays,
            dry,
            times,
            throughs: Mutex::new(throughs),
            astray: Mutex::new(HashSet::new()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Throughs> {
        self.throughs.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The pages passed on now, by their key, in the order they were made.
    pub fn seen(&self) -> Vec<(String, Seen)> {
        self.lock()
            .iter()
            .map(|(k, t)| {
                let seen = Seen {
                    q: t.q,
                    front: t.front,
                    servers: t.servers.iter().map(|(ip, _)| ip.clone()).collect(),
                    at: through::get_time(&t.at),
                    live: t.live.len(),
                };
                (k.clone(), seen)
            })
            .collect()
    }

    /// A page's last use set (as a test sets `t['at']`).
    pub fn set_at(&self, key: &str, at: f64) {
        if let Some((_, t)) = self.lock().iter().find(|(k, _)| k == key) {
            through::put_time(&t.at, at);
        }
    }

    /// How names are looked up and which were found near (`_near`).
    pub fn near(&self) -> &Arc<Near> {
        &self.near
    }

    /// What Tailscale was asked and said (`_serve`).
    pub fn served(&self) -> &Arc<Served> {
        &self.served
    }

    fn cfg_all(&self) -> Value {
        self.cfg.all()
    }

    /// (`int(self.cfg.get('port') or 0)`, `int(self.cfg.get('https_port', 7443))`)
    fn deck_ports(&self) -> (i64, i64) {
        let cfg = self.cfg_all();
        let port = py::get(&cfg, "port");
        let port = if py::truthy(port) { py::int(port) } else { 0 };
        (port, py::int(&cfg_or(&cfg, "https_port", json!(7443))))
    }

    /// Whether the tailnet is used (`self.cfg.get('tailnet', True) and not DRY`).
    fn tailnet_on(&self) -> bool {
        py::truthy(&cfg_or(&self.cfg_all(), "tailnet", json!(true))) && !self.dry
    }

    /// (`_tailnet.get('name')`, as `rstrip('.').lower()` has it)
    fn tailnet_name(&self) -> String {
        py::lower(
            self.tailnet
                .this()
                .0
                .unwrap_or_default()
                .trim_end_matches('.'),
        )
    }

    /// The pages passed on are listened for from the start, and on a tailnet address as soon as there is one
    /// (`through_loop`, every 30 seconds): one pass. The tailnet is asked again first, at most as often as it is
    /// anywhere. And nothing of Tailscale's is left leading to a port that is another program's by now
    /// (`fronts_astray_off`).
    pub fn through_loop_step(&self) {
        if self.tailnet_on() {
            let _ = self.tailnet.this();
        }
        self.through_keep();
        self.fronts_astray_off();
    }

    /// What Tailscale stands on in front of a page leads to this machine's own address at the port the page is
    /// passed on by. Where that port is another program's by now, it would lead the tailnet to that program, past
    /// the deck's sign-in: it is taken away. The page stays kept on its port (it is moved only when it is asked
    /// for, `through_open_in`) and gets a front again then, where it is asked for by https. Only a port seen to be
    /// another's at two passes running counts: one the deck itself let go a moment ago (this part loaded anew: a
    /// listener takes half a second to close) is not another program's. Tailscale is asked outside the pages'
    /// lock, as it may take its time; at the first it cannot be asked for, the rest wait for the next pass. A deck
    /// to try things on asks nothing of Tailscale.
    pub fn fronts_astray_off(&self) {
        if self.dry {
            return;
        }
        let astray: Vec<(String, u16, u16)> = {
            let g = self.lock();
            g.iter()
                .filter(|(_, t)| {
                    t.front != 0
                        && !t.servers.iter().any(|(ip, _)| ip == "127.0.0.1")
                        && (bound_at("127.0.0.1", t.q) || someone_at("127.0.0.1", t.q))
                })
                .map(|(k, t)| (k.clone(), t.q, t.front))
                .collect()
        };
        let twice: Vec<(String, u16, u16)> = {
            let mut seen = self.astray.lock().unwrap_or_else(|e| e.into_inner());
            let twice = astray
                .iter()
                .filter(|(k, q, _)| seen.contains(&(k.clone(), *q)))
                .cloned()
                .collect();
            *seen = astray.iter().map(|(k, q, _)| (k.clone(), *q)).collect();
            twice
        };
        for (key, q, front) in twice {
            // (`front_off` looks first whether it still leads to that port: one that leads elsewhere by now is left)
            if !self.served.front_off(q, front) {
                break;
            }
            let mut g = self.lock();
            // (the page as it was looked at: one moved or stopped meanwhile has had its own taken care of)
            if let Some(i) = g
                .iter()
                .position(|(k, t)| *k == key && t.q == q && t.front == front)
            {
                g[i].1.front = 0;
                let _ = self.write(&g);
            }
        }
    }

    /// Every listener closed (the part unloads): the pages stay kept, and are passed on again when it loads.
    pub fn close_all(&self) {
        for (_, t) in self.lock().iter_mut() {
            for (_, srv) in t.servers.drain(..) {
                srv.close();
            }
            t.live.shut_all();
        }
    }

    /// Every page that is passed on is listened for, on this machine's own address and on each of its tailnet
    /// addresses: what is not yet, is now (the tailnet comes up after the deck; an address is taken a moment). A deck
    /// to try things on listens on this machine's own address only.
    pub fn through_keep(&self) {
        let mut g = self.lock();
        self.through_keep_in(&mut g);
    }

    /// The addresses a page passed on is listened for on: this machine's own, and each of its tailnet ones. Not those
    /// where the deck itself is reached by https: such a page then comes by https too, from Tailscale to this machine's
    /// own address, and nothing is to be had in the plain.
    pub fn listen_ips(&self) -> Vec<String> {
        let mut ips = vec!["127.0.0.1".to_string()];
        if self.tailnet_on() && !by_https(&self.cfg_all()) {
            ips.extend(self.tailnet.ips().into_iter().filter(|ip| ip.contains('.')));
        }
        ips
    }

    /// `through_keep`, the pages under its hand. What it gives back: the pages whose port another program has on one
    /// of the addresses (it is not taken from under it; such a page is passed on by another port when it is next
    /// asked for: `through_open_in`).
    fn through_keep_in(&self, g: &mut Throughs) -> Vec<String> {
        let ips = self.listen_ips();
        let deck = self.deck_ports();
        let mut theirs: Vec<String> = Vec::new();
        for (key, t) in g.iter_mut() {
            for ip in &ips {
                if t.servers.iter().any(|(have, _)| have == ip) {
                    continue;
                }
                // (another program's by now: not taken from under it. Looked at by binding first: a listener nobody
                // answers on is seen at once so, and not waited for)
                if bound_at(ip, t.q) || someone_at(ip, t.q) {
                    if !theirs.contains(key) {
                        theirs.push(key.clone());
                    }
                    continue;
                }
                let to = ThroughTo {
                    to: t.to.clone(),
                    slots: t.slots.clone(),
                    live: Some(t.live.clone()),
                    used: Some(t.at.clone()),
                    deck,
                    timeout: self.times.timeout,
                    wait: self.times.wait,
                    idle: self.times.idle,
                    tailnet: self.tailnet.clone(),
                    access: self.access.clone(),
                    resolve: self.near.resolve.clone(),
                };
                match ThroughServer::bind(ip, t.q, Arc::new(to)) {
                    Ok(srv) => t.servers.push((ip.clone(), srv)),
                    // (taken between the look and the listening)
                    Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                        if !theirs.contains(key) {
                            theirs.push(key.clone());
                        }
                    }
                    Err(_) => {}
                }
            }
        }
        theirs
    }

    /// The ports that are the deck's own, or in use for a page it passes on: none of them is taken for another.
    pub fn ports_taken(&self) -> HashSet<i64> {
        let g = self.lock();
        self.ports_taken_in(&g)
    }

    fn ports_taken_in(&self, g: &Throughs) -> HashSet<i64> {
        let (port, https_port) = self.deck_ports();
        let mut taken: HashSet<i64> = [port, https_port].into();
        taken.extend(g.iter().map(|(_, t)| i64::from(t.q)));
        taken.extend(
            g.iter()
                .filter(|(_, t)| t.front != 0)
                .map(|(_, t)| i64::from(t.front)),
        );
        taken
    }

    fn write(&self, g: &Throughs) -> std::io::Result<()> {
        let items: Vec<(String, u16, u16, Value)> = g
            .iter()
            .map(|(k, t)| (k.clone(), t.q, t.front, t.made.clone()))
            .collect();
        relays_write(&self.relays, &items)
    }

    /// The port a page is passed on by, listened on from now on: it, or None when none could be taken. TO: the page
    /// (see way_to).
    pub fn through_open(&self, to: &To) -> Option<u16> {
        let mut g = self.lock();
        self.through_open_in(&mut g, to).ok()
    }

    fn through_open_in(&self, g: &mut Throughs, to: &To) -> Result<u16, NotOpen> {
        let key = way_key(to);
        if g.iter().any(|(k, _)| *k == key) && self.through_keep_in(g).contains(&key) {
            // (passed on before, and its port another program's by now: another port from here on, as if it were
            // asked for the first time. What Tailscale stands on in front of the old port goes first, as when a
            // page makes way; a deck to try things on asks nothing of Tailscale and only forgets it)
            let front = g
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, t)| (t.q, t.front));
            if let Some((q, front)) = front
                && front != 0
                && !self.dry
                && !self.served.front_off(q, front)
            {
                return Err(NotOpen::Front);
            }
            self.through_close_in(g, &key);
        }
        if !g.iter().any(|(k, _)| *k == key) {
            if g.len() >= RELAYS_MAX {
                // (a dozen at most: the one longest unused makes way)
                let mut old = 0;
                for (i, (_, t)) in g.iter().enumerate() {
                    if t.last() < g[old].1.last() {
                        old = i;
                    }
                }
                let (old_key, q, front) = (g[old].0.clone(), g[old].1.q, g[old].1.front);
                if front != 0 && (self.dry || !self.served.front_off(q, front)) {
                    return Err(NotOpen::Full);
                }
                self.through_close_in(g, &old_key);
            }
            let taken = self.ports_taken_in(g);
            let p = i64::from(to.2);
            let mut tries: Vec<i64> = [20000, 30000, 40000, 50000]
                .iter()
                .map(|k| k + p % 10000)
                .collect();
            tries.extend((0..8).map(|i| 20000 + (p * 7 + i * 131) % 40000));
            // (free on this machine's own address, and nobody's on its others: the same number is asked for there)
            let others: Vec<String> = self.listen_ips().into_iter().skip(1).collect();
            let free = |q: u16| {
                through::port_free(q)
                    && !others.iter().any(|ip| bound_at(ip, q) || someone_at(ip, q))
            };
            let q = tries
                .into_iter()
                .find(|q| !taken.contains(q) && free(*q as u16))
                .ok_or(NotOpen::Port)?;
            let t = now();
            g.push((
                key.clone(),
                Passed::new(q as u16, to.clone(), 0, json!(t), t),
            ));
            // (not kept: passed on until the deck is started again)
            let _ = self.write(g);
        }
        self.through_keep_in(g);
        match g.iter().find(|(k, _)| *k == key) {
            Some((_, t)) if !t.servers.is_empty() => Ok(t.q),
            _ => Err(NotOpen::Listen),
        }
    }

    /// A page is passed on no longer: nothing listens for it from now on, whatever becomes of the note of it.
    pub fn through_close(&self, key: &str) -> bool {
        let mut g = self.lock();
        self.through_close_in(&mut g, key)
    }

    fn through_close_in(&self, g: &mut Throughs, key: &str) -> bool {
        let Some(i) = g.iter().position(|(k, _)| k == key) else {
            return false;
        };
        let (_, t) = g.remove(i);
        let _ = self.write(g);
        for (_, srv) in &t.servers {
            srv.close();
        }
        // (… and what is under way by it ends with it: an answer kept open, a socket)
        t.live.shut_all();
        true
    }

    /// The deck's address as a browser has it, when it is one the deck is reached by: ('https', its tailnet name), or
    /// ('http', a name or address it listens under, the address its listener for that is bound on); else None.
    pub fn origin_of(&self, origin: &str) -> Option<(String, String, String)> {
        let o = py::urlsplit(origin).ok()?;
        o.port().ok()?;
        let host = py::lower(&o.hostname().unwrap_or_default());
        let filled = |x: Option<String>| x.is_some_and(|x| !x.is_empty());
        if !["http", "https"].contains(&o.scheme.as_str())
            || host.is_empty()
            || filled(o.username())
            || filled(o.password())
            || !["", "/"].contains(&o.path.as_str())
            || !o.query.is_empty()
            || !o.fragment.is_empty()
        {
            return None;
        }
        let tailnet = self.tailnet_on();
        let name = if tailnet && self.served.serve.tailscale().is_some() {
            self.tailnet.this().0
        } else {
            None
        };
        if o.scheme == "https" {
            // (https is what tailscale serve makes, under this machine's name)
            return name
                .filter(|n| !n.is_empty() && host == *n)
                .map(|n| ("https".into(), n, "127.0.0.1".into()));
        }
        if host == "127.0.0.1" || host == "localhost" {
            return Some(("http".into(), host, "127.0.0.1".into()));
        }
        let ips: Vec<String> = if tailnet {
            self.tailnet
                .ips()
                .into_iter()
                .filter(|ip| ip.contains('.'))
                .collect()
        } else {
            Vec::new()
        };
        if ips.contains(&host) {
            return Some(("http".into(), host.clone(), host));
        }
        let name = name.filter(|n| !n.is_empty())?;
        let short = name.split('.').next().unwrap_or("").to_string();
        (!ips.is_empty() && (host == name || host == short))
            .then(|| ("http".into(), host, ips[0].clone()))
    }

    /// `web_way`, with what is passed on for the page as it stands: (its port, the addresses it is listened on).
    fn web_way_by(&self, url: &str, origin: &str, t: Option<(u16, Vec<String>)>, to: &To) -> Obj {
        let mut out = Obj::new();
        let Some(at) = self.origin_of(origin) else {
            out.insert("relay".into(), json!("no"));
            return out;
        };
        let u = py::urlsplit(py::strip(url)).unwrap_or_default();
        let there = |scheme: &str, port: i64, mine: bool| {
            let path = if u.path.is_empty() { "/" } else { &u.path };
            let through = py::urlunsplit(
                scheme,
                &format!("{}:{port}", at.1),
                path,
                &u.query,
                &u.fragment,
            );
            let mut o = Obj::new();
            o.insert("through".into(), json!(through));
            o.insert("mine".into(), json!(mine));
            o
        };
        if at.0 == "https" {
            // (the page must come by https too: by tailscale serve, in front of the deck's own passing on, or straight to
            // the page as the person set it up themselves)
            let (ways, _) = serve_ways(self.served.serve_config(false).as_ref());
            // (what Tailscale stands on leads to this machine's own address: it is the deck's way only while the
            // deck is the one that listens there)
            if let Some((q, servers)) = &t
                && servers.iter().any(|ip| ip == "127.0.0.1")
                && let Some(w) = ways.get(&i64::from(*q)).filter(|w| **w != 0)
            {
                return there("https", *w, true);
            }
            let looped =
                to.0 == "http" && ["127.0.0.1", "localhost", "[::1]"].contains(&to.1.as_str());
            if looped && let Some(w) = ways.get(&i64::from(to.2)).filter(|w| **w != 0) {
                return there("https", *w, false);
            }
            out.insert("relay".into(), json!("can"));
            return out;
        }
        match t {
            Some((q, servers)) if servers.contains(&at.2) => there("http", i64::from(q), true),
            _ => {
                out.insert("relay".into(), json!("can"));
                out
            }
        }
    }

    /// (what is passed on for a page, as `web_way` reads it)
    fn passed_of(g: &Throughs, key: &str) -> Option<(u16, Vec<String>)> {
        g.iter()
            .find(|(k, _)| k == key)
            .map(|(_, t)| (t.q, t.servers.iter().map(|(ip, _)| ip.clone()).collect()))
    }

    /// `web_way` as it is asked within `web_relay`, the pages under its hand.
    fn web_way_in(&self, g: &Throughs, url: &str, origin: &str) -> Obj {
        let Some(to) = self
            .near
            .way_to(&json!(url))
            .filter(|_| !api::Pages::is_deck(self, url))
        else {
            return Obj::new();
        };
        let t = Self::passed_of(g, &way_key(&to));
        self.web_way_by(url, origin, t, &to)
    }

    fn no(zh: &str, en: &str) -> Done {
        (false, Reply::Msg(tx(zh, en).to_string()))
    }
}

impl api::Pages for Pages {
    fn is_deck(&self, url: &str) -> bool {
        let Ok(u) = py::urlsplit(url) else {
            return false;
        };
        let host = py::lower(&u.hostname().unwrap_or_default())
            .trim_end_matches('.')
            .to_string();
        let name = self.tailnet_name();
        let cfg = self.cfg_all();
        let mut names: Vec<String> = vec!["localhost".into()];
        let host_cfg = py::get(&cfg, "host");
        names.push(if py::truthy(host_cfg) {
            py::lower(&py::py_str(host_cfg))
        } else {
            String::new()
        });
        names.extend(self.tailnet.ips());
        names.push(name.clone());
        names.push(name.split('.').next().unwrap_or("").to_string());
        let here = Ip::parse(&host).is_some_and(|ip| {
            let ip = if ip.version == 6 {
                ip.ipv4_mapped().unwrap_or(ip)
            } else {
                ip
            };
            ip.is_loopback()
        });
        let Ok(port) = u.port() else { return false };
        let port = match port {
            Some(p) if p != 0 => i64::from(p),
            _ if u.scheme == "https" => 443,
            _ => 80,
        };
        let (deck, https) = self.deck_ports();
        (here || (!host.is_empty() && names.contains(&host))) && [deck, https, 443].contains(&port)
    }

    fn is_near(&self, url: &str) -> bool {
        let Ok(u) = py::urlsplit(url) else {
            return false;
        };
        let host = py::lower(&u.hostname().unwrap_or_default());
        let name = self.tailnet_name();
        if (!host.is_empty() && (host == "localhost" || host == name))
            || host.ends_with(".localhost")
        {
            return true;
        }
        Ip::parse(&host).is_some_and(|ip| near_ip(&ip))
    }

    fn web_relay(&self, url: &str, on: bool, origin: &str) -> anyhow::Result<Done> {
        let to = self
            .near
            .way_to(&json!(url))
            .filter(|_| !api::Pages::is_deck(self, url));
        let Some(to) = to else {
            return Ok(Self::no(
                "只有这台电脑上、或者它所在网络里的页面才转",
                "Only a page of this machine, or of the network it stands in, is passed on",
            ));
        };
        let key = way_key(&to);
        if !on {
            let mut g = self.lock();
            if let Some((_, t)) = g.iter().find(|(k, _)| *k == key)
                && t.front != 0
                && !self.dry
                && !self.served.front_off(t.q, t.front)
            {
                return Ok(Self::no(
                    "没有停成：现在问不到 Tailscale，它那一层还在。过一会儿再停",
                    "Not stopped: Tailscale could not be asked just now, and what it stands in front of is still there. Stop it again in a moment",
                ));
            }
            self.through_close_in(&mut g, &key);
            return Ok((true, Reply::Msg(String::new())));
        }
        // (nothing is begun that cannot be finished)
        let Some(at) = self.origin_of(origin) else {
            return Ok(Self::no(
                "这个浏览器打开 Sturnus 用的地址，Sturnus 自己不在上面听：它转不过去",
                "Sturnus does not listen at the address this browser reached it by: it cannot pass the page on there",
            ));
        };
        // (one at a time, from the look at what is there to the making of what is not)
        let mut g = self.lock();
        let had = g.iter().any(|(k, _)| *k == key);
        let undo = |g: &mut Throughs, why: Done| {
            if !had {
                self.through_close_in(g, &key);
            }
            why
        };
        let q = match self.through_open_in(&mut g, &to) {
            Ok(q) => q,
            Err(why) => {
                let (zh, en) = why.words();
                return Ok(undo(&mut g, Self::no(&zh, &en)));
            }
        };
        if at.0 == "https" && !self.web_way_in(&g, url, origin).contains_key("through") {
            // (reached by https: the one port more needs https in front of it)
            let ts = self.served.serve.tailscale();
            let cfg = if ts.is_some() && !self.dry {
                self.served.serve_config(true)
            } else {
                None
            };
            let (Some(ts), Some(cfg)) = (ts, cfg) else {
                return Ok(undo(
                    &mut g,
                    Self::no(
                        "这个 Sturnus 是经 https 打开的，页面也得走 https，这要 Tailscale 来做，而现在问不到它",
                        "This Sturnus was opened by https, so the page needs https too; Tailscale makes that, and could not be asked just now",
                    ),
                ));
            };
            let (_, used) = serve_ways(Some(&cfg));
            let p = i64::from(to.2);
            let mut tries: Vec<i64> = if p >= 1024 { vec![p] } else { Vec::new() };
            tries.extend([50000, 40000, 30000].iter().map(|k| k + p % 10000));
            let q2 = tries
                .into_iter()
                .find(|c| !used.contains(c) && !self.ports_taken_in(&g).contains(c));
            let Some(q2) = q2 else {
                return Ok(undo(
                    &mut g,
                    Self::no("没有空着的端口可以用", "No port is free for it"),
                ));
            };
            let argv = [
                ts,
                vec![
                    "serve".into(),
                    "--bg".into(),
                    format!("--https={q2}"),
                    format!("http://127.0.0.1:{q}"),
                ],
            ]
            .concat();
            let r = {
                // (not between another's look and its asking: `Served::changing`)
                let _one = self.served.changing();
                self.served.serve.run(&argv, 30.0)
            };
            self.served.forget();
            if r.returncode != 0 {
                let why = py::tail(py::strip(r.said()), 200).to_string();
                // (Tailscale takes no change from this user: what to do comes first, and once. Its own words say the
                // same at greater length, and name a port the person never chose)
                let said = if why.to_lowercase().contains("denied") {
                    tx(
                        "没有转成：这台电脑的 Tailscale 只接受 root 的设置。在这台电脑上运行一次 sudo tailscale set --operator=$USER ，之后 Sturnus 自己就能把页面转过来，不用再运行。",
                        "Not passed on: Tailscale on this machine takes settings from root only. Run sudo tailscale set --operator=$USER on it once; after that Sturnus passes pages on by itself.",
                    )
                    .to_string()
                } else {
                    tx(
                        &format!("没有转成：{why}"),
                        &format!("Not passed on: {why}"),
                    )
                    .to_string()
                };
                return Ok(undo(&mut g, (false, Reply::Msg(said))));
            }
            if let Some((_, t)) = g.iter_mut().find(|(k, _)| *k == key) {
                t.front = q2 as u16;
            }
            let _ = self.write(&g);
        }
        let way = self.web_way_in(&g, url, origin);
        if way.contains_key("through") {
            let mut msg = Obj::new();
            msg.insert("msg".into(), json!(""));
            msg.extend(way);
            return Ok((true, Reply::Data(msg)));
        }
        Ok(undo(
            &mut g,
            Self::no(
                "没有转成：Sturnus 在这个地址上没有听起来",
                "Not passed on: Sturnus could not listen at that address",
            ),
        ))
    }

    fn web_way(&self, url: &str, origin: &str) -> anyhow::Result<Obj> {
        let Some(to) = self
            .near
            .way_to(&json!(url))
            .filter(|_| !api::Pages::is_deck(self, url))
        else {
            return Ok(Obj::new());
        };
        let t = Self::passed_of(&self.lock(), &way_key(&to));
        Ok(self.web_way_by(url, origin, t, &to))
    }
}

/// The part as a plugin: the pages kept are passed on from the start, and listened for again every half minute
/// (`through_loop`); every listener is closed when it unloads.
pub fn plugin() -> Rc<dyn Plugin> {
    plugin_fn(
        api::PAGES,
        Inject::new(api::needs(api::PAGES).iter().copied()),
        |ctx, _| {
            let cfg = ctx.get::<Config>(api::CONFIG)?;
            let access = ctx.get::<Access>(api::ACCESS)?;
            // (what the web side's gate knows of the tailnet: the same for both, asked once)
            let tailnet = ctx.get::<crate::web::Web>(api::WEB)?.tailnet.clone();
            let pages = Arc::new(Pages::new(
                cfg,
                tailnet,
                Arc::new(Served::new(Arc::new(RealServe))),
                Arc::new(Near::new(system_resolve())),
                access,
                relays_path(),
                sturnus_base::paths::dry(),
                Times::default(),
            ));
            let part: Arc<dyn api::Pages> = pages.clone();
            ctx.provide(api::PAGES, Arc::new(part))?;
            let looped = pages.clone();
            crate::part::looping(ctx, "through_loop", move || {
                looped.through_loop_step();
                30.0
            })?;
            ctx.defer(move || pages.close_all())?;
            Ok(())
        },
    )
}
