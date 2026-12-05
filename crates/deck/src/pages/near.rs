//! Which pages are of this machine or the network it stands in, and the note of those passed on. (`sturnus`:
//! `near_ip`, `near_addrs`, `way_to`, `way_key`, `relays_read`, `relays_write`; `NEAR_NETS`, `RELAYS`, `_near`.)

use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use regex::Regex;
use serde_json::{Map, Value, json};
use sturnus_base::py::{self, Ip, Net};
use sturnus_base::{now, paths};

use super::RELAYS_MAX;

/// A page that may be passed on: (scheme, host as it is written in an address, port).
pub type To = (String, String, u16);

/// How a name is looked up (`socket.getaddrinfo(host, port, type=SOCK_STREAM)`): the addresses, in the order given.
pub type Resolve = Arc<dyn Fn(&str, u16) -> io::Result<Vec<IpAddr>> + Send + Sync>;

/// The system's own lookup. (A name the idna codec refuses is no name, as Python's `getaddrinfo` refuses it.)
pub fn system_resolve() -> Resolve {
    Arc::new(|host: &str, port: u16| {
        py::idna_encode(host).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        Ok((host, port).to_socket_addrs()?.map(|a| a.ip()).collect())
    })
}

/// (the addresses of a network one stands in, and of a tailnet: named outright, as what a library calls private
/// differs by its version)
static NEAR_NETS: LazyLock<Vec<Net>> = LazyLock::new(|| {
    [
        "10.0.0.0/8",
        "172.16.0.0/12",
        "192.168.0.0/16",
        "fc00::/7",
        "100.64.0.0/10",
        "fd7a:115c:a1e0::/48",
    ]
    .iter()
    .map(|n| py::net(n))
    .collect()
});

/// The pages passed on, as they are kept (`RELAYS`): beside the settings.
pub fn relays_path() -> PathBuf {
    paths::conf()
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default()
        .join("relays.json")
}

/// Whether an address is of this machine or of the network it stands in: its own loopback, link-local, a private
/// network, the tailnet. (An address of the old kind written as one of the new is judged as what it is.)
pub fn near_ip(ip: &Ip) -> bool {
    let ip = match ip.ipv4_mapped() {
        Some(m) if ip.version == 6 => m,
        _ => ip.clone(),
    };
    ip.is_loopback() || ip.is_link_local() || NEAR_NETS.iter().any(|n| ip.within(*n))
}

static NUMBERISH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9a-fx.:]+$").unwrap());

/// The addresses a host is at that are of this machine or its network: for a name, looked up now (and none of them,
/// when any of what it is at is out on the web: such a name is not of here). [(family, address)].
pub fn near_addrs(host: &str, port: u16, resolve: &Resolve) -> Vec<(i32, String)> {
    let h = host.trim_matches(|c| c == '[' || c == ']');
    if let Some(ip) = Ip::parse(h) {
        let fam = if ip.version == 6 {
            libc::AF_INET6
        } else {
            libc::AF_INET
        };
        return if near_ip(&ip) {
            vec![(fam, h.to_string())]
        } else {
            Vec::new()
        };
    }
    // (a number that is no address as an address is written: not looked up as a name, which would read it as one)
    if NUMBERISH.is_match(h) {
        return Vec::new();
    }
    if h == "localhost" || h.ends_with(".localhost") {
        return vec![
            (libc::AF_INET, "127.0.0.1".into()),
            (libc::AF_INET6, "::1".into()),
        ];
    }
    let Ok(got) = resolve(h, port) else {
        return Vec::new();
    };
    let got: Vec<(i32, String)> = got
        .iter()
        .map(|a| match a {
            IpAddr::V4(v) => (libc::AF_INET, v.to_string()),
            IpAddr::V6(v) => (libc::AF_INET6, v.to_string()),
        })
        .collect();
    let all_near = got
        .iter()
        .all(|(_, a)| Ip::parse(a).is_some_and(|ip| near_ip(&ip)));
    if !got.is_empty() && all_near {
        got
    } else {
        Vec::new()
    }
}

static HOST_OK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:[a-z0-9](?:[a-z0-9.-]{0,251}[a-z0-9])?|[0-9a-f:.]{2,45})$").unwrap()
});

/// Which names were found near, and when (`_near`): a name is looked up again after a minute.
pub struct Near {
    pub resolve: Resolve,
    seen: Mutex<HashMap<(String, u16), (f64, bool)>>,
}

impl Near {
    pub fn new(resolve: Resolve) -> Near {
        Near {
            resolve,
            seen: Mutex::new(HashMap::new()),
        }
    }

    /// (`_near.clear()`)
    pub fn clear(&self) {
        self.seen.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    /// For a page the deck may pass on to a browser elsewhere: (scheme, host as it is written, port), else None. An
    /// http or https address of this machine's loopback or of the network it stands in; a name counts when all it is
    /// at is of that kind (looked up, and remembered for a minute).
    pub fn way_to(&self, url: &Value) -> Option<To> {
        let url = sturnus_matters::Matters::web_address(url)?;
        let u = py::urlsplit(&url).ok()?;
        let host = u.hostname().unwrap_or_default().to_lowercase();
        let port = match u.port().ok()? {
            Some(p) if p != 0 => p,
            _ if u.scheme == "https" => 443,
            _ => 80,
        };
        if !HOST_OK.is_match(&host) {
            return None;
        }
        // (written as a number: only as an address is written, not in the other ways a number can stand for one)
        if NUMBERISH.is_match(&host) && Ip::parse(&host).is_none() {
            return None;
        }
        let at = (
            if host.contains(':') {
                format!("[{host}]")
            } else {
                host
            },
            port,
        );
        let hit = {
            let seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
            seen.get(&at)
                .filter(|hit| now() - hit.0 <= 60.0)
                .map(|hit| hit.1)
        };
        let near = match hit {
            Some(near) => near,
            None => {
                // (looked up with no lock held: a slow name holds up no other)
                let near = !near_addrs(&at.0, at.1, &self.resolve).is_empty();
                let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
                if seen.len() > 200 {
                    seen.clear();
                }
                seen.insert(at.clone(), (now(), near));
                near
            }
        };
        near.then_some((u.scheme, at.0, at.1))
    }
}

pub fn way_key(t: &To) -> String {
    format!("{}://{}:{}", t.0, t.1, t.2)
}

/// A page passed on as it was kept: the port it is passed on by, the https port Tailscale stands on for it (0: none),
/// when it was made (a number as it was written), and the page.
#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub q: u16,
    pub front: u16,
    pub made: Value,
    pub to: To,
}

static RELAY_KEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(https?)://([a-z0-9.-]{1,253}|\[[0-9a-f:.]{2,45}\]):([0-9]{1,5})$").unwrap()
});

/// The pages passed on, as they were kept: only what is such a page (see way_to: the file is anybody's to write who
/// runs as this user), by a port that can be one, a dozen at most. Whatever else stands there is not read.
pub fn relays_read(path: &Path) -> Vec<(String, Kept)> {
    if std::fs::metadata(path).map_or(true, |m| m.len() > 65536) {
        return Vec::new();
    }
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let Ok(text) = String::from_utf8(bytes) else {
        return Vec::new();
    };
    let Ok(Value::Object(d)) = py::loads(&text) else {
        return Vec::new();
    };
    let num = |x: Option<&Value>| x.and_then(|v| v.as_i64().filter(|_| !v.is_f64()));
    let mut out: Vec<(String, Kept)> = Vec::new();
    for (k, v) in &d {
        let Some(m) = RELAY_KEY.captures(k) else {
            continue;
        };
        let Value::Object(v) = v else { continue };
        let Some(q) = num(v.get("q")).filter(|q| (1024..=65535).contains(q)) else {
            continue;
        };
        let front = match v.get("front") {
            None => 0,
            some => match num(some).filter(|f| (0..=65535).contains(f)) {
                Some(f) => f,
                None => continue,
            },
        };
        let port: i64 = m[3].parse().unwrap_or(0);
        if !(1..=65535).contains(&port) {
            continue;
        }
        let made = match v.get("made") {
            Some(made @ Value::Number(_)) => made.clone(),
            _ => json!(0),
        };
        let to = (m[1].to_string(), m[2].to_string(), port as u16);
        let kept = Kept {
            q: q as u16,
            front: front as u16,
            made,
            to,
        };
        out.push((k.clone(), kept));
        if out.len() >= RELAYS_MAX {
            break;
        }
    }
    out
}

/// The pages passed on are kept: `{page: {q, front, made}}`, as `json.dump` writes it.
pub fn relays_write(path: &Path, items: &[(String, u16, u16, Value)]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut d = Map::new();
    for (k, q, front, made) in items {
        d.insert(k.clone(), json!({"q": q, "front": front, "made": made}));
    }
    let tmp = PathBuf::from(format!("{}.{}.tmp", path.display(), std::process::id()));
    std::fs::write(&tmp, py::dumps(&Value::Object(d), true))?;
    std::fs::rename(&tmp, path)
}
