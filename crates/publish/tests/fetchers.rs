//! The numbers read back, against a stand-in server of the test's own on 127.0.0.1: each kind's address and what it
//! reads; what a request carries (the headers and the address, nothing else); a failure kept and not tried again the
//! same day; an answer that sends elsewhere followed only within its host; the YouTube key used and kept out of every
//! fault and the record.

mod w;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::json;
use sturnus_publish::look::{self, Bases};
use sturnus_publish::store;
use w::{W, contains};

/// A request as the server saw it: its first line and its headers (names in small letters).
#[derive(Clone, Debug)]
struct Seen {
    line: String,
    heads: Vec<(String, String)>,
}

type Handler = Arc<dyn Fn(&str) -> (u16, Vec<(String, String)>, Vec<u8>) + Send + Sync>;

struct Srv {
    port: u16,
    seen: Arc<Mutex<Vec<Seen>>>,
    stop: Arc<AtomicBool>,
}

impl Srv {
    fn new(h: Handler) -> Srv {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        l.set_nonblocking(true).unwrap();
        let (seen, stop): (Arc<Mutex<Vec<Seen>>>, Arc<AtomicBool>) =
            (Arc::default(), Arc::default());
        let (s2, st2) = (seen.clone(), stop.clone());
        std::thread::spawn(move || {
            while !st2.load(Ordering::SeqCst) {
                match l.accept() {
                    Ok((conn, _)) => {
                        let (h, s) = (h.clone(), s2.clone());
                        std::thread::spawn(move || serve_one(conn, h, s));
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(5)),
                }
            }
        });
        Srv { port, seen, stop }
    }

    fn base(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}

impl Drop for Srv {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

fn serve_one(mut s: TcpStream, h: Handler, seen: Arc<Mutex<Vec<Seen>>>) {
    let _ = s.set_nonblocking(false);
    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
    let mut got = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        if got.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
        match s.read(&mut buf) {
            Ok(0) | Err(_) => return,
            Ok(n) => got.extend_from_slice(&buf[..n]),
        }
    }
    let text = String::from_utf8_lossy(&got).into_owned();
    let mut lines = text.split("\r\n");
    let line = lines.next().unwrap_or("").to_string();
    let heads: Vec<(String, String)> = lines
        .take_while(|l| !l.is_empty())
        .filter_map(|l| {
            l.split_once(':')
                .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        })
        .collect();
    let path = line.split(' ').nth(1).unwrap_or("").to_string();
    seen.lock().unwrap().push(Seen { line, heads });
    let (status, more, body) = h(&path);
    let mut out = format!(
        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in more {
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    out.push_str("\r\n");
    let _ = s.write_all(out.as_bytes());
    let _ = s.write_all(&body);
}

fn key() -> String {
    concat!("AIza", "Sy", "Test0nlyNotARealKey", "0123456789ab").to_string()
}

fn js(v: serde_json::Value) -> (u16, Vec<(String, String)>, Vec<u8>) {
    (
        200,
        vec![("Content-Type".into(), "application/json".into())],
        v.to_string().into_bytes(),
    )
}

fn handler() -> Handler {
    Arc::new(|path: &str| match path {
        "/v0/item/4242.json" => {
            js(json!({"id": 4242, "score": 57, "descendants": 9, "by": "someone"}))
        }
        "/v0/item/4243.json" => (500, vec![], b"down".to_vec()),
        "/comments/abc12.json" => {
            js(json!([{"data": {"children": [{"data": {"score": 31, "num_comments": 4}}]}}]))
        }
        "/comments/abc13.json" => (403, vec![], b"blocked".to_vec()),
        "/repos/OWNER/REPO" => js(json!({"stargazers_count": 120})),
        "/v0/item/4244.json" => (
            302,
            vec![("Location".into(), "/v0/item/4242.json".into())],
            vec![],
        ),
        "/v0/item/4245.json" => (
            302,
            vec![(
                "Location".into(),
                "http://192.0.2.1/v0/item/4242.json".into(),
            )],
            vec![],
        ),
        "/v0/item/4246.json" => js(json!({"score": "x".repeat(300 << 10)})),
        p if p.starts_with("/youtube/v3/videos?") => {
            if p.contains(&format!("key={}", key())) {
                js(
                    json!({"items": [{"statistics": {"viewCount": "1000", "likeCount": "50", "commentCount": "7"}}]}),
                )
            } else {
                (400, vec![], format!("bad key in {p}").into_bytes())
            }
        }
        _ => (404, vec![], b"no".to_vec()),
    })
}

/// Reddit's numbers read, by a file of the person's own: the shipped one reads none (Reddit refuses a read without a
/// sign-in), and says a file of one's own may still try.
fn reads_reddit(w: &W) {
    let own = w.own();
    std::fs::create_dir_all(&own).unwrap();
    let shipped = include_str!("../platforms/reddit.json");
    assert_eq!(shipped.matches(r#""track": {"kind": "none"}"#).count(), 1);
    std::fs::write(
        own.join("reddit.json"),
        shipped.replace(
            r#""track": {"kind": "none"}"#,
            r#""track": {"kind": "reddit"}"#,
        ),
    )
    .unwrap();
}

/// A post of the platform PLATFORM at URL, made by the person.
fn post(w: &W, platform: &str, title: &str, url: &str) -> String {
    let p = w.piece(title, "say", "https://example.invalid/demo");
    let v = w.version(&p, platform);
    let fields = match platform {
        "reddit" => {
            json!({"do": "version_set", "id": v, "title": title, "text": "words", "where": "rust"})
        }
        "x" => json!({"do": "version_set", "id": v, "text": title}),
        _ => json!({"do": "version_set", "id": v, "title": title}),
    };
    w.ok(fields);
    if platform == "youtube" {
        // (YouTube needs a video: posted straight from the record, as the page cannot make one final without it)
        let mut ver = w.v(&v);
        ver.state = "ready".into();
        w.p.book.tx(|c| store::version_update(c, &ver)).unwrap();
    } else {
        w.ok(json!({"do": "version_ready", "id": v, "at": w.v(&v).at}));
    }
    w.ok(json!({"do": "posted", "id": v, "url": url, "at": w.v(&v).at}));
    v
}

#[test]
fn each_kind_is_read_and_a_request_carries_nothing_of_the_person_s() {
    let srv = Srv::new(handler());
    let mut w = W::new();
    reads_reddit(&w);
    w.p.bases = Bases::all_at(&srv.base());
    w.p.secrets.set("youtube_api_key", &key(), 1.0).unwrap();
    let hn = post(
        &w,
        "hn",
        "Show HN: a",
        "https://news.ycombinator.com/item?id=4242",
    );
    let rd = post(
        &w,
        "reddit",
        "b",
        "https://www.reddit.com/r/rust/comments/abc12/b/",
    );
    let yt = post(&w, "youtube", "c", "https://youtu.be/abcdefghijk");
    let x = post(&w, "x", "d", "https://x.com/someone/status/123");
    let pc = w.piece("stars", "say", "https://github.com/OWNER/REPO");
    let due = w.p.due();
    assert!(
        due.contains(&hn) && due.contains(&rd) && due.contains(&yt) && due.contains(&pc),
        "{due:?}"
    );
    assert!(
        !due.contains(&x),
        "X has no fetcher: its numbers are the person's to write"
    );
    w.p.look_pass();
    let nums = |of: &str| -> Vec<(String, f64)> {
        w.p.book
            .read(|c| store::stats_of(c, of, 0))
            .unwrap()
            .into_iter()
            .map(|s| (s.name, s.value))
            .collect()
    };
    assert_eq!(
        nums(&hn),
        vec![("comments".to_string(), 9.0), ("points".to_string(), 57.0)]
    );
    assert_eq!(
        nums(&rd),
        vec![("comments".to_string(), 4.0), ("points".to_string(), 31.0)]
    );
    assert_eq!(nums(&yt).len(), 3);
    assert_eq!(nums(&pc), vec![("stars".to_string(), 120.0)]);
    // what each request was: the address fixed in code, the post's id; a generic name; nothing else
    let seen = srv.seen();
    let lines: Vec<&str> = seen.iter().map(|s| s.line.as_str()).collect();
    for want in [
        "GET /v0/item/4242.json HTTP/1.1",
        "GET /comments/abc12.json HTTP/1.1",
        "GET /repos/OWNER/REPO HTTP/1.1",
    ] {
        assert!(lines.contains(&want), "{want} not in {lines:?}");
    }
    let yt_line = lines.iter().find(|l| l.contains("/youtube/")).unwrap();
    assert_eq!(
        *yt_line,
        format!(
            "GET /youtube/v3/videos?part=statistics&id=abcdefghijk&key={} HTTP/1.1",
            key()
        )
    );
    for s in &seen {
        let names: Vec<&str> = s.heads.iter().map(|(k, _)| k.as_str()).collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(
            sorted,
            vec!["accept", "host", "user-agent"],
            "{:?}",
            s.heads
        );
        assert_eq!(
            s.heads.iter().find(|(k, _)| k == "accept").unwrap().1,
            "application/json"
        );
        let ua = s
            .heads
            .iter()
            .find(|(k, _)| k == "user-agent")
            .map(|(_, v)| v.as_str());
        assert_eq!(ua, Some("sturnus-publish"));
        let home = std::env::var("HOME").unwrap();
        for (_, v) in &s.heads {
            assert!(!v.contains(&home) && !v.contains("sturnus/0"), "{v}");
        }
    }
    // the key is in no fault, and nowhere in the record
    assert!(!contains(&w.record_bytes(), &key()));
    // looked at today: not again today
    assert!(w.p.due().is_empty(), "{:?}", w.p.due());
    let n = srv.seen().len();
    w.p.look_pass();
    assert_eq!(srv.seen().len(), n);
    // the next day, again; a change since the day before is shown
    w.later(86400.0);
    assert_eq!(w.p.due().len(), 4);
    w.p.look_pass();
    let g = w.get();
    let gv = g["pieces"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|p| p["versions"].as_array().unwrap().clone())
        .find(|v| v["id"] == hn.as_str())
        .unwrap();
    assert_eq!(gv["post"]["numbers"].as_array().unwrap().len(), 2);
    assert_eq!(gv["post"]["numbers"][0]["change"], json!(0.0));
}

#[test]
fn a_failure_is_kept_and_tried_again_only_the_next_day() {
    let srv = Srv::new(handler());
    let mut w = W::new();
    reads_reddit(&w);
    w.p.bases = Bases::all_at(&srv.base());
    let down = post(&w, "hn", "a", "https://news.ycombinator.com/item?id=4243");
    let refused = post(
        &w,
        "reddit",
        "b",
        "https://www.reddit.com/r/rust/comments/abc13/",
    );
    let yt = post(&w, "youtube", "c", "https://youtu.be/abcdefghijk");
    let near = post(&w, "hn", "d", "https://news.ycombinator.com/item?id=4244");
    let away = post(&w, "hn", "e", "https://news.ycombinator.com/item?id=4245");
    let big = post(&w, "hn", "f", "https://news.ycombinator.com/item?id=4246");
    w.p.look_pass();
    let fault = |v: &str| {
        w.p.book
            .read(|c| store::post_get(c, v))
            .unwrap()
            .unwrap()
            .fault
    };
    assert_eq!(fault(&down), "answered 500");
    assert!(fault(&refused).contains("403"), "{}", fault(&refused));
    assert!(fault(&yt).contains("youtube_api_key"), "{}", fault(&yt));
    assert_eq!(fault(&near), "", "a redirect within the host is followed");
    assert!(fault(&away).contains("another host"), "{}", fault(&away));
    assert!(fault(&big).contains("256 KB"), "{}", fault(&big));
    assert!(!srv.seen().iter().any(|s| s.line.contains("192.0.2.1")));
    let n = srv.seen().len();
    w.later(3600.0);
    w.p.look_pass();
    assert_eq!(srv.seen().len(), n, "not tried again the same day");
    // the key set, a wrong one: the fault does not say it
    let wrong = concat!("AIza", "Sy", "Wrong0nlyNotARealKey", "0123456789a").to_string();
    w.p.secrets.set("youtube_api_key", &wrong, 1.0).unwrap();
    w.later(86400.0);
    w.p.look_pass();
    assert!(srv.seen().len() > n);
    assert!(!fault(&yt).contains(&wrong), "{}", fault(&yt));
    assert!(!contains(&w.record_bytes(), &wrong));
    // 「现在看」: the person's look, at once
    assert!(w.p.look(&down).is_err());
    assert_eq!(fault(&down), "answered 500");
}

#[test]
fn an_address_is_fixed_in_code_whatever_a_file_says() {
    // (a post's id of another shape is put in no address)
    let b = Bases::all_at("http://127.0.0.1:9");
    assert_eq!(look::address(&b, "hn", "1/../../x", ""), None);
    assert_eq!(look::address(&b, "reddit", "ABC", ""), None);
    assert_eq!(
        look::address(&b, "youtube", "abcdefghijk", "k&evil=1"),
        None
    );
    assert!(
        look::get_json("http://192.0.2.1/x").is_err(),
        "plain http goes to this machine only"
    );
}
