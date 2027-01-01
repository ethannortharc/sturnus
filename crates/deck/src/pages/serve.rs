//! What `tailscale serve` hands on from this machine, and what this deck asks of it. (`sturnus`: `serve_https`,
//! `serve_config`, `serve_ways`, `front_off`, `relays_off`; `_serve`.)

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};

use regex::Regex;
use serde_json::Value;
use sturnus_base::py;
use sturnus_base::run::{Ran, Run};

use super::near::{relays_read, relays_write};
use crate::tailnet::{Tailnet, at_loopback};

/// Tailscale as the deck asks things of it: its command, and a way to run that. (A trait so that no test runs it.)
pub trait Serve: Send + Sync {
    /// `tailscale()`: the command as the start of an argv, or none without one.
    fn tailscale(&self) -> Option<Vec<String>>;
    /// `run(argv, timeout)`: what it said; code 1 and why where it could not be run or took too long.
    fn run(&self, argv: &[String], timeout: f64) -> Ran;
}

/// The tailscale command of this machine (`crate::tailnet::tailscale`), run as the Python runs it.
pub struct RealServe;

impl Serve for RealServe {
    fn tailscale(&self) -> Option<Vec<String>> {
        crate::tailnet::tailscale()
    }

    fn run(&self, argv: &[String], timeout: f64) -> Ran {
        Run::new(argv.iter().cloned()).timeout(timeout).go()
    }
}

/// What Tailscale said it hands on, and when it was asked (`_serve`), with the way it is asked.
pub struct Served {
    pub serve: Arc<dyn Serve>,
    said: Mutex<(f64, Option<Value>)>,
    /// (`changing`)
    one: Mutex<()>,
}

impl Served {
    pub fn new(serve: Arc<dyn Serve>) -> Served {
        Served {
            serve,
            said: Mutex::new((0.0, None)),
            one: Mutex::new(()),
        }
    }

    /// One change asked of Tailscale at a time, each with its look at what is there before it: held by whoever
    /// asks for one (`front_off` for all of it; the passing on of a page while it asks for its front). The pass
    /// every 30 seconds asks outside the pages' lock, so without this its taking away of a front could fall
    /// between its own look and its asking after another had put a new front by the same number, and take that.
    pub fn changing(&self) -> std::sync::MutexGuard<'_, ()> {
        self.one.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// (`_serve['at'] = 0`: asked again next time)
    pub fn forget(&self) {
        self.said.lock().unwrap_or_else(|e| e.into_inner()).0 = 0.0;
    }

    /// What `tailscale serve` hands on from this machine, as Tailscale itself says it ({} with nothing handed on);
    /// None when it could not be asked (no Tailscale, or it did not answer): nothing is then known, and nothing may be
    /// taken for free. Asked again every half minute.
    pub fn serve_config(&self, fresh: bool) -> Option<Value> {
        let mut said = self.said.lock().unwrap_or_else(|e| e.into_inner());
        if fresh || sturnus_base::now() - said.0 > 30.0 {
            let mut cfg = None;
            if let Some(ts) = self.serve.tailscale() {
                let r = self.serve.run(
                    &[ts, vec!["serve".into(), "status".into(), "--json".into()]].concat(),
                    8.0,
                );
                if r.returncode == 0 {
                    cfg = if py::strip(&r.stdout).is_empty() {
                        Some(Value::Object(Default::default()))
                    } else {
                        py::loads(&r.stdout).ok()
                    };
                }
            }
            *said = (sturnus_base::now(), cfg.filter(Value::is_object));
        }
        said.1.clone()
    }

    /// What this deck asked of Tailscale for a page it passes on is taken away again: the https port FRONT, if it
    /// still leads to the deck's own port Q. Whether nothing of the deck's is left there (one that leads elsewhere by
    /// now is the person's own, and is left alone). False: it is still there, as Tailscale could not be asked or said
    /// no.
    pub fn front_off(&self, q: u16, front: u16) -> bool {
        let Some(ts) = self.serve.tailscale() else {
            return false;
        };
        let _one = self.changing();
        let Some(cfg) = self.serve_config(true) else {
            return false;
        };
        if serve_ways(Some(&cfg)).0.get(&i64::from(q)) != Some(&i64::from(front)) {
            return true;
        }
        let argv = [
            ts,
            vec!["serve".into(), format!("--https={front}"), "off".into()],
        ]
        .concat();
        let ok = self.serve.run(&argv, 20.0).returncode == 0;
        self.forget();
        ok
    }
}

static PORT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9]{1,5}$").unwrap());
static LOOPBACK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^http://(?:127\.[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}|localhost|\[::1\]):([0-9]{1,5})/?$",
    )
    .unwrap()
});

/// Of what `tailscale serve` hands on: ({a port of this machine's loopback: the https port of the tailnet that leads
/// to it, whole}, every tailnet port in use). Only what leads to the whole of a plain http service on the loopback
/// counts as a way to it.
pub fn serve_ways(cfg: Option<&Value>) -> (HashMap<i64, i64>, HashSet<i64>) {
    let empty = serde_json::Map::new();
    let cfg = cfg.and_then(Value::as_object).unwrap_or(&empty);
    let tcp = cfg.get("TCP").and_then(Value::as_object).unwrap_or(&empty);
    let (mut ways, mut used) = (HashMap::new(), HashSet::new());
    for port in tcp.keys() {
        if PORT.is_match(port) {
            used.insert(port.parse().unwrap_or(0));
        }
    }
    for (hostport, w) in cfg.get("Web").and_then(Value::as_object).unwrap_or(&empty) {
        let q = hostport.rsplit(':').next().unwrap_or("");
        let at = w
            .as_object()
            .and_then(|w| w.get("Handlers"))
            .and_then(Value::as_object)
            .and_then(|h| h.get("/"))
            .filter(|at| py::truthy(at));
        let Some(at) = at.and_then(Value::as_object) else {
            continue;
        };
        let proxy = at
            .get("Proxy")
            .filter(|p| py::truthy(p))
            .map(py::py_str)
            .unwrap_or_default();
        let Some(m) = LOOPBACK.captures(&proxy) else {
            continue;
        };
        let https = tcp
            .get(q)
            .and_then(Value::as_object)
            .is_some_and(|t| py::truthy_opt(t.get("HTTPS")));
        if PORT.is_match(q) && https {
            ways.entry(m[1].parse().unwrap_or(0))
                .or_insert(q.parse().unwrap_or(0));
        }
    }
    (ways, used)
}

/// A setting as `cfg.get(key, default)` has it: the default only where the settings do not name it.
pub fn cfg_or(cfg: &Value, key: &str, default: Value) -> Value {
    cfg.get(key).cloned().unwrap_or(default)
}

/// https://<machine>.<tailnet>.ts.net:<https_port>, by tailscale serve to the deck on 127.0.0.1: Tailscale's
/// certificate is for the machine's name (an address gets none); who comes in is checked as on the address. Returns
/// the address, or why there is none. CFG: the settings.
pub fn serve_https(cfg: &Value, on: bool, serve: &dyn Serve, tailnet: &dyn Tailnet) -> String {
    let (ts, port) = (
        serve.tailscale(),
        py::int(&cfg_or(cfg, "https_port", 7443.into())),
    );
    if !on {
        if let Some(ts) = ts
            && py::truthy(py::get(cfg, "https"))
        {
            serve.run(
                &[
                    ts,
                    vec!["serve".into(), format!("--https={port}"), "off".into()],
                ]
                .concat(),
                20.0,
            );
        }
        return String::new();
    }
    let Some(ts) = ts.filter(|_| py::truthy(&cfg_or(cfg, "tailnet", true.into()))) else {
        return String::new();
    };
    if !at_loopback(cfg) {
        let host = py::py_str(py::get(cfg, "host"));
        return format!("https: not set up (the deck listens at {host} only; it needs 127.0.0.1)");
    }
    let to = format!("http://127.0.0.1:{}", py::py_str(py::get(cfg, "port")));
    let r = serve.run(
        &[
            ts,
            vec!["serve".into(), "--bg".into(), format!("--https={port}"), to],
        ]
        .concat(),
        30.0,
    );
    let (name, _) = tailnet.this();
    match name.filter(|n| !n.is_empty() && r.returncode == 0) {
        Some(name) => format!("https://{name}:{port}"),
        None => {
            let why = py::tail(py::strip(r.said()), 300).to_string();
            let hint = if why.to_lowercase().contains("denied") {
                "; sudo tailscale set --operator=$USER lets this user run it"
            } else {
                ""
            };
            format!("https: not set up ({why}{hint})")
        }
    }
}

/// What this deck asked of Tailscale for the pages it passes on is taken away again (the deck is being removed).
/// RELAYS: where the pages passed on are kept.
pub fn relays_off(relays: &Path, served: &Served) -> std::io::Result<()> {
    let mine = relays_read(relays);
    let left: Vec<(String, u16, u16, Value)> = mine
        .iter()
        .filter(|(_, v)| v.front != 0 && !served.front_off(v.q, v.front))
        .map(|(k, v)| (k.clone(), v.q, v.front, v.made.clone()))
        .collect();
    if !mine.is_empty() {
        relays_write(relays, &left)?;
    }
    Ok(())
}
