//! Pages built in a project's folder, served on this machine so that a card can show them. (`sturnus` 1840 to 1932:
//! `SHELF_BASE`, `SHELF_SPAN`, `shelf_handler`, `Shelf`.)
//!
//! What each server answers is `SimpleHTTPRequestHandler`'s with the Python's `Shelved` over it, on the wire, to the
//! status line and the headers: one request on a connection (HTTP/1.0), GET and HEAD only, by this machine's own
//! name for it, nothing outside the folder, no list of a folder's files, `If-Modified-Since` heeded,
//! `Cache-Control: no-cache` on every answer. Only the `Date` header differs, as the time does; and, since 0.45.1, as
//! the pages' proxy does: the `Server` header names this program (`SERVER`), an error page names a code by its words
//! where Python 3.9 wrote its enum, and a connection that says nothing for as long as the deck's own listener lets
//! one wait is closed (`Shelf::waits`).

use std::collections::HashMap;
use std::io::{self, Read};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::os::fd::{AsRawFd, FromRawFd};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Map, Value, json};
use sha1::{Digest, Sha1};
use sturnus_base::py;
use sturnus_store::Book;

use crate::pages::http::{self, PyReader, Sock, Wire, latin1, latin1_bytes};
use crate::web::listen::Waits;

/// (the ports pages built in a folder are served on: one of these each, the same one each time while it is free)
pub const SHELF_BASE: i64 = 28900;
pub const SHELF_SPAN: i64 = 600;

/// The `Server` header: this program, by the version the deck's state says, as the pages' proxy says it
/// (`pages::through::SERVER`). (Fixed in 0.45.1: the Python's was its library's word for itself, `SimpleHTTP/0.6
/// Python/3.9.6`, on every machine.)
pub const SERVER: &str = concat!("Sturnus/", env!("CARGO_PKG_VERSION"));

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// One folder's server: its listener's loop, told to stop, and the connections it has under way.
struct Server {
    stop: Arc<AtomicBool>,
    live: Arc<Live>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Server {
    /// `shutdown()` (the loop ends: within half a second) and `server_close()` (its socket closed).
    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// The connections a server has under way, to be shut when it stops.
#[derive(Default)]
struct Live {
    socks: Mutex<HashMap<u64, TcpStream>>,
    next: AtomicU64,
}

impl Live {
    fn add(&self, s: &TcpStream) -> Option<u64> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        lock(&self.socks).insert(id, s.try_clone().ok()?);
        Some(id)
    }

    fn remove(&self, id: Option<u64>) {
        if let Some(id) = id {
            lock(&self.socks).remove(&id);
        }
    }

    fn shut_all(&self) {
        for s in lock(&self.socks).values() {
            let _ = s.shutdown(Shutdown::Both);
        }
    }
}

/// Pages built in a project's folder, served on this machine so that a card can show them: the folder they are in,
/// on a port of its own on 127.0.0.1, the same one each time while it is free (kept in the record), so that a page
/// kept by its address is there again after the deck restarts. Read only; what the browser needs from another device
/// comes by the deck's passing on, as any page of this machine does.
pub struct Shelf {
    pub book: Arc<Book>,
    /// `self.on`: folder -> (port, its server), in the order they were started.
    on: Mutex<Vec<(String, i64, Server)>>,
    /// The part has gone: no folder is served any more (the Python's shelf goes with its process).
    closed: AtomicBool,
    /// How long a connection may say nothing while its request is said (`next`), and one piece of its answer may
    /// wait to be taken (`answer`): the deck's own listener's, so that a connection that never sends its request
    /// does not hold a thread for good. (Fixed in 0.45.1: the Python's shelf had no limit.) Read as a folder is
    /// served.
    pub waits: Waits,
}

impl Shelf {
    pub fn new(book: Arc<Book>) -> Shelf {
        Shelf {
            book,
            on: Mutex::new(Vec::new()),
            closed: AtomicBool::new(false),
            waits: Waits::default(),
        }
    }

    /// The folders served before and their ports, as the record keeps them (`meta('shelf')`): what is no number is
    /// left out (a `true` is the number 1, as Python's `isinstance(p, int)` has it).
    pub fn kept(&self) -> anyhow::Result<Vec<(String, i64)>> {
        let raw = self.book.meta("shelf", None)?.filter(|s| !s.is_empty());
        let v = py::loads(raw.as_deref().unwrap_or("{}")).unwrap_or_else(|_| json!({}));
        let Value::Object(o) = v else {
            return Ok(vec![]);
        };
        Ok(o.iter()
            .filter_map(|(k, p)| match p {
                Value::Bool(b) => Some((k.clone(), i64::from(*b))),
                Value::Number(n) if !n.is_f64() => {
                    Some((k.clone(), n.as_i64().unwrap_or(i64::MAX)))
                }
                _ => None,
            })
            .collect())
    }

    /// The ports a folder is served on, as they are now (`{root: port for root, (port, _) in self.on.items()}`).
    pub fn on(&self) -> Vec<(String, i64)> {
        lock(&self.on)
            .iter()
            .map(|(r, p, _)| (r.clone(), *p))
            .collect()
    }

    /// The port the folder is served on, started if it is not: None when no port could be had.
    pub fn serve(&self, folder: &str) -> anyhow::Result<Option<i64>> {
        let root = py::realpath(folder);
        if !py::isdir(&root) {
            return Ok(None);
        }
        let mut on = lock(&self.on);
        if self.closed.load(Ordering::SeqCst) {
            return Ok(None);
        }
        if let Some((_, port, _)) = on.iter().find(|(r, _, _)| *r == root) {
            return Ok(Some(*port));
        }
        let kept = self.kept()?;
        let mine = kept.iter().find(|(r, _)| *r == root).map(|(_, p)| *p);
        let hex: String = Sha1::digest(root.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let first = i64::from_str_radix(&hex[..6], 16).unwrap_or(0);
        let ports = mine
            .into_iter()
            .chain((0..SHELF_SPAN).map(|i| SHELF_BASE + (first + i) % SHELF_SPAN));
        for port in ports {
            if kept.iter().any(|(_, p)| *p == port) && mine != Some(port) {
                continue; // (another folder's, which may be served again later)
            }
            let Ok(port16) = u16::try_from(port) else {
                // (`bind()`: "port must be 0-65535", an OverflowError nothing here catches)
                return Err(py::raise("OverflowError", "bind(): port must be 0-65535."));
            };
            let Ok(listener) = listen(SocketAddr::from(([127, 0, 0, 1], port16)), 5) else {
                continue;
            };
            let server = start(listener, root.clone(), port, self.waits)?;
            on.push((root.clone(), port, server));
            if mine != Some(port) {
                let mut all = Map::new();
                for (r, p) in &kept {
                    all.insert(r.clone(), json!(p));
                }
                all.insert(root.clone(), json!(port));
                self.book
                    .meta("shelf", Some(&py::dumps(&Value::Object(all), true)))?;
            }
            return Ok(Some(port));
        }
        Ok(None)
    }

    /// At the deck's start: the folders served before, served again on their ports.
    pub fn restore(&self) -> anyhow::Result<()> {
        for (root, _) in self.kept()? {
            if py::isdir(&root) {
                self.serve(&root)?;
            }
        }
        Ok(())
    }

    /// No folder served any more (each server's loop ended and its socket closed); one may be served again.
    pub fn stop(&self) {
        let mut on = lock(&self.on);
        for (_, _, server) in on.iter_mut() {
            server.shutdown();
            server.live.shut_all();
        }
        on.clear();
    }

    /// The part goes: every folder stops being served, and none is served again.
    pub fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        self.stop();
    }
}

/// A listening socket as Python's `TCPServer` makes one: `SO_REUSEADDR`, bound, listening with that many waiting.
fn listen(addr: SocketAddr, backlog: i32) -> io::Result<TcpListener> {
    // SAFETY: a socket made, set, bound and listened on here; the descriptor goes to the TcpListener (closed with it).
    unsafe {
        let fd = libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0);
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let listener = TcpListener::from_raw_fd(fd);
        let one: libc::c_int = 1;
        let size = std::mem::size_of::<libc::c_int>() as libc::socklen_t;
        if libc::setsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_REUSEADDR,
            (&one as *const libc::c_int).cast(),
            size,
        ) != 0
        {
            return Err(io::Error::last_os_error());
        }
        let (sa, len) = crate::pages::through::sockaddr(addr);
        if libc::bind(fd, (&sa as *const libc::sockaddr_storage).cast(), len) != 0 {
            return Err(io::Error::last_os_error());
        }
        if libc::listen(fd, backlog) != 0 {
            return Err(io::Error::last_os_error());
        }
        listener.set_nonblocking(true)?;
        Ok(listener)
    }
}

/// The server's loop on a thread of its own (`serve_forever`, half a second between looks at whether it is to stop),
/// each connection on another (`ThreadingHTTPServer`, its threads daemons), with the time limits WAITS.
fn start(listener: TcpListener, root: String, port: i64, waits: Waits) -> anyhow::Result<Server> {
    let (stop, live) = (Arc::new(AtomicBool::new(false)), Arc::new(Live::default()));
    let (stopped, under) = (stop.clone(), live.clone());
    let thread = std::thread::Builder::new()
        .name(format!("shelf {port}"))
        .spawn(move || {
            let root = Arc::new(root);
            while !stopped.load(Ordering::SeqCst) {
                match http::wait_fd(listener.as_raw_fd(), false, Some(0.5)) {
                    Ok(true) => {}
                    Ok(false) => continue,
                    Err(_) => break,
                }
                if stopped.load(Ordering::SeqCst) {
                    break;
                }
                let Ok((conn, _)) = listener.accept() else {
                    continue;
                };
                let (root, under) = (root.clone(), under.clone());
                let _ = std::thread::Builder::new()
                    .name("shelf".into())
                    .spawn(move || {
                        let id = under.add(&conn);
                        if let Ok(mut sock) = Sock::new(conn) {
                            // (a request that does not come in time is not waited for: the connection is closed,
                            // nothing said, as a handler with a time limit closes it)
                            sock.settimeout(Some(waits.next));
                            let mut h = Shelved::new(sock, &root, port, waits.answer);
                            h.handle_one_request();
                            // (`shutdown_request`: the writing side shut, then closed)
                            let _ = h.sock.stream.shutdown(Shutdown::Write);
                        }
                        under.remove(id);
                    });
            }
        })?;
    Ok(Server {
        stop,
        live,
        thread: Some(thread),
    })
}

/// (`BaseHTTPRequestHandler.responses` and `HTTPStatus`: a code's phrase and its description, for the codes this
/// server answers with)
fn status(code: u16) -> (&'static str, &'static str) {
    match code {
        200 => ("OK", "Request fulfilled, document follows"),
        301 => (
            "Moved Permanently",
            "Object moved permanently -- see URI list",
        ),
        304 => ("Not Modified", "Document has not changed since given time"),
        400 => ("Bad Request", "Bad request syntax or unsupported method"),
        403 => (
            "Forbidden",
            "Request forbidden -- authorization will not help",
        ),
        404 => ("Not Found", "Nothing matches the given URI"),
        414 => ("Request-URI Too Long", "URI is too long"),
        431 => (
            "Request Header Fields Too Large",
            "The server is unwilling to process the request because its header fields are too large",
        ),
        501 => ("Not Implemented", "Server does not support this operation"),
        505 => ("HTTP Version Not Supported", "Cannot fulfill request"),
        _ => ("???", "???"),
    }
}

/// `html.escape(s, quote=False)`.
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// How a code was given to `send_error`: as an `HTTPStatus` (written by its words in the page) or a plain number.
#[derive(Clone, Copy)]
enum Code {
    Status(u16),
    Int(u16),
}

/// (what ends a request the Python's handler raises out of: nothing more is said, the connection closed)
struct Raised;

impl From<io::Error> for Raised {
    fn from(_: io::Error) -> Self {
        Raised
    }
}

/// A request for a file under ROOT, as it is: by GET or HEAD only, by this machine's own name for it (no other name
/// reaches it: no page rebinding a name of its own to this machine), nothing outside ROOT (no link out of it either),
/// no list of a folder's files.
struct Shelved<'a> {
    sock: Sock,
    rfile: PyReader,
    /// (seconds one piece of the answer may wait to be taken, once the request is read)
    answer_wait: f64,
    root: &'a str,
    hosts: [String; 3],
    command: Option<String>,
    path: String,
    headers: Vec<(String, String)>,
    headers_buffer: Vec<u8>,
}

impl<'a> Shelved<'a> {
    fn new(sock: Sock, root: &'a str, port: i64, answer_wait: f64) -> Shelved<'a> {
        Shelved {
            sock,
            rfile: PyReader::new(),
            answer_wait,
            root,
            hosts: [
                format!("127.0.0.1:{port}"),
                format!("localhost:{port}"),
                format!("[::1]:{port}"),
            ],
            command: None,
            path: String::new(),
            headers: Vec::new(),
            headers_buffer: Vec::new(),
        }
    }

    // ---------- what `BaseHTTPRequestHandler` does ----------

    fn handle_one_request(&mut self) {
        let _ = self.one();
    }

    fn one(&mut self) -> Result<(), Raised> {
        let raw = self.rfile.readline(&mut self.sock, 65537)?;
        if raw.len() > 65536 {
            self.command = Some(String::new());
            return self.send_error(Code::Status(414), None, None);
        }
        if raw.is_empty() {
            return Ok(());
        }
        if !self.parse_request(&raw)? {
            return Ok(());
        }
        // (the request read: the answer may take as long as a large file over a slow link needs)
        self.sock.settimeout(Some(self.answer_wait));
        let command = self.command.clone().unwrap_or_default();
        match command.as_str() {
            "GET" | "HEAD" => self.send_head(command == "GET"),
            _ => self.send_error(
                Code::Status(501),
                Some(format!("Unsupported method ({})", py::repr_str(&command))),
                None,
            ),
        }
    }

    /// Whether the request could be read; when not, it has been answered.
    ///
    /// (Fixed in 0.45.1, as the pages' proxy: only a request of HTTP/1 is taken, its version written as HTTP writes
    /// one, two numbers of ASCII digits. The Python took a line of two words, HTTP/0.9, and a version `int()` reads,
    /// `HTTP/0.9` or `HTTP/+1.1` among them, and answered what it took for HTTP/0.9 with no status line or headers.)
    fn parse_request(&mut self, raw: &[u8]) -> Result<bool, Raised> {
        self.command = None;
        let line = latin1(raw);
        let requestline = line.trim_end_matches(['\r', '\n']).to_string();
        let words: Vec<String> = py::split(&requestline)
            .into_iter()
            .map(str::to_string)
            .collect();
        if words.is_empty() {
            return Ok(false);
        }
        if words.len() >= 3 {
            let version = &words[words.len() - 1];
            let digits = |n: &str| -> Option<u64> {
                (!n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
                    .then(|| n.parse().ok())
                    .flatten()
            };
            let number = version.strip_prefix("HTTP/").and_then(|base| {
                let (major, minor) = base.split_once('.')?;
                Some((digits(major)?, digits(minor)?))
            });
            let Some(number) = number.filter(|n| *n >= (1, 0)) else {
                let msg = format!("Bad request version ({})", py::repr_str(version));
                self.send_error(Code::Status(400), Some(msg), None)?;
                return Ok(false);
            };
            if number >= (2, 0) {
                let base = version.split_once('/').map_or("", |(_, b)| b);
                let msg = format!("Invalid HTTP version ({base})");
                self.send_error(Code::Status(505), Some(msg), None)?;
                return Ok(false);
            }
        }
        if words.len() != 3 {
            let msg = format!("Bad request syntax ({})", py::repr_str(&requestline));
            self.send_error(Code::Status(400), Some(msg), None)?;
            return Ok(false);
        }
        let (command, mut path) = (words[0].clone(), words[1].clone());
        self.command = Some(command);
        // (gh-87389: a path that begins with '//' is reduced to one '/', as clients take //path for an address)
        if path.starts_with("//") {
            path = format!("/{}", path.trim_start_matches('/'));
        }
        self.path = path;
        match http::read_headers(&mut self.rfile, &mut self.sock) {
            Ok(head) => self.headers = http::parse_headers(&head),
            Err(http::HeadError::LineTooLong(e)) => {
                self.send_error(Code::Status(431), Some("Line too long".into()), Some(e))?;
                return Ok(false);
            }
            Err(http::HeadError::TooMany(e)) => {
                self.send_error(Code::Status(431), Some("Too many headers".into()), Some(e))?;
                return Ok(false);
            }
            Err(http::HeadError::Io(_)) => return Err(Raised),
        }
        Ok(true)
    }

    fn send_header(&mut self, keyword: &str, value: &str) {
        self.headers_buffer
            .extend(latin1_bytes(&format!("{keyword}: {value}\r\n")));
    }

    fn send_response(&mut self, code: u16, message: Option<&str>) {
        let message = message.unwrap_or(status(code).0);
        self.headers_buffer
            .extend(latin1_bytes(&format!("HTTP/1.0 {code} {message}\r\n")));
        self.send_header("Server", SERVER);
        self.send_header("Date", &http::http_date(sturnus_base::now()));
    }

    /// (`Shelved.end_headers`: `Cache-Control: no-cache` on every answer, then `BaseHTTPRequestHandler`'s)
    fn end_headers(&mut self) -> Result<(), Raised> {
        self.send_header("Cache-Control", "no-cache");
        self.headers_buffer.extend_from_slice(b"\r\n");
        let head = std::mem::take(&mut self.headers_buffer);
        self.sock.sendall(&head)?;
        Ok(())
    }

    fn send_error(
        &mut self,
        code: Code,
        message: Option<String>,
        explain: Option<String>,
    ) -> Result<(), Raised> {
        let n = match code {
            Code::Status(n) | Code::Int(n) => n,
        };
        let (short, long) = status(n);
        let message = message.unwrap_or_else(|| short.to_string());
        let explain = explain.unwrap_or_else(|| long.to_string());
        self.send_response(n, Some(&message));
        self.send_header("Connection", "close");
        let mut body = None;
        if n >= 200 && ![204, 205, 304].contains(&n) {
            // (`%(code)s`: an HTTPStatus by its words, a plain number as it is. Fixed in 0.45.1, as the pages' proxy:
            // Python 3.9 wrote `str()` of its enum, `HTTPStatus.NOT_FOUND`)
            let code_text = match code {
                Code::Status(_) => short.to_string(),
                Code::Int(n) => n.to_string(),
            };
            let content = format!(
                "<!DOCTYPE HTML PUBLIC \"-//W3C//DTD HTML 4.01//EN\"\n        \"http://www.w3.org/TR/html4/strict.dtd\">\n<html>\n    <head>\n        <meta http-equiv=\"Content-Type\" content=\"text/html;charset=utf-8\">\n        <title>Error response</title>\n    </head>\n    <body>\n        <h1>Error response</h1>\n        <p>Error code: {n}</p>\n        <p>Message: {}.</p>\n        <p>Error code explanation: {code_text} - {}.</p>\n    </body>\n</html>\n",
                escape(&message),
                escape(&explain)
            );
            self.send_header("Content-Type", "text/html;charset=utf-8");
            self.send_header("Content-Length", &content.len().to_string());
            body = Some(content.into_bytes());
        }
        self.end_headers()?;
        if let Some(body) = body
            && self.command.as_deref() != Some("HEAD")
        {
            self.sock.sendall(&body)?;
        }
        Ok(())
    }

    // ---------- what `SimpleHTTPRequestHandler` does, with `Shelved` over it ----------

    /// `translate_path`: the request's path as a file under ROOT (what is not a plain name of a file or a folder left
    /// out). None: the path names a surrogate standing alone, which no file of the system can be named.
    fn translate_path(&self, path: &str) -> Option<String> {
        let path = path.split('?').next().unwrap_or("");
        let path = path.split('#').next().unwrap_or("");
        let trailing_slash = py::rstrip(path).ends_with('/');
        let path = match py::unquote_surrogatepass(path) {
            py::Unquoted::Text(t) => t,
            py::Unquoted::Lone => return None,
            py::Unquoted::Raises => py::unquote(path),
        };
        let path = py::normpath(&path);
        let mut out = self.root.to_string();
        for word in path.split('/').filter(|w| !w.is_empty()) {
            if word == "." || word == ".." {
                continue;
            }
            out = py::pjoin(&out, word);
        }
        if trailing_slash {
            out.push('/');
        }
        Some(out)
    }

    /// `guess_type`: the handler's own few extensions first, then `mimetypes`.
    fn guess_type(path: &str) -> String {
        const MAP: [(&str, &str); 4] = [
            (".gz", "application/gzip"),
            (".Z", "application/octet-stream"),
            (".bz2", "application/x-bzip2"),
            (".xz", "application/x-xz"),
        ];
        let (_, ext) = py::splitext(path);
        let low = py::lower(&ext);
        if let Some((_, t)) = MAP
            .iter()
            .find(|(e, _)| *e == ext)
            .or_else(|| MAP.iter().find(|(e, _)| *e == low))
        {
            return t.to_string();
        }
        py::mime::guess_type(path).unwrap_or_else(|| "application/octet-stream".into())
    }

    /// `Shelved.send_head`, then `SimpleHTTPRequestHandler.send_head` and the file copied (GET) or not (HEAD).
    fn send_head(&mut self, get: bool) -> Result<(), Raised> {
        let host = py::lower(http::get(&self.headers, "Host").unwrap_or(""));
        if !self.hosts.contains(&host) {
            return self.send_error(Code::Int(403), None, None);
        }
        let Some(mut p) = self.translate_path(&self.path.clone()) else {
            return self.send_error(Code::Int(404), None, None);
        };
        if py::isdir(&p) {
            p = py::pjoin(&p, "index.html");
        }
        let real = py::realpath(&p);
        if !(real == self.root || real.starts_with(&format!("{}/", self.root)))
            || !py::isfile(&real)
        {
            return self.send_error(Code::Int(404), None, None);
        }
        // (`super().send_head()`)
        let Some(mut path) = self.translate_path(&self.path.clone()) else {
            return self.send_error(Code::Int(404), None, None);
        };
        if py::isdir(&path) {
            // (a path that urlsplit refuses raises out of the handler: nothing said, the connection closed)
            let parts = py::urlsplit(&self.path).map_err(|_| Raised)?;
            if !parts.path.ends_with('/') {
                self.send_response(301, None);
                let to = py::urlunsplit(
                    &parts.scheme,
                    &parts.netloc,
                    &format!("{}/", parts.path),
                    &parts.query,
                    &parts.fragment,
                );
                self.send_header("Location", &to);
                self.send_header("Content-Length", "0");
                return self.end_headers();
            }
            match ["index.html", "index.htm"]
                .iter()
                .map(|i| py::pjoin(&path, i))
                .find(|i| py::exists(i))
            {
                Some(index) => path = index,
                // (`list_directory`: no list of a folder's files)
                None => return self.send_error(Code::Int(404), None, None),
            }
        }
        let ctype = Self::guess_type(&path);
        if path.ends_with('/') {
            return self.send_error(Code::Status(404), Some("File not found".into()), None);
        }
        let Ok(mut f) = std::fs::File::open(&path) else {
            return self.send_error(Code::Status(404), Some("File not found".into()), None);
        };
        let fs = f.metadata()?;
        let mtime = py::mtime(&fs);
        if http::get(&self.headers, "If-Modified-Since").is_some()
            && http::get(&self.headers, "If-None-Match").is_none()
        {
            let ims = http::get(&self.headers, "If-Modified-Since").unwrap_or("");
            match py::parsedate_to_datetime(ims) {
                // (a time with no zone, or a zone of no offset, is UTC's; one of another zone is not compared)
                Ok((at, off)) if off.is_none_or(|o| o == 0) => {
                    // (the file's time by the second, as If-Modified-Since says it)
                    if mtime_secs(mtime) <= at {
                        self.send_response(304, None);
                        return self.end_headers();
                    }
                }
                Ok(_) | Err(py::DateFault::Ill) => {}
            }
        }
        self.send_response(200, None);
        self.send_header("Content-type", &ctype);
        self.send_header("Content-Length", &fs.len().to_string());
        self.send_header("Last-Modified", &http::http_date(mtime));
        self.end_headers()?;
        if get {
            // (`shutil.copyfileobj`: 64 KiB at a time)
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                let n = f.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                self.sock.sendall(&buf[..n])?;
            }
        }
        Ok(())
    }
}

/// `datetime.fromtimestamp(t, utc).replace(microsecond=0)`, as seconds: the time to the microsecond, then the second
/// it is in.
fn mtime_secs(t: f64) -> i64 {
    let micros = (t * 1e6).round_ties_even();
    (micros / 1e6).floor() as i64
}
