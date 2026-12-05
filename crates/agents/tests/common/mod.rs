//! What the tests of agents share: a small HTTP server on 127.0.0.1 (as the Python tests' ThreadingHTTPServer, one
//! request a connection, HTTP/1.0), the deck that answers an agent's MCP server for the jobs of a Runs, and the tools
//! the Python tests give their jobs.
#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Map, Value, json};
use sturnus_agents::py::{dumps, py_str};
use sturnus_agents::{Runs, Tool};

pub struct Request {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn header(&self, k: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(a, _)| a.eq_ignore_ascii_case(k))
            .map(|(_, v)| v.as_str())
    }
}

/// What answers a request: its status and body.
pub type Handler = dyn Fn(&Request) -> (u16, Vec<u8>) + Send + Sync;

pub struct Server {
    pub port: u16,
    stop: Arc<AtomicBool>,
}

impl Server {
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port)); // (the accept that waits is woken, and sees it is over)
    }
}

fn reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        403 => "Forbidden",
        500 => "Internal Server Error",
        _ => "Other",
    }
}

fn handle(s: TcpStream, h: &Handler) -> std::io::Result<()> {
    let mut rd = BufReader::new(s.try_clone()?);
    let mut line = String::new();
    rd.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let (method, path) = (
        parts.next().unwrap_or("").to_string(),
        parts.next().unwrap_or("").to_string(),
    );
    let mut headers = Vec::new();
    loop {
        let mut l = String::new();
        if rd.read_line(&mut l)? == 0 || l.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    let n: usize = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(0);
    let mut body = vec![0; n];
    rd.read_exact(&mut body)?;
    let (code, out) = h(&Request {
        method,
        path,
        headers,
        body,
    });
    let mut w = s;
    w.write_all(
        format!(
            "HTTP/1.0 {code} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            reason(code),
            out.len()
        )
        .as_bytes(),
    )?;
    w.write_all(&out)?;
    w.flush()
}

/// A server on a port of its own, each request answered by H on a thread of its own; it stops when dropped.
pub fn serve(h: impl Fn(&Request) -> (u16, Vec<u8>) + Send + Sync + 'static) -> Server {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let stop = Arc::new(AtomicBool::new(false));
    let h: Arc<Handler> = Arc::new(h);
    let s2 = stop.clone();
    std::thread::spawn(move || {
        for c in l.incoming() {
            if s2.load(Ordering::SeqCst) {
                break;
            }
            let Ok(c) = c else { continue };
            let h = h.clone();
            std::thread::spawn(move || {
                let _ = handle(c, &*h);
            });
        }
    });
    Server { port, stop }
}

/// A deck that answers the two calls an agent's MCP server makes, for the jobs of RUNS, by their token.
pub fn deck_for(runs: Arc<Runs>) -> Server {
    serve(move |r| {
        let body: Value = serde_json::from_slice(if r.body.is_empty() { b"{}" } else { &r.body })
            .unwrap_or(json!({}));
        let tok = r.header("X-Sturnus-Agent").unwrap_or("");
        if runs.tools(tok).is_none() || r.header("X-Deck") != Some("1") {
            return (403, Vec::new());
        }
        let out = if r.path == "/api/agent/tools" {
            json!({"ok": true, "tools": runs.tools(tok).unwrap().iter().map(Tool::spec).collect::<Vec<_>>()})
        } else {
            let null = Value::Null;
            let (ok, text) = runs.call(
                tok,
                body.get("name").unwrap_or(&null),
                body.get("args").unwrap_or(&null),
            );
            json!({"ok": ok, "text": text})
        };
        (200, dumps(&out, true).into_bytes())
    })
}

pub type Seen = Arc<Mutex<Vec<(String, Map<String, Value>)>>>;

/// The tools the Python tests give their jobs: two that answer, writing down what they were asked, and one that fails.
pub fn tools(seen: &Seen) -> Vec<Tool> {
    let (s1, s2) = (seen.clone(), seen.clone());
    vec![
        Tool::new("matters", "every matter", json!({}), &[], move |a| {
            s1.lock().unwrap().push(("matters".into(), a.clone()));
            Ok("m-1 | touhu | 一壶千年".into())
        }),
        Tool::new(
            "pages",
            "where it can be seen",
            json!({"id": {"type": "string"}}),
            &["id"],
            move |a| {
                s2.lock().unwrap().push(("pages".into(), a.clone()));
                Ok(format!(
                    "file:dist/index.html for {}",
                    py_str(a.get("id").unwrap_or(&Value::Null))
                ))
            },
        ),
        Tool::new("broken", "fails", json!({}), &[], |_| {
            let zero = std::hint::black_box(0i64);
            Ok((1 / zero).to_string())
        }),
    ]
}

pub fn seen() -> Seen {
    Arc::new(Mutex::new(Vec::new()))
}

/// This tree's top.
pub fn repo() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

/// The folder of the Python program (its agents.py): `reference/`.
pub fn reference() -> std::path::PathBuf {
    repo().join("reference")
}

/// The MCP server as the final program starts it (`sturnus agent-mcp`): this crate's own stand-in for that program.
pub fn here() -> [&'static str; 2] {
    [env!("CARGO_BIN_EXE_sturnus-agent-mcp"), "agent-mcp"]
}
