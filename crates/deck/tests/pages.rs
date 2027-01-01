//! The Python's tests of `pages`, ported: the classes `Relay` (test_app.py 2612) and `Web` (3175), each test under its
//! own name, with its comments. Tailscale is a stand-in here: what would be asked of it is written down, and nothing
//! of it is run. Everything else is real, on this machine's own loopback.
//!
//! Where the Python's tests name an address out on the web (8.8.8.8, 93.184.216.34, Google's IPv6 one) the port names
//! one of the addresses set aside for documentation (192.0.2.8, 198.51.100.34, 2001:db8::8888): out on the web all the
//! same, and never dialled. Where they give the tailnet an address this machine cannot listen on (100.64.0.9), the
//! port gives it 127.0.0.2, which is this machine's loopback on Linux and nobody's on macOS: the step that needs it
//! not to be listened on is passed over where it can be.

mod pages_common;

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use pages_common::*;
use serde_json::{Map, Value, json};
use sturnus_base::py;
use sturnus_deck::access::Access;
use sturnus_deck::api::Pages as _;
use sturnus_deck::config::Config;
use sturnus_deck::pages::{self, Near, Pages, Served, Slots, ThroughServer, ThroughTo, Times};
use sturnus_deck::web::Reply;

// ---------- the Relay class's fixtures ----------

/// (as Tailscale says it: three ways the person set up themselves, and a forward that is no page)
fn served() -> Value {
    json!({"TCP": {"3080": {"HTTPS": true}, "443": {"HTTPS": true}, "5197": {"TCPForward": "127.0.0.1:5197"}, "7443": {"HTTPS": true}},
        "Web": {format!("{HOST}:3080"): {"Handlers": {"/": {"Proxy": "http://127.0.0.1:3080"}}}, format!("{HOST}:443"): {"Handlers": {"/": {"Proxy": "http://127.0.0.1:8000"}}},
                format!("{HOST}:7443"): {"Handlers": {"/": {"Proxy": "http://127.0.0.1:7788"}}}}})
}

struct Relay {
    _alone: Alone,
    _tmp: tempfile::TempDir,
    dir: PathBuf,
    net: Arc<Net>,
    asked: Arc<Asked>,
    looked: Arc<Mutex<Vec<String>>>,
}

impl Relay {
    fn new() -> Relay {
        let alone = alone(); // (before anything of the test listens)
        let (tmp, dir) = home("relay");
        Relay {
            _alone: alone,
            _tmp: tmp,
            dir,
            net: Net::new(Some(HOST), Some(OWNER), &[]),
            asked: Asked::new(served()),
            looked: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn relays(&self) -> PathBuf {
        self.dir.join("relays.json")
    }

    fn resolve(&self) -> pages::Resolve {
        resolve_with(self.looked.clone())
    }

    /// A deck as the Python's test makes one: its settings (`{'port': 7788, 'tailnet': True, **cfg}`), the stand-ins.
    fn deck(&self, cfg: Value, dry: bool) -> Pages {
        let mut c = json!({"port": 7788, "tailnet": true});
        for (k, v) in cfg.as_object().unwrap() {
            c[k] = v.clone();
        }
        let file = self
            .dir
            .join(format!("config-{}.json", py::int(&c["port"])));
        std::fs::write(&file, c.to_string()).unwrap();
        Pages::new(
            Arc::new(Config::load_at(&file)),
            self.net.clone(),
            Arc::new(Served::new(self.asked.clone())),
            Arc::new(Near::new(self.resolve())),
            access(&self.dir),
            self.relays(),
            dry,
            Times::default(),
        )
    }

    fn served(&self) -> Arc<Served> {
        Arc::new(Served::new(self.asked.clone()))
    }

    fn through(
        &self,
        to: (&str, &str, u16),
        at_once: usize,
        wait: f64,
        timeout: f64,
    ) -> ThroughServer {
        let mut t = ThroughTo::new(
            (to.0.to_string(), to.1.to_string(), to.2),
            (7788, 7443),
            self.net.clone(),
            access(&self.dir),
            self.resolve(),
        );
        t.slots = Slots::new(at_once);
        t.wait = wait;
        t.timeout = timeout;
        ThroughServer::bind("127.0.0.1", 0, Arc::new(t)).unwrap()
    }
}

fn way(d: &Pages, u: &str, o: &str) -> Value {
    Value::Object(d.web_way(u, o).unwrap())
}

/// `web_relay` as the Python returns it: (ok, the line, or the data).
fn relay(d: &Pages, u: &str, on: bool, o: &str) -> (bool, Value) {
    let (ok, r) = d.web_relay(u, on, o).unwrap();
    (
        ok,
        match r {
            Reply::Msg(m) => json!(m),
            Reply::Data(d) => Value::Object(d),
        },
    )
}

/// The ports the part tries for a page on port P, in its order (`through_open`): the four worked out from the page's
/// own number, then eight more. Which of them it takes is the machine's of the moment: one just let go by an
/// earlier run of these tests is not free for half a minute.
fn tries(p: i64) -> Vec<i64> {
    let mut all: Vec<i64> = [20000, 30000, 40000, 50000]
        .iter()
        .map(|k| k + p % 10000)
        .collect();
    all.extend((0..8).map(|i| 20000 + (p * 7 + i * 131) % 40000));
    all
}

fn q_of(d: &Pages, key: &str) -> u16 {
    d.seen().into_iter().find(|(k, _)| k == key).unwrap().1.q
}

fn seen(d: &Pages, key: &str) -> Option<pages::Seen> {
    d.seen().into_iter().find(|(k, _)| k == key).map(|(_, s)| s)
}

fn kept(path: &Path) -> HashMap<String, pages::Kept> {
    pages::relays_read(path).into_iter().collect()
}

// ---------- a page of this machine, standing in for one ----------

/// What a page was asked: the request line, the headers, the body.
type Asks = Vec<(String, Map<String, Value>, Vec<u8>)>;

/// What a page of this machine does, standing in for one: it says what it was asked, keeps an answer open, sends
/// elsewhere, and talks over a socket of its own. (Its port, what it got, the word to go on.)
struct Page {
    port: u16,
    got: Arc<Mutex<Asks>>,
    go: Arc<(Mutex<bool>, Condvar)>,
}

impl Page {
    fn start() -> Page {
        let srv = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = srv.local_addr().unwrap().port();
        let got = Arc::new(Mutex::new(Vec::new()));
        let go = Arc::new((Mutex::new(false), Condvar::new()));
        let (g2, go2) = (got.clone(), go.clone());
        std::thread::spawn(move || {
            for c in srv.incoming() {
                let Ok(c) = c else { return };
                let (got, go) = (g2.clone(), go2.clone());
                std::thread::spawn(move || Page::one(c, port, &got, &go));
            }
        });
        Page { port, got, go }
    }

    fn wait(go: &(Mutex<bool>, Condvar), secs: u64) {
        let (lock, cv) = go;
        let g = lock.lock().unwrap();
        let _ = cv
            .wait_timeout_while(g, Duration::from_secs(secs), |went| !*went)
            .unwrap();
    }

    fn set(&self) {
        let (lock, cv) = &*self.go;
        *lock.lock().unwrap() = true;
        cv.notify_all();
    }

    fn got(&self) -> Asks {
        self.got.lock().unwrap().clone()
    }

    fn clear(&self) {
        self.got.lock().unwrap().clear();
    }

    fn one(mut c: TcpStream, port: u16, got: &Mutex<Asks>, go: &(Mutex<bool>, Condvar)) {
        let mut f = BufReader::new(c.try_clone().unwrap());
        let mut head = Vec::new();
        loop {
            let mut line = Vec::new();
            if f.read_until(b'\n', &mut line).is_err() {
                return;
            }
            let line: String = line.iter().map(|&b| b as char).collect();
            let line = line.trim_end_matches(['\r', '\n']).to_string();
            if line.is_empty() {
                break;
            }
            head.push(line);
        }
        if head.is_empty() || head[0].split(' ').count() < 3 {
            return;
        }
        let mut lists: Vec<(String, Vec<String>)> = Vec::new();
        for h in &head[1..] {
            let (k, v) = h.split_once(':').unwrap_or((h, ""));
            let (k, v) = (k.trim().to_lowercase(), v.trim().to_string());
            match lists.iter_mut().find(|(n, _)| *n == k) {
                Some((_, vs)) => vs.push(v),
                None => lists.push((k, vec![v])),
            }
        }
        let mut hs = Map::new();
        for (k, vs) in lists {
            hs.insert(
                k,
                if vs.len() == 1 {
                    json!(vs[0])
                } else {
                    json!(vs)
                },
            );
        }
        let mut body = Vec::new();
        if let Some(n) = hs
            .get("content-length")
            .and_then(Value::as_str)
            .and_then(|n| n.parse::<usize>().ok())
        {
            body = vec![0; n];
            if f.read_exact(&mut body).is_err() {
                return;
            }
        }
        if hs.get("transfer-encoding") == Some(&json!("chunked")) {
            loop {
                let mut line = String::new();
                if f.read_line(&mut line).is_err() {
                    return;
                }
                let Ok(size) = usize::from_str_radix(line.trim(), 16) else {
                    return;
                };
                let mut piece = vec![0; size];
                if f.read_exact(&mut piece).is_err() {
                    return;
                }
                body.extend(piece);
                let mut end = String::new();
                let _ = f.read_line(&mut end);
                if size == 0 {
                    break;
                }
            }
        }
        got.lock()
            .unwrap()
            .push((head[0].clone(), hs.clone(), body.clone()));
        let path = head[0].split(' ').nth(1).unwrap_or("").to_string();
        let say = |c: &mut TcpStream, status: &str, more: &[String], data: &[u8]| {
            let mut out = format!(
                "HTTP/1.1 {status}\r\n{}\r\n",
                more.iter().map(|h| format!("{h}\r\n")).collect::<String>()
            )
            .into_bytes();
            out.extend_from_slice(data);
            let _ = c.write_all(&out);
        };
        let s = |x: &str| x.to_string();
        if path.starts_with("/stream") {
            say(
                &mut c,
                "200 OK",
                &[
                    s("Content-Type: text/event-stream"),
                    s("Connection: keep-alive"),
                ],
                b"data: one\n\n",
            );
            Page::wait(go, 5);
            let _ = c.write_all(b"data: two\n\n");
        } else if path == "/away" {
            say(
                &mut c,
                "302 Found",
                &[
                    format!("Location: http://127.0.0.1:{port}/next?a=1"),
                    s("Content-Length: 0"),
                ],
                b"",
            );
        } else if path == "/out" {
            say(
                &mut c,
                "302 Found",
                &[
                    s("Location: https://example.invalid/x"),
                    s("Set-Cookie: deck=stolen; Path=/"),
                    s("Set-Cookie: DECK = also; Path=/"),
                    s("Set-Cookie: app=1; Path=/"),
                    s("Content-Length: 0"),
                ],
                b"",
            );
        } else if path == "/early" {
            say(
                &mut c,
                "103 Early Hints",
                &[s("Link: </app.js>; rel=preload")],
                b"",
            );
            say(
                &mut c,
                "200 OK",
                &[
                    s("Content-Length: 2"),
                    s("Connection: keep-alive"),
                    s("Set-Cookie: deck=late"),
                ],
                b"ok",
            );
            std::thread::sleep(Duration::from_millis(500));
        } else if path == "/big" {
            say(
                &mut c,
                "200 OK",
                &[
                    format!("X-Pad: {}", "p".repeat(70000)),
                    s("Content-Length: 3"),
                    s("Set-Cookie: deck=behind"),
                ],
                b"big",
            );
        } else if path == "/huge" {
            say(
                &mut c,
                "200 OK",
                &[
                    format!("X-Pad: {}", "p".repeat(300000)),
                    s("Set-Cookie: deck=huge"),
                    s("Content-Length: 4"),
                ],
                b"huge",
            );
        } else if path == "/lf" {
            let _ = c.write_all(format!("HTTP/1.1 302 Found\nSet-Cookie: deck=lf; Path=/\nSet-Cookie: =deck=nameless\nSet-Cookie: Deck; Path=/\nSet-Cookie: app=2\nLocation: http://127.0.0.1:{port}/lf2\nContent-Length: 0\n\n").as_bytes());
        } else if path == "/trunc" {
            let _ = c.write_all(b"HTTP/1.1 200 OK\r\nSet-Cookie: deck=cut; Path=/\r\n");
        } else if let Some(v) = path.strip_prefix("/framed/") {
            let v = sturnus_deck::web::req::unquote(v);
            say(
                &mut c,
                "200 OK",
                &[
                    format!("Content-Security-Policy: {v}"),
                    s("Content-Security-Policy: default-src 'self'"),
                    s("X-Frame-Options: DENY"),
                    s("Content-Length: 2"),
                ],
                b"ok",
            );
        } else if path == "/kept" {
            say(
                &mut c,
                "200 OK",
                &[s("Cache-Control: max-age=600"), s("Content-Length: 4")],
                b"kept",
            );
        } else if path == "/silent" {
            Page::wait(go, 5);
        } else if path == "/never" {
            // (says nothing for as long as anybody waits)
            c.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
            let _ = c.read(&mut [0u8; 1]);
        } else if path == "/ws" {
            say(
                &mut c,
                "101 Switching Protocols",
                &[s("Upgrade: websocket"), s("Connection: Upgrade")],
                b"",
            );
            let mut buf = [0u8; 1024];
            loop {
                match c.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if c.write_all(&buf[..n].to_ascii_uppercase()).is_err() {
                            break;
                        }
                    }
                }
            }
        } else {
            let data = serde_json::to_vec(&json!({"line": head[0], "headers": hs, "body": body.iter().map(|&b| b as char).collect::<String>()})).unwrap();
            say(
                &mut c,
                "200 OK",
                &[
                    s("Content-Type: application/json"),
                    format!("Content-Length: {}", data.len()),
                    s("Connection: keep-alive"),
                ],
                &data,
            );
        }
        let _ = c.shutdown(Shutdown::Both);
    }
}

/// `http.client` asking one thing of a port: (status, headers in lower case, body).
fn ask(
    q: u16,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    host: Option<&str>,
) -> (u16, HashMap<String, String>, Vec<u8>) {
    ask_for(q, method, path, headers, body, host, 5)
}

fn ask_for(
    q: u16,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    host: Option<&str>,
    wait: u64,
) -> (u16, HashMap<String, String>, Vec<u8>) {
    let mut c = TcpStream::connect(("127.0.0.1", q)).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(wait))).unwrap();
    let host = host.map_or(format!("127.0.0.1:{q}"), str::to_string);
    let mut out =
        format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nAccept-Encoding: identity\r\n");
    for (k, v) in headers {
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    let chunked = headers
        .iter()
        .any(|(k, _)| k.eq_ignore_ascii_case("transfer-encoding"));
    if let Some(b) = body
        && !chunked
    {
        out.push_str(&format!("Content-Length: {}\r\n", b.len()));
    }
    out.push_str("\r\n");
    let mut bytes = out.into_bytes();
    bytes.extend_from_slice(body.unwrap_or(b""));
    let _ = c.write_all(&bytes);
    let mut got = Vec::new();
    let _ = c.read_to_end(&mut got);
    let Some(end) = got.windows(4).position(|w| w == b"\r\n\r\n") else {
        panic!("no answer: {}", shown(&got));
    };
    let head: String = got[..end].iter().map(|&b| b as char).collect();
    let mut lines = head.split("\r\n");
    let status: u16 = lines
        .next()
        .unwrap()
        .split(' ')
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let mut hs = HashMap::new();
    for l in lines {
        let (k, v) = l.split_once(':').unwrap();
        hs.insert(k.trim().to_lowercase(), v.trim().to_string());
    }
    let mut data = got[end + 4..].to_vec();
    if method == "HEAD" {
        data.clear();
    } else if let Some(n) = hs
        .get("content-length")
        .and_then(|n| n.parse::<usize>().ok())
    {
        data.truncate(n);
    }
    (status, hs, data)
}

/// Every value of a header of an answer, in order.
fn all_of(q: u16, path: &str, headers: &[(&str, &str)], host: &str, name: &str) -> Vec<String> {
    let mut c = TcpStream::connect(("127.0.0.1", q)).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut out = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nAccept-Encoding: identity\r\n");
    for (k, v) in headers {
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    out.push_str("\r\n");
    c.write_all(out.as_bytes()).unwrap();
    let mut got = Vec::new();
    let _ = c.read_to_end(&mut got);
    let text: String = got.iter().map(|&b| b as char).collect();
    let head = text.split("\r\n\r\n").next().unwrap();
    head.split("\r\n")
        .skip(1)
        .filter_map(|l| l.split_once(':'))
        .filter(|(k, _)| k.trim().eq_ignore_ascii_case(name))
        .map(|(_, v)| v.trim().to_string())
        .collect()
}

/// TEXT sent as it is (its `\n` as `\r\n`), and MORE after it; all that comes back, to the end.
fn raw(q: u16, text: &str, more: &[u8]) -> Vec<u8> {
    let mut c = TcpStream::connect(("127.0.0.1", q)).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut bytes = text.replace('\n', "\r\n").into_bytes();
    bytes.extend_from_slice(more);
    let _ = c.write_all(&bytes);
    let mut data = Vec::new();
    let mut buf = [0u8; 65536];
    loop {
        match c.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => data.extend_from_slice(&buf[..n]),
        }
    }
    data
}

fn json_of(b: &[u8]) -> Value {
    serde_json::from_slice(b).unwrap_or_else(|e| panic!("{e}: {}", shown(b)))
}

fn after_head(b: &[u8]) -> Value {
    let end = b.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    json_of(&b[end + 4..])
}

fn status_of(b: &[u8]) -> String {
    String::from_utf8_lossy(b.split(|c| *c == b'\r').next().unwrap_or(b""))
        .get(9..12)
        .unwrap_or("")
        .to_string()
}

fn has(b: &[u8], what: &[u8]) -> bool {
    b.windows(what.len()).any(|w| w == what)
}

fn count(b: &[u8], what: &[u8]) -> usize {
    b.windows(what.len()).filter(|w| *w == what).count()
}

fn can_bind(ip: &str) -> bool {
    TcpListener::bind((ip, 0)).is_ok()
}

// ---------- Relay ----------

#[test]
fn test_which_pages_are_of_here_and_what_tailscale_hands_on_is_read_as_it_says_it() {
    let t = Relay::new();
    let (ways, used) = pages::serve_ways(Some(&served()));
    assert_eq!(
        (ways, used),
        (
            [(3080, 3080), (8000, 443), (7788, 7443)].into(),
            [3080, 443, 5197, 7443].into()
        )
    );
    // (only the whole of a plain http service on the loopback, over https, is a way to it; whatever else is said is no
    // way, and breaks nothing)
    let odd = json!({"TCP": {"1": {"HTTPS": true}, "2": {"HTTPS": true}, "3": {}, "4": {"HTTPS": true}, "5": {"HTTPS": true}, "x": {"HTTPS": true}, "6": 7, "٣": {"HTTPS": true}},
        "Web": {"h:1": {"Handlers": {"/api": {"Proxy": "http://127.0.0.1:1001"}}}, "h:2": {"Handlers": {"/": {"Proxy": "https+insecure://127.0.0.1:1002"}}}, "h:3": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:1003"}}},
                "h:4": {"Handlers": {"/": {"Proxy": "http://10.0.0.5:1004"}}}, "h:5": {"Handlers": {"/": {"Proxy": "http://localhost:1005/"}}}, "h:x": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:1006"}}}, "h:6": "no", "none": null, "h:7": {"Handlers": ["/"]},
                "h:٣": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:1007"}}}}});
    assert_eq!(
        pages::serve_ways(Some(&odd)),
        ([(1005, 5)].into(), [1, 2, 3, 4, 5, 6].into())
    );
    let ways: Vec<_> = [json!({}), Value::Null, json!({"TCP": 7, "Web": []}), json!({"Web": {"h:9": {"Handlers": {"/": {"Proxy": "http://[::1]:9000"}}}}, "TCP": {"9": {"HTTPS": true}}})]
        .iter()
        .map(|x| pages::serve_ways(Some(x)))
        .collect();
    assert_eq!(
        ways,
        vec![
            (HashMap::new(), Default::default()),
            (HashMap::new(), Default::default()),
            (HashMap::new(), Default::default()),
            ([(9000, 9)].into(), [9].into())
        ]
    );
    // (Tailscale not there, not answering, or answering what is no answer: nothing is known, which is not "nothing is
    // handed on")
    let s = t.served();
    assert_eq!(s.serve_config(true), Some(served()));
    t.asked.dumb.store(true, Ordering::SeqCst);
    assert_eq!(s.serve_config(true), None);
    t.asked.dumb.store(false, Ordering::SeqCst);
    t.asked.there.store(false, Ordering::SeqCst);
    assert_eq!(s.serve_config(true), None);
    t.asked.there.store(true, Ordering::SeqCst);
    // (a page of here: http or https, of this machine's loopback or of the network it stands in; what is out on the
    // web is not)
    let near = Near::new(t.resolve());
    let w = |u: Value| {
        near.way_to(&u)
            .map(|t| json!([t.0, t.1, t.2]))
            .unwrap_or(Value::Null)
    };
    let got: Vec<Value> = [
        "http://127.0.0.1:8790/x?y=1",
        "http://localhost:3000",
        "http://LOCALHOST/",
        "https://127.0.0.1:8443/",
        "http://[::1]:5173/",
        "https://app.localhost/",
        "http://192.168.1.5:3000/",
        "https://10.2.3.4/",
        "http://100.64.3.2:8790/",
        "http://169.254.7.7/",
        "http://[fd00::7]:81/",
    ]
    .iter()
    .map(|u| w(json!(u)))
    .collect();
    assert_eq!(
        got,
        vec![
            json!(["http", "127.0.0.1", 8790]),
            json!(["http", "localhost", 3000]),
            json!(["http", "localhost", 80]),
            json!(["https", "127.0.0.1", 8443]),
            json!(["http", "[::1]", 5173]),
            json!(["https", "app.localhost", 443]),
            json!(["http", "192.168.1.5", 3000]),
            json!(["https", "10.2.3.4", 443]),
            json!(["http", "100.64.3.2", 8790]),
            json!(["http", "169.254.7.7", 80]),
            json!(["http", "[fd00::7]", 81])
        ]
    );
    let got: Vec<Value> = [
        json!("http://192.0.2.8/"),
        json!("https://[2001:db8::8888]/"),
        json!("http://[::ffff:192.0.2.8]/"),
        json!("http://u:p@127.0.0.1:1/"),
        json!("ftp://127.0.0.1/"),
        json!("javascript:alert(1)"),
        json!("http://2130706433/"),
        json!("http://127.1/"),
        json!("http://0x7f.1/"),
        json!(""),
        Value::Null,
        json!(7),
    ]
    .into_iter()
    .map(w)
    .collect();
    assert_eq!(got, vec![Value::Null; 12]);
    // (a name: where it is at is looked up, and it is of here only when all of that is)
    t.looked.lock().unwrap().clear();
    let got: Vec<Value> = [
        "nas.home.example",
        "both.example",
        "public.example",
        "six.home.example",
        "nowhere.example",
        "nas.home.example",
    ]
    .iter()
    .map(|h| w(json!(format!("http://{h}:8080/"))))
    .collect();
    assert_eq!(
        got,
        vec![
            json!(["http", "nas.home.example", 8080]),
            Value::Null,
            Value::Null,
            json!(["http", "six.home.example", 8080]),
            Value::Null,
            json!(["http", "nas.home.example", 8080])
        ]
    );
    let r = t.resolve();
    let looked = t
        .looked
        .lock()
        .unwrap()
        .iter()
        .filter(|h| *h == "nas.home.example")
        .count();
    assert_eq!(
        (
            looked,
            pages::near_addrs("both.example", 80, &r),
            pages::near_addrs("nas.home.example", 80, &r),
            pages::near_addrs("localhost", 80, &r),
            pages::near_addrs("192.0.2.8", 80, &r),
            pages::near_addrs("[::1]", 80, &r)
        ),
        (
            1,
            vec![],
            vec![(libc::AF_INET, "192.168.1.9".into())],
            vec![
                (libc::AF_INET, "127.0.0.1".into()),
                (libc::AF_INET6, "::1".into())
            ],
            vec![],
            vec![(libc::AF_INET6, "::1".into())]
        )
    );
    // (what was kept of the pages passed on is anybody's to write who runs as this user: only what is such a page, by a
    // port that can be one, a dozen at most)
    let good = json!({"http://127.0.0.1:8790": {"q": 28790, "front": 8790, "made": 5.0}, "https://nas.home.example:8443": {"q": 28443, "front": 0, "made": 6}});
    let bad = json!({"ftp://127.0.0.1:21": {"q": 20021}, "http://127.0.0.1": {"q": 20080}, "http://127.0.0.1:99999": {"q": 29999}, "http://127.0.0.1:0": {"q": 20000}, "http://127.0.0.1:81": {"q": 81}, "http://127.0.0.1:82": {"q": "20082"}, "http://127.0.0.1:83": {"q": true},
        "http://127.0.0.1:84": "x", "http://127.0.0.1:٣": {"q": 20003}, "http://EVIL host:85": {"q": 20085}, "http://127.0.0.1:86": {"q": 20086, "front": -1}, "http://127.0.0.1:87/x": {"q": 20087}, "8790": {"q": 28790}});
    let mut both = bad.as_object().unwrap().clone();
    both.extend(good.as_object().unwrap().clone());
    std::fs::write(t.relays(), Value::Object(both).to_string()).unwrap();
    let read: Vec<Value> = pages::relays_read(&t.relays())
        .into_iter()
        .map(|(k, v)| json!([k, {"q": v.q, "front": v.front, "made": v.made, "to": [v.to.0, v.to.1, v.to.2]}]))
        .collect();
    assert_eq!(
        py::dumps(&json!(read), true),
        py::dumps(
            &json!([["http://127.0.0.1:8790", {"q": 28790, "front": 8790, "made": 5.0, "to": ["http", "127.0.0.1", 8790]}],
            ["https://nas.home.example:8443", {"q": 28443, "front": 0, "made": 6, "to": ["https", "nas.home.example", 8443]}]]),
            true
        )
    );
    let many: Map<String, Value> = (0..40)
        .map(|i| {
            (
                format!("http://127.0.0.1:{}", 3000 + i),
                json!({"q": 23000 + i}),
            )
        })
        .collect();
    std::fs::write(t.relays(), Value::Object(many).to_string()).unwrap();
    assert_eq!(pages::relays_read(&t.relays()).len(), pages::RELAYS_MAX);
    for junk in [
        "[1, 2]".to_string(),
        "\"x\"".into(),
        "not json".into(),
        "[".repeat(100000),
        json!({"http://127.0.0.1:1": {"q": 20001}, "pad": "x".repeat(70000)}).to_string(),
    ] {
        std::fs::write(t.relays(), &junk).unwrap();
        assert!(
            pages::relays_read(&t.relays()).is_empty(),
            "{}",
            py::head(&junk, 20)
        );
    }
    std::fs::remove_file(t.relays()).unwrap();
    assert!(pages::relays_read(&t.relays()).is_empty());
}

#[test]
fn test_a_page_is_passed_on_by_the_deck_itself_and_tailscale_is_asked_only_for_https() {
    let t = Relay::new();
    let d = t.deck(json!({}), false);
    let (bx, name, key) = (
        "http://box:7788",
        format!("https://{HOST}:7443"),
        "http://127.0.0.1:8790",
    );
    *t.net.ips.lock().unwrap() = vec!["127.0.0.1".into()]; // (the tailnet address, for the test: one this machine can listen on)
    // (no page of here, or the deck itself: nothing to say, whoever asks)
    let got: Vec<Value> = [
        "https://example.invalid/",
        "http://192.0.2.8:3000/",
        "http://127.0.0.1:7788/",
        &format!("https://{HOST}:7443/x"),
        "nonsense",
        "",
    ]
    .iter()
    .map(|u| way(&d, u, bx))
    .collect();
    assert_eq!(got, vec![json!({}); 6]);
    let got: Vec<bool> = [
        format!("https://{HOST}:7443/"),
        format!("https://{HOST}/"),
        "http://box:7788/".into(),
        "http://127.0.0.9:7788/".into(),
        "http://localhost:7443/".into(),
        "http://127.0.0.1:8790/".into(),
        "http://192.168.1.5:7788/".into(),
        format!("https://{HOST}:8790/"),
    ]
    .iter()
    .map(|u| d.is_deck(u))
    .collect();
    assert_eq!(got, [vec![true; 5], vec![false; 3]].concat());
    // (reached by a name the deck listens under, by plain http: it can be passed on. By https, a way the person set up
    // themselves straight to a page of the loopback is used as it is)
    assert_eq!(
        (
            way(&d, "http://127.0.0.1:8790/", bx),
            way(&d, "https://192.168.1.5:8443/", bx),
            way(&d, "http://127.0.0.1:3080/a/b?c=1#d", &name),
            way(&d, "http://127.0.0.1:8790/", &name),
            way(&d, "http://192.168.1.5:3080/", &name)
        ),
        (
            json!({"relay": "can"}),
            json!({"relay": "can"}),
            json!({"through": format!("https://{HOST}:3080/a/b?c=1#d"), "mine": false}),
            json!({"relay": "can"}),
            json!({"relay": "can"})
        )
    );
    // (the deck's address as the browser has it is taken only as what it is: by a name the deck is reached by, and
    // nothing more to it)
    let mut got: Vec<Value> = [
        "http://elsewhere.example:7788",
        "https://elsewhere.example",
        "https://box:7443",
        &format!("https://{HOST}.:7443"),
        &format!("https://x@{HOST}:7443"),
        &format!("https://{HOST}:bad"),
        &format!("https://{HOST}:7443/path"),
        &format!("https://{HOST}:7443/?q=1"),
        "ftp://127.0.0.1",
        "http://[::1]:7788",
        "http://100.64.0.9:7788",
        "",
        "nonsense",
        "http://[::1",
        "None",
        "7",
    ]
    .iter()
    .map(|o| way(&d, "http://127.0.0.1:8790/", o))
    .collect();
    got.push(json!(
        relay(
            &d,
            "http://127.0.0.1:8790/",
            true,
            "https://elsewhere.example"
        )
        .0
    ));
    assert_eq!(
        got,
        [vec![json!({"relay": "no"}); 16], vec![json!(false)]].concat()
    );
    assert!(d.seen().is_empty() && t.asked.asked().is_empty());
    let got: Vec<Value> = [
        format!("HTTPS://{}:7443", HOST.to_uppercase()),
        "HTTP://BOX:7788".into(),
        format!("http://{HOST}:7788"),
        "http://127.0.0.1:7788".into(),
        "http://localhost:7788".into(),
    ]
    .iter()
    .map(|o| way(&d, "http://127.0.0.1:8790/", o))
    .collect();
    assert_eq!(got, vec![json!({"relay": "can"}); 5]);
    // (passed on: one port more of the deck's own, listened on; nothing is asked of Tailscale for a browser that came by
    // http)
    let (ok, r) = relay(&d, "http://127.0.0.1:8790/console?x=1", true, bx);
    let q = q_of(&d, key);
    assert_eq!(
        (
            ok,
            r,
            q >= 20000,
            // (the Python's test says `q % 10000 == 8790`: true of the first four only)
            tries(8790).contains(&i64::from(q)),
            seen(&d, key).unwrap().servers,
            t.asked.asked(),
            kept(&t.relays())[key].q
        ),
        (
            true,
            json!({"msg": "", "through": format!("http://box:{q}/console?x=1"), "mine": true}),
            true,
            true,
            vec!["127.0.0.1".to_string()],
            vec![],
            q
        )
    );
    assert_eq!(
        (
            relay(&d, "http://127.0.0.1:8790/other", true, bx).1["through"].clone(),
            d.seen().len(),
            way(&d, "http://127.0.0.1:8790/", "http://127.0.0.1:7788")
        ),
        (
            json!(format!("http://box:{q}/other")),
            1,
            json!({"through": format!("http://127.0.0.1:{q}/"), "mine": true})
        )
    );
    TcpStream::connect(("127.0.0.1", q)).unwrap(); // (it listens)
    // (the same port by another name of the machine is another page: `localhost` may be where 127.0.0.1 is not)
    let ok = relay(&d, "http://localhost:8790/", true, bx).0;
    let keys: Vec<String> = d.seen().into_iter().map(|(k, _)| k).collect();
    assert_eq!(
        (ok, keys, q_of(&d, "http://localhost:8790") != q),
        (
            true,
            vec![key.to_string(), "http://localhost:8790".into()],
            true
        )
    );
    d.through_close("http://localhost:8790");
    // (where the deck could not listen on the address the browser came by, it says so, and gives no address that leads
    // nowhere)
    if !can_bind("127.0.0.2") {
        *t.net.ips.lock().unwrap() = vec!["127.0.0.1".into(), "127.0.0.2".into()];
        assert_eq!(
            (
                way(&d, "http://127.0.0.1:8790/", "http://127.0.0.2:7788"),
                relay(&d, "http://127.0.0.1:8790/", true, "http://127.0.0.2:7788").0,
                seen(&d, key).is_some(),
                relay(&d, "http://127.0.0.1:4100/", true, "http://127.0.0.2:7788").0,
                seen(&d, "http://127.0.0.1:4100").is_some()
            ),
            (json!({"relay": "can"}), false, true, false, false)
        );
        *t.net.ips.lock().unwrap() = vec!["127.0.0.1".into()];
    }
    // (the same page for a browser that came by https: Tailscale is asked to stand in front of that one port, by the
    // page's own number where it is free)
    assert_eq!(
        way(&d, "http://127.0.0.1:8790/", &name),
        json!({"relay": "can"})
    );
    let (ok, r) = relay(
        &d,
        "http://127.0.0.1:8790/console",
        true,
        &format!("HTTPS://{}:7443", HOST.to_uppercase()),
    );
    assert_eq!(
        (
            ok,
            r,
            t.asked.asked(),
            seen(&d, key).unwrap().front,
            kept(&t.relays())[key].front
        ),
        (
            true,
            json!({"msg": "", "through": format!("https://{HOST}:8790/console"), "mine": true}),
            vec![vec![
                "--bg".to_string(),
                "--https=8790".into(),
                format!("http://127.0.0.1:{q}")
            ]],
            8790,
            8790
        )
    );
    // (there already: nothing asked again; and still there by http)
    assert_eq!(
        (
            relay(&d, "http://127.0.0.1:8790/", true, &name).0,
            t.asked.asked().len(),
            way(&d, "http://127.0.0.1:8790/", bx)["through"].clone()
        ),
        (true, 1, json!(format!("http://box:{q}/")))
    );
    // (a page whose own number Tailscale has in use, or a small one: another number in front. A page of the network, by
    // https: the same)
    t.asked.cfg.lock().unwrap()["TCP"]["22090"] = json!({"TCPForward": "127.0.0.1:1"});
    let got: Vec<Value> = [
        "http://localhost:22090/",
        "http://127.0.0.1:80/",
        "https://192.168.1.5:8443/admin",
    ]
    .iter()
    .map(|u| relay(&d, u, true, &name).1["through"].clone())
    .collect();
    // (the number in front, as it is looked for: the page's own from 1024 on where Tailscale has it free, then
    // 50000, 40000 and 30000 with the page's last four digits, and never the port the page is passed on by. Which
    // port that is, is the machine's of the moment (`tries`): another program may have the first of them)
    let front_of = |key: &str, p: i64, used: &[i64]| -> i64 {
        let q = i64::from(q_of(&d, key));
        let mut all: Vec<i64> = if p >= 1024 { vec![p] } else { vec![] };
        all.extend([50000, 40000, 30000].iter().map(|k| k + p % 10000));
        all.into_iter()
            .find(|c| *c != q && !used.contains(c))
            .unwrap()
    };
    assert_eq!(
        got,
        vec![
            json!(format!(
                "https://{HOST}:{}/",
                front_of("http://localhost:22090", 22090, &[22090])
            )),
            json!(format!(
                "https://{HOST}:{}/",
                front_of("http://127.0.0.1:80", 80, &[])
            )),
            json!(format!("https://{HOST}:8443/admin"))
        ]
    );
    let fronts: Vec<String> = t.asked.asked()[1..]
        .iter()
        .map(|a| a.last().unwrap().clone())
        .collect();
    let want: Vec<String> = [
        "http://localhost:22090",
        "http://127.0.0.1:80",
        "https://192.168.1.5:8443",
    ]
    .iter()
    .map(|k| format!("http://127.0.0.1:{}", q_of(&d, k)))
    .collect();
    assert_eq!(fronts, want);
    // (… and never a number that is the deck's own, or one a page is passed on by: a page elsewhere may well have the
    // deck's)
    let other = q_of(&d, "http://127.0.0.1:80");
    let got: Vec<Value> = [
        "http://192.168.1.5:7788/".to_string(),
        "http://192.168.1.5:7443/".into(),
        format!("http://192.168.1.6:{other}/"),
    ]
    .iter()
    .map(|u| relay(&d, u, true, &name).1["through"].clone())
    .collect();
    // (the last: its own number is a page's passing-on port, and the next is that page's front)
    assert_eq!(
        got,
        vec![
            json!(format!("https://{HOST}:57788/")),
            json!(format!("https://{HOST}:57443/")),
            json!(format!("https://{HOST}:{}/", 40000 + other % 10000))
        ]
    );
    for u in [
        "http://192.168.1.5:7788/".to_string(),
        "http://192.168.1.5:7443/".into(),
        format!("http://192.168.1.6:{other}/"),
        "https://192.168.1.5:8443/".into(),
    ] {
        assert_eq!(relay(&d, &u, false, &name), (true, json!("")));
    }
    // (two at once ask for the same page: one front, not two)
    t.asked.asked.lock().unwrap().clear();
    let got: Vec<(bool, Value)> = std::thread::scope(|s| {
        let a: Vec<_> = (0..2)
            .map(|_| s.spawn(|| relay(&d, "http://127.0.0.1:8723/", true, &name)))
            .collect();
        a.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let throughs: std::collections::HashSet<String> =
        got.iter().map(|g| g.1["through"].to_string()).collect();
    assert_eq!(
        (
            got.iter().map(|g| g.0).collect::<Vec<_>>(),
            throughs.len(),
            t.asked.asked()
        ),
        (
            vec![true, true],
            1,
            vec![vec![
                "--bg".to_string(),
                "--https=8723".into(),
                format!("http://127.0.0.1:{}", q_of(&d, "http://127.0.0.1:8723"))
            ]]
        )
    );
    // (Tailscale takes no change from this user: what to do about it, alone and short, not Tailscale's own words; what
    // was begun for it is undone)
    *t.asked.refuse.lock().unwrap() = "Access denied: serve config denied".into();
    let (ok, why) = relay(&d, "http://127.0.0.1:4000/", true, &name);
    let why = why.as_str().unwrap().to_string();
    assert!(
        [
            "没有转成：这台电脑的 Tailscale 只接受 root 的设置。在这台电脑上运行一次 sudo tailscale set --operator=$USER ，之后 Sturnus 自己就能把页面转过来，不用再运行。",
            "Not passed on: Tailscale on this machine takes settings from root only. Run sudo tailscale set --operator=$USER on it once; after that Sturnus passes pages on by itself.",
        ]
        .contains(&why.as_str()),
        "{why}"
    );
    assert_eq!(
        (
            ok,
            why.contains("denied"),
            seen(&d, "http://127.0.0.1:4000").is_some(),
            kept(&t.relays()).contains_key("http://127.0.0.1:4000")
        ),
        (false, false, false, false)
    );
    // (another refusal is said as Tailscale says it, and nothing more)
    *t.asked.refuse.lock().unwrap() = "serve: no such certificate".into();
    let (ok, why) = relay(&d, "http://127.0.0.1:4000/", true, &name);
    let why = why.as_str().unwrap().to_string();
    assert!(
        !ok && why.contains("serve: no such certificate") && !why.contains("--operator"),
        "{why}"
    );
    assert!(seen(&d, "http://127.0.0.1:4000").is_none());
    t.asked.refuse.lock().unwrap().clear();
    // (Tailscale cannot be asked what it hands on: nothing of its is taken for free, and nothing is asked of it)
    t.asked.asked.lock().unwrap().clear();
    t.asked.dumb.store(true, Ordering::SeqCst);
    assert_eq!(
        (
            relay(&d, "http://127.0.0.1:5197/", true, &name).0,
            t.asked.asked(),
            seen(&d, "http://127.0.0.1:5197").is_some()
        ),
        (false, vec![], false)
    );
    // (… and nothing is said to be stopped that may still be there)
    assert_eq!(
        (
            relay(&d, "http://127.0.0.1:8790/", false, &name).0,
            seen(&d, key).is_some(),
            seen(&d, key).unwrap().front
        ),
        (false, true, 8790)
    );
    t.asked.dumb.store(false, Ordering::SeqCst);
    *t.asked.refuse.lock().unwrap() = "cannot".into();
    assert_eq!(
        (
            relay(&d, "http://127.0.0.1:8790/", false, &name).0,
            seen(&d, key).is_some(),
            t.asked.asked()
        ),
        (
            false,
            true,
            vec![vec!["--https=8790".to_string(), "off".into()]]
        )
    );
    t.asked.refuse.lock().unwrap().clear();
    // (no longer passed on: the deck stops listening, and takes away what it asked of Tailscale; what the person set up,
    // or made their own since, is theirs)
    t.asked.asked.lock().unwrap().clear();
    t.asked.cfg.lock().unwrap()["Web"][format!("{HOST}:50080")]["Handlers"]["/"]["Proxy"] =
        json!("http://127.0.0.1:9999"); // (the person pointed this one elsewhere)
    let got = (
        relay(&d, "http://127.0.0.1:8790/", false, &name),
        relay(&d, "http://127.0.0.1:80/", false, &name),
        relay(&d, "http://127.0.0.1:3080/", false, &name),
        relay(&d, "http://127.0.0.1:9999/", false, bx),
    );
    assert_eq!(
        (
            got,
            t.asked.asked(),
            seen(&d, key).is_some(),
            seen(&d, "http://127.0.0.1:80").is_some(),
            t.asked.cfg.lock().unwrap()["TCP"].get("50080").is_some(),
            way(&d, "http://127.0.0.1:3080/", &name)["mine"].clone()
        ),
        (
            (
                (true, json!("")),
                (true, json!("")),
                (true, json!("")),
                (true, json!(""))
            ),
            vec![vec!["--https=8790".to_string(), "off".into()]],
            false,
            false,
            true,
            json!(false)
        )
    );
    let mut gone = false;
    for _ in 0..50 {
        match TcpStream::connect_timeout(
            &format!("127.0.0.1:{q}").parse().unwrap(),
            Duration::from_millis(200),
        ) {
            Ok(_) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => {
                gone = true;
                break;
            }
        }
    }
    assert!(gone, "it still listens");
    // (it cannot be kept: passed on all the same while the deck runs, and stopped all the same)
    let stuck = t.dir.join("a-file");
    std::fs::write(&stuck, "").unwrap();
    let unkept = Pages::new(
        Arc::new(Config::load_at(&t.dir.join("config-7788.json"))),
        t.net.clone(),
        t.served(),
        Arc::new(Near::new(t.resolve())),
        access(&t.dir),
        stuck.join("relays.json"),
        false,
        Times::default(),
    );
    assert_eq!(
        (
            relay(&unkept, "http://127.0.0.1:4200/", true, bx).0,
            relay(&unkept, "http://127.0.0.1:4200/", false, bx),
            seen(&unkept, "http://127.0.0.1:4200").is_some()
        ),
        (true, (true, json!("")), false)
    );
    // (a dozen at most: one more, and the one longest unused makes way, with what Tailscale stood in front of it; when
    // Tailscale cannot be asked to take that away, nothing makes way)
    let have = d.seen().len();
    for i in 0..pages::RELAYS_MAX - have {
        assert!(relay(&d, &format!("http://127.0.0.1:{}/", 5000 + i), true, bx).0);
    }
    for (i, (k, _)) in d.seen().into_iter().enumerate() {
        d.set_at(&k, 1000.0 + i as f64);
    }
    let fronted: Vec<String> = d
        .seen()
        .into_iter()
        .filter(|(_, s)| s.front != 0)
        .map(|(k, _)| k)
        .collect();
    d.set_at(&fronted[0], 1.0); // (the longest unused: one with a front)
    t.asked.asked.lock().unwrap().clear();
    t.asked.dumb.store(true, Ordering::SeqCst);
    assert_eq!(
        (
            relay(&d, "http://127.0.0.1:6000/", true, bx).0,
            d.seen().len(),
            seen(&d, &fronted[0]).is_some(),
            t.asked.asked()
        ),
        (false, pages::RELAYS_MAX, true, vec![])
    );
    t.asked.dumb.store(false, Ordering::SeqCst);
    let gone = seen(&d, &fronted[0]).unwrap().front;
    assert_eq!(
        (
            relay(&d, "http://127.0.0.1:6000/", true, bx).0,
            d.seen().len(),
            seen(&d, &fronted[0]).is_some(),
            seen(&d, "http://127.0.0.1:6000").is_some(),
            t.asked.asked()
        ),
        (
            true,
            pages::RELAYS_MAX,
            false,
            true,
            vec![vec![format!("--https={gone}"), "off".into()]]
        )
    );
    // (kept: a deck started again passes the same pages on by the same ports; the deck removed: what it asked of
    // Tailscale is taken away, none of the person's)
    let kept_q: HashMap<String, u16> = kept(&t.relays())
        .into_iter()
        .map(|(k, v)| (k, v.q))
        .collect();
    let live_q: HashMap<String, u16> = d.seen().into_iter().map(|(k, s)| (k, s.q)).collect();
    assert_eq!(kept_q, live_q);
    let mut fronts: Vec<u16> = d
        .seen()
        .into_iter()
        .filter(|(_, s)| s.front != 0)
        .map(|(_, s)| s.front)
        .collect();
    fronts.sort();
    t.asked.asked.lock().unwrap().clear();
    pages::relays_off(&t.relays(), &t.served()).unwrap();
    let mut asked: Vec<u16> = t
        .asked
        .asked()
        .iter()
        .map(|a| a[0].split('=').nth(1).unwrap().parse().unwrap())
        .collect();
    asked.sort();
    let mut tcp: Vec<String> = t.asked.cfg.lock().unwrap()["TCP"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    tcp.sort();
    assert_eq!(
        (
            asked,
            t.asked.asked().iter().all(|a| a[1] == "off"),
            kept(&t.relays()).is_empty(),
            tcp
        ),
        (
            fronts,
            true,
            true,
            vec![
                "22090".to_string(),
                "3080".into(),
                "443".into(),
                "50080".into(),
                "5197".into(),
                "7443".into()
            ]
        )
    );
    // (a port another program has by now is not taken from under it, by whatever name of the machine it listens)
    let theirs = TcpListener::bind("127.0.0.1:0").unwrap();
    let theirs_q = theirs.local_addr().unwrap().port();
    std::fs::write(
        t.relays(),
        json!({"http://127.0.0.1:8790": {"q": theirs_q, "front": 0, "made": 1}}).to_string(),
    )
    .unwrap();
    let late = t.deck(json!({}), false);
    late.through_keep();
    assert_eq!(
        (
            seen(&late, "http://127.0.0.1:8790").unwrap().servers,
            way(&late, "http://127.0.0.1:8790/", "http://127.0.0.1:7788")
        ),
        (Vec::<String>::new(), json!({"relay": "can"}))
    );
    d.close_all();
    late.close_all();
}

#[test]
fn test_a_page_that_lets_the_deck_show_it_lets_this_deck_by_whichever_address_a_browser_has_for_it()
{
    let t = Relay::new();
    *t.net.ips.lock().unwrap() = vec!["100.64.0.9".into()];
    let owns = pages::deck_origins(7788, 7443, Some(HOST), &t.net.ips.lock().unwrap());
    assert_eq!(
        owns,
        vec![
            "http://127.0.0.1:7788",
            "http://localhost:7788",
            &format!("http://{HOST}:7788"),
            "http://box:7788",
            "http://100.64.0.9:7788",
            &format!("https://{HOST}:7443")
        ]
    );
    let (now, page) = (format!("https://{HOST}:7443"), "http://127.0.0.1:22090");
    let passed = |v: &str| pages::frame_passed(v, &owns, page, &now).unwrap();
    // (it names the deck by an address of the deck's own, and not by the one this browser has: that one is added.
    // Nothing else of what it says is touched)
    let mine = "frame-ancestors http://127.0.0.1:7788 http://localhost:7788";
    assert_eq!(
        (
            passed(mine),
            passed(&format!("default-src 'self'; {mine}; img-src *")),
            passed(&format!("script-src 'none', {mine} ;report-uri /r"))
        ),
        (
            format!("{mine} {now}"),
            format!("default-src 'self'; {mine} {now}; img-src *"),
            format!("script-src 'none', {mine} {now};report-uri /r")
        )
    );
    // (it lets this browser's address in already, lets nobody in, only itself, or somebody who is not the deck: as it
    // says)
    for v in [
        format!("frame-ancestors {now}"),
        "frame-ancestors *".into(),
        "frame-ancestors 'none'".into(),
        "frame-ancestors 'self'".into(),
        "frame-ancestors https://other.example http://127.0.0.1:9999".into(),
        "default-src 'self'".into(),
        "frame-ancestors".into(),
        String::new(),
        "frame-ancestors 'none'".into(),
    ] {
        assert_eq!(passed(&v), v, "{v}");
    }
    // (two policies: each is its own, and the one that lets nobody in still does)
    assert_eq!(
        passed(&format!("frame-ancestors 'none', {mine}")),
        format!("frame-ancestors 'none', {mine} {now}")
    );
    // (NOW is the deck's own word for itself, never what a browser says: see deck_now)
    assert_eq!(
        pages::frame_passed(mine, &owns, page, "https://evil.example").unwrap(),
        format!("{mine} https://evil.example")
    );
    // (the probe says both: whether it lets the address asked from in, and, for a page the deck may pass on, whether it
    // lets the deck in by any of its addresses)
    let p = Page::start();
    let q = |v: &str| py::url_quote(v, "");
    let url = |v: &str| json!(format!("http://127.0.0.1:{}/framed/{}", p.port, q(v)));
    let none: Vec<String> = Vec::new();
    let r = resolve();
    let got: Vec<(Value, Value, Value)> = [
        (mine.to_string(), now.clone(), &owns),
        (mine.into(), "http://127.0.0.1:7788".into(), &owns),
        (mine.into(), now.clone(), &none),
        ("frame-ancestors 'none'".into(), now.clone(), &owns),
        (
            "frame-ancestors https://other.example".into(),
            now.clone(),
            &owns,
        ),
        (format!("frame-ancestors {now}"), now.clone(), &owns),
    ]
    .iter()
    .map(|(v, o, w)| {
        let r = pages::web_probe(&url(v), &json!(o), true, w, &r);
        (
            r["ok"].clone(),
            r["why"].clone(),
            r.get("own").cloned().unwrap_or(Value::Null),
        )
    })
    .collect();
    assert_eq!(
        got,
        vec![
            (json!(false), json!("framing"), json!(true)),
            (json!(true), json!(""), Value::Null),
            (json!(false), json!("framing"), Value::Null),
            (json!(false), json!("framing"), Value::Null),
            (json!(false), json!("framing"), Value::Null),
            (json!(true), json!(""), Value::Null)
        ]
    );
    // (… and what is passed on says it in the address the browser has for the deck: by https through tailscale serve,
    // by plain http to a name of the machine; with what else the page says left as it is)
    let srv = t.through(
        ("http", "127.0.0.1", p.port),
        8,
        pages::THROUGH_WAIT,
        pages::THROUGH_TIMEOUT,
    );
    let tq = srv.addr.port();
    let via = [
        ("Cookie", "deck=good"),
        ("X-Forwarded-For", "100.64.0.7"),
        ("X-Forwarded-Host", &format!("{HOST}:22090")),
        ("X-Forwarded-Proto", "https"),
        ("Tailscale-User-Login", OWNER),
    ];
    let via: Vec<(&str, &str)> = via.iter().map(|(k, v)| (*k, *v)).collect();
    let csp = |path: &str, headers: &[(&str, &str)], host: &str| {
        (
            all_of(tq, path, headers, host, "Content-Security-Policy"),
            all_of(tq, path, headers, host, "X-Frame-Options"),
        )
    };
    assert_eq!(
        csp(
            &format!("/framed/{}", q(mine)),
            &via,
            &format!("{HOST}:22090")
        ),
        (
            vec![format!("{mine} {now}"), "default-src 'self'".into()],
            vec!["DENY".to_string()]
        )
    );
    let good = [("Cookie", "deck=good")];
    assert_eq!(
        csp(
            &format!("/framed/{}", q(mine)),
            &good,
            &format!("127.0.0.1:{tq}")
        )
        .0,
        vec![mine.to_string(), "default-src 'self'".into()]
    ); // (asked by the address it names already)
    assert_eq!(
        csp(
            &format!("/framed/{}", q(mine)),
            &good,
            &format!("localhost:{tq}")
        )
        .0,
        vec![mine.to_string(), "default-src 'self'".into()]
    );
    let only = "frame-ancestors http://127.0.0.1:7788";
    assert_eq!(
        csp(
            &format!("/framed/{}", q(only)),
            &good,
            &format!("localhost:{tq}")
        )
        .0,
        vec![
            format!("{only} http://localhost:7788"),
            "default-src 'self'".into()
        ]
    );
    // (it does not let the deck in: it is not made to)
    assert_eq!(
        csp(
            &format!("/framed/{}", q("frame-ancestors https://other.example")),
            &via,
            &format!("{HOST}:22090")
        )
        .0,
        vec![
            "frame-ancestors https://other.example".to_string(),
            "default-src 'self'".into()
        ]
    );
}

#[test]
fn test_what_is_under_way_ends_with_the_passing_on() {
    let t = Relay::new();
    let p = Page::start();
    let d = t.deck(json!({}), false);
    let (me, url) = (
        "http://127.0.0.1:7788",
        format!("http://127.0.0.1:{}/stream", p.port),
    );
    let (ok, _) = relay(&d, &url, true, me);
    let key = format!("http://127.0.0.1:{}", p.port);
    let q = q_of(&d, &key);
    d.set_at(&key, 0.0);
    let mut c = TcpStream::connect(("127.0.0.1", q)).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    c.write_all(
        format!("GET /stream HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\n\r\n")
            .as_bytes(),
    )
    .unwrap();
    let mut first = Vec::new();
    let mut buf = [0u8; 4096];
    while !has(&first, b"data: one") {
        let n = c.read(&mut buf).unwrap();
        first.extend_from_slice(&buf[..n]);
    }
    // (… and its use is noted: the one longest unused is the one that makes way)
    let s = seen(&d, &key).unwrap();
    assert_eq!(
        (ok, s.live, sturnus_base::now() - s.at < 5.0),
        (true, 2, true)
    );
    let began = Instant::now();
    assert_eq!(relay(&d, &url, false, me), (true, json!("")));
    let mut rest = Vec::new();
    loop {
        match c.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => rest.extend_from_slice(&buf[..n]),
        }
    }
    // (ended at once: the page was not waited for)
    assert_eq!(
        (rest, began.elapsed() < Duration::from_secs(3)),
        (Vec::<u8>::new(), true)
    );
    p.set();
}

/// Where the deck is reached by https, a page it passes on is not to be had by the machine's tailnet address in the
/// plain: it is listened for on this machine alone, and Tailscale's https stands in front of it.
#[test]
fn a_page_is_not_passed_on_in_the_plain_where_the_deck_has_https() {
    let t = Relay::new();
    *t.net.ips.lock().unwrap() = vec!["100.64.0.9".into()];
    let own = vec!["127.0.0.1".to_string()];
    let both = [own.clone(), vec!["100.64.0.9".into()]].concat();
    for (cfg, ips) in [
        (json!({}), &both),
        (json!({"https": false}), &both),
        (json!({"https": true}), &own),
        (json!({"https": true, "host": "100.64.0.9"}), &both),
        (json!({"https": true, "tailnet": false}), &own),
        (json!({"tailnet": false}), &own),
    ] {
        assert_eq!(&t.deck(cfg.clone(), false).listen_ips(), ips, "{cfg}");
    }
}

#[test]
fn test_a_deck_to_try_things_on_passes_on_only_on_its_own_machine_and_asks_nothing_of_tailscale() {
    let t = Relay::new();
    let d = t.deck(json!({"port": 7821, "tailnet": false}), true);
    let (name, key) = (format!("https://{HOST}:7443"), "http://127.0.0.1:8790");
    let mut got: Vec<Value> = [name.as_str(), "http://box:7821", "http://127.0.0.1:7821"]
        .iter()
        .map(|o| way(&d, "http://127.0.0.1:3080/", o))
        .collect();
    got.push(json!(relay(&d, "http://127.0.0.1:8790/", true, &name).0));
    got.push(json!(
        relay(&d, "http://127.0.0.1:8790/", true, "http://box:7821").0
    ));
    got.push(json!(d.seen().len()));
    assert_eq!(
        got,
        vec![
            json!({"relay": "no"}),
            json!({"relay": "no"}),
            json!({"relay": "can"}),
            json!(false),
            json!(false),
            json!(0)
        ]
    );
    let (ok, r) = relay(&d, "http://127.0.0.1:8790/", true, "http://127.0.0.1:7821");
    let q = q_of(&d, key);
    assert_eq!(
        (
            ok,
            r["through"].clone(),
            seen(&d, key).unwrap().servers,
            relay(&d, "http://127.0.0.1:8790/", false, "http://127.0.0.1:7821"),
            t.asked.asked()
        ),
        (
            true,
            json!(format!("http://127.0.0.1:{q}/")),
            vec!["127.0.0.1".to_string()],
            (true, json!("")),
            vec![]
        )
    );
}

#[test]
fn test_what_is_passed_on_goes_to_the_one_signed_in_as_the_page_gives_it_and_to_nobody_else() {
    let t = Relay::new();
    let p = Page::start();
    let srv = t.through(
        ("http", "127.0.0.1", p.port),
        8,
        pages::THROUGH_WAIT,
        pages::THROUGH_TIMEOUT,
    );
    let q = srv.addr.port();
    let port = p.port;
    // (not signed in to the deck, or signed in elsewhere; or asking by a name that is not this machine's: nothing of the
    // page, and the page is not even asked)
    let evil = format!("evil.example:{q}");
    let got: Vec<u16> = [
        (vec![], None),
        (vec![("Cookie", "deck=bad")], None),
        (vec![("Cookie", "app=1")], None),
        (vec![("Cookie", "deck=good")], Some(evil.as_str())),
        (
            vec![("Cookie", "deck=good"), ("X-Forwarded-For", "203.0.113.9")],
            None,
        ),
    ]
    .iter()
    .map(|(h, host)| ask(q, "GET", "/hello", h, None, *host).0)
    .collect();
    assert_eq!((got, p.got().len()), (vec![401; 5], 0));
    // (signed in: the request as it stands, under the page's own address; the deck's sign-in stays with the deck,
    // however it is written, and what else the browser keeps for the page goes with it)
    let origin = format!("http://127.0.0.1:{q}");
    let referer = format!("https://127.0.0.1:{q}/page?z=1");
    let (st, hs, data) = ask(
        q,
        "GET",
        "/hello?x=1&y=%E4%B8%AD",
        &[
            (
                "Cookie",
                "theme=dark; deck=bogus; deck=good; DECK = other; app=7",
            ),
            ("Origin", &origin),
            ("Referer", &referer),
            ("Accept", "text/html"),
            ("X-Folded", "a\r\n b"),
        ],
        None,
        None,
    );
    let said = json_of(&data);
    let h = &said["headers"];
    assert_eq!(
        (
            st,
            said["line"].clone(),
            h["host"].clone(),
            h["cookie"].clone(),
            h["origin"].clone(),
            h["referer"].clone(),
            h["connection"].clone(),
            h["accept"].clone(),
            hs["connection"].clone(),
            h["x-folded"].clone()
        ),
        (
            200,
            json!("GET /hello?x=1&y=%E4%B8%AD HTTP/1.1"),
            json!(format!("127.0.0.1:{port}")),
            json!("theme=dark; app=7"),
            json!(format!("http://127.0.0.1:{port}")),
            json!(format!("http://127.0.0.1:{port}/page?z=1")),
            json!("close"),
            json!("text/html"),
            "close".to_string(),
            json!("a b")
        )
    );
    assert!(
        json_of(&ask(q, "GET", "/hello", &[("Cookie", "deck=good")], None, None).2)["headers"]
            .get("cookie")
            .is_none()
    );
    let two = after_head(&raw(
        q,
        &format!(
            "GET /hello HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\nCookie: app=2; deck=good\n\n"
        ),
        b"",
    ));
    assert_eq!(two["headers"]["cookie"], json!("app=2")); // (said in two lines: taken out of each)
    // (come by way of tailscale serve: who the tailnet says is asking is the deck's to know, and is not handed on to the
    // page; nor is a sign-in that does not hold taken for the one that does)
    let fh = format!("{HOST}:8790");
    let o = format!("https://{HOST}:8790");
    let (st, _, data) = ask(
        q,
        "GET",
        "/hello",
        &[
            ("Cookie", "deck=x; deck=good"),
            ("X-Forwarded-For", "100.64.0.7"),
            ("X-Forwarded-Host", &fh),
            ("X-Forwarded-Proto", "https"),
            ("Tailscale-User-Login", OWNER),
            ("Tailscale-User-Name", "Me"),
            ("Tailscale-User-Profile-Pic", "https://pic.example/x"),
            ("Forwarded", "for=100.64.0.7"),
            ("X-Real-IP", "100.64.0.7"),
            ("Origin", &o),
            ("X-Mine", "kept"),
        ],
        None,
        Some(&fh),
    );
    let via = json_of(&data)["headers"].as_object().unwrap().clone();
    let leaked: Vec<&String> = via
        .keys()
        .filter(|k| {
            ["tailscale", "x-forwarded", "forwarded", "x-real"]
                .iter()
                .any(|p| k.starts_with(p))
        })
        .collect();
    assert_eq!(
        (
            st,
            leaked.is_empty(),
            via["origin"].clone(),
            via["x-mine"].clone(),
            via.contains_key("cookie")
        ),
        (
            200,
            true,
            json!(format!("http://127.0.0.1:{port}")),
            json!("kept"),
            false
        )
    );
    // (what is sent with a request: whole, by its length or piece by piece; said to be of two lengths, or of both kinds:
    // not passed on as said)
    let big = [b"{\"a\": \"".to_vec(), vec![b'x'; 200000], b"\"}".to_vec()].concat();
    let (st, _, data) = ask(
        q,
        "POST",
        "/save",
        &[
            ("Cookie", "deck=good"),
            ("Content-Type", "application/json"),
        ],
        Some(&big),
        None,
    );
    assert_eq!(
        (st, json_of(&data)["body"].as_str().unwrap().chars().count()),
        (200, 200009)
    );
    let (st, _, data) = ask(
        q,
        "PUT",
        "/save",
        &[("Cookie", "deck=good"), ("Transfer-Encoding", "chunked")],
        Some(b"5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n"),
        None,
    );
    assert_eq!(
        (st, json_of(&data)["body"].clone()),
        (200, json!("hello world"))
    );
    let both = after_head(&raw(
        q,
        &format!(
            "POST /save HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\nContent-Length: 3\nTransfer-Encoding: chunked\n\n"
        ),
        b"5\r\nhello\r\n0\r\n\r\nGET /smuggled HTTP/1.1\r\n\r\n",
    ));
    assert_eq!(
        (
            both["body"].clone(),
            both["headers"].get("content-length").is_some(),
            both["headers"]["transfer-encoding"].clone()
        ),
        (json!("hello"), false, json!("chunked"))
    );
    let tail = after_head(&raw(
        q,
        &format!(
            "POST /save HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\nTransfer-Encoding: chunked\nTrailer: X-After\n\n"
        ),
        b"5;ext=1\r\nhello\r\n0\r\nX-After: smuggled\r\n\r\n",
    ));
    // (what is said after the last piece is not handed on)
    assert_eq!(
        (
            tail["body"].clone(),
            tail["headers"].get("x-after").is_some(),
            tail["headers"].get("trailer").is_some()
        ),
        (json!("hello"), false, false)
    );
    p.clear();
    let got: Vec<String> = [
        "Content-Length: 3\nContent-Length: 30",
        "Content-Length: -3",
        "Content-Length: 3x",
        "Transfer-Encoding: gzip, chunked",
        "Transfer-Encoding: chunked\nTransfer-Encoding: identity",
        "Transfer-Encoding: xchunked",
    ]
    .iter()
    .map(|h| {
        status_of(&raw(
            q,
            &format!("POST /save HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\n{h}\n\n"),
            b"abc",
        ))
    })
    .collect();
    assert_eq!(got, vec!["400"; 6]);
    let got: Vec<Vec<u8>> = [&b"zz\r\nhello\r\n0\r\n\r\n"[..], b"-5\r\nhello\r\n0\r\n\r\n", b"5 \r\nhello\r\n0\r\n\r\n", b"5\nhello\n0\n\n", b"5\r\nhelloXX0\r\n\r\n"]
        .iter()
        .map(|bad| raw(q, &format!("POST /save HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\nTransfer-Encoding: chunked\n\n"), bad))
        .collect();
    // (a piece whose length is no length, or that is not as long as it says: nothing of it is passed on as a request)
    assert_eq!((got, p.got().len()), (vec![Vec::<u8>::new(); 5], 0));
    assert_eq!(
        (
            ask(q, "HEAD", "/hello", &[("Cookie", "deck=good")], None, None).0,
            ask(q, "DELETE", "/x", &[("Cookie", "deck=good")], None, None).0,
            ask(q, "OPTIONS", "/x", &[("Cookie", "deck=good")], None, None).0
        ),
        (200, 200, 200)
    );
    // (an address of its own the page sends the browser to is one the browser can reach; one elsewhere is as it is;
    // nothing passes for the deck's sign-in)
    let (st, hs, _) = ask(q, "GET", "/away", &[("Cookie", "deck=good")], None, None);
    assert_eq!((st, hs["location"].clone()), (302, "/next?a=1".to_string()));
    let host = format!("127.0.0.1:{q}");
    assert_eq!(
        (
            ask(q, "GET", "/out", &[("Cookie", "deck=good")], None, None).1["location"].clone(),
            all_of(q, "/out", &[("Cookie", "deck=good")], &host, "Set-Cookie")
        ),
        (
            "https://example.invalid/x".to_string(),
            vec!["app=1; Path=/".to_string()]
        )
    );
    // (an answer before the answer is handed on, and the answer after it is read as closely; a head longer than is read
    // at once goes as it came)
    let early = raw(
        q,
        &format!("GET /early HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\n\n"),
        b"",
    );
    assert_eq!(
        (early.starts_with(b"HTTP/1.1 103 Early Hints\r\nLink: </app.js>; rel=preload\r\n\r\nHTTP/1.1 200 OK\r\n"), early.ends_with(b"\r\n\r\nok"), count(&early, b"Connection: close"),
            has(&early, b"keep-alive"), has(&early, b"deck=late")),
        (true, true, 1, false, false)
    );
    let big = raw(
        q,
        &format!("GET /big HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\n\n"),
        b"",
    );
    // (a long head: read whole all the same)
    assert_eq!(
        (
            big.len() > 70000,
            big.ends_with(b"\r\n\r\nbig"),
            has(&big, b"deck=behind"),
            count(&big, b"Connection: close")
        ),
        (true, true, false, 1)
    );
    // (a head that is longer than a head is, or does not end: nothing of it reaches the browser, which would act on what
    // it says)
    let got: Vec<(String, bool)> = ["huge", "trunc"]
        .iter()
        .map(|p| {
            raw(
                q,
                &format!("GET /{p} HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\n\n"),
                b"",
            )
        })
        .map(|x| (status_of(&x), has(&x, b"deck=")))
        .collect();
    assert_eq!(got, vec![("502".to_string(), false); 2]);
    // (written with other line ends, or with no name before it: the deck's sign-in is the deck's to set, however a page
    // writes it)
    let lf = raw(
        q,
        &format!("GET /lf HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\n\n"),
        b"",
    );
    let lines: Vec<&[u8]> = lf
        .split(|c| *c == b'\r')
        .map(|l| l.strip_prefix(b"\n").unwrap_or(l))
        .collect();
    let cookies: Vec<String> = lines
        .iter()
        .filter(|l| {
            l.to_ascii_lowercase().starts_with(b"set-cookie")
                || l.to_ascii_lowercase().starts_with(b"location")
        })
        .map(|l| String::from_utf8_lossy(l).into_owned())
        .collect();
    assert_eq!(
        (
            String::from_utf8_lossy(lines[0]).into_owned(),
            cookies,
            has(
                &lf.iter()
                    .copied()
                    .filter(|c| *c != b'\r')
                    .collect::<Vec<_>>(),
                b"\n\n\n"
            )
        ),
        (
            "HTTP/1.1 302 Found".to_string(),
            vec!["Set-Cookie: app=2".to_string(), "Location: /lf2".into()],
            false
        )
    );
    // (an answer kept open comes as it is given: the first of it is here before the rest is said)
    let mut c = TcpStream::connect(("127.0.0.1", q)).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    c.write_all(
        format!("GET /stream HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\n\r\n")
            .as_bytes(),
    )
    .unwrap();
    let mut first = Vec::new();
    let mut buf = [0u8; 4096];
    while !has(&first, b"data: one") {
        let n = c.read(&mut buf).unwrap();
        first.extend_from_slice(&buf[..n]);
    }
    assert!(!has(&first, b"data: two"));
    p.set();
    let mut rest = Vec::new();
    loop {
        let n = c.read(&mut buf).unwrap();
        if n == 0 {
            break;
        }
        rest.extend_from_slice(&buf[..n]);
    }
    assert_eq!(
        (
            has(&first, b"text/event-stream"),
            has(&first, b"Connection: close"),
            has(&first, b"keep-alive"),
            rest
        ),
        (true, true, false, b"data: two\n\n".to_vec())
    );
    // (a socket of the page's own: both ways, for as long as both stay. Fixed in 0.45.1: the browser says nothing
    // before it has the 101, as a browser waits for it; the Python's test said its first words right behind its
    // asking, which the Python handed on as the socket's first data and the Rust takes for the end of the
    // connection, below)
    let asking = format!(
        "GET /ws HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nOrigin: http://127.0.0.1:{q}\r\n\r\n"
    );
    let mut c = TcpStream::connect(("127.0.0.1", q)).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    c.write_all(asking.as_bytes()).unwrap();
    let mut head = Vec::new();
    while !has(&head, b"\r\n\r\n") {
        let n = c.read(&mut buf).unwrap();
        assert!(n > 0, "ended before the 101: {}", shown(&head));
        head.extend_from_slice(&buf[..n]);
    }
    let at = head.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    assert_eq!(
        (
            head.starts_with(b"HTTP/1.1 101 Switching Protocols\r\n"),
            has(&head, b"Connection: Upgrade"),
            head[at + 4..].to_vec()
        ),
        (true, true, Vec::new())
    );
    c.write_all(b"hello").unwrap();
    let n = c.read(&mut buf).unwrap();
    assert_eq!(&buf[..n], b"HELLO");
    c.write_all(b"again").unwrap();
    let n = c.read(&mut buf).unwrap();
    assert_eq!(&buf[..n], b"AGAIN");
    drop(c);
    // (a browser here for one time only keeps nothing of a page passed on; taken out, it keeps no socket of one)
    let once = |path: &str, more: &str| {
        let mut c = TcpStream::connect(("127.0.0.1", q)).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
        c.write_all(
            format!(
                "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=once\r\n{more}\r\n"
            )
            .as_bytes(),
        )
        .unwrap();
        c
    };
    let mut said = Vec::new();
    once("/kept", "").read_to_end(&mut said).unwrap();
    assert!(
        has(&said, b"Cache-Control: no-store") && !has(&said, b"max-age"),
        "{}",
        shown(&said)
    );
    let mut c = once("/ws", "Connection: Upgrade\r\nUpgrade: websocket\r\n");
    let n = c.read(&mut buf).unwrap();
    assert!(buf[..n].starts_with(b"HTTP/1.1 101"));
    c.write_all(b"there").unwrap();
    let n = c.read(&mut buf).unwrap();
    assert_eq!(&buf[..n], b"THERE");
    // (nor does it get what it was still waiting for)
    let mut late = once("/never", "");
    std::thread::sleep(Duration::from_millis(300));
    let from = Instant::now();
    Access::open(&t.dir.join("access.json"))
        .unwrap()
        .drop_key(&Access::key("once"));
    // (ended, not merely silent; within the two seconds that lie between two looks)
    let ended = |c: &mut TcpStream| {
        let mut buf = [0u8; 4096];
        let end = match c.read(&mut buf) {
            Ok(0) => true,
            Ok(_) => false,
            Err(e) => e.kind() == std::io::ErrorKind::ConnectionReset,
        };
        (end, from.elapsed() < Duration::from_millis(3500))
    };
    assert_eq!(ended(&mut c), (true, true));
    assert_eq!(ended(&mut late), (true, true));
    // (fixed in 0.45.1: said right behind the asking, before the 101: the connection ends, nothing handed on)
    let mut c = TcpStream::connect(("127.0.0.1", q)).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    c.write_all(format!("{asking}hello").as_bytes()).unwrap();
    let mut back = Vec::new();
    while let Ok(n) = c.read(&mut buf) {
        if n == 0 {
            break;
        }
        back.extend_from_slice(&buf[..n]);
    }
    assert_eq!(shown(&back), "");
    drop(c);
    let ws = p
        .got()
        .into_iter()
        .find(|g| g.0.starts_with("GET /ws"))
        .unwrap()
        .1;
    assert_eq!(
        (
            ws["connection"].clone(),
            ws["upgrade"].clone(),
            ws["origin"].clone(),
            ws.contains_key("cookie")
        ),
        (
            json!("Upgrade"),
            json!("websocket"),
            json!(format!("http://127.0.0.1:{port}")),
            false
        )
    );
    // (more said on a connection that was for one request is not passed on unread: the deck's sign-in in it would go
    // with it)
    p.clear();
    let mut c = TcpStream::connect(("127.0.0.1", q)).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    c.write_all(
        format!("GET /hello HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\n\r\n")
            .as_bytes(),
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(300));
    if c.write_all(
        format!("GET /second HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\n\r\n")
            .as_bytes(),
    )
    .is_ok()
    {
        while let Ok(n) = c.read(&mut buf) {
            if n == 0 {
                break;
            }
        }
    }
    drop(c);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        p.got().into_iter().map(|g| g.0).collect::<Vec<_>>(),
        vec!["GET /hello HTTP/1.1".to_string()]
    );
    // (a request that is none, by its address or by what is to be switched to)
    let got: Vec<String> = [format!("GET /a\x01b HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\n\n"), format!("GET http://example.invalid/ HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\n\n"),
        format!("GET /ws HTTP/1.1\nHost: 127.0.0.1:{q}\nCookie: deck=good\nConnection: Upgrade\nUpgrade: web socket\n\n")]
        .iter()
        .map(|t| status_of(&raw(q, t, b"")))
        .collect();
    assert_eq!(got, vec!["400"; 3]);
    p.set();
}

#[test]
fn test_a_page_that_is_down_slow_crowded_or_not_of_here_and_one_that_speaks_https() {
    let t = Relay::new();
    let p = Page::start();
    let port = p.port;
    let good = [("Cookie", "deck=good")];
    // (what serves the page is not up; the page is not of this machine or its network, whatever was kept of it: not
    // connected to)
    let got: Vec<u16> = [
        ("http", "127.0.0.1", 9),
        ("http", "203.0.113.5", 80),
        ("http", "2130706433", 80),
        ("http", "127.1", 80),
        ("http", "[::ffff:192.0.2.8]", 80),
    ]
    .iter()
    .map(|to| {
        let srv = t.through(*to, 8, pages::THROUGH_WAIT, pages::THROUGH_TIMEOUT);
        ask(srv.addr.port(), "GET", "/", &good, None, None).0
    })
    .collect();
    assert_eq!(got, vec![502; 5]); // (down; not of here; a number that is no address as an address is written)
    // (a name that led here when it was kept and leads out on the web now: looked up again at every connection, and not
    // followed there)
    t.looked.lock().unwrap().clear();
    let srv = t.through(
        ("http", "away.example", 80),
        8,
        pages::THROUGH_WAIT,
        pages::THROUGH_TIMEOUT,
    );
    assert_eq!(
        (
            ask(srv.addr.port(), "GET", "/", &good, None, None).0,
            t.looked.lock().unwrap().clone()
        ),
        (502, vec!["away.example".to_string()])
    );
    let srv = t.through(
        ("http", "app.home.example", port),
        8,
        pages::THROUGH_WAIT,
        pages::THROUGH_TIMEOUT,
    );
    let (st, _, data) = ask(srv.addr.port(), "GET", "/hello", &good, None, None);
    assert_eq!(
        (st, json_of(&data)["headers"]["host"].clone()),
        (200, json!(format!("app.home.example:{port}")))
    );
    // (it does not begin its answer in time: said so, and the connection is not kept)
    let srv = t.through(("http", "127.0.0.1", port), 8, 0.4, pages::THROUGH_TIMEOUT);
    assert_eq!(
        ask(srv.addr.port(), "GET", "/silent", &good, None, None).0,
        504
    );
    // (a connection that says nothing is closed; so many at a time, and the next is told to come back)
    let idle = t.through(("http", "127.0.0.1", port), 8, 0.4, 0.3);
    let mut c = TcpStream::connect(("127.0.0.1", idle.addr.port())).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let began = Instant::now();
    let mut buf = [0u8; 64];
    assert_eq!(
        (
            c.read(&mut buf).unwrap(),
            began.elapsed() < Duration::from_secs(3)
        ),
        (0, true)
    );
    drop(c);
    let one = t.through(("http", "127.0.0.1", port), 1, 30.0, pages::THROUGH_TIMEOUT);
    let oq = one.addr.port();
    let mut c = TcpStream::connect(("127.0.0.1", oq)).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    c.write_all(
        format!("GET /stream HTTP/1.1\r\nHost: 127.0.0.1:{oq}\r\nCookie: deck=good\r\n\r\n")
            .as_bytes(),
    )
    .unwrap();
    let mut first = Vec::new();
    let mut buf = [0u8; 4096];
    while !has(&first, b"data: one") {
        let n = c.read(&mut buf).unwrap();
        first.extend_from_slice(&buf[..n]);
    }
    assert_eq!(
        (
            ask(oq, "GET", "/hello", &good, None, None).0,
            ask(oq, "GET", "/hello", &[], None, None).0
        ),
        (503, 401)
    );
    p.set();
    while c.read(&mut buf).is_ok_and(|n| n > 0) {}
    drop(c);
    let mut back = false;
    for _ in 0..40 {
        if ask(oq, "GET", "/hello", &good, None, None).0 == 200 {
            back = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(back, "its place was not given back");
    // (a page that speaks https with a certificate of its own making, as a page of here does: passed on all the same,
    // under its own address)
    if sturnus_base::run::which("openssl").is_none() {
        eprintln!("no openssl to make a certificate with: passed over");
        return;
    }
    let Some(tls) = python_running(&t.dir, &["tlspage", t.dir.join("home").to_str().unwrap()])
    else {
        eprintln!("openssl made no certificate: passed over");
        return;
    };
    let sport = tls.port;
    let sq = t.through(
        ("https", "127.0.0.1", sport),
        8,
        pages::THROUGH_WAIT,
        pages::THROUGH_TIMEOUT,
    );
    let sqp = sq.addr.port();
    let origin = format!("http://127.0.0.1:{sqp}");
    let (st, _, data) = ask(
        sqp,
        "POST",
        "/hello",
        &[("Cookie", "deck=good"), ("Origin", &origin)],
        Some(&[b'x'; 40000]),
        None,
    );
    let said = json_of(&data);
    assert_eq!(
        (
            st,
            said["headers"]["host"].clone(),
            said["headers"]["origin"].clone(),
            said["body"].as_str().unwrap().len(),
            ask(sqp, "GET", "/away", &good, None, None).1["location"].clone(),
            ask(sqp, "GET", "/hello", &[], None, None).0
        ),
        (
            200,
            json!(format!("127.0.0.1:{sport}")),
            json!(format!("https://127.0.0.1:{sport}")),
            40000,
            "/next?a=1".to_string(),
            401
        )
    );
    // (asked as a browser asks: its certificate is not taken; asked as the deck passes it on: it answers)
    let r = resolve();
    let url = json!(format!("https://127.0.0.1:{sport}/hello"));
    assert_eq!(
        (
            pages::web_probe(&url, &json!(""), true, &[], &r)["why"].clone(),
            pages::web_probe(&url, &json!(""), false, &[], &r)["ok"].clone()
        ),
        (json!("cert"), json!(true))
    );
    // (said to speak https, and does not: given up on after a few seconds)
    let wrong = t.through(
        ("https", "127.0.0.1", port),
        8,
        pages::THROUGH_WAIT,
        pages::THROUGH_TIMEOUT,
    );
    assert_eq!(
        ask_for(wrong.addr.port(), "GET", "/", &good, None, None, 15).0,
        502
    );
}

// ---------- Web ----------

/// A page that answers CODE with HEADERS (as `http.server` does), and two bytes.
fn serve(headers: &[(&str, &str)], code: u16) -> (String, TcpListener) {
    let srv = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = srv.local_addr().unwrap().port();
    let l = srv.try_clone().unwrap();
    let head: String = headers
        .iter()
        .map(|(k, v)| format!("{k}: {v}\r\n"))
        .collect();
    std::thread::spawn(move || {
        for c in l.incoming() {
            let Ok(mut c) = c else { return };
            let head = head.clone();
            std::thread::spawn(move || {
                let mut r = BufReader::new(c.try_clone().unwrap());
                loop {
                    let mut line = String::new();
                    if r.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                }
                let _ = c.write_all(
                    format!(
                        "HTTP/1.0 {code} Said\r\nServer: test\r\n{head}Content-Length: 2\r\n\r\nok"
                    )
                    .as_bytes(),
                );
            });
        }
    });
    (format!("http://127.0.0.1:{port}/"), srv)
}

#[test]
fn test_a_page_that_answers_and_lets_itself_be_framed_can_be_shown() {
    let deck = "http://127.0.0.1:7788";
    let r = resolve();
    let mut keep = Vec::new();
    let mut why = |headers: &[(&str, &str)], code: u16| {
        let (url, srv) = serve(headers, code);
        keep.push(srv);
        let got = pages::web_probe(&json!(url), &json!(deck), true, &[], &r);
        (got["ok"].clone(), got["why"].clone())
    };
    let (t, f) = ((json!(true), json!("")), (json!(false), json!("framing")));
    let csp = "Content-Security-Policy";
    let got: Vec<_> = [
        vec![],
        vec![("X-Frame-Options", "DENY")],
        vec![("X-Frame-Options", "sameorigin")],
        vec![(csp, "default-src 'self'; frame-ancestors 'none'")],
        vec![(csp, "frame-ancestors 'self'")],
        vec![(
            csp,
            "frame-ancestors http://127.0.0.1:7788 https://x.example",
        )],
        vec![(csp, "frame-ancestors *")],
        vec![(csp, "frame-ancestors http:")],
        vec![(csp, "default-src 'self'")],
    ]
    .iter()
    .map(|h| why(h, 200))
    .collect();
    assert_eq!(
        got,
        vec![
            t.clone(),
            f.clone(),
            f.clone(),
            f.clone(),
            f.clone(),
            t.clone(),
            t.clone(),
            t.clone(),
            t.clone()
        ]
    );
    // (a page of its own for the trouble can be shown as well)
    assert_eq!(
        (why(&[], 404), why(&[("X-Frame-Options", "DENY")], 500)),
        (t.clone(), f.clone())
    );
    // (every policy that names who may frame it must let the deck in; one that does stands over X-Frame-Options; the
    // words in another directive's value are not a directive)
    let got: Vec<_> = [
        vec![(csp, "frame-ancestors *"), (csp, "frame-ancestors 'none'")],
        vec![(csp, "frame-ancestors *, frame-ancestors 'none'")],
        vec![(csp, "frame-ancestors http://127.0.0.1:*")],
        vec![(csp, "frame-ancestors 127.0.0.1:7788")],
        vec![(csp, "frame-ancestors 127.0.0.1:9")],
        vec![(csp, "frame-ancestors http://127.0.0.1")],
        vec![(csp, "frame-ancestors *.0.0.1:7788 https://x.example")],
        vec![
            ("X-Frame-Options", "DENY"),
            (csp, "frame-ancestors http://127.0.0.1:7788"),
        ],
        vec![(
            csp,
            "default-src 'self'; report-uri /frame-ancestors 'none'",
        )],
        vec![(csp, "frame-ancestors")],
        vec![(csp, "FRAME-ANCESTORS 'NONE'")],
    ]
    .iter()
    .map(|h| why(h, 200))
    .collect();
    assert_eq!(
        got,
        vec![
            f.clone(),
            f.clone(),
            t.clone(),
            t.clone(),
            f.clone(),
            f.clone(),
            f.clone(),
            t.clone(),
            t.clone(),
            f.clone(),
            f.clone()
        ]
    );
    let (own, srv) = serve(
        &[
            ("X-Frame-Options", "SAMEORIGIN"),
            (csp, "frame-ancestors 'self'"),
        ],
        200,
    );
    // (a page of its own origin may show it)
    assert_eq!(
        (
            pages::web_probe(
                &json!(own),
                &json!(own.trim_end_matches('/')),
                true,
                &[],
                &r
            )["ok"]
                .clone(),
            pages::web_probe(&json!(own), &json!(deck), true, &[], &r)["ok"].clone()
        ),
        (json!(true), json!(false))
    );
    drop(srv);
    // (a page that was there and is not: its port let go of)
    let gone = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://127.0.0.1:{}/", l.local_addr().unwrap().port())
    };
    let got: Vec<Value> = [
        json!(""),
        json!("javascript:alert(1)"),
        json!("file:///etc/passwd"),
        json!("http://x y/"),
        json!(format!("http://{}", "a".repeat(700))),
        Value::Null,
        json!(7),
    ]
    .iter()
    .map(|u| pages::web_probe(u, &json!(deck), true, &[], &r)["why"].clone())
    .collect();
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(
        (
            pages::web_probe(&json!(gone), &json!(deck), true, &[], &r)["why"].clone(),
            got
        ),
        (json!("down"), vec![json!("address"); 7])
    );
}

#[test]
fn test_an_address_is_given_its_time_and_no_more_and_is_followed_only_to_a_page() {
    let deck = "http://127.0.0.1:7788";
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let shut = Arc::new(AtomicU64::new(0));
    let srv = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = srv.local_addr().unwrap().port();
    let (s2, sh2) = (seen.clone(), shut.clone());
    std::thread::spawn(move || {
        for c in srv.incoming() {
            let Ok(mut c) = c else { return };
            let (seen, shut) = (s2.clone(), sh2.clone());
            std::thread::spawn(move || {
                let mut r = BufReader::new(c.try_clone().unwrap());
                let mut first = String::new();
                let _ = r.read_line(&mut first);
                loop {
                    let mut line = String::new();
                    if r.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                }
                let path = first.split(' ').nth(1).unwrap_or("").to_string();
                seen.lock().unwrap().push(path.clone());
                if path == "/slow" {
                    // (its headers come a little at a time, for ever)
                    let _ = c.write_all(b"HTTP/1.1 200 OK\r\n");
                    for i in 0..200 {
                        if c.write_all(format!("X-{i}: y\r\n").as_bytes()).is_err() {
                            shut.fetch_add(1, Ordering::SeqCst);
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(250));
                    }
                    return;
                }
                let to = match path.as_str() {
                    "/loop" => Some("/loop"),
                    "/on" => Some("/page"),
                    "/away" => Some("ftp://x.example/file"),
                    "/far" => Some("/far2"),
                    "/far2" => Some("/far3"),
                    "/far3" => Some("/far4"),
                    "/far4" => Some("/far5"),
                    "/body" => Some("/page"),
                    _ => None,
                };
                let mut out = format!(
                    "HTTP/1.0 {} Said\r\nServer: test\r\n",
                    if to.is_some() { 302 } else { 200 }
                );
                if let Some(to) = to {
                    out.push_str(&format!("Location: {to}\r\n"));
                }
                if path == "/page" {
                    out.push_str("X-Frame-Options: DENY\r\n");
                }
                out.push_str("\r\n");
                let _ = c.write_all(out.as_bytes());
                if path == "/body" {
                    // (a reply that sends on, with a body that never ends: none of it is waited for)
                    for _ in 0..4000 {
                        if c.write_all(&[b'x'; 65536]).is_err() {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(10));
                    }
                }
            });
        }
    });
    let at = format!("http://127.0.0.1:{port}");
    let r = resolve();
    let probe = |path: &str, secs: f64| {
        let got = pages::web_probe_in(
            &json!(format!("{at}{path}")),
            &json!(deck),
            true,
            &[],
            &r,
            secs,
        );
        (
            got["ok"].clone(),
            got["why"].clone(),
            got.get("msg").cloned().unwrap_or(json!("")),
        )
    };
    // (sent on for ever is no page; sent on to a page, it is that page's word that counts; not sent on to what is no web
    // page)
    assert_eq!(
        (
            probe("/loop", 5.0),
            probe("/far", 5.0),
            probe("/on", 5.0),
            probe("/away", 5.0)
        ),
        (
            (json!(false), json!("down"), json!("redirects")),
            (json!(false), json!("down"), json!("redirects")),
            (json!(false), json!("framing"), json!("")),
            (json!(false), json!("address"), json!(""))
        )
    );
    assert_eq!(
        seen.lock()
            .unwrap()
            .iter()
            .filter(|p| *p == "/loop")
            .count(),
        4
    );
    let t = Instant::now();
    assert_eq!(
        (probe("/body", 5.0), t.elapsed() < Duration::from_secs(3)),
        ((json!(false), json!("framing"), json!("")), true)
    );
    seen.lock().unwrap().clear();
    // (asked for as a browser asks for it)
    assert_eq!(
        (
            probe("/应用/页?q=中文&x=1%20y", 5.0),
            seen.lock().unwrap().clone()
        ),
        (
            (json!(true), json!(""), json!("")),
            vec!["/%E5%BA%94%E7%94%A8/%E9%A1%B5?q=%E4%B8%AD%E6%96%87&x=1%20y".to_string()]
        )
    );
    let t = Instant::now();
    assert_eq!(
        (
            probe("/slow", 1.0),
            t.elapsed() < Duration::from_millis(2500)
        ),
        ((json!(false), json!("down"), json!("slow")), true)
    );
    // (and what was waited on is let go of: the other end sees it shut)
    for _ in 0..40 {
        if shut.load(Ordering::SeqCst) > 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(shut.load(Ordering::SeqCst), 1);
}

/// (`http_json`, which no test of the Python's holds: what its callers rely on, as its three lines say it. A page of
/// the test's own answers by the path asked)
#[test]
fn json_is_asked_of_an_address_and_a_failure_says_its_code_and_words() {
    let srv = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = srv.local_addr().unwrap().port();
    let asked = Arc::new(Mutex::new(Vec::<String>::new()));
    let seen = asked.clone();
    std::thread::spawn(move || {
        for c in srv.incoming() {
            let Ok(mut c) = c else { return };
            let mut r = BufReader::new(c.try_clone().unwrap());
            let mut first = String::new();
            let _ = r.read_line(&mut first);
            let mut length = 0;
            loop {
                let mut line = String::new();
                if r.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = n.trim().parse().unwrap_or(0);
                }
            }
            let mut body = vec![0; length];
            let _ = r.read_exact(&mut body);
            seen.lock().unwrap().push(format!(
                "{} {}",
                first.trim(),
                String::from_utf8_lossy(&body)
            ));
            let (status, said) = match first.split(' ').nth(1).unwrap_or("") {
                "/ok" => (
                    "200 OK",
                    "{\"text\": \"\u{4e2d} hi\", \"n\": 1.5}".to_string(),
                ),
                "/empty" => ("200 OK", String::new()),
                "/missing" => (
                    "404 Not Found",
                    format!("{}{}", "\u{e9}".repeat(10), "x".repeat(300)),
                ),
                _ => ("500 Oops", "no".to_string()),
            };
            let _ = c.write_all(
                format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{said}",
                    said.len()
                )
                .as_bytes(),
            );
        }
    });
    let at = |p: &str| format!("http://127.0.0.1:{port}{p}");
    assert_eq!(
        pages::http_json(&at("/ok"), None, &[], None, 5.0).unwrap(),
        json!({"text": "\u{4e2d} hi", "n": 1.5})
    );
    assert_eq!(
        pages::http_json(&at("/empty"), None, &[], None, 5.0).unwrap(),
        json!({})
    );
    let posted = pages::http_json(
        &at("/ok"),
        Some(b"{\"a\": 1}"),
        &[("Content-Type", "application/json")],
        None,
        5.0,
    )
    .unwrap();
    assert_eq!(posted["n"], json!(1.5));
    assert_eq!(
        asked.lock().unwrap().last().unwrap(),
        "POST /ok HTTP/1.1 {\"a\": 1}"
    );
    let e = pages::http_json(&at("/missing"), None, &[], Some("DELETE"), 5.0).unwrap_err();
    let raised = e.downcast_ref::<py::Raised>().unwrap();
    assert_eq!(
        (raised.kind.as_str(), raised.text.clone()),
        (
            "RuntimeError",
            format!("404: {}{}", "\u{e9}".repeat(10), "x".repeat(230))
        )
    );
    assert!(
        asked
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .starts_with("DELETE /missing ")
    );
}

// ---------- since 0.45.1: what the deck listens on is its own, and a port lost to another program ----------

/// The port a descriptor of this process is bound to, when it is a socket of the internet.
fn port_of(fd: i32) -> Option<u16> {
    // SAFETY: getsockname writes into the storage given, which is as long as it is told; the storage is read as the
    // kind of address its family says it is.
    unsafe {
        let mut ss: libc::sockaddr_storage = std::mem::zeroed();
        let mut len = std::mem::size_of::<libc::sockaddr_storage>() as libc::socklen_t;
        if libc::getsockname(
            fd,
            (&mut ss as *mut libc::sockaddr_storage).cast(),
            &mut len,
        ) != 0
        {
            return None;
        }
        match i32::from(ss.ss_family) {
            libc::AF_INET => {
                let sin: libc::sockaddr_in =
                    std::ptr::read((&ss as *const libc::sockaddr_storage).cast());
                Some(u16::from_be(sin.sin_port))
            }
            libc::AF_INET6 => {
                let sin6: libc::sockaddr_in6 =
                    std::ptr::read((&ss as *const libc::sockaddr_storage).cast());
                Some(u16::from_be(sin6.sin6_port))
            }
            _ => None,
        }
    }
}

fn until(secs: f64, mut what: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs_f64(secs);
    loop {
        if what() {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// (Seen on a real machine, 2026-12-08: a tmux server the deck started held every port the deck passed pages on by,
/// on after the deck was started again; the new deck found the ports taken and passed none of those pages on.)
#[test]
fn what_the_deck_listens_on_is_not_handed_to_a_program_it_starts() {
    let t = Relay::new();
    let d = t.deck(json!({}), false);
    *t.net.ips.lock().unwrap() = vec!["127.0.0.1".into()];
    assert!(relay(&d, "http://127.0.0.1:8790/", true, "http://box:7788").0);
    let q = q_of(&d, "http://127.0.0.1:8790");
    // (the listener is marked as this process's own)
    let mine: Vec<(i32, bool)> = (3..4096)
        .filter(|fd| port_of(*fd) == Some(q))
        // SAFETY: the flags of a descriptor of this process are read.
        .map(|fd| {
            (
                fd,
                unsafe { libc::fcntl(fd, libc::F_GETFD) } & libc::FD_CLOEXEC != 0,
            )
        })
        .collect();
    assert!(
        !mine.is_empty() && mine.iter().all(|(_, own)| *own),
        "{mine:?}"
    );
    // (and as it goes on a machine: a program started while the page is passed on lives on after the deck has
    // stopped listening, and the port is nobody's)
    let mut kid = std::process::Command::new("sleep")
        .arg("30")
        .spawn()
        .unwrap();
    assert!(pages::bound_at("127.0.0.1", q));
    d.close_all();
    let free = until(5.0, || !pages::bound_at("127.0.0.1", q));
    let _ = (kid.kill(), kid.wait());
    assert!(
        free,
        "the port {q} stayed taken by a program started beside the deck"
    );
}

#[test]
fn a_page_kept_on_a_port_that_is_another_program_s_by_now_is_passed_on_by_another_port_when_it_is_asked_for()
 {
    let t = Relay::new();
    let (bx, name, key) = (
        "http://box:7788",
        format!("https://{HOST}:7443"),
        "http://127.0.0.1:8790",
    );
    *t.net.ips.lock().unwrap() = vec!["127.0.0.1".into()];
    // (another program listens where the deck passed the page on before; nobody answers on it, as with a listener
    // left behind: more have knocked than it lets wait)
    let theirs = TcpListener::bind("127.0.0.1:0").unwrap();
    let theirs_q = theirs.local_addr().unwrap().port();
    let _knocked: Vec<_> = (0..8)
        .map(|_| {
            TcpStream::connect_timeout(&theirs.local_addr().unwrap(), Duration::from_millis(200))
        })
        .collect();
    let keep = |front: u16| {
        std::fs::write(
            t.relays(),
            json!({key: {"q": theirs_q, "front": front, "made": 1}}).to_string(),
        )
        .unwrap();
    };
    // by http: found at once (nothing is waited out on a listener that does not answer), and moved when asked for
    keep(0);
    let d = t.deck(json!({}), false);
    let began = Instant::now();
    d.through_keep();
    assert!(
        began.elapsed() < Duration::from_millis(250),
        "{:?}",
        began.elapsed()
    );
    assert_eq!(
        (
            seen(&d, key).unwrap().servers,
            way(&d, "http://127.0.0.1:8790/", bx)
        ),
        (Vec::<String>::new(), json!({"relay": "can"}))
    );
    let (ok, said) = relay(&d, "http://127.0.0.1:8790/", true, bx);
    let q = q_of(&d, key);
    assert_eq!(
        (
            ok,
            said,
            q != theirs_q,
            seen(&d, key).unwrap().servers,
            kept(&t.relays())[key].q
        ),
        (
            true,
            json!({"msg": "", "through": format!("http://box:{q}/"), "mine": true}),
            true,
            vec!["127.0.0.1".to_string()],
            q
        )
    );
    assert!(tries(8790).contains(&i64::from(q)));
    d.close_all();
    // by https, with Tailscale in front of the old port: that goes, and the new port gets its own
    keep(8790);
    {
        let mut cfg = t.asked.cfg.lock().unwrap();
        cfg["TCP"]["8790"] = json!({"HTTPS": true});
        cfg["Web"][format!("{HOST}:8790")] =
            json!({"Handlers": {"/": {"Proxy": format!("http://127.0.0.1:{theirs_q}")}}});
    }
    let d = t.deck(json!({}), false);
    // (Tailscale cannot be asked: nothing is moved, and it is said as what it is)
    t.asked.dumb.store(true, Ordering::SeqCst);
    let (ok, said) = relay(&d, "http://127.0.0.1:8790/", true, &name);
    assert_eq!(
        (
            ok,
            said.as_str().unwrap().contains("Tailscale"),
            q_of(&d, key),
            kept(&t.relays())[key].front,
            t.asked.asked()
        ),
        (false, true, theirs_q, 8790, vec![])
    );
    t.asked.dumb.store(false, Ordering::SeqCst);
    let (ok, said) = relay(&d, "http://127.0.0.1:8790/", true, &name);
    let q = q_of(&d, key);
    assert_eq!(
        (
            ok,
            said,
            q != theirs_q,
            kept(&t.relays())[key].front,
            t.asked.asked()
        ),
        (
            true,
            json!({"msg": "", "through": format!("https://{HOST}:8790/"), "mine": true}),
            true,
            8790,
            vec![
                vec!["--https=8790".to_string(), "off".into()],
                vec![
                    "--bg".to_string(),
                    "--https=8790".into(),
                    format!("http://127.0.0.1:{q}")
                ]
            ]
        )
    );
    // (the other program's port was never the deck's to take: it listens there still)
    assert!(pages::bound_at("127.0.0.1", theirs_q));
    drop(theirs);
    d.close_all();
}

/// What Tailscale stands on in front of a page leads to this machine's own address at the page's port: once that
/// port is another program's, it would lead the tailnet to that program, past the deck's sign-in.
#[test]
fn what_tailscale_stands_on_in_front_of_a_port_that_is_another_program_s_by_now_is_taken_away() {
    let t = Relay::new();
    let (name, key, own) = (
        format!("https://{HOST}:7443"),
        "http://127.0.0.1:8790",
        "http://127.0.0.1:8791",
    );
    *t.net.ips.lock().unwrap() = vec!["127.0.0.1".into()];
    // (two pages kept, each with Tailscale in front: the port of the one is another program's by now, the port of
    // the other is free, and the deck's again as soon as it looks)
    let theirs = TcpListener::bind("127.0.0.1:0").unwrap();
    let theirs_q = theirs.local_addr().unwrap().port();
    let own_q = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let keep = |front: u16| {
        std::fs::write(
            t.relays(),
            json!({key: {"q": theirs_q, "front": front, "made": 1},
                   own: {"q": own_q, "front": 8791, "made": 2}})
            .to_string(),
        )
        .unwrap();
    };
    let stands = |front: u16, q: u16| {
        let mut cfg = t.asked.cfg.lock().unwrap();
        cfg["TCP"][front.to_string()] = json!({"HTTPS": true});
        cfg["Web"][format!("{HOST}:{front}")] =
            json!({"Handlers": {"/": {"Proxy": format!("http://127.0.0.1:{q}")}}});
    };
    // (asked by itself: what is asked of Tailscale's stand-in meanwhile needs its settings too)
    let stood = |front: u16| {
        let cfg = t.asked.cfg.lock().unwrap();
        cfg["TCP"].get(front.to_string()).is_some()
    };
    let fronts = |t: &Relay| {
        let k = kept(&t.relays());
        (k[key].q, k[key].front, k[own].q, k[own].front)
    };
    keep(8790);
    stands(8790, theirs_q);
    stands(8791, own_q);
    // a deck to try things on asks nothing of Tailscale
    let d = t.deck(json!({}), true);
    d.through_loop_step();
    d.through_loop_step();
    assert_eq!(
        (fronts(&t), t.asked.asked()),
        ((theirs_q, 8790, own_q, 8791), vec![])
    );
    d.close_all();
    // (a listener takes half a second to close: the port is free for the next deck after that)
    let let_go = |q: u16| until(3.0, || !pages::bound_at("127.0.0.1", q));
    assert!(let_go(own_q));
    // Tailscale cannot be asked: nothing is forgotten, and it is tried again at the next pass
    let d = t.deck(json!({}), false);
    t.asked.dumb.store(true, Ordering::SeqCst);
    d.through_loop_step();
    d.through_loop_step();
    assert_eq!(
        (fronts(&t), t.asked.asked(), seen(&d, own).unwrap().servers),
        (
            (theirs_q, 8790, own_q, 8791),
            vec![],
            vec!["127.0.0.1".to_string()]
        )
    );
    // it can: the one that leads to the other program goes, and only that one; the page stays kept where it was,
    // and the browser is not sent by a way that is not the deck's
    t.asked.dumb.store(false, Ordering::SeqCst);
    d.through_loop_step();
    let off = vec![vec!["--https=8790".to_string(), "off".into()]];
    assert_eq!(
        (
            fronts(&t),
            t.asked.asked(),
            stood(8790),
            seen(&d, key).unwrap().servers,
            way(&d, "http://127.0.0.1:8790/", &name),
            way(&d, "http://127.0.0.1:8791/", &name)
        ),
        (
            (theirs_q, 0, own_q, 8791),
            off.clone(),
            false,
            Vec::<String>::new(),
            json!({"relay": "can"}),
            json!({"through": format!("https://{HOST}:8791/"), "mine": true})
        )
    );
    // (and nothing is asked a second time)
    d.through_loop_step();
    assert_eq!(t.asked.asked(), off);
    // asked for again by https, the page is passed on by another port, with Tailscale in front of that one
    let (ok, said) = relay(&d, "http://127.0.0.1:8790/", true, &name);
    let q = q_of(&d, key);
    assert_eq!(
        (ok, said, q != theirs_q, fronts(&t), t.asked.asked().len()),
        (
            true,
            json!({"msg": "", "through": format!("https://{HOST}:8790/"), "mine": true}),
            true,
            (q, 8790, own_q, 8791),
            2
        )
    );
    assert_eq!(
        t.asked.asked()[1],
        vec![
            "--bg".to_string(),
            "--https=8790".into(),
            format!("http://127.0.0.1:{q}")
        ]
    );
    d.close_all();
    // one that leads elsewhere by now is the person's own: it is left, and only forgotten as the deck's. And a port
    // is another program's only when it was seen so at two passes running
    assert!(let_go(own_q));
    keep(8790);
    stands(8790, 3000);
    *t.asked.asked.lock().unwrap() = Vec::new();
    let d = t.deck(json!({}), false);
    d.through_loop_step();
    assert_eq!(fronts(&t), (theirs_q, 8790, own_q, 8791));
    d.through_loop_step();
    assert_eq!(
        (fronts(&t), t.asked.asked(), stood(8790)),
        ((theirs_q, 0, own_q, 8791), vec![], true)
    );
    d.close_all();
    // (on Linux, where the machine has more addresses of its own: the deck listens for the page on a second one
    // while its own address is the other program's. What Tailscale stands on leads to that program all the same:
    // it is no way the deck gives out, and it goes)
    if can_bind("127.0.0.2") {
        *t.net.ips.lock().unwrap() = vec!["127.0.0.2".into()];
        keep(8790);
        stands(8790, theirs_q);
        assert!(let_go(own_q));
        let d = t.deck(json!({}), false);
        d.through_loop_step();
        assert_eq!(
            (
                seen(&d, key).unwrap().servers,
                way(&d, "http://127.0.0.1:8790/", &name),
                fronts(&t)
            ),
            (
                vec!["127.0.0.2".to_string()],
                json!({"relay": "can"}),
                (theirs_q, 8790, own_q, 8791)
            )
        );
        d.through_loop_step();
        assert_eq!(
            (fronts(&t), t.asked.asked()),
            ((theirs_q, 0, own_q, 8791), off)
        );
        d.close_all();
    }
    // (the other program's port was never the deck's to take)
    assert!(pages::bound_at("127.0.0.1", theirs_q));
    drop(theirs);
}

#[test]
fn why_a_page_is_not_passed_on_is_said_as_what_it_is() {
    let all = [
        pages::NotOpen::Full,
        pages::NotOpen::Front,
        pages::NotOpen::Port,
        pages::NotOpen::Listen,
    ];
    let words: Vec<(String, String)> = all.iter().map(|w| w.words()).collect();
    for (i, (zh, en)) in words.iter().enumerate() {
        assert!(
            zh.starts_with("没有转成：") && en.starts_with("Not passed on: "),
            "{zh} / {en}"
        );
        assert!(
            words
                .iter()
                .enumerate()
                .all(|(j, w)| i == j || (w.0 != *zh && w.1 != *en))
        );
    }
    // (only the first is about how many there are)
    assert_eq!(
        words
            .iter()
            .map(|(zh, _)| zh.contains(&pages::RELAYS_MAX.to_string()))
            .collect::<Vec<_>>(),
        vec![true, false, false, false]
    );
}
