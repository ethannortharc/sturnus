//! The listener: HTTP as the browser speaks it, each request handed to the tables. (`ThreadingHTTPServer`, `serve`,
//! and the limits of `Handler`: `NEXT_WAIT`, `ANSWER_WAIT`.)
//!
//! A request is answered on a worker thread of its own, as the Python answers each on a thread: what handles it may
//! take its time (the record, a command run), and never holds up another. An answer may take its connection over
//! (`Answer::upgrade`): the 101 is sent, and the connection is handed on as a plain blocking one, with what had been
//! read from it already.

use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;

use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio::time::{Instant, Sleep};

use super::req::Req;
use super::table::Web;

/// (bytes of a request's body: a recording to be put into words is the largest thing sent, 25 MB at most)
const BODY_MOST: usize = 32 * 1024 * 1024;

/// How long a connection may stand still. (The Python's `NEXT_WAIT` and `ANSWER_WAIT`.)
#[derive(Clone, Copy, Debug)]
pub struct Waits {
    /// Seconds a connection may stay open with nothing asked on it: a browser's spare connection, or one kept for
    /// its next request.
    pub next: f64,
    /// Seconds one piece of a request's body may take to come, and one piece of an answer to be taken: a large file
    /// over a slow link.
    pub answer: f64,
}

impl Default for Waits {
    fn default() -> Waits {
        Waits {
            next: 75.0,
            answer: 3600.0,
        }
    }
}

/// A connection that ends when nothing has moved on it for as long as it may stand still: `waits.answer` while a
/// request is being handled (`busy`: from its head to its answer's making) or a piece of an answer waits to be
/// taken (`blocked`), `waits.next` otherwise: while it waits for a request.
struct Timed {
    stream: TcpStream,
    waits: Waits,
    busy: Arc<AtomicBool>,
    /// A piece of an answer could not be written yet: the far side is slow to take it.
    blocked: bool,
    /// When something last moved.
    last: Instant,
    still: Pin<Box<Sleep>>,
}

impl Timed {
    fn new(stream: TcpStream, waits: Waits, busy: Arc<AtomicBool>) -> Timed {
        let last = Instant::now();
        let still = Box::pin(tokio::time::sleep_until(
            last + Duration::from_secs_f64(waits.next),
        ));
        Timed {
            stream,
            waits,
            busy,
            blocked: false,
            last,
            still,
        }
    }

    /// Something moved: the wait begins anew.
    fn moved(&mut self) {
        self.last = Instant::now();
    }

    /// Nothing moves now: whether it has stood still for too long, by the limit that holds at this moment.
    fn too_long(&mut self, cx: &mut Context<'_>) -> Poll<std::io::Error> {
        let at_work = self.blocked || self.busy.load(Ordering::Relaxed);
        let limit = if at_work {
            self.waits.answer
        } else {
            self.waits.next
        };
        let until = self.last + Duration::from_secs_f64(limit);
        if self.still.deadline() != until {
            self.still.as_mut().reset(until);
        }
        match self.still.as_mut().poll(cx) {
            Poll::Ready(()) => Poll::Ready(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("nothing moved for {limit} s"),
            )),
            Poll::Pending => Poll::Pending,
        }
    }
}

impl AsyncRead for Timed {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match Pin::new(&mut self.stream).poll_read(cx, buf) {
            Poll::Ready(done) => {
                self.moved();
                Poll::Ready(done)
            }
            Poll::Pending => self.too_long(cx).map(Err),
        }
    }
}

impl AsyncWrite for Timed {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match Pin::new(&mut self.stream).poll_write(cx, buf) {
            Poll::Ready(done) => {
                self.blocked = false;
                self.moved();
                // (a piece of an answer is out. The read that waits for the next request was begun while this one
                // was at work, with the long limit: the wait is set anew here, by the limit that holds now, so that
                // the connection is looked at again when it runs out)
                let _ = self.too_long(cx);
                Poll::Ready(done)
            }
            Poll::Pending => {
                self.blocked = true;
                self.too_long(cx).map(Err)
            }
        }
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}

/// A request is no longer being handled when this goes (however its handling ends).
struct Done(Arc<AtomicBool>);

impl Drop for Done {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

fn plain(status: StatusCode) -> Response<Full<Bytes>> {
    let mut r = Response::new(Full::new(Bytes::new()));
    *r.status_mut() = status;
    r
}

async fn answer(
    web: Arc<Web>,
    peer: SocketAddr,
    busy: Arc<AtomicBool>,
    mut request: Request<Incoming>,
) -> Result<Response<Full<Bytes>>, std::convert::Infallible> {
    // (a request has begun: until its answer is made, a piece of its body may take as long as a large file needs)
    busy.store(true, Ordering::Relaxed);
    let _done = Done(busy);
    let on_upgrade = hyper::upgrade::on(&mut request);
    let (parts, body) = request.into_parts();
    let Ok(body) = Limited::new(body, BODY_MOST).collect().await else {
        return Ok(plain(StatusCode::PAYLOAD_TOO_LARGE));
    };
    let req = Req {
        method: parts.method.as_str().to_string(),
        path: parts
            .uri
            .path_and_query()
            .map_or_else(|| parts.uri.path().to_string(), |p| p.as_str().to_string()),
        headers: parts
            .headers
            .iter()
            .map(|(k, v)| {
                (
                    k.as_str().to_lowercase(),
                    String::from_utf8_lossy(v.as_bytes()).into_owned(),
                )
            })
            .collect(),
        peer: peer.ip().to_canonical().to_string(),
        body: body.to_bytes().to_vec(),
    };
    let done = tokio::task::spawn_blocking(move || web.handle(&req)).await;
    let Ok(a) = done else {
        // (what handled it panicked: said so, and the listener goes on)
        return Ok(plain(StatusCode::INTERNAL_SERVER_ERROR));
    };
    if let Some(taking) = a.takeover.as_ref().and_then(|t| t.take()) {
        // (the 101 goes out, then the connection is no longer HTTP's: handed on as a blocking one, as the Python
        // goes on with the raw connection)
        tokio::spawn(async move {
            let Ok(upgraded) = on_upgrade.await else {
                return;
            };
            let Ok(parts) = upgraded.downcast::<TokioIo<Timed>>() else {
                return;
            };
            let (timed, read) = (parts.io.into_inner(), parts.read_buf.to_vec());
            let Ok(stream) = timed.stream.into_std() else {
                return;
            };
            if stream.set_nonblocking(false).is_ok() {
                let _ = tokio::task::spawn_blocking(move || taking(stream, read)).await;
            }
        });
    }
    let mut out = Response::builder().status(a.status);
    for (k, v) in &a.headers {
        out = out.header(k.as_str(), v.as_str());
    }
    Ok(out
        .body(Full::new(Bytes::from(a.body)))
        .unwrap_or_else(|_| plain(StatusCode::INTERNAL_SERVER_ERROR)))
}

/// Bind an address: an error says why it could not be had (taken by another program, not this machine's).
pub async fn bind(addr: SocketAddr) -> std::io::Result<tokio::net::TcpListener> {
    tokio::net::TcpListener::bind(addr).await
}

/// Answer what comes in on a bound address until the task is dropped.
pub async fn serve(web: Arc<Web>, listener: tokio::net::TcpListener) -> std::io::Result<()> {
    serve_with(web, listener, Waits::default()).await
}

/// Listen on this machine's Tailscale address too: only the tailnet reaches it; who comes in is checked per request.
/// (`bind_tailnet`.) The first of its addresses that can be had is served for good; while none can (Tailscale not
/// up yet) the tailnet is asked anew after `again`. Bound to the address as it is at that time: it only changes when
/// the node is registered anew.
pub async fn bind_tailnet(web: Arc<Web>, port: u16, again: Duration) {
    loop {
        let tailnet = web.tailnet.clone();
        // (asking runs the tailscale command: not on the thread the listeners share)
        let ips = tokio::task::spawn_blocking(move || {
            tailnet.this();
            tailnet.ips()
        })
        .await
        .unwrap_or_default();
        for ip in ips {
            let Ok(addr) = format!("{ip}:{port}").parse::<SocketAddr>() else {
                continue;
            };
            let Ok(listener) = bind(addr).await else {
                continue; // (Tailscale not up yet)
            };
            match web.https_now() {
                None => println!("sturnus also on http://{ip}:{port}"),
                Some(https) => {
                    println!("http://{ip}:{port} leads to {https} and gives nothing else")
                }
            }
            if let Err(e) = serve(web.clone(), listener).await {
                tracing::error!("the listener on {ip} ended: {e}");
            }
        }
        tokio::time::sleep(again).await;
        web.tailnet.forget();
    }
}

/// `serve`, with other limits than the usual ones (a test's).
pub async fn serve_with(
    web: Arc<Web>,
    listener: tokio::net::TcpListener,
    waits: Waits,
) -> std::io::Result<()> {
    loop {
        let (stream, peer) = match listener.accept().await {
            Ok(came) => came,
            // (out of files for a moment, or a connection gone before it was taken: the listener goes on)
            Err(e) => {
                tracing::warn!("a connection could not be taken: {e}");
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            }
        };
        let web = web.clone();
        tokio::spawn(async move {
            let _ = stream.set_nodelay(true);
            let busy = Arc::new(AtomicBool::new(false));
            let io = TokioIo::new(Timed::new(stream, waits, busy.clone()));
            let service =
                service_fn(move |request| answer(web.clone(), peer, busy.clone(), request));
            // (a connection that ends badly, or stood still too long, is simply over)
            let _ = http1::Builder::new()
                .serve_connection(io, service)
                .with_upgrades()
                .await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    use serde_json::json;

    use crate::access::Access;
    use crate::tailnet::NoTailnet;
    use crate::web::Answer;

    /// A tailnet of the test's own making: what it says this machine's addresses are changes as the test says,
    /// and each asking and each forgetting is counted. Nothing is asked of Tailscale.
    #[derive(Default)]
    struct Net {
        ips: std::sync::Mutex<Vec<String>>,
        asked: std::sync::atomic::AtomicUsize,
        forgot: std::sync::atomic::AtomicUsize,
    }

    impl crate::tailnet::Tailnet for Net {
        fn this(&self) -> (Option<String>, Option<String>) {
            self.asked.fetch_add(1, Ordering::SeqCst);
            (Some("box.example-net.ts.net".into()), None)
        }
        fn ips(&self) -> Vec<String> {
            self.ips.lock().unwrap().clone()
        }
        fn login(&self, _ip: &str) -> Option<(Option<String>, Option<String>)> {
            None
        }
        fn forget(&self) {
            self.forgot.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn the_tailnet_s_address_is_listened_on_once_it_can_be_had() {
        let dir = tempfile::tempdir().unwrap();
        let access = Arc::new(Access::open(&dir.path().join("access.json")).unwrap());
        let net = Arc::new(Net::default());
        let web = Arc::new(Web::new(access, net.clone(), dir.path().join("web")));
        web.route(
            1,
            "GET",
            "/api/asked",
            Arc::new(|a| Answer::json(a.req, &json!({"path": a.req.path}), 200)),
        );
        let signed = web.access.login(&web.access.token(), "browser").0.unwrap();
        // (a port nobody listens on: taken for a moment to learn its number)
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let task = rt.spawn(bind_tailnet(web, port, Duration::from_millis(40)));
        let until = |what: &dyn Fn() -> bool, why: &str| {
            let end = std::time::Instant::now() + Duration::from_secs(10);
            while !what() {
                assert!(std::time::Instant::now() < end, "{why}");
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        // (Tailscale not up yet: no address, then one that is not this machine's: asked again and again, each
        // time anew)
        until(
            &|| net.forgot.load(Ordering::SeqCst) >= 2,
            "it did not ask again",
        );
        *net.ips.lock().unwrap() = vec!["not an address".into(), "192.0.2.1".into()];
        let seen = net.forgot.load(Ordering::SeqCst);
        until(
            &|| net.forgot.load(Ordering::SeqCst) >= seen + 2,
            "it did not ask again",
        );
        assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err());
        assert!(net.asked.load(Ordering::SeqCst) >= net.forgot.load(Ordering::SeqCst));
        // (up: the first address that can be had is listened on, and served for good)
        *net.ips.lock().unwrap() = vec!["192.0.2.1".into(), "127.0.0.1".into(), "127.0.0.1".into()];
        until(
            &|| std::net::TcpStream::connect(("127.0.0.1", port)).is_ok(),
            "the address was not listened on",
        );
        let mut conn = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        conn.set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        write!(
            conn,
            "GET /api/asked HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nCookie: deck={signed}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut said = String::new();
        conn.read_to_string(&mut said).unwrap();
        assert!(said.starts_with("HTTP/1.1 200"), "{said}");
        assert!(said.ends_with(r#"{"path": "/api/asked"}"#), "{said}");
        // (and nothing more is asked of the tailnet while it is served)
        let (asked, forgot) = (
            net.asked.load(Ordering::SeqCst),
            net.forgot.load(Ordering::SeqCst),
        );
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(
            (asked, forgot),
            (
                net.asked.load(Ordering::SeqCst),
                net.forgot.load(Ordering::SeqCst)
            )
        );
        // (the part gone: its listener with it)
        task.abort();
        until(
            &|| std::net::TcpStream::connect(("127.0.0.1", port)).is_err(),
            "the listener stayed",
        );
    }

    /// A deck's web side on a port of its own, with a route that says what it was asked and one that takes the
    /// connection over and says back what it is sent, in capitals.
    fn listening(waits: Waits) -> (tokio::runtime::Runtime, Deck, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let access = Arc::new(Access::open(&dir.path().join("access.json")).unwrap());
        let web = Arc::new(Web::new(
            access,
            Arc::new(NoTailnet),
            dir.path().join("web"),
        ));
        let signed = web.access.login(&web.access.token(), "browser").0.unwrap();
        web.route(
            1,
            "GET",
            "/api/asked",
            Arc::new(|a| {
                Answer::json(a.req, &json!({"path": a.req.path, "peer": a.req.peer}), 200)
            }),
        );
        web.route(
            2,
            "POST",
            "/api/len",
            Arc::new(|a| Answer::json(a.req, &json!({"n": a.req.body.len()}), 200)),
        );
        web.route(
            3,
            "GET",
            "/api/shout",
            Arc::new(|_| {
                Answer::upgrade(
                    &[("Upgrade", "shout"), ("Connection", "Upgrade")],
                    |mut conn, read| {
                        // (what came with the request, then what comes: each piece back in capitals, until "bye")
                        let mut said = read;
                        let mut buf = [0u8; 64];
                        loop {
                            if !said.is_empty() {
                                let _ = conn.write_all(&said.to_ascii_uppercase());
                                if said.ends_with(b"bye") {
                                    return;
                                }
                            }
                            match conn.read(&mut buf) {
                                Ok(n) if n > 0 => said = buf[..n].to_vec(),
                                _ => return,
                            }
                        }
                    },
                )
            }),
        );
        web.route(
            4,
            "GET",
            "/api/big",
            Arc::new(|_| Answer {
                status: 200,
                headers: vec![("Content-Type".into(), "application/octet-stream".into())],
                body: vec![b'z'; 24 * 1024 * 1024],
                takeover: None,
            }),
        );
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let listener = rt.block_on(bind("127.0.0.1:0".parse().unwrap())).unwrap();
        let addr = listener.local_addr().unwrap();
        rt.spawn(serve_with(web, listener, waits));
        // (the headers of one signed in, asking this very address)
        let head = format!(
            "Host: 127.0.0.1:{}\r\nCookie: deck={signed}\r\n",
            addr.port()
        );
        (rt, Deck { addr, head }, dir)
    }

    /// Where the deck listens, and the header lines of a request from one signed in.
    struct Deck {
        addr: SocketAddr,
        head: String,
    }

    impl Deck {
        fn connect(&self) -> std::net::TcpStream {
            std::net::TcpStream::connect(self.addr).unwrap()
        }

        /// A request's head: its first line, the sign-in, and MORE header lines (each ended).
        fn ask(&self, line: &str, more: &str) -> Vec<u8> {
            format!("{line} HTTP/1.1\r\n{}{more}\r\n", self.head).into_bytes()
        }
    }

    /// What comes back on a connection until its far side closes it or nothing comes for a while.
    fn rest(conn: &mut std::net::TcpStream, wait: Duration) -> (String, bool) {
        conn.set_read_timeout(Some(wait)).unwrap();
        let (mut all, mut buf) = (Vec::new(), [0u8; 4096]);
        loop {
            match conn.read(&mut buf) {
                Ok(0) => return (String::from_utf8_lossy(&all).into_owned(), true),
                Ok(n) => all.extend_from_slice(&buf[..n]),
                Err(_) => return (String::from_utf8_lossy(&all).into_owned(), false),
            }
        }
    }

    #[test]
    fn a_browser_taken_out_keeps_no_connection_it_had_open() {
        let (_rt, deck, dir) = listening(Waits::default());
        let mut conn = deck.connect();
        conn.write_all(&deck.ask(
            "GET /api/shout",
            "Connection: Upgrade\r\nUpgrade: shout\r\n",
        ))
        .unwrap();
        let (head, _) = rest(&mut conn, Duration::from_millis(300));
        assert!(head.starts_with("HTTP/1.1 101"), "{head}");
        // (looked at more than once while it holds)
        std::thread::sleep(crate::web::answer::LOOK * 2);
        conn.write_all(b"here").unwrap();
        assert_eq!(
            rest(&mut conn, Duration::from_millis(300)),
            ("HERE".into(), false)
        );
        let sid = deck.head.split("deck=").nth(1).unwrap().trim();
        // (as another process does it: the file is read anew)
        let other = Access::open(&dir.path().join("access.json")).unwrap();
        other.drop_key(&Access::key(sid));
        let (_, closed) = rest(&mut conn, crate::web::answer::LOOK * 3);
        assert!(closed);
    }

    #[test]
    fn requests_are_answered_one_after_another_on_a_connection_kept() {
        let (_rt, deck, _dir) = listening(Waits::default());
        let mut conn = deck.connect();
        conn.write_all(&deck.ask("GET /api/asked?x=1", "")).unwrap();
        let (first, closed) = rest(&mut conn, Duration::from_millis(400));
        assert!(
            first.starts_with("HTTP/1.1 200 OK\r\n")
                && first.contains(r#""path": "/api/asked?x=1""#)
                && first.contains(r#""peer": "127.0.0.1""#),
            "{first}"
        );
        assert!(!closed);
        let body = "x".repeat(70000);
        let mut post = deck.ask(
            "POST /api/len",
            &format!("X-Deck: 1\r\nContent-Length: {}\r\n", body.len()),
        );
        post.extend_from_slice(body.as_bytes());
        conn.write_all(&post).unwrap();
        let (second, closed) = rest(&mut conn, Duration::from_millis(400));
        assert!(second.contains(r#"{"n": 70000}"#) && !closed, "{second}");
        // (one not signed in is turned away by the gate, through the same listener)
        let mut other = deck.connect();
        other
            .write_all(b"GET /api/asked HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .unwrap();
        assert!(
            rest(&mut other, Duration::from_millis(400))
                .0
                .starts_with("HTTP/1.1 401 ")
        );
    }

    #[test]
    fn a_connection_with_nothing_asked_on_it_is_closed_after_its_wait_and_one_at_work_is_not() {
        let (_rt, deck, _dir) = listening(Waits {
            next: 0.6,
            answer: 30.0,
        });
        // (nothing asked at all)
        let mut idle = deck.connect();
        let began = std::time::Instant::now();
        let (got, closed) = rest(&mut idle, Duration::from_secs(5));
        assert!(closed && got.is_empty(), "{got:?}");
        assert!(
            began.elapsed() >= Duration::from_millis(500)
                && began.elapsed() < Duration::from_secs(3),
            "{:?}",
            began.elapsed()
        );
        // (kept after a request: the same wait for the next one)
        let mut kept = deck.connect();
        kept.write_all(&deck.ask("GET /api/asked", "")).unwrap();
        let began = std::time::Instant::now();
        let (got, closed) = rest(&mut kept, Duration::from_secs(5));
        assert!(closed && got.contains("200 OK"), "{got:?}");
        assert!(
            began.elapsed() >= Duration::from_millis(500)
                && began.elapsed() < Duration::from_secs(3),
            "{:?}",
            began.elapsed()
        );
        // (a body that comes slowly is a request at work: pieces a second apart are waited for, past the wait for a
        // next request)
        let mut slow = deck.connect();
        slow.write_all(&deck.ask("POST /api/len", "X-Deck: 1\r\nContent-Length: 4\r\n"))
            .unwrap();
        for piece in [b"ab", b"cd"] {
            std::thread::sleep(Duration::from_millis(1000));
            slow.write_all(piece).unwrap();
        }
        let (got, _) = rest(&mut slow, Duration::from_millis(400));
        assert!(got.contains(r#"{"n": 4}"#), "{got:?}");
    }

    #[test]
    fn an_upgrade_let_in_hands_the_connection_over_with_what_was_already_read() {
        let (_rt, deck, _dir) = listening(Waits {
            next: 0.6,
            answer: 30.0,
        });
        let mut conn = deck.connect();
        // (the first words come in the same packet as the request)
        let mut ask = deck.ask(
            "GET /api/shout",
            "Connection: Upgrade\r\nUpgrade: shout\r\n",
        );
        ask.extend_from_slice(b"hello");
        conn.write_all(&ask).unwrap();
        let (got, closed) = rest(&mut conn, Duration::from_millis(500));
        assert!(
            got.starts_with("HTTP/1.1 101 Switching Protocols\r\n"),
            "{got}"
        );
        let head_end = got.find("\r\n\r\n").unwrap() + 4;
        let head = got[..head_end].to_lowercase();
        assert!(
            head.contains("upgrade: shout\r\n") && head.contains("connection: upgrade\r\n"),
            "{got}"
        );
        assert_eq!((&got[head_end..], closed), ("HELLO", false));
        // (taken over, it is no longer held to the wait for a next request)
        std::thread::sleep(Duration::from_millis(1200));
        conn.write_all(b"still here").unwrap();
        assert_eq!(
            rest(&mut conn, Duration::from_millis(400)),
            ("STILL HERE".to_string(), false)
        );
        conn.write_all(b"bye").unwrap();
        assert_eq!(
            rest(&mut conn, Duration::from_secs(3)),
            ("BYE".to_string(), true)
        );
    }

    #[test]
    fn an_answer_taken_slowly_is_waited_for_past_the_wait_for_a_next_request() {
        let (_rt, deck, _dir) = listening(Waits {
            next: 0.6,
            answer: 30.0,
        });
        let mut conn = deck.connect();
        conn.write_all(&deck.ask("GET /api/big", "Connection: close\r\n"))
            .unwrap();
        // (more than the connection's buffers hold: the listener cannot write on until this side reads)
        std::thread::sleep(Duration::from_millis(1800));
        conn.set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        let mut all = Vec::new();
        conn.read_to_end(&mut all).unwrap();
        assert!(all.len() > 24 * 1024 * 1024, "{} bytes came", all.len());
        assert!(all.ends_with(b"zzzz"));
    }

    #[test]
    fn many_at_once_are_each_answered() {
        let (_rt, deck, _dir) = listening(Waits::default());
        let deck = Arc::new(deck);
        let asked: Vec<_> = (0..40)
            .map(|i| {
                let deck = deck.clone();
                std::thread::spawn(move || {
                    let mut conn = deck.connect();
                    conn.write_all(
                        &deck.ask(&format!("GET /api/asked?n={i}"), "Connection: close\r\n"),
                    )
                    .unwrap();
                    rest(&mut conn, Duration::from_secs(10))
                        .0
                        .contains(&format!("/api/asked?n={i}\""))
                })
            })
            .collect();
        assert!(asked.into_iter().all(|t| t.join().unwrap()));
    }
}
