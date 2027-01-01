//! One page passed on: the listener of its port and what it does with each connection. (`sturnus`: `ThroughServer`,
//! `someone_at`, `through_connect`, `Through`, with what `Handler` and `BaseHTTPRequestHandler` do for it: reading
//! the request, the answers it makes itself.)
//!
//! It is the part of the deck that speaks to the network for others, so it is the Python's on the wire, byte for
//! byte: what it reads of a request and what it leaves unread, what it hands on and what it answers, a refusal's
//! status line and headers and the time each wait is given. Only the `Date` header differs, as the time does; and,
//! since 0.45.1, where the Python's was a fault (`docs/design/porting.md`, "Pages passed on"): a head with a line
//! that is no header, or a bare CR, is refused, from the browser or the page; only HTTP/1 is passed on, and every
//! refusal has a status line; an upgrade goes through only as asked, to a browser that waits for its 101; what a
//! browser still says after its request is read and let go of before the connection is closed; and the proxy's own
//! answers name it (`SERVER`).

use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::os::fd::{AsRawFd, FromRawFd};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use regex::Regex;
use sturnus_base::{now, py, tx};

use super::frame::{deck_origins, frame_passed};
use super::http::{self, PyReader, Sock, Wire, get, get_all, latin1, latin1_bytes};
use super::near::{Resolve, To, near_addrs};
use crate::access::Access;
use crate::tailnet::Tailnet;
use crate::web::Req;
use crate::web::answer::watch;
use crate::web::gate::{signed, who};

/// (seconds a connection that is passed on may stay silent: a page that keeps an answer open says something more
/// often than that)
pub const THROUGH_IDLE: f64 = 900.0;
/// (connections one page is passed on by at one time: a browser opens six)
pub const THROUGH_AT_ONCE: usize = 48;
/// (seconds a page has to begin its answer, and either side to take what it is sent)
pub const THROUGH_WAIT: f64 = 60.0;
/// (seconds a connection may say nothing while its request is said: `Through.timeout`)
pub const THROUGH_TIMEOUT: f64 = 15.0;
/// (seconds one piece of a request's body may take to come, and one answer to be sent: `ANSWER_WAIT`)
const ANSWER_WAIT: f64 = 3600.0;
/// The `Server` header of the answers the proxy makes itself: this program, by the version the deck's state says.
/// (Fixed in 0.45.1: the Python's was its library's word for itself, `BaseHTTP/0.6 Python/3.9.6`, on every machine.)
pub const SERVER: &str = concat!("Sturnus/", env!("CARGO_PKG_VERSION"));
/// (seconds, and bytes, that what a browser still says once it has its answer is read and let go of before its
/// connection is closed: one closed with bytes unread is reset, and the reset can take the answer's end with it)
const LINGER: f64 = 2.0;
/// (bytes: see `LINGER`)
pub const LINGER_MOST: usize = 65536;

/// So many at a time and no more: a `BoundedSemaphore` taken without waiting.
pub struct Slots(AtomicUsize);

impl Slots {
    pub fn new(n: usize) -> Arc<Slots> {
        Arc::new(Slots(AtomicUsize::new(n)))
    }

    fn take(&self) -> bool {
        self.0
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            .is_ok()
    }

    fn give(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }

    /// One of the places, held until what is given back here goes; None when all are taken.
    fn hold(self: &Arc<Slots>) -> Option<Held> {
        self.take().then(|| Held(self.clone()))
    }
}

/// A place taken, given back when this goes, whatever ends the one that held it: the Python's `finally`. (A
/// connection's thread that stops on a fault of the program's own must not take its place with it: a dozen of those
/// and the page would be refused to everyone.)
pub struct Held(Arc<Slots>);

impl Drop for Held {
    fn drop(&mut self) {
        self.0.give();
    }
}

/// What is under way by a page's passing on (the connections to the page and to the browser), to be ended with it.
#[derive(Default)]
pub struct Live {
    socks: Mutex<HashMap<u64, Vec<TcpStream>>>,
    next: AtomicU64,
}

/// A connection noted as under way, taken off again when this goes (see `Held`).
struct Under(Arc<Live>, u64);

impl Drop for Under {
    fn drop(&mut self) {
        self.0.remove(self.1);
    }
}

impl Live {
    fn add(&self, socks: Vec<TcpStream>) -> u64 {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        self.socks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, socks);
        id
    }

    fn remove(&self, id: u64) {
        self.socks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id);
    }

    /// The two ends of a connection noted as under way until what is given back here goes.
    fn note(self: &Arc<Live>, socks: Vec<TcpStream>) -> Under {
        Under(self.clone(), self.add(socks))
    }

    /// How many connections are under way (both ends of each).
    pub fn len(&self) -> usize {
        self.socks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .map(Vec::len)
            .sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Everything under way is shut (`sock.shutdown(SHUT_RDWR)`), whatever waits on it.
    pub fn shut_all(&self) {
        for socks in self
            .socks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
        {
            for s in socks {
                let _ = s.shutdown(Shutdown::Both);
            }
        }
    }
}

/// A time as the bits of an f64, to be read and written from any thread (a page's last use).
pub fn put_time(at: &AtomicU64, t: f64) {
    at.store(t.to_bits(), Ordering::SeqCst);
}

pub fn get_time(at: &AtomicU64) -> f64 {
    f64::from_bits(at.load(Ordering::SeqCst))
}

/// What one page's listeners hand on, and to whom (the class `ThroughTo` the Python makes for each).
pub struct ThroughTo {
    /// The page.
    pub to: To,
    pub slots: Arc<Slots>,
    /// What is under way by this page's passing on, to be ended with it.
    pub live: Option<Arc<Live>>,
    /// Where its last use is written.
    pub used: Option<Arc<AtomicU64>>,
    /// The deck's own port, and the one its https is on: by them the deck's own addresses are known.
    pub deck: (i64, i64),
    /// `Through.timeout`, `THROUGH_WAIT`, `THROUGH_IDLE`.
    pub timeout: f64,
    pub wait: f64,
    pub idle: f64,
    pub tailnet: Arc<dyn Tailnet>,
    pub access: Arc<Access>,
    pub resolve: Resolve,
}

impl ThroughTo {
    /// One with the usual times, and `THROUGH_AT_ONCE` connections at once.
    pub fn new(
        to: To,
        deck: (i64, i64),
        tailnet: Arc<dyn Tailnet>,
        access: Arc<Access>,
        resolve: Resolve,
    ) -> ThroughTo {
        ThroughTo {
            to,
            slots: Slots::new(THROUGH_AT_ONCE),
            live: None,
            used: None,
            deck,
            timeout: THROUGH_TIMEOUT,
            wait: THROUGH_WAIT,
            idle: THROUGH_IDLE,
            tailnet,
            access,
            resolve,
        }
    }
}

/// The listener of one page that is passed on, on one address: so many connections at a time and no more (a
/// connection is a thread, whoever it is from), each a thread of its own.
pub struct ThroughServer {
    pub addr: SocketAddr,
    stop: Arc<AtomicBool>,
}

impl ThroughServer {
    /// Listening at IP:PORT (as `HTTPServer` binds: the address may be taken again at once, five waiting at most).
    pub fn bind(ip: &str, port: u16, to: Arc<ThroughTo>) -> io::Result<ThroughServer> {
        let ip: IpAddr = ip
            .parse()
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "no address"))?;
        let listener = listen(SocketAddr::new(ip, port), 5)?;
        let addr = listener.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        std::thread::Builder::new()
            .name(format!("through {port}"))
            .spawn(move || serve_forever(listener, to, stopped))?;
        Ok(ThroughServer { addr, stop })
    }

    /// No longer listened on (`shutdown()` and `server_close()`): within half a second, its socket closed.
    pub fn close(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

impl Drop for ThroughServer {
    fn drop(&mut self) {
        self.close();
    }
}

/// A descriptor the deck made by the system's own call stays the deck's: it is not handed to the programs the deck
/// starts. (Python's sockets are so by themselves, and the standard library's; one made by `socket()` is not. A
/// terminal's server, an app or an agent lives on after the deck: a listening socket left with one of them keeps
/// its port taken with nobody answering on it, and the next deck cannot listen there. Seen on a real machine: a
/// tmux server held every port a deck passed pages on by.)
pub fn own_only(fd: libc::c_int) -> io::Result<()> {
    // SAFETY: fcntl on a descriptor of this process, reading and setting its flags.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFD);
        if flags < 0 || libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC) < 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// A TCP socket that is the deck's own from the start (`own_only`). Where the system makes it so in the one call
/// (Linux), it does: no program another thread starts at that very moment gets it. Elsewhere it is marked right
/// after it is made.
fn socket_own(fam: libc::c_int) -> io::Result<libc::c_int> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    let kind = libc::SOCK_STREAM | libc::SOCK_CLOEXEC;
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    let kind = libc::SOCK_STREAM;
    // SAFETY: a socket made here; where it cannot be marked it is closed, else it is the caller's to close.
    unsafe {
        let fd = libc::socket(fam, kind, 0);
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        if let Err(e) = own_only(fd) {
            libc::close(fd);
            return Err(e);
        }
        Ok(fd)
    }
}

/// A listening socket as Python's `TCPServer` makes one: `SO_REUSEADDR`, bound, listening with that many waiting,
/// and the deck's own (`socket_own`).
pub(crate) fn listen(addr: SocketAddr, backlog: i32) -> io::Result<TcpListener> {
    let fam = if addr.is_ipv6() {
        libc::AF_INET6
    } else {
        libc::AF_INET
    };
    // SAFETY: a socket made, set, bound and listened on here; the descriptor goes to the TcpListener, or is closed.
    unsafe {
        let fd = socket_own(fam)?;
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
        let (sa, len) = sockaddr(addr);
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

/// An address as the system takes it.
pub fn sockaddr(addr: SocketAddr) -> (libc::sockaddr_storage, libc::socklen_t) {
    // SAFETY: an all-zero sockaddr_storage is a valid value; the part for the family is written over it.
    let mut ss: libc::sockaddr_storage = unsafe { std::mem::zeroed() };
    let len = match addr {
        SocketAddr::V4(a) => {
            let sin = libc::sockaddr_in {
                #[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
                sin_len: std::mem::size_of::<libc::sockaddr_in>() as u8,
                sin_family: libc::AF_INET as libc::sa_family_t,
                sin_port: a.port().to_be(),
                sin_addr: libc::in_addr {
                    s_addr: u32::from(*a.ip()).to_be(),
                },
                sin_zero: [0; 8],
            };
            // SAFETY: sockaddr_in fits in sockaddr_storage.
            unsafe { std::ptr::write((&mut ss as *mut libc::sockaddr_storage).cast(), sin) };
            std::mem::size_of::<libc::sockaddr_in>()
        }
        SocketAddr::V6(a) => {
            // SAFETY: an all-zero sockaddr_in6 is valid; its fields are set below.
            let mut sin6: libc::sockaddr_in6 = unsafe { std::mem::zeroed() };
            #[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
            {
                sin6.sin6_len = std::mem::size_of::<libc::sockaddr_in6>() as u8;
            }
            sin6.sin6_family = libc::AF_INET6 as libc::sa_family_t;
            sin6.sin6_port = a.port().to_be();
            sin6.sin6_addr.s6_addr = a.ip().octets();
            sin6.sin6_scope_id = a.scope_id();
            // SAFETY: sockaddr_in6 fits in sockaddr_storage.
            unsafe { std::ptr::write((&mut ss as *mut libc::sockaddr_storage).cast(), sin6) };
            std::mem::size_of::<libc::sockaddr_in6>()
        }
    };
    (ss, len as libc::socklen_t)
}

/// Whether a port is free on this machine's own address: bound for a moment as a plain socket binds (not taken again
/// where something waits out its end on it), and let go.
pub fn port_free(port: u16) -> bool {
    // SAFETY: a socket made, bound and closed here.
    unsafe {
        let Ok(fd) = socket_own(libc::AF_INET) else {
            return false;
        };
        let (sa, len) = sockaddr(SocketAddr::from(([127, 0, 0, 1], port)));
        let ok = libc::bind(fd, (&sa as *const libc::sockaddr_storage).cast(), len) == 0;
        libc::close(fd);
        ok
    }
}

/// Whether a socket listens at IP:PORT already, as far as binding there tells: bound as the deck's own listeners
/// bind (an address something waits out its end on is not counted), not listened on, and let go. No connection is
/// made, so a listener nobody answers on (one left with a program an earlier deck started) is found at once, where
/// `someone_at` would wait out its time. A listener on every address of the machine is not always found so: that
/// is `someone_at`'s to see.
pub fn bound_at(ip: &str, port: u16) -> bool {
    let Ok(ip) = ip.parse::<IpAddr>() else {
        return false;
    };
    let fam = if ip.is_ipv6() {
        libc::AF_INET6
    } else {
        libc::AF_INET
    };
    // SAFETY: a socket made, set, bound and closed here.
    unsafe {
        let Ok(fd) = socket_own(fam) else {
            return false;
        };
        let one: libc::c_int = 1;
        libc::setsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_REUSEADDR,
            (&one as *const libc::c_int).cast(),
            std::mem::size_of::<libc::c_int>() as libc::socklen_t,
        );
        let (sa, len) = sockaddr(SocketAddr::new(ip, port));
        let taken = libc::bind(fd, (&sa as *const libc::sockaddr_storage).cast(), len) != 0
            && io::Error::last_os_error().kind() == io::ErrorKind::AddrInUse;
        libc::close(fd);
        taken
    }
}

/// (`serve_forever`, half a second between looks at whether it is to stop; `process_request`: past the room it has,
/// a connection is shut at once)
fn serve_forever(listener: TcpListener, to: Arc<ThroughTo>, stop: Arc<AtomicBool>) {
    let room = Slots::new(THROUGH_AT_ONCE * 2);
    while !stop.load(Ordering::SeqCst) {
        match http::wait_fd(listener.as_raw_fd(), false, Some(0.5)) {
            Ok(true) => {}
            Ok(false) => continue,
            Err(_) => break,
        }
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let Ok((conn, peer)) = listener.accept() else {
            continue;
        };
        let Some(held) = room.hold() else {
            shutdown_request(conn);
            continue;
        };
        let to = to.clone();
        // (no thread to be had: the connection and its place go with what was to run)
        let _ = std::thread::Builder::new()
            .name("through".into())
            .spawn(move || {
                let _held = held;
                if let Ok(sock) = Sock::new(conn) {
                    let mut h = Through::new(sock, peer, &to);
                    h.handle_one_request();
                    linger(h.sock);
                }
            });
    }
}

/// (`shutdown_request`: the writing side shut, then closed)
fn shutdown_request(conn: TcpStream) {
    let _ = conn.shutdown(Shutdown::Write);
    drop(conn);
}

/// The end of a connection that was handled: its writing side shut (the browser has all of the answer), then what
/// the browser still says is read and let go of, until it closes its side, for `LINGER` seconds and `LINGER_MOST`
/// bytes at most (each read asks for no more than what is left of them); then it is closed. (Fixed in 0.45.1: the
/// Python closed at once, and a connection closed with the browser's bytes unread is reset, which the browser could
/// meet before it had read the answer's end.)
fn linger(mut sock: Sock) {
    sock.shutdown(Shutdown::Write);
    let end = std::time::Instant::now() + Duration::from_secs_f64(LINGER);
    let (mut got, mut buf) = (0, vec![0u8; 16384]);
    while got < LINGER_MOST {
        let left = end.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            break;
        }
        sock.settimeout(Some(left.as_secs_f64()));
        let most = buf.len().min(LINGER_MOST - got);
        match sock.recv_into(&mut buf[..most]) {
            Ok(n) if n > 0 => got += n,
            _ => break,
        }
    }
}

/// Whether something listens at an address already: asked by going there, as the address may be another program's by
/// another name of it (every address of the machine at once), which the taking of it would not notice.
pub fn someone_at(ip: &str, port: u16) -> bool {
    let Ok(ip) = ip.parse::<IpAddr>() else {
        return false;
    };
    TcpStream::connect_timeout(&SocketAddr::new(ip, port), Duration::from_millis(300)).is_ok()
}

/// A connection to a page that is passed on: to an address of this machine or its network and no other (a name is
/// looked up now, whatever it was at before). Its certificate, where it has one, is not asked about: a page of here
/// has one of its own making. An error when there is none to connect to.
pub fn through_connect(
    scheme: &str,
    host: &str,
    port: u16,
    resolve: &Resolve,
) -> io::Result<Box<dyn Wire>> {
    let mut last = io::Error::other("not of this machine or its network");
    for (_, addr) in near_addrs(host, port, resolve).into_iter().take(4) {
        let Ok(ip) = addr.split('%').next().unwrap_or("").parse::<IpAddr>() else {
            continue;
        };
        let up =
            match TcpStream::connect_timeout(&SocketAddr::new(ip, port), Duration::from_secs(5)) {
                Ok(up) => up,
                Err(e) => {
                    last = e;
                    continue;
                }
            };
        if scheme != "https" {
            let mut sock = Sock::new(up)?;
            sock.settimeout(Some(5.0));
            return Ok(Box::new(sock));
        }
        let name = host.trim_matches(|c| c == '[' || c == ']');
        let by_number =
            !name.is_empty() && name.bytes().all(|b| b"0123456789abcdef:.".contains(&b));
        match super::tls::wrap(up, name, by_number, Some(5.0)) {
            Ok(tls) => return Ok(Box::new(tls)),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// (an error the Python lets go of where it happens: what was under way just ends)
struct Stop;

impl From<io::Error> for Stop {
    fn from(_: io::Error) -> Self {
        Stop
    }
}

/// (`self.do_<command>` there is: what `Through` takes)
const DO: [&str; 7] = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"];

static PATH_OK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^/[\x21-\x7e]*$").unwrap());
static LENGTH_OK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9]{1,15}$").unwrap());
static TOKEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9!#$%&'*+.^_`|~-]+$").unwrap());
static UPGRADE_OK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9!#$%&'*+.^_`|~/-]+$").unwrap());
static CHUNK: LazyLock<regex::bytes::Regex> = LazyLock::new(|| {
    regex::bytes::Regex::new(r"(?-u)^[0-9A-Fa-f]{1,12}(;[\x20-\x7e]*)?\r\n$").unwrap()
});
static STATUS_1XX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^1[0-9][0-9]$").unwrap());

/// (`HTTPStatus`: a code's phrase and its description)
fn status(code: u16) -> (&'static str, &'static str) {
    match code {
        400 => ("Bad Request", "Bad request syntax or unsupported method"),
        401 => ("Unauthorized", "No permission -- see authorization schemes"),
        414 => ("Request-URI Too Long", "URI is too long"),
        431 => (
            "Request Header Fields Too Large",
            "The server is unwilling to process the request because its header fields are too large",
        ),
        501 => ("Not Implemented", "Server does not support this operation"),
        502 => ("Bad Gateway", "Invalid responses from another server/proxy"),
        503 => (
            "Service Unavailable",
            "The server cannot process the request due to a high load",
        ),
        504 => (
            "Gateway Timeout",
            "The gateway server did not receive a timely response",
        ),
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

/// Text that matches a literal at its start, letter case aside (Python's `re.I` on characters of one byte): how much
/// of it.
fn starts_ci(s: &str, lit: &str) -> Option<usize> {
    let mut it = s.char_indices();
    for l in lit.chars() {
        let (_, c) = it.next()?;
        if c != l && c.to_lowercase().next() != l.to_lowercase().next() {
            return None;
        }
    }
    Some(it.next().map_or(s.len(), |(i, _)| i))
}

/// One connection to a page passed on (see `RELAYS`): a request of the one signed in to the deck is handed to the
/// page as it stands, and what the page answers goes back as it is given, piece by piece, so a page that keeps an
/// answer open, or talks over a socket of its own, works as on this machine. Who comes in is checked as the deck
/// checks it (this machine or the owner's own devices, by a name of this machine, with the deck's sign-in), and
/// anyone else gets nothing of the page. The deck's own sign-in is not handed on with the rest. One request to a
/// connection; a connection that says nothing is closed; so many at a time and no more.
struct Through<'a> {
    sock: Sock,
    rfile: PyReader,
    peer: String,
    to: &'a ThroughTo,
    command: Option<String>,
    path: String,
    headers: Vec<(String, String)>,
    headers_buffer: Vec<u8>,
    https: bool,
    /// The sign-in the request came with: looked at again as long as its connection is open.
    sid: String,
}

impl<'a> Through<'a> {
    fn new(sock: Sock, peer: SocketAddr, to: &'a ThroughTo) -> Through<'a> {
        let mut sock = sock;
        sock.settimeout(Some(to.timeout)); // (`setup`)
        Through {
            sock,
            rfile: PyReader::new(),
            peer: peer.ip().to_string(),
            to,
            command: None,
            path: String::new(),
            headers: Vec::new(),
            headers_buffer: Vec::new(),
            https: false,
            sid: String::new(),
        }
    }

    // ---------- what `BaseHTTPRequestHandler` does ----------

    fn handle_one_request(&mut self) {
        self.sock.settimeout(Some(self.to.timeout)); // (for the wait for a request: `Handler.handle_one_request`)
        let Ok(raw) = self.rfile.readline(&mut self.sock, 65537) else {
            return; // (a read timed out: the connection is let go of)
        };
        if raw.len() > 65536 {
            self.command = Some(String::new());
            let _ = self.send_error(414, None, None);
            return;
        }
        if raw.is_empty() {
            return;
        }
        let ok = self.parse_request(&raw);
        self.sock.settimeout(Some(ANSWER_WAIT)); // (asked: from here on it is the request's body and its answer)
        if !matches!(ok, Ok(true)) {
            return;
        }
        let command = self.command.clone().unwrap_or_default();
        if !DO.contains(&command.as_str()) {
            let _ = self.send_error(
                501,
                Some(format!("Unsupported method ({})", py::repr_str(&command))),
                None,
            );
            return;
        }
        self.pass_on();
    }

    /// Whether the request could be read; when not, it has been answered. Err: a read failed (or timed out).
    ///
    /// (Fixed in 0.45.1: only a request of HTTP/1 is taken, its version written as HTTP writes one, two numbers of
    /// ASCII digits. The Python took a line of two words, HTTP/0.9, and a version `int()` reads, `HTTP/-1.5` or
    /// `HTTP/0.9` among them, passed them on as HTTP/1.1, and answered a request it took for HTTP/0.9 with no status
    /// line.)
    fn parse_request(&mut self, raw: &[u8]) -> io::Result<bool> {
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
                let _ = self.send_error(
                    400,
                    Some(format!("Bad request version ({})", py::repr_str(version))),
                    None,
                );
                return Ok(false);
            };
            if number >= (2, 0) {
                let base = version.split_once('/').map_or("", |(_, b)| b);
                let _ = self.send_error(505, Some(format!("Invalid HTTP version ({base})")), None);
                return Ok(false);
            }
        }
        if words.len() != 3 {
            let _ = self.send_error(
                400,
                Some(format!(
                    "Bad request syntax ({})",
                    py::repr_str(&requestline)
                )),
                None,
            );
            return Ok(false);
        }
        let (command, mut path) = (words[0].clone(), words[1].clone());
        self.command = Some(command);
        // (gh-87389: a path that begins with '//' is reduced to one '/', as clients take //path for an address)
        if path.starts_with("//") {
            path = format!("/{}", path.trim_start_matches('/'));
        }
        self.path = path;
        match http::read_headers_with(&mut self.rfile, &mut self.sock, &http::header_line) {
            Ok(Some(head)) => self.headers = http::parse_headers(&head),
            Ok(None) => {
                // (a line that is no header: fixed in 0.45.1, see `header_line`)
                let _ = self.send_error(400, Some("Bad header line".into()), None);
                return Ok(false);
            }
            Err(http::HeadError::LineTooLong(e)) => {
                let _ = self.send_error(431, Some("Line too long".into()), Some(e));
                return Ok(false);
            }
            Err(http::HeadError::TooMany(e)) => {
                let _ = self.send_error(431, Some("Too many headers".into()), Some(e));
                return Ok(false);
            }
            Err(http::HeadError::Io(e)) => return Err(e),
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
        self.send_header("Date", &http::http_date(now()));
    }

    /// (`BaseHTTPRequestHandler.end_headers`)
    fn end_headers(&mut self) -> io::Result<()> {
        self.headers_buffer.extend_from_slice(b"\r\n");
        let head = std::mem::take(&mut self.headers_buffer);
        self.sock.sendall(&head)
    }

    /// (`Handler.end_headers`: never inside a frame, its own included)
    fn end_headers_framed(&mut self) -> io::Result<()> {
        self.send_header("X-Frame-Options", "DENY");
        self.send_header("Content-Security-Policy", "frame-ancestors 'none'");
        self.send_header("X-Content-Type-Options", "nosniff");
        self.send_header("Referrer-Policy", "no-referrer");
        self.end_headers()
    }

    fn send_error(
        &mut self,
        code: u16,
        message: Option<String>,
        explain: Option<String>,
    ) -> io::Result<()> {
        let (short, long) = status(code);
        let message = message.unwrap_or_else(|| short.to_string());
        let explain = explain.unwrap_or_else(|| long.to_string());
        self.send_response(code, Some(&message));
        self.send_header("Connection", "close");
        let mut body = None;
        if code >= 200 && ![204, 205, 304].contains(&code) {
            // (the code by its words: fixed in 0.45.1, where Python 3.9 wrote `str()` of its enum,
            // `HTTPStatus.BAD_REQUEST`)
            let content = format!(
                "<!DOCTYPE HTML PUBLIC \"-//W3C//DTD HTML 4.01//EN\"\n        \"http://www.w3.org/TR/html4/strict.dtd\">\n<html>\n    <head>\n        <meta http-equiv=\"Content-Type\" content=\"text/html;charset=utf-8\">\n        <title>Error response</title>\n    </head>\n    <body>\n        <h1>Error response</h1>\n        <p>Error code: {code}</p>\n        <p>Message: {}.</p>\n        <p>Error code explanation: {short} - {}.</p>\n    </body>\n</html>\n",
                escape(&message),
                escape(&explain)
            );
            self.send_header("Content-Type", "text/html;charset=utf-8");
            self.send_header("Content-Length", &content.len().to_string());
            body = Some(content.into_bytes());
        }
        self.end_headers_framed()?;
        if let Some(body) = body
            && self.command.as_deref() != Some("HEAD")
            && !body.is_empty()
        {
            self.sock.sendall(&body)?;
        }
        Ok(())
    }

    // ---------- what `Through` does ----------

    fn refuse(&mut self, code: u16, text: &str) -> io::Result<()> {
        let data = text.as_bytes().to_vec();
        self.send_response(code, None);
        self.send_header("Content-Type", "text/plain; charset=utf-8");
        self.send_header("Content-Length", &data.len().to_string());
        self.send_header("Cache-Control", "no-store");
        self.send_header("Connection", "close");
        self.end_headers()?;
        if self.command.as_deref() != Some("HEAD") {
            self.sock.sendall(&data)?;
        }
        Ok(())
    }

    /// The request as the gate reads it.
    fn req(&self) -> Req {
        Req {
            method: self.command.clone().unwrap_or_default(),
            path: self.path.clone(),
            headers: self
                .headers
                .iter()
                .map(|(k, v)| (k.to_ascii_lowercase(), v.clone()))
                .collect(),
            peer: self.peer.clone(),
            body: Vec::new(),
        }
    }

    /// The deck's own address as the browser that asks has it: the name it asked by, on the deck's port (by https,
    /// through tailscale serve, the port that stands on). Err: the asked name is no address (`ValueError`).
    fn deck_now(&self) -> Result<String, Stop> {
        let said = get(&self.headers, "X-Forwarded-Host")
            .filter(|h| !h.is_empty())
            .or(get(&self.headers, "Host"))
            .unwrap_or("");
        let host = py::urlsplit(&format!("//{said}"))
            .map_err(|_| Stop)?
            .hostname()
            .unwrap_or_default();
        let host = if host.contains(':') {
            format!("[{host}]")
        } else {
            py::lower(&host)
        };
        Ok(if self.https {
            format!("https://{host}:{}", self.to.deck.1)
        } else {
            format!("http://{host}:{}", self.to.deck.0)
        })
    }

    fn pass_on(&mut self) {
        let req = self.req();
        let came = who(&req, self.to.tailnet.as_ref());
        if came.is_none() || signed(&req, &self.to.access).is_none() {
            let _ = self.refuse(
                401,
                tx(
                    "先在这个浏览器里登录 Sturnus。",
                    "Sign in to Sturnus in this browser first.",
                ),
            );
            return;
        }
        self.https = came.is_some_and(|c| c.https);
        self.sid = signed(&req, &self.to.access).unwrap_or_default();
        if let Some(used) = &self.to.used {
            put_time(used, now());
        }
        let Some(_held) = self.to.slots.hold() else {
            let _ = self.refuse(
                503,
                tx(
                    "这个页面同时开的连接太多了，稍后再试。",
                    "Too many connections to this page at once: try again in a moment.",
                ),
            );
            return;
        };
        let _ = self.carry();
    }

    /// Whether the browser has said anything past its request: read ahead already, or waiting to be read. (Looked at
    /// once, with nothing waited for; what was there is taken.)
    fn said_more(&mut self) -> bool {
        if self.rfile.ahead() > 0 {
            return true;
        }
        self.sock.setblocking(false);
        let more = self
            .rfile
            .read1(&mut self.sock, 1)
            .is_ok_and(|b| !b.is_empty());
        self.sock.settimeout(Some(self.to.wait));
        more
    }

    fn carry(&mut self) -> Result<(), Stop> {
        let (scheme, host, port) = self.to.to.clone();
        let usual = if scheme == "https" { 443 } else { 80 };
        // (the page's own address, as it stands in a request to it)
        let at = if port == usual {
            host.clone()
        } else {
            format!("{host}:{port}")
        };
        let flat = |v: &str| py::squash(&v.replace(['\r', '\n'], " "));
        // (this passing-on address as the browser has it, by http or, through a front, by https)
        let asked = flat(
            get(&self.headers, "X-Forwarded-Host")
                .filter(|h| !h.is_empty())
                .or(get(&self.headers, "Host"))
                .unwrap_or(""),
        );
        let seen = |v: &str| -> Option<usize> {
            let n = starts_ci(v, "https://").or_else(|| starts_ci(v, "http://"))?;
            let m = n + starts_ci(&v[n..], &asked)?;
            (m == v.len() || v[m..].starts_with('/')).then_some(m)
        };
        let upgrade =
            if py::lower(get(&self.headers, "Connection").unwrap_or("")).contains("upgrade") {
                flat(get(&self.headers, "Upgrade").unwrap_or(""))
            } else {
                String::new()
            };
        let coded: Vec<String> = get_all(&self.headers, "Transfer-Encoding")
            .iter()
            .flat_map(|line| line.split(','))
            .filter(|x| !py::strip(x).is_empty())
            .map(|x| py::lower(py::strip(x)))
            .collect();
        let chunked = coded == ["chunked"];
        let lengths = get_all(&self.headers, "Content-Length");
        // (a length is digits, with white space about them that `int()` reads past too: fixed in 0.45.1, where the
        // Python took the 0x1c to 0x1f that `strip()` takes and `int()` does not, and closed with no answer)
        let length = |v: &str| {
            LENGTH_OK
                .is_match(py::strip(v))
                .then(|| py::int_str(v).ok())
                .flatten()
        };
        if !PATH_OK.is_match(&self.path)
            || (!coded.is_empty() && !chunked)
            || lengths.len() > 1
            || (!lengths.is_empty() && length(lengths[0]).is_none())
            || (!upgrade.is_empty() && !UPGRADE_OK.is_match(&upgrade))
        {
            self.refuse(400, "bad request")?;
            return Ok(());
        }
        let mut n = if !lengths.is_empty() && !chunked {
            length(lengths[0]).unwrap_or(0).max(0) as u64
        } else {
            0
        };
        let mut head = vec![
            format!(
                "{} {} HTTP/1.1",
                self.command.as_deref().unwrap_or(""),
                self.path
            ),
            format!("Host: {at}"),
        ];
        for (k, v) in &self.headers {
            let low = k.to_ascii_lowercase();
            let mut v = flat(v);
            // (not handed on: what is of this one connection; and who the tailnet says is asking, which is the deck's to
            // know and not a page's)
            if [
                "host",
                "connection",
                "keep-alive",
                "proxy-connection",
                "upgrade",
                "te",
                "expect",
                "trailer",
                "forwarded",
                "x-real-ip",
            ]
            .contains(&low.as_str())
                || low.starts_with("tailscale-")
                || low.starts_with("x-forwarded-")
                || (low == "content-length" && chunked)
                || !TOKEN.is_match(k)
            {
                continue;
            }
            if low == "cookie" {
                // (the deck's own sign-in stays with the deck)
                v = v
                    .split(';')
                    .map(py::strip)
                    .filter(|c| !c.is_empty() && !deck_named(c, false))
                    .collect::<Vec<_>>()
                    .join("; ");
                if v.is_empty() {
                    continue;
                }
            }
            if (low == "origin" || low == "referer")
                && let Some(m) = seen(&v)
            {
                // (to the page it is its own address that asks, as on this machine)
                v = format!("{scheme}://{at}{}", &v[m..]);
            }
            head.push(format!("{k}: {v}"));
        }
        if upgrade.is_empty() {
            head.push("Connection: close".into());
        } else {
            head.push("Connection: Upgrade".into());
            head.push(format!("Upgrade: {upgrade}"));
        }
        let mut up = match through_connect(&scheme, &host, port, &self.to.resolve) {
            Ok(up) => up,
            Err(_) => {
                self.refuse(
                    502,
                    tx(
                        "这个页面的服务现在没有起来，或者它不在这台电脑和它的网络里。",
                        "What serves this page is not up now, or it is not of this machine and its network.",
                    ),
                )?;
                return Ok(());
            }
        };
        let both: Vec<TcpStream> = [up.tcp().ok(), self.sock.tcp().ok()]
            .into_iter()
            .flatten()
            .collect();
        // (a browser that was taken out keeps nothing of a page: not one that streams, nor one still waited for. Its own
        // end first: it is not told that the page went away either)
        let lines = both
            .iter()
            .rev()
            .filter_map(|s| s.try_clone().ok())
            .collect();
        let (access, sid) = (self.to.access.clone(), self.sid.clone());
        let watched = watch(lines, move || access.holds(&sid));
        let under = self.to.live.as_ref().map(|live| live.note(both));
        let went = self.carry_up(
            up.as_mut(),
            &scheme,
            &host,
            port,
            &at,
            &head,
            &mut n,
            chunked,
            !upgrade.is_empty(),
        );
        drop(watched);
        drop(under);
        drop(up);
        went
    }

    #[allow(clippy::too_many_arguments)] // (the Python's locals of one method)
    fn carry_up(
        &mut self,
        up: &mut dyn Wire,
        scheme: &str,
        host: &str,
        port: u16,
        at: &str,
        head: &[String],
        n: &mut u64,
        chunked: bool,
        upgrade: bool,
    ) -> Result<(), Stop> {
        up.settimeout(Some(self.to.wait));
        self.sock.settimeout(Some(self.to.wait));
        up.sendall(&latin1_bytes(&format!("{}\r\n\r\n", head.join("\r\n"))))?;
        // (what was sent with the request: so much, and no more of what the browser says goes to the page unread)
        while *n > 0 {
            let piece = self.rfile.read(&mut self.sock, (*n).min(65536) as usize)?;
            if piece.is_empty() {
                return Ok(());
            }
            up.sendall(&piece)?;
            *n -= piece.len() as u64;
        }
        // (… or piece by piece, each with its length before it, to the piece of no length and the blank line after it)
        #[allow(clippy::while_immutable_condition)]
        // (the Python's `while chunked:`, left by its breaks and returns)
        while chunked {
            let line = self.rfile.readline(&mut self.sock, 1026)?;
            let size = if CHUNK.is_match(&line) {
                let digits = line.split(|b| *b == b';').next().unwrap_or(b"");
                let digits = String::from_utf8_lossy(digits);
                u64::from_str_radix(digits.trim_end_matches(['\r', '\n']), 16).ok()
            } else {
                None
            };
            let Some(size) = size else { return Ok(()) };
            up.sendall(format!("{size:x}\r\n").as_bytes())?;
            if size == 0 {
                // (what is said after the last piece is not handed on: the end is written anew)
                for _ in 0..64 {
                    let l = self.rfile.readline(&mut self.sock, 8194)?;
                    if l == b"\r\n" || l == b"\n" || l.is_empty() {
                        break;
                    }
                }
                up.sendall(b"\r\n")?;
                break;
            }
            let mut left = size;
            while left > 0 {
                let piece = self.rfile.read(&mut self.sock, left.min(65536) as usize)?;
                if piece.is_empty() {
                    return Ok(());
                }
                up.sendall(&piece)?;
                left -= piece.len() as u64;
            }
            if self.rfile.read(&mut self.sock, 2)? != b"\r\n" {
                return Ok(());
            }
            up.sendall(b"\r\n")?;
        }
        // (the head of what it answers: read whole, so that an address of its own it sends the browser to is one the
        // browser can reach, and nothing passes for the deck's sign-in. An answer before the answer, as "go on", is
        // handed on and the next head read)
        let names: Vec<&str> = if ["127.0.0.1", "localhost", "[::1]"].contains(&host) {
            vec!["127.0.0.1", "localhost", "[::1]", host]
        } else {
            vec![host]
        };
        let usual = port == if scheme == "https" { 443 } else { 80 };
        // (a browser that is to keep nothing keeps nothing of the pages passed on either)
        let unkept = self.to.access.brief(&self.sid);
        let own = |v: &str| -> Option<usize> {
            let s = starts_ci(v, &format!("{scheme}://"))?;
            for name in &names {
                let Some(h) = starts_ci(&v[s..], name) else {
                    continue;
                };
                let after = s + h;
                let with_port = starts_ci(&v[after..], &format!(":{port}")).map(|p| after + p);
                let tries = if usual {
                    vec![with_port, Some(after)]
                } else {
                    vec![with_port]
                };
                for end in tries.into_iter().flatten() {
                    if end == v.len() || v[end..].starts_with(['/', '?', '#']) {
                        return Some(end);
                    }
                }
            }
            None
        };
        let (mut buf, mut said) = (Vec::<u8>::new(), false);
        let mut tunnel;
        let rest;
        loop {
            while head_end(&buf).is_none() && buf.len() < 262144 {
                let mut piece = vec![0u8; 65536];
                let got = match up.recv_into(&mut piece) {
                    Ok(got) => got,
                    Err(e) if e.kind() == io::ErrorKind::TimedOut => {
                        if !said {
                            self.refuse(
                                504,
                                tx(
                                    "这个页面的服务没有在一分钟里回答。",
                                    "What serves this page did not answer within a minute.",
                                ),
                            )?;
                        }
                        return Ok(());
                    }
                    Err(_) => return Err(Stop),
                };
                if got == 0 {
                    break;
                }
                buf.extend_from_slice(&piece[..got]);
            }
            // (a head that does not end, or is longer than a head is: nothing of it is handed on unread, as what it
            // says is what a browser acts on)
            let Some((start, end)) = head_end(&buf).filter(|(_, end)| *end <= 262144) else {
                if !said {
                    self.refuse(
                        502,
                        tx(
                            "这个页面的服务没有答完，或者答得不像样。",
                            "What serves this page did not finish its answer, or answered what is no answer.",
                        ),
                    )?;
                }
                return Ok(());
            };
            let top = latin1(&buf[..start]);
            let after = buf[end..].to_vec();
            let lines: Vec<&str> = top.split('\n').map(|x| x.trim_end_matches('\r')).collect();
            let code = lines[0].split(' ').nth(1);
            tunnel = code == Some("101");
            let before = code.is_some_and(|c| STATUS_1XX.is_match(c)) && !tunnel;
            // (a CR in it that does not end a line: this reading ends lines at LF, a browser may end one there too,
            // and read a header hidden behind another's value, a `Set-Cookie: deck=…` among them. And a 101 to a
            // request that asked for no socket of its own (it went with `Connection: close`). Neither is an answer
            // to pass on: fixed in 0.45.1, where the Python passed on both)
            let bare_cr = top
                .char_indices()
                .any(|(i, c)| c == '\r' && !top[i + 1..].starts_with('\n'));
            if bare_cr || (tunnel && !upgrade) {
                if !said {
                    self.refuse(
                        502,
                        tx(
                            "这个页面的服务没有答完，或者答得不像样。",
                            "What serves this page did not finish its answer, or answered what is no answer.",
                        ),
                    )?;
                }
                return Ok(());
            }
            // (a browser says nothing more until it has the 101: what it said before, past its request, is no part
            // of the socket, and a page that read on as HTTP would take it for a second request. The connection
            // ends, nothing of it handed on: fixed in 0.45.1, where the Python handed it on as the socket's first
            // words)
            if tunnel && self.said_more() {
                return Ok(());
            }
            let mut out = vec![lines[0].to_string()];
            for line in &lines[1..] {
                let (k, v) = line.split_once(':').unwrap_or((line, ""));
                let (low, v) = (py::lower(py::strip(k)), py::strip(v));
                // (the deck's sign-in is the deck's to set: nothing a page sets is taken for it, however it is written)
                if (["connection", "keep-alive"].contains(&low.as_str()) && !tunnel)
                    || (low == "set-cookie" && deck_named(v, true))
                {
                    continue;
                }
                if unkept && ["cache-control", "expires", "pragma"].contains(&low.as_str()) {
                    continue;
                }
                let mut line = line.to_string();
                if low == "location"
                    && let Some(m) = own(v)
                {
                    let kept = &v[m..];
                    line = format!("{k}: {}", if kept.is_empty() { "/" } else { kept });
                }
                if low == "content-security-policy" && py::lower(v).contains("frame-ancestors") {
                    // (who may show it inside: the deck, by the address this browser has for it, where the page lets
                    // the deck in by another)
                    let (name, _) = self.to.tailnet.this();
                    let owns = deck_origins(
                        self.to.deck.0,
                        self.to.deck.1,
                        name.as_deref(),
                        &self.to.tailnet.ips(),
                    );
                    let now = self.deck_now()?;
                    let passed = frame_passed(v, &owns, &format!("{scheme}://{at}"), &now)
                        .map_err(|_| Stop)?;
                    line = format!("{k}: {passed}");
                }
                out.push(line);
            }
            if !tunnel && !before {
                if unkept {
                    out.push("Cache-Control: no-store".into());
                }
                out.push("Connection: close".into());
            }
            let text = format!("{}\r\n\r\n", out.join("\r\n"));
            if text.chars().any(|c| c as u32 > 255) {
                return Err(Stop); // (`encode('latin-1')`: UnicodeEncodeError)
            }
            self.sock.sendall(&latin1_bytes(&text))?;
            said = true;
            if !before {
                rest = after;
                break;
            }
            buf = after;
        }
        if !rest.is_empty() {
            self.sock.sendall(&rest)?;
        }
        // (… and the rest as it comes. A socket of the page's own: both ways, until either side is done; nothing of
        // the browser's is read ahead by now, see `said_more`)
        loop {
            let (from_up, from_browser) = if up.pending() {
                (true, false)
            } else {
                match ready(up.fd(), self.sock.fd(), self.to.idle)? {
                    Some(r) => r,
                    None => break,
                }
            };
            if from_up {
                let mut piece = vec![0u8; 65536];
                let got = match up.recv_into(&mut piece) {
                    Ok(got) => got,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => continue, // (`SSLWantReadError`)
                    Err(_) => return Err(Stop),
                };
                if got == 0 {
                    break;
                }
                self.sock.sendall(&piece[..got])?;
            }
            if from_browser {
                let mut piece = vec![0u8; 65536];
                let got = self.sock.recv_into(&mut piece)?;
                // (the browser is gone; or says more on a connection that was for one request: not passed on unread)
                if got == 0 || !tunnel {
                    break;
                }
                up.sendall(&piece[..got])?;
            }
        }
        Ok(())
    }
}

/// (`re.match(r'=?\s*deck\s*(=|;|$)', v, re.I)` of a cookie set, or `re.match(r'deck\s*=', c, re.I)` of one sent):
/// whether it is the deck's sign-in, however it is written.
fn deck_named(v: &str, set: bool) -> bool {
    let mut s = v;
    if set {
        s = s.strip_prefix('=').unwrap_or(s);
        s = s.trim_start_matches(py::isspace);
    }
    let Some(n) = starts_ci(s, "deck") else {
        return false;
    };
    let s = s[n..].trim_start_matches(py::isspace);
    if set {
        s.is_empty() || s.starts_with(['=', ';'])
    } else {
        s.starts_with('=')
    }
}

/// Where a head ends (`\r?\n\r?\n`, the first): (where it ends, where what follows begins).
fn head_end(buf: &[u8]) -> Option<(usize, usize)> {
    for i in 0..buf.len() {
        let mut j = i;
        if buf[j] == b'\r' {
            j += 1;
        }
        if buf.get(j) != Some(&b'\n') {
            continue;
        }
        j += 1;
        if buf.get(j) == Some(&b'\r') {
            j += 1;
        }
        if buf.get(j) == Some(&b'\n') {
            return Some((i, j + 1));
        }
    }
    None
}

/// (`select.select([up, browser], [], [], idle)`) which of the two has something to read; none when neither does in
/// time.
fn ready(up: i32, browser: i32, idle: f64) -> Result<Option<(bool, bool)>, Stop> {
    let mut fds = [
        libc::pollfd {
            fd: up,
            events: libc::POLLIN,
            revents: 0,
        },
        libc::pollfd {
            fd: browser,
            events: libc::POLLIN,
            revents: 0,
        },
    ];
    let ms = (idle * 1000.0).min(i32::MAX as f64) as i32;
    loop {
        // SAFETY: two pollfds, owned here, for the length given.
        let n = unsafe { libc::poll(fds.as_mut_ptr(), 2, ms) };
        if n < 0 {
            if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(Stop);
        }
        if n == 0 {
            return Ok(None);
        }
        let any = |p: &libc::pollfd| {
            p.revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0
        };
        return Ok(Some((any(&fds[0]), any(&fds[1]))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_head_ends_where_the_python_s_pattern_finds_it() {
        assert_eq!(head_end(b"a\r\n\r\nb"), Some((1, 5)));
        assert_eq!(head_end(b"a\n\r\nb"), Some((1, 4)));
        assert_eq!(head_end(b"a\n\nb"), Some((1, 3)));
        assert_eq!(head_end(b"a\r\n\rb\n"), None);
        assert_eq!(head_end(b"a\r\r\n\n"), Some((2, 5)));
    }

    #[test]
    fn the_deck_s_cookie_is_known_however_it_is_written() {
        for (v, set, want) in [
            ("deck=x", true, true),
            ("=deck=x", true, true),
            ("DECK = also", true, true),
            ("Deck; Path=/", true, true),
            ("Deck", true, true),
            ("decks=1", true, false),
            ("app=1", true, false),
            (" deck=1", false, false),
            ("Deck  =1", false, true),
            ("deck;", false, false),
        ] {
            assert_eq!(deck_named(v, set), want, "{v:?}");
        }
    }
}
