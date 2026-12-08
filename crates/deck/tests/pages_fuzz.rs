//! The proxy that passes pages on, given what nobody would write: requests and answers broken at random, by the
//! hundred. `pages_cross` holds it to the Python's on the wire for requests made to trip it; this holds what no
//! comparison can: that no thread of it stops on a fault of the program's own whatever bytes come, from the browser's
//! side or the page's, and that every connection gives its place back.
//!
//!     cargo test -p sturnus-deck --test pages_fuzz
//!
//! Nothing real is reached: the far side is the test's own on this machine's loopback, Tailscale and the deck's
//! sign-in are stand-ins. The same bytes every run (the numbers are drawn from a fixed start).

mod pages_common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pages_common::*;
use sturnus_deck::pages::{self, ThroughServer, ThroughTo};

/// Numbers drawn one after another from a start (xorshift): the same every run.
struct Drawn(u64);

impl Drawn {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// The bytes a reader of HTTP trips on.
const TROUBLE: &[&[u8]] = &[
    b"\r",
    b"\n",
    b"\r\n",
    b"\r\n\r\n",
    b"\n\n",
    b"\0",
    b":",
    b" ",
    b"\t",
    b"\x0b",
    b"\x0c",
    b"\x1c",
    b"\x80",
    b"\xff",
    b"\xc3\x28",
    b";",
    b",",
    b"=",
    b"%",
    b"%00",
    b"%zz",
    b"/",
    b"//",
    b"..",
    b"?",
    b"#",
    b"[",
    b"]",
    b"@",
    b"-",
    b"0",
    b"9999999999999999999999",
    b"-1",
    b"0x10",
    b"chunked",
    b"Transfer-Encoding: chunked\r\n",
    b"Content-Length: 7\r\n",
    b"Content-Length: 0\r\n",
    b"Host: evil.example\r\n",
    b"Connection: upgrade\r\n",
    b"Upgrade: websocket\r\n",
    b"Cookie: deck=good\r\n",
    b"Set-Cookie: deck=x\r\n",
    b"HTTP/1.1",
    b"HTTP/0.9",
    b"HTTP/9.9",
    b"1\r\nx\r\n",
    b"0\r\n\r\n",
    b"ffffffffffff\r\n",
    b" \r\n continued",
];

/// One of the bytes broken: some changed, some put in, some taken out, some said twice, the rest cut off.
fn broken(d: &mut Drawn, whole: &[u8]) -> Vec<u8> {
    let mut b = whole.to_vec();
    for _ in 0..1 + d.below(4) {
        let at = d.below(b.len() + 1);
        match d.below(7) {
            0 if !b.is_empty() => {
                let i = at.min(b.len() - 1);
                b[i] = d.next() as u8;
            }
            1 | 2 => {
                let t = TROUBLE[d.below(TROUBLE.len())];
                b.splice(at..at, t.iter().copied());
            }
            3 if !b.is_empty() => {
                let end = (at + 1 + d.below(12)).min(b.len());
                b.drain(at.min(end)..end);
            }
            4 if !b.is_empty() => {
                let end = (at + 1 + d.below(40)).min(b.len());
                let again: Vec<u8> = b[at.min(end)..end].to_vec();
                b.splice(at..at, again);
            }
            5 => b.truncate(at),
            _ => {
                let many = vec![TROUBLE[d.below(TROUBLE.len())]; 1 + d.below(300)].concat();
                b.splice(at..at, many);
            }
        }
    }
    b
}

/// What a browser may ask (signed in to the deck: what is not, is turned away before anything is read of it).
fn asks(q: u16) -> Vec<Vec<u8>> {
    let me = format!("Host: 127.0.0.1:{q}\r\nCookie: deck=good\r\n");
    [
        format!("GET /s/any?x=1 HTTP/1.1\r\n{me}Accept: text/html\r\n\r\n"),
        format!("HEAD /s/any HTTP/1.1\r\n{me}\r\n"),
        format!("POST /s/any HTTP/1.1\r\n{me}Content-Type: application/json\r\nContent-Length: 11\r\n\r\n{{\"a\": \"xy\"}}"),
        format!("PUT /s/any HTTP/1.1\r\n{me}Transfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6;ext=1\r\n world\r\n0\r\nX-After: t\r\n\r\n"),
        format!("GET /s/any HTTP/1.1\r\n{me}Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\nfirst words"),
        format!("GET /s/any HTTP/1.1\r\n{me}Origin: http://127.0.0.1:{q}\r\nReferer: http://127.0.0.1:{q}/page?z=1\r\nX-Forwarded-Host: 127.0.0.1:{q}\r\nX-Forwarded-Proto: https\r\n\r\n"),
        format!("OPTIONS /s/any HTTP/1.0\r\n{me}X-Folded: a\r\n b\r\n\r\n"),
        format!("DELETE /s/any HTTP/1.1\r\n{me}Content-Length: 3\r\nExpect: 100-continue\r\n\r\nabc"),
    ]
    .into_iter()
    .map(String::into_bytes)
    .collect()
}

/// What a page may answer.
fn answers(far: u16) -> Vec<Vec<u8>> {
    [
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 5\r\nConnection: keep-alive\r\n\r\nhello".to_string(),
        format!("HTTP/1.1 302 Found\r\nSet-Cookie: deck=stolen; Path=/\r\nSet-Cookie: app=1\r\nLocation: http://127.0.0.1:{far}/next?a=1\r\nContent-Length: 0\r\n\r\n"),
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n".to_string(),
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\nfrom the page".to_string(),
        "HTTP/1.1 103 Early Hints\r\nLink: </app.js>; rel=preload\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok".to_string(),
        "HTTP/1.1 200 OK\r\nContent-Security-Policy: default-src 'self'; frame-ancestors http://127.0.0.1:7788\r\nX-Frame-Options: DENY\r\nContent-Length: 2\r\n\r\nok".to_string(),
        "HTTP/1.0 204 No Content\r\n\r\n".to_string(),
        "HTTP/1.1 304 Not Modified\r\nETag: \"x\"\r\n\r\n".to_string(),
    ]
    .into_iter()
    .map(String::into_bytes)
    .collect()
}

const CLEAN: &[u8] =
    b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 5\r\n\r\nclean";

#[test]
fn no_thread_of_the_proxy_stops_whatever_bytes_come_and_every_place_is_given_back() {
    let (_tmp, dir) = home("fuzz");
    // (a fault of the program's own in one of the proxy's threads is counted, with its words)
    static FAULTS: AtomicUsize = AtomicUsize::new(0);
    static WORDS: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if std::thread::current()
            .name()
            .is_some_and(|n| n.starts_with("through"))
        {
            FAULTS.fetch_add(1, Ordering::SeqCst);
            let mut w = WORDS.lock().unwrap_or_else(|e| e.into_inner());
            if w.len() < 5 {
                w.push(info.to_string());
            }
        }
        before(info);
    }));

    // the page: broken answers, drawn as they are asked for; a whole one for a path that says so
    let far_port = Arc::new(Mutex::new(0u16));
    let (port_of, drawn) = (
        far_port.clone(),
        Arc::new(Mutex::new(Drawn(0x9e37_79b9_7f4a_7c15))),
    );
    let script: Script = Arc::new(move |path: &str, _got: &[u8]| {
        if path.starts_with("/clean") {
            return Act::Say(CLEAN.to_vec());
        }
        let mut d = drawn.lock().unwrap();
        let all = answers(*port_of.lock().unwrap());
        let which = d.below(all.len());
        let said = broken(&mut d, &all[which]);
        match d.below(10) {
            0 => Act::Close,
            1 | 2 => Act::SayClose(said),
            3 => Act::Upper(said),
            _ => Act::Say(said),
        }
    });
    let far = Far::start(script, Duration::from_millis(15));
    *far_port.lock().unwrap() = far.port;

    let live = Arc::new(pages::Live::default());
    let mut to = ThroughTo::new(
        ("http".into(), "127.0.0.1".into(), far.port),
        (7788, 7443),
        Net::new(Some(HOST), Some(OWNER), &[]),
        access(&dir),
        resolve(),
    );
    to.live = Some(live.clone());
    to.used = Some(Arc::new(std::sync::atomic::AtomicU64::new(0)));
    (to.wait, to.timeout, to.idle) = (0.4, 0.4, 0.4);
    let through = ThroughServer::bind("127.0.0.1", 0, Arc::new(to)).unwrap();
    let q = through.addr.port();

    // eight browsers at once, a hundred and fifty requests each: whole ones now and then, the rest broken; some say
    // all they have and shut their side, some stop in the middle and wait
    let answered = AtomicUsize::new(0);
    // (a head handed to the browser with a CR in it that ends no line: none, since 0.45.1, whatever the page said)
    let bare: Mutex<Vec<String>> = Mutex::new(Vec::new());
    std::thread::scope(|sc| {
        for n in 0..8u64 {
            let (answered, bare) = (&answered, &bare);
            sc.spawn(move || {
                let mut d = Drawn(0x2545_f491_4f6c_dd1d ^ (n + 1).wrapping_mul(0x9e37_79b9));
                let all = asks(q);
                for i in 0..150 {
                    let whole = &all[d.below(all.len())];
                    let said = if i % 10 == 0 {
                        whole.clone()
                    } else {
                        broken(&mut d, whole)
                    };
                    // (in one piece, or in two with a pause between them)
                    let cut = d.below(said.len() + 1);
                    let pieces = if d.below(4) == 0 {
                        vec![(0, said[..cut].to_vec()), (20, said[cut..].to_vec())]
                    } else {
                        vec![(0, said)]
                    };
                    let sent = Sent {
                        pieces,
                        half_close: d.below(5) != 0,
                        read_for: Duration::from_millis(1500),
                    };
                    let back = play(q, &sent, &|b: &[u8]| b.to_vec());
                    if back.bytes.starts_with(b"HTTP/1.") {
                        answered.fetch_add(1, Ordering::SeqCst);
                        let b = &back.bytes;
                        let end = b
                            .windows(4)
                            .position(|w| w == b"\r\n\r\n")
                            .unwrap_or(b.len());
                        if (0..end).any(|i| b[i] == b'\r' && b.get(i + 1) != Some(&b'\n')) {
                            bare.lock().unwrap().push(shown(&b[..end]));
                        }
                    }
                }
            });
        }
    });
    let faults = FAULTS.load(Ordering::SeqCst);
    assert_eq!(
        faults,
        0,
        "a thread of the proxy stopped on a fault of its own: {:?}",
        WORDS.lock().unwrap()
    );
    assert!(
        answered.load(Ordering::SeqCst) > 300,
        "most of them were answered in words: {}",
        answered.load(Ordering::SeqCst)
    );
    let bare = bare.into_inner().unwrap();
    assert!(bare.is_empty(), "heads with a bare CR handed on: {bare:?}");
    eprintln!(
        "1200 requests (one in ten whole, the rest broken), the page's answers broken as drawn: {} answered in words, \
         no head with a bare CR, no fault in a thread of the proxy",
        answered.load(Ordering::SeqCst)
    );

    // every place is given back: more whole requests than there are places, one after another, each answered
    // (a place not given back by any of the twelve hundred would be missing now)
    let clean = format!("GET /clean HTTP/1.1\r\nHost: 127.0.0.1:{q}\r\nCookie: deck=good\r\n\r\n")
        .into_bytes();
    let wait_until = Instant::now() + Duration::from_secs(5);
    while !live.is_empty() && Instant::now() < wait_until {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        live.is_empty(),
        "nothing is noted as under way any more: {}",
        live.len()
    );
    for i in 0..pages::THROUGH_AT_ONCE * 2 + 8 {
        let sent = Sent {
            pieces: vec![(0, clean.clone())],
            half_close: false,
            read_for: Duration::from_millis(1500),
        };
        let back = play(q, &sent, &|b: &[u8]| b.to_vec());
        assert!(
            back.bytes.starts_with(b"HTTP/1.1 200") && back.bytes.ends_with(b"clean"),
            "request {i}: {}",
            shown(&back.bytes)
        );
    }
    assert_eq!(
        FAULTS.load(Ordering::SeqCst),
        0,
        "{:?}",
        WORDS.lock().unwrap()
    );
    drop(through);
}
