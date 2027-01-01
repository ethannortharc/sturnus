//! How a request is answered: JSON packed where the browser takes that, marked so that what has not changed is not
//! sent again; the page's own files. (`Handler.send_json`, `static`, `takes_gzip`, `has_it`, `end_headers`, `gz`.)

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use regex::Regex;
use serde_json::Value;
use sha2::{Digest, Sha256};
use sturnus_base::py;

use super::req::Req;

/// (bytes an answer has before it is worth packing)
pub const PACK_FROM: usize = 1024;
/// (files that pack well: text. A font or a picture is packed already)
const PACKED: [&str; 6] = [".html", ".js", ".css", ".svg", ".json", ".txt"];

static STATIC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^((fonts|vendor)/)?[A-Za-z0-9][A-Za-z0-9._-]*$").unwrap());
static GZIP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(^|,)\s*gzip\s*(;\s*q=(1|0\.[0-9]*[1-9][0-9]*)[0-9.]*\s*)?(,|$)").unwrap()
});
type PackedKey = (PathBuf, i128, u64);
/// ((file, when it changed, its size) -> it, packed)
static PACKED_FILES: LazyLock<Mutex<HashMap<PackedKey, Arc<Vec<u8>>>>> =
    LazyLock::new(Default::default);

fn content_type(ext: &str) -> &'static str {
    match ext {
        ".html" => "text/html; charset=utf-8",
        ".js" => "text/javascript; charset=utf-8",
        ".css" => "text/css; charset=utf-8",
        ".svg" => "image/svg+xml",
        ".png" => "image/png",
        ".woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// How often the sign-in of a connection that stays open is looked at again.
pub const LOOK: std::time::Duration = std::time::Duration::from_secs(2);

/// What a connection is handed to once its upgrade has been answered: the connection itself (blocking), and what was
/// already read from it past the request.
pub type Taking = Box<dyn FnOnce(std::net::TcpStream, Vec<u8>) + Send>;

/// An answer that takes its connection over (the terminal's socket): what to do with it, taken once by the listener.
#[derive(Clone)]
pub struct Takeover(Arc<Mutex<Option<Taking>>>);

impl Takeover {
    pub fn take(&self) -> Option<Taking> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

impl std::fmt::Debug for Takeover {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Takeover")
    }
}

impl PartialEq for Takeover {
    fn eq(&self, other: &Takeover) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// An answer: its status, its headers in order, its body.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// Set by `Answer::upgrade`: the listener sends the answer (a 101) and hands the connection over.
    pub takeover: Option<Takeover>,
}

/// Bytes packed as gzip. Level 5 for what is made anew for each answer (most of the gain, a few thousandths of a
/// second for the largest); 9 for a file, packed once.
pub fn gz(data: &[u8], level: u32) -> Vec<u8> {
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::new(level));
    enc.write_all(data)
        .and_then(|_| enc.finish())
        .unwrap_or_default()
}

pub fn takes_gzip(req: &Req) -> bool {
    GZIP.is_match(&req.header("Accept-Encoding").unwrap_or("").to_lowercase())
}

/// Whether the browser says it has the answer of this mark already (If-None-Match).
pub fn has_it(req: &Req, mark: &str) -> bool {
    req.header("If-None-Match")
        .unwrap_or("")
        .split(',')
        .any(|x| {
            let x = x.trim();
            x.strip_prefix("W/").unwrap_or(x) == mark
        })
}

/// Shared by readers of one immutable state. The timestamp is outside the ETag.
pub struct JsonSnapshot {
    mark: String,
    at: String,
    data: Vec<u8>,
    packed: std::sync::OnceLock<Vec<u8>>,
}

impl JsonSnapshot {
    pub fn new(o: &serde_json::Map<String, Value>, apart: &str) -> Self {
        // (`json.dumps` of the dict without that key, written entry by entry)
        let mut body = String::from("{");
        for (k, v) in o.iter().filter(|(k, _)| k.as_str() != apart) {
            if body.len() > 1 {
                body.push_str(", ");
            }
            body.push_str(&py::dumps(&Value::String(k.clone()), false));
            body.push_str(": ");
            body.push_str(&py::dumps(v, false));
        }
        body.push('}');
        let m = format!(
            "\"{}\"",
            Sha256::digest(body.as_bytes())[..12]
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        );
        let at = py::dumps(o.get(apart).unwrap_or(&Value::Null), true);
        let key = py::dumps(&Value::String(apart.to_string()), true);
        let data = format!(
            "{}{}{key}: {at}}}",
            &body[..body.len() - 1],
            if body.len() > 2 { ", " } else { "" }
        )
        .into_bytes();
        Self {
            mark: m,
            at,
            data,
            packed: Default::default(),
        }
    }

    pub fn answer(&self, req: &Req, cookies: &[String]) -> Answer {
        if has_it(req, &self.mark) {
            return Answer::new(304)
                .head("ETag", self.mark.clone())
                .head("X-Apart", self.at.clone())
                .head("Cache-Control", "no-store")
                .secure();
        }
        let packed = self.data.len() >= PACK_FROM && takes_gzip(req);
        let data = if packed {
            self.packed.get_or_init(|| gz(&self.data, 5))
        } else {
            &self.data
        };
        Answer::json_payload(data.clone(), packed, Some(self.mark.clone()), 200, cookies)
    }
}

/// A sign-in looked at every two seconds as long as this lives; when HOLDS says no, the connections LINES are shut,
/// whatever waits on them.
pub struct Watch(#[allow(dead_code)] std::sync::mpsc::Sender<()>);

pub fn watch(lines: Vec<std::net::TcpStream>, holds: impl Fn() -> bool + Send + 'static) -> Watch {
    let (done, told) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        while told.recv_timeout(LOOK) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
            if !holds() {
                for line in &lines {
                    let _ = line.shutdown(std::net::Shutdown::Both);
                }
                return;
            }
        }
    });
    Watch(done)
}

impl Answer {
    fn new(status: u16) -> Answer {
        Answer {
            status,
            headers: Vec::new(),
            body: Vec::new(),
            takeover: None,
        }
    }

    /// The answer to an upgrade that is let in (`101 Switching Protocols`, with these headers and no others), after
    /// which the connection is THEN's: the Python writes the 101 itself and goes on reading and writing the raw
    /// connection (`Handler.term`).
    pub fn upgrade(
        headers: &[(&str, &str)],
        then: impl FnOnce(std::net::TcpStream, Vec<u8>) + Send + 'static,
    ) -> Answer {
        Answer {
            status: 101,
            headers: headers
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            body: Vec::new(),
            takeover: Some(Takeover(Arc::new(Mutex::new(Some(Box::new(then)))))),
        }
    }

    fn head(mut self, name: &str, value: impl Into<String>) -> Answer {
        self.headers.push((name.to_string(), value.into()));
        self
    }

    /// The same answer, with the browser told to forget what it kept of the deck: what lies in its cache and what the
    /// page wrote there. (Not its cookies: they are of the machine's name, whatever the port, and the person's other
    /// pages of that name would be signed out with it. Over plain http a browser does not follow this.)
    pub fn forgetting(self) -> Answer {
        self.head("Clear-Site-Data", "\"cache\", \"storage\"")
    }

    /// The same answer, left out of the browser's disk whatever its route says: what the deck answers under `/api/` is
    /// the person's (a conversation's picture, a file). The program's own files (`carried`) are kept as before.
    pub fn unkept(mut self) -> Answer {
        const CACHE: &str = "Cache-Control";
        if self.header(CACHE) != Some("no-cache") && self.header(CACHE) != Some("no-store") {
            self.headers.retain(|(k, _)| !k.eq_ignore_ascii_case(CACHE));
            self = self.head(CACHE, "no-store");
        }
        self
    }

    /// The same answer with one header more.
    pub fn also(self, name: &str, value: &str) -> Answer {
        self.head(name, value)
    }

    /// An answer that hands its connection over, held to a sign-in: looked at every two seconds while the connection
    /// is open, which ends when HOLDS says no. (A browser that was taken out keeps no terminal.)
    pub fn watched(mut self, holds: impl Fn() -> bool + Send + 'static) -> Answer {
        let Some(then) = self.takeover.take().and_then(|t| t.take()) else {
            return self;
        };
        let held: Taking = Box::new(move |conn, ahead| {
            let Ok(line) = conn.try_clone() else {
                return;
            };
            let _watch = watch(vec![line], holds);
            then(conn, ahead);
        });
        self.takeover = Some(Takeover(Arc::new(Mutex::new(Some(held)))));
        self
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// What every answer carries. (never inside a frame, its own included: a page of the deck inside the deck's
    /// product frame, reached by a redirect from another site, would be a page of this origin in a frame that runs
    /// scripts)
    fn secure(self) -> Answer {
        self.head("X-Frame-Options", "DENY")
            .head("Content-Security-Policy", "frame-ancestors 'none'")
            .head("X-Content-Type-Options", "nosniff")
            .head("Referrer-Policy", "no-referrer")
    }

    /// An answer with nothing in it but its status.
    pub fn empty(status: u16) -> Answer {
        Answer::new(status).secure()
    }

    /// An answer as JSON.
    pub fn json(req: &Req, obj: &Value, code: u16) -> Answer {
        Self::json_with(req, obj, code, &[], None)
    }

    /// An answer as JSON, packed (gzip) where the browser takes that and there is enough of it to pack.
    /// `apart` names a key of `obj` that is new with every answer (the time it was made). The page asks for such an
    /// answer every few seconds: its mark (ETag) is taken without that key, and a page that names the mark it has is
    /// told "not changed" (304) with no body, and the key's value in a header (X-Apart). What has changed is sent
    /// whole.
    pub fn json_with(
        req: &Req,
        obj: &Value,
        code: u16,
        cookies: &[String],
        apart: Option<&str>,
    ) -> Answer {
        match (apart, obj.as_object()) {
            (Some(apart), Some(o)) if code == 200 => {
                Self::json_parts(req, Some((o, apart)), obj, code, cookies)
            }
            _ => Self::json_parts(req, None, obj, code, cookies),
        }
    }

    /// `json_with` for a dict with a key that is new with every answer (the state the page asks for every two
    /// seconds), read where it is: nothing of it is copied.
    pub fn json_apart(req: &Req, obj: &serde_json::Map<String, Value>, apart: &str) -> Answer {
        Self::json_parts(req, Some((obj, apart)), &Value::Null, 200, &[])
    }

    fn json_parts(
        req: &Req,
        apart: Option<(&serde_json::Map<String, Value>, &str)>,
        obj: &Value,
        code: u16,
        cookies: &[String],
    ) -> Answer {
        if let Some((o, apart)) = apart {
            return JsonSnapshot::new(o, apart).answer(req, cookies);
        }
        let data = py::dumps(obj, false).into_bytes();
        let packed = data.len() >= PACK_FROM && takes_gzip(req);
        let data = if packed { gz(&data, 5) } else { data };
        Self::json_payload(data, packed, None, code, cookies)
    }

    fn json_payload(
        data: Vec<u8>,
        packed: bool,
        mark: Option<String>,
        code: u16,
        cookies: &[String],
    ) -> Answer {
        let mut a = Answer::new(code)
            .head("Content-Type", "application/json; charset=utf-8")
            .head("Cache-Control", "no-store");
        if let Some(mark) = mark {
            a = a.head("ETag", mark);
        }
        if packed {
            a = a.head("Content-Encoding", "gzip");
        }
        a = a
            .head("Vary", "Accept-Encoding")
            .head("Content-Length", data.len().to_string());
        for cookie in cookies {
            a = a.head("Set-Cookie", cookie.clone());
        }
        a.body = data;
        a.secure()
    }

    /// One of a built-in plugin's own files, carried in the program: answered as the page's own files are (the
    /// browser keeps it and asks each time whether it changed; text goes packed where the browser takes that).
    pub fn carried(req: &Req, name: &str, data: &[u8]) -> Answer {
        use sha2::{Digest, Sha256};
        let ext = name.rfind('.').map_or("", |i| &name[i..]);
        let sum = Sha256::digest(data);
        let mark = format!(
            "\"{}-{:x}\"",
            sum[..8]
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>(),
            data.len()
        );
        if has_it(req, &mark) {
            return Answer::new(304)
                .head("ETag", mark)
                .head("Cache-Control", "no-cache")
                .secure();
        }
        let text = PACKED.contains(&ext);
        let packed = text && data.len() >= PACK_FROM && takes_gzip(req);
        let body = if packed { gz(data, 6) } else { data.to_vec() };
        let mut a = Answer::new(200)
            .head("Content-Type", content_type(ext))
            .head("Cache-Control", "no-cache")
            .head("ETag", mark);
        if packed {
            a = a.head("Content-Encoding", "gzip");
        }
        if text {
            a = a.head("Vary", "Accept-Encoding");
        }
        a = a.head("Content-Length", body.len().to_string());
        a.body = body;
        a.secure()
    }

    /// One of the page's two documents with words for its scripts on it, there before any of them runs
    /// (`<html data-NAME="VALUE">`): that this browser is to keep nothing, and the mark of its sign-in, or that it is to
    /// forget what it kept. Not kept itself.
    pub fn page_told(req: &Req, web: &Path, name: &str, told: &[(&str, &str)]) -> Answer {
        let Ok(text) = std::fs::read_to_string(web.join(name)) else {
            return Answer::empty(404);
        };
        let told: String = told
            .iter()
            .map(|(k, v)| format!("data-{k}=\"{v}\" "))
            .collect();
        let data = text
            .replacen("<html ", &format!("<html {told}"), 1)
            .into_bytes();
        let packed = takes_gzip(req);
        let data = if packed { gz(&data, 5) } else { data };
        let mut a = Answer::new(200)
            .head("Content-Type", content_type(".html"))
            .head("Cache-Control", "no-store");
        if packed {
            a = a.head("Content-Encoding", "gzip");
        }
        a = a
            .head("Vary", "Accept-Encoding")
            .head("Content-Length", data.len().to_string());
        a.body = data;
        a.secure()
    }

    /// A text made now, of a kind nobody keeps.
    pub fn text(text: &str) -> Answer {
        let mut a = Answer::new(200)
            .head("Content-Type", "text/plain; charset=utf-8")
            .head("Cache-Control", "no-store")
            .secure();
        a.body = text.as_bytes().to_vec();
        a
    }

    /// One of the page's own files, from the folder they are in. (the browser keeps a file and asks each time whether
    /// it changed: one that did not is not sent again. A text file goes packed, and is packed once for each state it
    /// is in)
    pub fn file(req: &Req, web: &Path, name: &str) -> Answer {
        use std::os::unix::fs::MetadataExt;
        let f = web.join(name);
        let meta = match std::fs::metadata(&f) {
            Ok(meta) if STATIC.is_match(name) && meta.is_file() => meta,
            _ => return Answer::empty(404),
        };
        let ext = name
            .rfind('.')
            .filter(|i| *i > name.rfind('/').map_or(0, |s| s + 1))
            .map_or("", |i| &name[i..]);
        let mtime = meta.mtime() as i128 * 1_000_000_000 + meta.mtime_nsec() as i128;
        let mark = format!("\"{mtime:x}-{:x}\"", meta.size());
        let cache = if name.starts_with("fonts/") {
            "max-age=31536000, immutable"
        } else {
            "no-cache"
        };
        if has_it(req, &mark) {
            return Answer::new(304)
                .head("ETag", mark)
                .head("Cache-Control", cache)
                .secure();
        }
        let text = PACKED.contains(&ext);
        let packed = text && meta.size() >= PACK_FROM as u64 && takes_gzip(req);
        let data: Arc<Vec<u8>> = if packed {
            let key = (f.clone(), mtime, meta.size());
            let mut cache = PACKED_FILES.lock().unwrap_or_else(|e| e.into_inner());
            match cache.get(&key) {
                Some(data) => data.clone(),
                None => {
                    let Ok(raw) = std::fs::read(&f) else {
                        return Answer::empty(404);
                    };
                    let data = Arc::new(gz(&raw, 9));
                    cache.retain(|k, _| k.0 != f);
                    cache.insert(key, data.clone());
                    data
                }
            }
        } else {
            match std::fs::read(&f) {
                Ok(raw) => Arc::new(raw),
                Err(_) => return Answer::empty(404),
            }
        };
        let mut a = Answer::new(200)
            .head("Content-Type", content_type(ext))
            .head("Cache-Control", cache)
            .head("ETag", mark);
        if packed {
            a = a.head("Content-Encoding", "gzip");
        }
        if text {
            a = a.head("Vary", "Accept-Encoding");
        }
        a = a.head("Content-Length", data.len().to_string());
        a.body = data.to_vec();
        a.secure()
    }
}

#[cfg(test)]
mod tests {
    //! `tests/test_app.py`, `OverHttp.test_an_answer_goes_packed_and_one_not_changed_is_not_sent_again` and the
    //! page's files, by what they check.
    use super::*;
    use serde_json::json;
    use std::io::Read;

    fn unzip(data: &[u8]) -> String {
        let mut out = String::new();
        flate2::read::GzDecoder::new(data)
            .read_to_string(&mut out)
            .unwrap();
        out
    }

    fn asking(headers: &[(&str, &str)]) -> Req {
        Req::new("GET", "/api/state", "127.0.0.1", headers)
    }

    #[test]
    fn an_answer_goes_packed_and_one_not_changed_is_not_sent_again() {
        let sessions: Vec<Value> = (0..60)
            .map(|i| json!({"id": format!("claude:s{i}"), "title": "一件事", "state": "idle"}))
            .collect();
        let state = json!({"version": "0.45.0", "sessions": sessions, "at": 12.5});
        let a = Answer::json_with(
            &asking(&[("Accept-Encoding", "gzip")]),
            &state,
            200,
            &[],
            Some("at"),
        );
        assert_eq!(
            (a.status, a.header("Content-Encoding")),
            (200, Some("gzip"))
        );
        assert_eq!(
            serde_json::from_str::<Value>(&unzip(&a.body)).unwrap(),
            state
        );
        let mark = a.header("ETag").unwrap().to_string();
        // (nothing but its time is new: not changed, and the time is told)
        let later = json!({"version": "0.45.0", "sessions": state["sessions"], "at": 99.25});
        let b = Answer::json_with(
            &asking(&[("Accept-Encoding", "gzip"), ("If-None-Match", &mark)]),
            &later,
            200,
            &[],
            Some("at"),
        );
        assert_eq!(
            (
                b.status,
                b.body.len(),
                b.header("ETag"),
                b.header("X-Apart")
            ),
            (304, 0, Some(mark.as_str()), Some("99.25"))
        );
        // (changed: sent whole)
        let moved = json!({"version": "0.45.0", "sessions": [], "at": 99.25});
        let c = Answer::json_with(
            &asking(&[("If-None-Match", &mark)]),
            &moved,
            200,
            &[],
            Some("at"),
        );
        assert_eq!(
            (
                c.status,
                serde_json::from_slice::<Value>(&c.body).unwrap(),
                c.header("ETag") != Some(mark.as_str())
            ),
            (200, moved, true)
        );
        // (unpacked, the same mark; the key that is apart comes last)
        let d = Answer::json_with(&asking(&[]), &state, 200, &[], Some("at"));
        assert_eq!(
            (d.header("Content-Encoding"), d.header("ETag")),
            (None, Some(mark.as_str()))
        );
        assert!(String::from_utf8_lossy(&d.body).ends_with(", \"at\": 12.5}"));
        for (given, got) in [
            (json!({"at": 1}), "{\"at\": 1}"),
            (
                json!({"at": null, "a": "}"}),
                "{\"a\": \"}\", \"at\": null}",
            ),
            (json!({}), "{\"at\": null}"),
        ] {
            assert_eq!(
                String::from_utf8_lossy(
                    &Answer::json_with(&asking(&[]), &given, 200, &[], Some("at")).body
                ),
                got
            );
        }
        // (too little to pack; and no mark where none was asked for)
        let e = Answer::json(
            &asking(&[("Accept-Encoding", "gzip")]),
            &json!({"ok": true, "msg": "short"}),
            200,
        );
        assert_eq!(
            (
                e.header("Content-Encoding"),
                e.header("ETag"),
                e.body.as_slice()
            ),
            (None, None, "{\"ok\": true, \"msg\": \"short\"}".as_bytes())
        );
        // (an answer that is not a good one is never "not changed")
        let f = Answer::json_with(
            &asking(&[("If-None-Match", &mark)]),
            &state,
            503,
            &[],
            Some("at"),
        );
        assert_eq!(
            (f.status, serde_json::from_slice::<Value>(&f.body).unwrap()),
            (503, state)
        );
        let takes = |v: Option<&str>| {
            takes_gzip(&asking(
                &v.map(|v| vec![("Accept-Encoding", v)]).unwrap_or_default(),
            ))
        };
        let said = [
            Some("gzip"),
            Some("br, gzip;q=0.8"),
            Some("GZIP"),
            Some("deflate, gzip"),
            None,
            Some(""),
            Some("br"),
            Some("gzip;q=0"),
            Some("gzip; q=0.0"),
            Some("x-gzip"),
            Some("identity"),
        ];
        assert_eq!(
            said.map(takes),
            [
                true, true, true, true, false, false, false, false, false, false, false
            ]
        );
        assert_eq!(e.header("X-Frame-Options"), Some("DENY"));
        assert_eq!(
            Answer::json_with(
                &asking(&[]),
                &json!({}),
                200,
                &["deck=x; HttpOnly".to_string()],
                None
            )
            .header("Set-Cookie"),
            Some("deck=x; HttpOnly")
        );
    }

    #[test]
    fn a_file_of_the_page_goes_packed_with_a_mark_and_nothing_else_is_served() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("fonts")).unwrap();
        std::fs::write(dir.path().join("app.js"), "const a = 1;\n".repeat(200)).unwrap();
        std::fs::write(dir.path().join("fonts/a.woff2"), vec![7u8; 2000]).unwrap();
        std::fs::write(dir.path().join("small.css"), "a{}").unwrap();
        let a = Answer::file(
            &asking(&[("Accept-Encoding", "gzip")]),
            dir.path(),
            "app.js",
        );
        assert_eq!(
            (
                a.status,
                a.header("Content-Encoding"),
                a.header("Content-Type"),
                a.header("Cache-Control")
            ),
            (
                200,
                Some("gzip"),
                Some("text/javascript; charset=utf-8"),
                Some("no-cache")
            )
        );
        assert_eq!(unzip(&a.body), "const a = 1;\n".repeat(200));
        let mark = a.header("ETag").unwrap().to_string();
        let b = Answer::file(&asking(&[("If-None-Match", &mark)]), dir.path(), "app.js");
        assert_eq!((b.status, b.body.len()), (304, 0));
        let plain = Answer::file(&asking(&[]), dir.path(), "app.js");
        assert_eq!(
            (
                plain.header("Content-Encoding"),
                plain.header("Vary"),
                plain.body.len()
            ),
            (None, Some("Accept-Encoding"), 2600)
        );
        let font = Answer::file(
            &asking(&[("Accept-Encoding", "gzip")]),
            dir.path(),
            "fonts/a.woff2",
        );
        assert_eq!(
            (
                font.status,
                font.header("Content-Encoding"),
                font.header("Cache-Control"),
                font.header("Vary")
            ),
            (200, None, Some("max-age=31536000, immutable"), None)
        );
        assert_eq!(
            Answer::file(
                &asking(&[("Accept-Encoding", "gzip")]),
                dir.path(),
                "small.css"
            )
            .header("Content-Encoding"),
            None
        );
        for name in [
            "../app.js",
            "nothing.js",
            "fonts",
            ".hidden",
            "fonts/../app.js",
            "a/b.js",
            "",
        ] {
            assert_eq!(
                Answer::file(&asking(&[]), dir.path(), name).status,
                404,
                "{name}"
            );
        }
    }
}
