//! Whether a web page can be shown inside the deck's page, asked as a browser asks.
//! (`sturnus`: `web_ask`, `web_probe`; `WEB_SECONDS`. `http_json` is `crate::fetch`'s.)
//!
//! `web_ask` is `http.client` as the Python uses it, by hand: the same request to the byte, the answer's status line
//! and head read as it reads them, and its failures named by their Python classes (`ConnectionRefusedError`,
//! `RemoteDisconnected`, `BadStatusLine`, …), which the probe says as its `msg`.

use std::io;
use std::net::{SocketAddr, TcpStream};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use sturnus_base::py;

use super::frame::frame_ok;
use super::http::{self, PyReader, Sock, Wire};
use super::near::Resolve;
use crate::api::Obj;

/// (all the time an address is given to answer in, whatever it sends and however slowly)
pub const WEB_SECONDS: f64 = 5.0;

/// What `web_ask` raises, by the name of its Python class (`type(e).__name__`).
#[derive(Debug)]
pub struct Raised {
    pub kind: String,
    /// A certificate a browser does not take (`ssl.SSLCertVerificationError`).
    pub cert: bool,
}

fn raised(kind: &str) -> Raised {
    Raised {
        kind: kind.to_string(),
        cert: false,
    }
}

impl From<io::Error> for Raised {
    fn from(e: io::Error) -> Self {
        raised(py::os_error_kind(&e))
    }
}

fn obj(v: Value) -> Obj {
    match v {
        Value::Object(o) => o,
        _ => Obj::new(),
    }
}

/// (`HTTPConnection._get_hostport`: with no port given, one after the last ':' of the host, as it reads it)
fn get_hostport(host: &str, port: Option<u16>, default: u16) -> Result<(String, i64), Raised> {
    if let Some(port) = port {
        return Ok((host.to_string(), i64::from(port)));
    }
    let (mut host, mut port) = (host.to_string(), i64::from(default));
    let (i, j) = (host.rfind(':'), host.rfind(']'));
    if let Some(i) = i
        && j.is_none_or(|j| i > j)
    {
        let after = host[i + 1..].to_string();
        match py::int_str(&after) {
            Ok(p) => port = p,
            Err(_) if after.is_empty() => {}
            Err(_) => return Err(raised("InvalidURL")),
        }
        host.truncate(i);
    }
    if host.starts_with('[') && host.ends_with(']') && host.len() >= 2 {
        host = host[1..host.len() - 1].to_string();
    }
    Ok((host, port))
}

/// (`socket.create_connection((host, port), timeout)`: each address the name is at, in turn, the last failure raised)
fn create_connection(
    host: &str,
    port: i64,
    timeout: f64,
    resolve: &Resolve,
) -> Result<TcpStream, Raised> {
    let Ok(port) = u16::try_from(port) else {
        return Err(raised("OverflowError"));
    };
    let addrs = match host.parse::<std::net::IpAddr>() {
        Ok(ip) => vec![ip],
        Err(_) => resolve(host, port).map_err(|_| raised("gaierror"))?,
    };
    let mut last = raised("OSError");
    for ip in addrs {
        match TcpStream::connect_timeout(
            &SocketAddr::new(ip, port),
            Duration::from_secs_f64(timeout),
        ) {
            Ok(s) => return Ok(s),
            Err(e) if e.kind() == io::ErrorKind::TimedOut => last = raised("timeout"),
            Err(e) => last = e.into(),
        }
    }
    Err(last)
}

/// The status line and head of an answer, as `HTTPResponse.begin` reads them: (status, headers). What it raises is
/// named by its class.
fn begin(r: &mut PyReader, w: &mut dyn Wire) -> Result<(i64, Vec<(String, String)>), Raised> {
    let status = loop {
        let raw = r.readline(w, http::MAXLINE + 1)?;
        if raw.len() > http::MAXLINE {
            return Err(raised("LineTooLong"));
        }
        let line = http::latin1(&raw);
        if line.is_empty() {
            return Err(raised("RemoteDisconnected"));
        }
        // (`line.split(None, 2)`)
        let words: Vec<&str> = py::split(&line);
        let (version, status) = match words.len() {
            0 => ("", ""),
            1 => (words[0], ""),
            _ => (words[0], words[1]),
        };
        if !version.starts_with("HTTP/") {
            return Err(raised("BadStatusLine"));
        }
        let status = match py::int_str(status) {
            Ok(s) if (100..=999).contains(&s) => s,
            _ => return Err(raised("BadStatusLine")),
        };
        if status != 100 {
            if !(["HTTP/1.0", "HTTP/0.9"].contains(&version) || version.starts_with("HTTP/1.")) {
                return Err(raised("UnknownProtocol"));
            }
            break status;
        }
        // (the head of a 100 is passed over)
        match http::read_headers(r, w) {
            Ok(_) => {}
            Err(http::HeadError::LineTooLong(_)) => return Err(raised("LineTooLong")),
            Err(http::HeadError::TooMany(_)) => return Err(raised("HTTPException")),
            Err(http::HeadError::Io(e)) => return Err(e.into()),
        }
    };
    match http::read_headers(r, w) {
        Ok(head) => Ok((status, http::parse_headers(&head))),
        Err(http::HeadError::LineTooLong(_)) => Err(raised("LineTooLong")),
        Err(http::HeadError::TooMany(_)) => Err(raised("HTTPException")),
        Err(http::HeadError::Io(e)) => Err(e.into()),
    }
}

/// The connection under way (`conns`), to be shut from outside when the probe has waited long enough.
pub type Conns = Arc<Mutex<Option<TcpStream>>>;

/// The page at an address, asked for as a browser would ask for it, and no more of it read than its headers. A reply
/// that sends on elsewhere is followed by hand, a few times, and only to http and https. CONNS: where the connection
/// under way is put, so that it can be shut from outside. (`{ok, why, status, own?}`; Err: what the Python raises.)
pub fn web_ask(
    url: &str,
    origin: &str,
    conns: &Conns,
    verify: bool,
    owns: &[String],
    resolve: &Resolve,
) -> Result<Obj, Raised> {
    let mut url = url.to_string();
    for _ in 0..4 {
        let u = py::urlsplit(&url).map_err(|_| raised("ValueError"))?;
        let address = || obj(json!({"ok": false, "why": "address"}));
        let Ok(host) = py::idna_encode(&u.hostname().unwrap_or_default()) else {
            return Ok(address());
        };
        let Ok(port) = u.port() else {
            return Ok(address());
        };
        if !["http", "https"].contains(&u.scheme.as_str()) || host.is_empty() {
            return Ok(address());
        }
        let https = u.scheme == "https";
        let default = if https { 443 } else { 80 };
        let (host, port) = get_hostport(&host, port, default)?;
        // (`_validate_host`: no control characters, no space)
        if host.chars().any(|c| c <= ' ' || c == '\x7f') {
            return Err(raised("InvalidURL"));
        }
        // (an address is sent as a browser sends it: what is not plain in its path and query is written as its bytes)
        let mut path = py::url_quote(
            if u.path.is_empty() { "/" } else { &u.path },
            "/%:@!$&'()*+,;=~-._",
        );
        if !u.query.is_empty() {
            path = format!("{path}?{}", py::url_quote(&u.query, "/%:@!$&'()*+,;=~-._?"));
        }
        let hostport = {
            let h = if host.contains(':') {
                format!("[{host}]")
            } else {
                host.clone()
            };
            if port == i64::from(default) {
                h
            } else {
                format!("{h}:{port}")
            }
        };
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: {hostport}\r\nAccept-Encoding: identity\r\nUser-Agent: sturnus\r\nAccept: text/html,*/*;q=0.8\r\nConnection: close\r\n\r\n"
        );
        let tcp = create_connection(&host, port, 3.0, resolve)?;
        *conns.lock().unwrap_or_else(|e| e.into_inner()) = tcp.try_clone().ok();
        let asked = (|| -> Result<(i64, Vec<(String, String)>), Raised> {
            let mut w: Box<dyn Wire> = if https {
                let tls =
                    super::tls::connect(tcp, &host, false, verify, Some(3.0)).map_err(|e| {
                        Raised {
                            kind: if super::tls::is_cert(&e) {
                                "SSLCertVerificationError".into()
                            } else {
                                "SSLError".into()
                            },
                            cert: super::tls::is_cert(&e),
                        }
                    })?;
                Box::new(tls)
            } else {
                let mut sock = Sock::new(tcp)?;
                sock.settimeout(Some(3.0));
                Box::new(sock)
            };
            w.sendall(request.as_bytes())?;
            let mut r = PyReader::new();
            begin(&mut r, w.as_mut())
        })();
        // (nothing of the body is read, whatever it is)
        if let Some(c) = conns.lock().unwrap_or_else(|e| e.into_inner()).take() {
            drop(c);
        }
        let (status, h) = asked?;
        let location = http::get(&h, "Location").filter(|l| !l.is_empty());
        if [301, 302, 303, 307, 308].contains(&status)
            && let Some(location) = location
        {
            url = py::urljoin(&url, location).map_err(|_| raised("ValueError"))?;
            continue;
        }
        let here = format!("{}://{}", u.scheme, u.netloc);
        let ok = frame_ok(&h, origin, &here).map_err(|_| raised("ValueError"))?;
        let mut out =
            obj(json!({"ok": ok, "why": if ok { "" } else { "framing" }, "status": status}));
        // (OWNS: it lets the deck in by another of the deck's addresses than the one asked from: so it does, for a
        // browser that gets it by the deck's passing on)
        if !ok {
            for o in owns {
                if frame_ok(&h, o, &here).map_err(|_| raised("ValueError"))? {
                    out.insert("own".into(), json!(true));
                    break;
                }
            }
        }
        return Ok(out);
    }
    Ok(obj(json!({"ok": false, "why": "down", "msg": "redirects"}))) // (sent on and on: no page is come to)
}

/// Whether a web page can be shown inside this deck's page: it answers, and it does not refuse to be framed by a page
/// of the deck's origin. It is asked for once (and where it sends on, there, a few times), its headers are read and
/// nothing of its body, and nothing of it is handed on but this. All of it takes five seconds at most: one that is
/// slower than that is as good as down. {ok, why}: why is 'address' (not a whole http or https address), 'down'
/// (nothing answers there, or not in time), 'framing', or ''. URL and ORIGIN: as the page sent them (anything).
pub fn web_probe(
    url: &Value,
    origin: &Value,
    verify: bool,
    owns: &[String],
    resolve: &Resolve,
) -> Obj {
    web_probe_in(url, origin, verify, owns, resolve, WEB_SECONDS)
}

/// `web_probe` with SECONDS in place of `WEB_SECONDS`.
pub fn web_probe_in(
    url: &Value,
    origin: &Value,
    verify: bool,
    owns: &[String],
    resolve: &Resolve,
    seconds: f64,
) -> Obj {
    let whole = |u: &str| {
        sturnus_matters::WEB
            .find(u)
            .is_some_and(|m| m.start() == 0 && m.end() == u.len())
    };
    let Some(url) = url.as_str().filter(|u| whole(u)).map(str::to_string) else {
        return obj(json!({"ok": false, "why": "address"}));
    };
    let origin = origin.as_str().unwrap_or("").to_string();
    let (owns, resolve) = (owns.to_vec(), resolve.clone());
    let conns: Conns = Arc::new(Mutex::new(None));
    let (tell, told) = mpsc::channel();
    let shared = conns.clone();
    std::thread::spawn(move || {
        let out = match web_ask(&url, &origin, &shared, verify, &owns, &resolve) {
            Ok(out) => out,
            Err(e) if e.cert => obj(json!({"ok": false, "why": "cert"})), // (it answers, with a certificate a browser does not take)
            Err(e) => obj(json!({"ok": false, "why": "down", "msg": e.kind})),
        };
        let _ = tell.send(out);
    });
    match told.recv_timeout(Duration::from_secs_f64(seconds)) {
        Ok(out) => out,
        Err(_) => {
            // (too slow: what it is still waiting on is shut under it, so that nothing is left waiting)
            if let Some(c) = conns.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                let _ = c.shutdown(std::net::Shutdown::Both);
            }
            obj(json!({"ok": false, "why": "down", "msg": "slow"}))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_without_a_port_is_read_as_http_client_reads_it() {
        assert_eq!(
            get_hostport("example.com", None, 80).ok(),
            Some(("example.com".into(), 80))
        );
        // (an IPv6 address with no port given: its last group is taken for one, as the Python's library does)
        assert_eq!(get_hostport("::1", None, 80).ok(), Some((":".into(), 1)));
        assert_eq!(
            get_hostport("fd00::7", None, 80).ok(),
            Some(("fd00:".into(), 7))
        );
        assert_eq!(
            get_hostport("::1", Some(8080), 80).ok(),
            Some(("::1".into(), 8080))
        );
        assert!(get_hostport("fe80::1%en0", None, 80).is_err());
    }
}
