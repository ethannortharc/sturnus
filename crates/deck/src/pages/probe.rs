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

/// Where an address is asked: its host, at the port it gives or else its scheme's usual one. (Fixed in 0.45.1: the
/// Python handed the host alone to `HTTPConnection`, which reads a port after its last ':', so an IPv6 address with no
/// port given, `http://[::1]/`, was asked for at host `:` port 1.)
fn asked_at(host: &str, port: Option<u16>, https: bool) -> (String, i64) {
    let usual = if https { 443 } else { 80 };
    (host.to_string(), port.map_or(usual, i64::from))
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
    let address = || obj(json!({"ok": false, "why": "address"}));
    // (an origin that is no address: no page can be judged against it, one that names who may frame it (its sources
    // are matched against the origin) no more than one that says SAMEORIGIN (it is compared with it) or nothing (any
    // origin may): the same answer for all, the one for an address that is none, and nothing asked of the page on its
    // strength. Fixed in 0.45.1: the Python failed a page with a `frame-ancestors` (`down`, `ValueError`) and judged
    // the others)
    if py::urlsplit(origin).is_err() {
        return Ok(address());
    }
    let mut url = url.to_string();
    for _ in 0..4 {
        // (an address `urlsplit` refuses, given or sent on to, is no whole address: fixed in 0.45.1, where the Python
        // said `down`, `ValueError`)
        let Ok(u) = py::urlsplit(&url) else {
            return Ok(address());
        };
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
        let (host, port) = asked_at(&host, port, https);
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
            let Ok(next) = py::urljoin(&url, location) else {
                return Ok(address());
            };
            url = next;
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
    fn an_address_is_asked_at_the_port_it_gives_or_its_scheme_s_usual_one() {
        assert_eq!(
            asked_at("example.com", None, false),
            ("example.com".into(), 80)
        );
        // (an IPv6 address with no port given: at the usual port; its last group is no port, as the Python's
        // library took it to be)
        assert_eq!(asked_at("::1", None, false), ("::1".into(), 80));
        assert_eq!(asked_at("fd00::7", None, true), ("fd00::7".into(), 443));
        assert_eq!(asked_at("::1", Some(8080), false), ("::1".into(), 8080));
        assert_eq!(asked_at("h", Some(0), true), ("h".into(), 0));
    }
}
