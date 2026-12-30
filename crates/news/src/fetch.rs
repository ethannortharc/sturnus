//! Links checked, pictures kept (§5 of the brief). Every candidate's page and every picture is fetched by the deck
//! itself, with care, because the address came from a search or a model:
//!
//! - `http`/`https` only, an address as the client reads it (a host of ASCII letters, digits, `-` and `.`, or an IP
//!   address; no name and password); the host is resolved and **only a public address is called** (`public`: not
//!   loopback, private, link-local, the carrier-grade range 100.64/10, unique-local or link-local IPv6, nor anything
//!   else that is not of the public internet; a name that resolves to one such address among others is refused), and
//!   the addresses resolved are the ones connected to (`Pinned`: the client asks nothing of the system's resolver
//!   itself); each redirect (at most `HOPS_MOST`) is judged again the same way; `WAIT` for all of it; at most
//!   `PAGE_MOST` of a page and `PICTURE_MOST` of a picture read; no cookie kept or sent, no proxy; a plain user agent
//!   that names nothing of the person; `AT_ONCE` at most at once.
//! - From a page, its own facts (`facts`): its title, description, picture (`og:image`), site name and date, each read
//!   as text and bounded. A page whose host does not resolve, or that says 404 or 410, is gone (`Fail::Gone`: the
//!   candidate is dropped); one refused as not public is dropped too; any other failure (a 403 is common) keeps the
//!   candidate, marked as not checked.
//! - A picture is kept only when its first bytes are JPEG, PNG, WebP or GIF (`kind_of`: never SVG, never HTML), under
//!   the deck's state folder (`news/img`, by the SHA-256 of its bytes), and given by a route of the plugin's with that
//!   type, `nosniff`, and nothing of the origin's (`picture_answer`). The page shows only these copies. Pictures of
//!   issues older than `KEEP_DAYS` are deleted; the items stay (`prune`).
//!
//! The resolver and a door are parameters (`Pages`): a test gives its own resolver and the one address of its own
//! stand-in, on 127.0.0.1, that is let through; nothing else is.

use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sturnus_store::Book;

/// Seconds a fetch is given, all of it; redirects followed at most; what is read of a page and of a picture at most;
/// fetches at once at most.
pub const WAIT: Duration = Duration::from_secs(8);
pub const HOPS_MOST: usize = 5;
pub const PAGE_MOST: u64 = 1536 << 10;
pub const PICTURE_MOST: u64 = 3 << 20;
pub const AT_ONCE: usize = 4;
/// Days a picture is kept after its issue was made.
pub const KEEP_DAYS: f64 = 90.0;
/// The name the deck's fetches go by: nothing of the person.
pub const AGENT: &str = "Mozilla/5.0 (compatible; sturnus-news)";
/// Characters of what a page says of itself.
pub const TITLE_MOST: usize = 300;
pub const DESCRIPTION_MOST: usize = 600;
pub const SITE_MOST: usize = 80;
pub const DATE_MOST: usize = 40;

/// A page fetched: the address it came from and what it says of itself, or why not.
pub type Fetched = Result<(String, Facts), Fail>;

/// How a host is resolved: (the host, the port, how long it may take) to its addresses.
pub type Resolve = Arc<dyn Fn(&str, u16, Duration) -> std::io::Result<Vec<IpAddr>> + Send + Sync>;

/// How pages and pictures are fetched.
#[derive(Clone)]
pub struct Pages {
    pub resolve: Resolve,
    /// The one address that is let through though it is not public: a test's own stand-in (None on this machine).
    pub door: Option<SocketAddr>,
    pub wait: Duration,
}

impl Pages {
    /// This machine's: the system's resolver, no door.
    pub fn real() -> Pages {
        Pages {
            resolve: Arc::new(system_resolve),
            door: None,
            wait: WAIT,
        }
    }
}

/// The system's resolver, given WAIT: on a thread of its own, let go when it is late.
pub fn system_resolve(host: &str, port: u16, wait: Duration) -> std::io::Result<Vec<IpAddr>> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let at = format!("{host}:{port}");
    std::thread::Builder::new()
        .name("news-resolve".into())
        .spawn(move || {
            let _ = tx.send(
                at.to_socket_addrs()
                    .map(|a| a.map(|s| s.ip()).collect::<Vec<_>>()),
            );
        })?;
    match rx.recv_timeout(wait) {
        Ok(r) => r,
        Err(_) => Err(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            "no answer from the resolver in time",
        )),
    }
}

/// Whether IP is an address of the public internet: none of loopback, private (10/8, 172.16/12, 192.168/16),
/// link-local, the carrier-grade range 100.64/10, the unspecified, the broadcast, multicast, the ranges set aside for
/// documentation, benchmarks, protocols and later use; for IPv6 only global unicast (2000::/3) outside documentation
/// and Teredo, and an IPv4 address carried in IPv6 (mapped, 6to4, NAT64) judged as itself.
pub fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => public_v4(a),
        IpAddr::V6(a) => public_v6(a),
    }
}

fn public_v4(a: Ipv4Addr) -> bool {
    let o = a.octets();
    let not = o[0] == 0
        || o[0] == 10
        || o[0] == 127
        || (o[0] == 100 && (64..128).contains(&o[1]))
        || (o[0] == 169 && o[1] == 254)
        || (o[0] == 172 && (16..32).contains(&o[1]))
        || (o[0] == 192 && o[1] == 0 && o[2] == 0)
        || (o[0] == 192 && o[1] == 0 && o[2] == 2)
        || (o[0] == 192 && o[1] == 88 && o[2] == 99)
        || (o[0] == 192 && o[1] == 168)
        || (o[0] == 198 && (18..20).contains(&o[1]))
        || (o[0] == 198 && o[1] == 51 && o[2] == 100)
        || (o[0] == 203 && o[1] == 0 && o[2] == 113)
        || o[0] >= 224;
    !not
}

fn public_v6(a: Ipv6Addr) -> bool {
    let s = a.segments();
    if let Some(v4) = a.to_ipv4_mapped() {
        return public_v4(v4);
    }
    // (6to4: the IPv4 address in the next 32 bits; NAT64: in the last 32)
    if s[0] == 0x2002 {
        return public_v4(Ipv4Addr::new(
            (s[1] >> 8) as u8,
            s[1] as u8,
            (s[2] >> 8) as u8,
            s[2] as u8,
        ));
    }
    if s[0] == 0x64 && s[1] == 0xff9b && s[2..6] == [0, 0, 0, 0] {
        return public_v4(Ipv4Addr::new(
            (s[6] >> 8) as u8,
            s[6] as u8,
            (s[7] >> 8) as u8,
            s[7] as u8,
        ));
    }
    let global = (s[0] & 0xe000) == 0x2000;
    let documentation = s[0] == 0x2001 && s[1] == 0x0db8;
    let teredo = s[0] == 0x2001 && s[1] == 0;
    let benchmark = s[0] == 0x2001 && s[1] == 0x0002 && s[2] == 0;
    global && !documentation && !teredo && !benchmark
}

/// An address as the client reads it: whether by https, its host (lower case; an IPv6 address without brackets), its
/// port. None for anything else: another scheme, a name and password, a host of other characters, a port of none.
pub fn address(url: &str) -> Option<(bool, String, u16)> {
    let uri: ureq::http::Uri = url.parse().ok()?;
    let https = match uri.scheme_str()? {
        "https" if url.starts_with("https://") => true,
        "http" if url.starts_with("http://") => false,
        _ => return None,
    };
    let auth = uri.authority()?.as_str();
    if auth.contains('@') {
        return None;
    }
    let (host, after) = if let Some(inner) = auth.strip_prefix('[') {
        let (h, after) = inner.split_once(']')?;
        h.parse::<Ipv6Addr>().ok()?;
        (h.to_string(), after)
    } else {
        let (h, after) = auth.find(':').map_or((auth, ""), |i| auth.split_at(i));
        let name = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'.';
        if h.is_empty() || !h.bytes().all(name) {
            return None;
        }
        (h.to_ascii_lowercase(), after)
    };
    let port = match after.strip_prefix(':') {
        None if after.is_empty() => {
            if https {
                443
            } else {
                80
            }
        }
        Some(p) if (1..=5).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()) => {
            p.parse::<u16>().ok()?
        }
        _ => return None,
    };
    if uri.port_u16().is_some_and(|p| p != port) {
        return None;
    }
    Some((https, host, port))
}

/// Why a fetch did not come to a body.
#[derive(Clone, Debug, PartialEq)]
pub enum Fail {
    /// The page is not there: its host does not resolve, or it says 404 or 410.
    Gone(String),
    /// It is not fetched at all: no http(s) address, or not a public one (or a redirect to one).
    Refused(String),
    /// Anything else (a 403, no answer in time, too many redirects, …).
    Other(String),
}

impl Fail {
    pub fn why(&self) -> &str {
        match self {
            Fail::Gone(w) | Fail::Refused(w) | Fail::Other(w) => w,
        }
    }
}

/// The addresses a request is made to, as resolved and judged: the client connects to these and nothing else.
#[derive(Debug)]
struct Pinned(Vec<SocketAddr>);

impl ureq::unversioned::resolver::Resolver for Pinned {
    fn resolve(
        &self,
        _uri: &ureq::http::Uri,
        _config: &ureq::config::Config,
        _timeout: ureq::unversioned::transport::NextTimeout,
    ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
        let mut out = self.empty();
        for a in self.0.iter().take(16) {
            out.push(*a);
        }
        if out.is_empty() {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(out)
    }
}

/// PATH (from its `/` on) with its `.` and `..` gone through, as a browser does.
fn undotted(path: &str) -> String {
    if !path.contains("/.") {
        return path.to_string();
    }
    let mut out: Vec<&str> = vec![];
    for s in path.split('/').skip(1) {
        match s {
            "." => {}
            ".." => {
                out.pop();
            }
            s => out.push(s),
        }
    }
    let folder = path.ends_with("/.") || path.ends_with("/..");
    let end = if folder && !out.is_empty() { "/" } else { "" };
    format!("/{}{end}", out.join("/"))
}

/// The address LOCATION names, read from the page at BASE.
pub fn joined(base: &str, location: &str) -> Option<String> {
    let l = location.trim();
    if l.starts_with("http://") || l.starts_with("https://") {
        return Some(l.to_string());
    }
    let (scheme, rest) = base.split_once("://")?;
    let (host, at) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    if let Some(r) = l.strip_prefix("//") {
        return Some(format!("{scheme}://{r}"));
    }
    // (another scheme, `javascript:` or `data:` among them: a colon before any slash)
    let end = l.find(['/', '?', '#']).unwrap_or(l.len());
    if l.is_empty() || l[..end].contains(':') {
        return None;
    }
    let at = at.split('#').next().unwrap_or("");
    let path = match at.split('?').next().unwrap_or("") {
        "" => "/",
        p => p,
    };
    // (only what is asked for, or a place on the page: the page's own address else)
    if l.starts_with('?') {
        return Some(format!("{scheme}://{host}{path}{l}"));
    }
    if l.starts_with('#') {
        let asked = &at[at.find('?').unwrap_or(at.len())..];
        return Some(format!("{scheme}://{host}{path}{asked}{l}"));
    }
    let (to, more) = l.split_at(l.find(['?', '#']).unwrap_or(l.len()));
    let whole = if to.starts_with('/') {
        undotted(to)
    } else {
        undotted(&format!(
            "{}{to}",
            &path[..path.rfind('/').map_or(0, |i| i + 1)]
        ))
    };
    Some(format!("{scheme}://{host}{whole}{more}"))
}

impl Pages {
    /// The addresses of URL's host, each judged: None when any is not public (and not the door); the host's
    /// failure to resolve as gone.
    fn judged(&self, url: &str, left: Duration) -> Result<(bool, String, Vec<SocketAddr>), Fail> {
        let Some((https, host, port)) = address(url) else {
            return Err(Fail::Refused(
                "not an http or https address the deck reads".into(),
            ));
        };
        let ips: Vec<IpAddr> = match host.parse::<IpAddr>() {
            Ok(ip) => vec![ip],
            Err(_) => match (self.resolve)(&host, port, left) {
                Ok(ips) if !ips.is_empty() => ips,
                _ => return Err(Fail::Gone("its host does not resolve".into())),
            },
        };
        let all: Vec<SocketAddr> = ips.iter().map(|ip| SocketAddr::new(*ip, port)).collect();
        if all.iter().any(|a| !public(a.ip()) && Some(*a) != self.door) {
            return Err(Fail::Refused(
                "its host is no public address of the internet: not called".into(),
            ));
        }
        Ok((https, host, all))
    }

    /// The body at URL: asked with ACCEPT, MOST bytes read at most (more: TOO_MUCH says whether that is a failure, as
    /// for a picture, or is cut, as for a page), redirects followed and judged again. The address it came from, the
    /// status, the body.
    pub fn get(
        &self,
        url: &str,
        accept: &str,
        most: u64,
        too_much: bool,
    ) -> Result<(String, Vec<u8>), Fail> {
        let begun = Instant::now();
        let mut at = url.to_string();
        for _ in 0..=HOPS_MOST {
            let left = self.wait.saturating_sub(begun.elapsed());
            if left.is_zero() {
                return Err(Fail::Other(format!(
                    "no answer in {} seconds",
                    self.wait.as_secs()
                )));
            }
            let (https, _, pinned) = self.judged(&at, left)?;
            let config = ureq::Agent::config_builder()
                .http_status_as_error(false)
                .max_redirects(0)
                .proxy(None)
                .https_only(https)
                .timeout_global(Some(left))
                .user_agent(AGENT)
                .tls_config(
                    ureq::tls::TlsConfig::builder()
                        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                        .build(),
                )
                .build();
            let agent = ureq::Agent::with_parts(
                config,
                ureq::unversioned::transport::DefaultConnector::new(),
                Pinned(pinned),
            );
            let r = agent
                .get(&at)
                .header("Accept", accept)
                .call()
                .map_err(|e| {
                    Fail::Other(match e {
                        ureq::Error::Timeout(_) => {
                            format!("no answer in {} seconds", self.wait.as_secs())
                        }
                        ureq::Error::ConnectionFailed => "no connection".into(),
                        ureq::Error::Tls(_) | ureq::Error::Rustls(_) => "https failed".into(),
                        ureq::Error::Io(io) => format!("not fetched: {}", io.kind()),
                        _ => "not fetched".into(),
                    })
                })?;
            let status = r.status().as_u16();
            if (300..400).contains(&status) {
                let to = r
                    .headers()
                    .get("location")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|l| joined(&at, l));
                match to {
                    Some(t) => {
                        at = t;
                        continue;
                    }
                    None => {
                        return Err(Fail::Other(format!("answered {status} with nowhere to go")));
                    }
                }
            }
            match status {
                200..=299 => {}
                404 | 410 => return Err(Fail::Gone(format!("answered {status}"))),
                s => return Err(Fail::Other(format!("answered {s}"))),
            }
            let mut body = Vec::new();
            let read = r
                .into_body()
                .into_with_config()
                .limit(most + 1)
                .reader()
                .take(most + 1)
                .read_to_end(&mut body);
            if read.is_err() {
                return Err(Fail::Other("broken off".into()));
            }
            if body.len() as u64 > most {
                if too_much {
                    return Err(Fail::Other(format!("more than {} KB", most >> 10)));
                }
                body.truncate(most as usize);
            }
            return Ok((at, body));
        }
        Err(Fail::Other(format!(
            "sent elsewhere more than {HOPS_MOST} times"
        )))
    }

    /// The page at URL: the address it came from, and what it says of itself.
    pub fn page(&self, url: &str) -> Result<(String, Facts), Fail> {
        let (at, body) = self.get(
            url,
            "text/html,application/xhtml+xml;q=0.9,*/*;q=0.5",
            PAGE_MOST,
            false,
        )?;
        let facts = facts(&body, &at);
        Ok((at, facts))
    }

    /// The picture at URL: its kind (`kind_of`) and its bytes; refused when it is none of the four.
    pub fn picture(&self, url: &str) -> Result<(&'static str, Vec<u8>), Fail> {
        let (_, body) = self.get(
            url,
            "image/webp,image/png,image/jpeg,image/gif;q=0.9",
            PICTURE_MOST,
            true,
        )?;
        match kind_of(&body) {
            Some(k) => Ok((k, body)),
            None => Err(Fail::Refused(
                "not a picture of JPEG, PNG, WebP or GIF".into(),
            )),
        }
    }

    /// Each page of URLS fetched, `AT_ONCE` at a time; STEP told each time one is done (how many are). In their
    /// order.
    pub fn pages(
        &self,
        urls: &[String],
        stop: &dyn Fn() -> bool,
        step: &(dyn Fn(usize) + Sync),
    ) -> Vec<Fetched> {
        at_once(urls.len(), stop, step, &|i| self.page(&urls[i]))
            .into_iter()
            .map(|r| r.unwrap_or_else(|| Err(Fail::Other("stopped".into()))))
            .collect()
    }
}

/// F done for each of 0..COUNT, `AT_ONCE` at a time, each on a thread of its own; STEP told each time one is done
/// (how many are); none begun once STOP says so (those under way finish). What each gave, in their order (None: not
/// begun).
pub fn at_once<R: Send>(
    count: usize,
    stop: &dyn Fn() -> bool,
    step: &(dyn Fn(usize) + Sync),
    f: &(dyn Fn(usize) -> R + Sync),
) -> Vec<Option<R>> {
    use std::sync::atomic::{AtomicBool, Ordering};
    let next = Mutex::new(0usize);
    let done = Mutex::new(0usize);
    let out: Mutex<Vec<Option<R>>> = Mutex::new((0..count).map(|_| None).collect());
    let stopped = AtomicBool::new(stop());
    std::thread::scope(|sc| {
        for _ in 0..AT_ONCE.min(count) {
            sc.spawn(|| {
                loop {
                    if stopped.load(Ordering::SeqCst) {
                        return;
                    }
                    let i = {
                        let mut n = next.lock().unwrap_or_else(|e| e.into_inner());
                        let i = *n;
                        *n += 1;
                        i
                    };
                    if i >= count {
                        return;
                    }
                    let got = f(i);
                    out.lock().unwrap_or_else(|e| e.into_inner())[i] = Some(got);
                    // (told under the lock: what is told only goes up)
                    let mut d = done.lock().unwrap_or_else(|e| e.into_inner());
                    *d += 1;
                    step(*d);
                }
            });
        }
        // (a stop asked for meanwhile: what is under way finishes, nothing more begins)
        while *done.lock().unwrap_or_else(|e| e.into_inner()) < count
            && !stopped.load(Ordering::SeqCst)
        {
            if stop() {
                stopped.store(true, Ordering::SeqCst);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    out.into_inner().unwrap_or_else(|e| e.into_inner())
}

// ---------- what a page says of itself ----------

/// What a page says of itself: each a text of one line, bounded; its picture a whole http(s) address.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub title: String,
    pub description: String,
    pub image: String,
    pub site: String,
    pub date: String,
}

/// T with HTML's character references read, each once: XML's five, the named ones texts are full of, numbered ones. Any
/// other stays as it is written.
pub(crate) fn decoded(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let mut rest = t;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        // (looked for in the few characters a name has: a text of `&` alone is not gone over again and again)
        let end = after.bytes().take(11).position(|b| b == b';');
        let got = end.and_then(|j| {
            let name = &after[..j];
            let c = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" | "#39" => Some('\''),
                "nbsp" => Some(' '),
                "mdash" => Some('\u{2014}'),
                "ndash" => Some('\u{2013}'),
                "hellip" => Some('\u{2026}'),
                "lsquo" => Some('\u{2018}'),
                "rsquo" => Some('\u{2019}'),
                "ldquo" => Some('\u{201C}'),
                "rdquo" => Some('\u{201D}'),
                "middot" => Some('\u{B7}'),
                "bull" => Some('\u{2022}'),
                "copy" => Some('\u{A9}'),
                "reg" => Some('\u{AE}'),
                "trade" => Some('\u{2122}'),
                _ => {
                    let n = if let Some(h) =
                        name.strip_prefix("#x").or_else(|| name.strip_prefix("#X"))
                    {
                        u32::from_str_radix(h, 16).ok()
                    } else {
                        name.strip_prefix('#').and_then(|d| d.parse::<u32>().ok())
                    };
                    n.and_then(char::from_u32)
                }
            };
            c.map(|c| (c, j))
        });
        match got {
            Some((c, j)) => {
                out.push(c);
                rest = &after[j + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// T with HTML's character references read (`decoded`), as one line of at most MOST characters without control
/// characters or characters that show nothing.
pub fn text_of(t: &str, most: usize) -> String {
    let t: String = sturnus_base::py::squash(&decoded(t))
        .chars()
        .filter(|c| !c.is_control() && !sturnus_base::text::unseen(*c))
        .collect();
    sturnus_base::py_slice(&t, 0, most).to_string()
}

/// The attributes of the tag that begins at T (after its name), lower-cased names: (name, value).
pub(crate) fn attributes(t: &str) -> Vec<(String, String)> {
    let b = t.as_bytes();
    let mut i = 0;
    let mut out = vec![];
    while i < b.len() && b[i] != b'>' {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            i += 1;
        }
        let s = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && !matches!(b[i], b'=' | b'>' | b'/') {
            i += 1;
        }
        let name = t[s..i].to_ascii_lowercase();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let q = b[i];
                let s = i + 1;
                i = s;
                while i < b.len() && b[i] != q {
                    i += 1;
                }
                value = t[s..i.min(b.len())].to_string();
                i += 1;
            } else {
                let s = i;
                while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' {
                    i += 1;
                }
                value = t[s..i].to_string();
            }
        }
        if name.is_empty() {
            if s == i {
                i += 1;
            }
            continue;
        }
        out.push((name, value));
    }
    out
}

/// What the page BODY (read from AT) says of itself: the `og:` facts first, the plain ones where they are missing.
pub fn facts(body: &[u8], at: &str) -> Facts {
    let html = String::from_utf8_lossy(body);
    let lower = html.to_ascii_lowercase();
    // (what a page says of itself is in its head: read up to its end, or the body's beginning)
    let end = lower
        .find("</head")
        .or_else(|| lower.find("<body"))
        .unwrap_or(lower.len());
    let (html, lower) = (&html[..end], &lower[..end]);
    let mut metas: Vec<(String, String)> = vec![];
    let mut from = 0;
    while let Some(i) = lower[from..].find("<meta") {
        let s = from + i + 5;
        let close = lower[s..].find('>').map_or(lower.len(), |j| s + j);
        let a = attributes(&html[s..close]);
        let key = a
            .iter()
            .find(|(k, _)| k == "property" || k == "name" || k == "itemprop")
            .map(|(_, v)| v.trim().to_ascii_lowercase());
        let content = a
            .iter()
            .find(|(k, _)| k == "content")
            .map(|(_, v)| v.clone());
        if let (Some(k), Some(c)) = (key, content) {
            metas.push((k, c));
        }
        from = close;
        if metas.len() > 400 {
            break;
        }
    }
    let first = |keys: &[&str]| -> String {
        keys.iter()
            .find_map(|k| metas.iter().find(|(m, c)| m == k && !c.trim().is_empty()))
            .map(|(_, c)| c.clone())
            .unwrap_or_default()
    };
    let title_tag = lower
        .find("<title")
        .and_then(|i| {
            let open = i + lower[i..].find('>')? + 1;
            let close = open + lower[open..].find("</title")?;
            Some(html[open..close].to_string())
        })
        .unwrap_or_default();
    let mut title = text_of(&first(&["og:title", "twitter:title"]), TITLE_MOST);
    if title.is_empty() {
        title = text_of(&title_tag, TITLE_MOST);
    }
    let image = first(&[
        "og:image",
        "og:image:url",
        "og:image:secure_url",
        "twitter:image",
    ]);
    let image = joined(at, &text_of(&image, sturnus_publish::LINK_MOST))
        .and_then(|u| sturnus_publish::a_link(&u))
        .unwrap_or_default();
    Facts {
        title,
        description: text_of(
            &first(&["og:description", "description", "twitter:description"]),
            DESCRIPTION_MOST,
        ),
        image,
        site: text_of(&first(&["og:site_name", "application-name"]), SITE_MOST),
        date: text_of(
            &first(&[
                "article:published_time",
                "og:article:published_time",
                "datepublished",
                "pubdate",
                "date",
                "article:modified_time",
            ]),
            DATE_MOST,
        ),
    }
}

// ---------- pictures ----------

/// The kind of a picture by its first bytes: `jpg`, `png`, `gif`, `webp`; None for anything else (SVG, HTML, …).
pub fn kind_of(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if b.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("png")
    } else if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        Some("gif")
    } else if b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

/// The type a picture of KIND is given as.
pub fn content_type(kind: &str) -> &'static str {
    match kind {
        "jpg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    }
}

/// Where the pictures are kept, under the deck's state folder STATE.
pub fn img_dir(state: &Path) -> PathBuf {
    state.join("img")
}

/// Whether NAME may be a kept picture's name: 32 hex digits and its kind's ending.
pub fn a_picture_name(name: &str) -> bool {
    let Some((h, ext)) = name.split_once('.') else {
        return false;
    };
    h.len() == 32
        && h.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && ["jpg", "png", "gif", "webp"].contains(&ext)
}

/// BYTES of the kind KIND kept in DIR, by the first 32 hex digits of their SHA-256: its name.
pub fn keep(dir: &Path, kind: &str, bytes: &[u8]) -> std::io::Result<String> {
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let name = format!("{}.{kind}", &super::search::sha256_hex(bytes)[..32]);
    let to = dir.join(&name);
    if std::fs::symlink_metadata(&to).is_ok_and(|m| m.is_file()) {
        return Ok(name);
    }
    // (a name of its own for each writing: two runs may keep the same picture at once)
    let part = dir.join(format!(
        ".{name}.{}.part",
        sturnus_publish::fill::frame_word()
    ));
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&part)?;
    let wrote = f
        .write_all(bytes)
        .and_then(|_| f.sync_all())
        .and_then(|_| std::fs::rename(&part, &to));
    if wrote.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    wrote.map(|_| name)
}

/// The picture NAME of DIR, as it is given: a plain file of its own (no link followed), of at most `PICTURE_MOST`
/// bytes, of the kind its name says by its first bytes. Its type and bytes.
pub fn kept(dir: &Path, name: &str) -> Option<(&'static str, Vec<u8>)> {
    use std::os::unix::fs::OpenOptionsExt;
    if !a_picture_name(name) {
        return None;
    }
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(dir.join(name))
        .ok()?;
    let m = f.metadata().ok()?;
    if !m.is_file() || m.len() > PICTURE_MOST {
        return None;
    }
    let mut b = Vec::new();
    f.take(PICTURE_MOST + 1).read_to_end(&mut b).ok()?;
    let ext = name.rsplit('.').next()?;
    (kind_of(&b) == Some(ext) && b.len() as u64 <= PICTURE_MOST).then(|| (content_type(ext), b))
}

/// The answer that carries the picture NAME of DIR: its type, told not to guess another (`nosniff`), run in nothing,
/// kept by the browser (its name is its bytes'), and no header the site it came from sent. 404 for anything else.
pub fn picture_answer(dir: &Path, name: &str) -> sturnus_deck::web::Answer {
    let Some((kind, body)) = kept(dir, name) else {
        return sturnus_deck::web::Answer::empty(404);
    };
    let head = |k: &str, v: &str| (k.to_string(), v.to_string());
    sturnus_deck::web::Answer {
        status: 200,
        headers: vec![
            head("Content-Type", kind),
            head("Content-Length", &body.len().to_string()),
            head("Cache-Control", "private, max-age=31536000, immutable"),
            head("X-Content-Type-Options", "nosniff"),
            head("Content-Security-Policy", "default-src 'none'; sandbox"),
            head("Cross-Origin-Resource-Policy", "same-origin"),
        ],
        body,
        takeover: None,
    }
}

/// How long a picture no item names is left alone, by the file's own time: an issue being made keeps its pictures
/// some seconds before its items name them, and one being written is a `.part` until it is whole.
pub const SPARE: std::time::Duration = std::time::Duration::from_secs(3600);

/// How long an address an issue carried is remembered (so that it is not carried again), and a slot of the clock.
const SEEN_DAYS: f64 = 180.0;
const SLOT_DAYS: f64 = 40.0;

/// Pictures of issues made more than `KEEP_DAYS` before NOW let go: the items no longer name them, and every file of
/// DIR no item names is deleted, but for one younger than `SPARE`. With them, what the record no longer needs: the
/// addresses seen and the sendings of more than `SEEN_DAYS` ago, and the clock's slots of more than `SLOT_DAYS`
/// ago. How many files went.
pub fn prune(book: &Book, dir: &Path, now: f64) -> anyhow::Result<usize> {
    let before = now - KEEP_DAYS * 86400.0;
    let named: std::collections::HashSet<String> = book.tx(|c| {
        c.execute(
            "UPDATE nw_items SET image = '' WHERE image != '' AND issue IN (SELECT id FROM nw_issues WHERE begun < ?)",
            [before],
        )?;
        c.execute("DELETE FROM nw_seen WHERE at < ?", [now - SEEN_DAYS * 86400.0])?;
        // (what was sent, as long as the addresses seen)
        c.execute("DELETE FROM nw_sent WHERE begun < ?", [now - SEEN_DAYS * 86400.0])?;
        c.execute("DELETE FROM nw_slots WHERE at < ?", [now - SLOT_DAYS * 86400.0])?;
        let mut st = c.prepare("SELECT DISTINCT image FROM nw_items WHERE image != ''")?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    })?;
    let mut gone = 0;
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let ours = a_picture_name(&n) || (n.starts_with('.') && n.ends_with(".part"));
        // (by the file's own time and the machine's: a file whose time cannot be read is left alone)
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age >= SPARE);
        if ours
            && old
            && !named.contains(&n)
            && e.file_type().is_ok_and(|t| t.is_file())
            && std::fs::remove_file(e.path()).is_ok()
        {
            gone += 1;
        }
    }
    Ok(gone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_joined_to_the_page_it_was_on() {
        let b = "https://news.example/a/b/page.html?x=1";
        assert_eq!(
            joined(b, "/img/1.jpg").as_deref(),
            Some("https://news.example/img/1.jpg")
        );
        assert_eq!(
            joined(b, "i.jpg").as_deref(),
            Some("https://news.example/a/b/i.jpg")
        );
        assert_eq!(
            joined(b, "//cdn.example/i.jpg").as_deref(),
            Some("https://cdn.example/i.jpg")
        );
        assert_eq!(
            joined(b, "http://other.example/").as_deref(),
            Some("http://other.example/")
        );
        let deep = "https://a.example/one/two/index.xml?x=1";
        for (l, whole) in [
            ("../a?b=/../c", "https://a.example/one/a?b=/../c"),
            ("./a/./b", "https://a.example/one/two/a/b"),
            ("../../../..", "https://a.example/"),
            ("..", "https://a.example/one/"),
            ("/x/../y", "https://a.example/y"),
            ("?p=1:2", "https://a.example/one/two/index.xml?p=1:2"),
            ("#top", "https://a.example/one/two/index.xml?x=1#top"),
        ] {
            assert_eq!(joined(deep, l).as_deref(), Some(whole), "{l}");
        }
        assert_eq!(joined(b, "javascript:alert(1)"), None);
        assert_eq!(joined(b, "data:image/png;base64,AAAA"), None);
    }

    #[test]
    fn character_references_are_read_and_the_text_is_one_bounded_line() {
        assert_eq!(
            text_of("A &amp; B &lt;i&gt; &#x4E2D;&#25991; &nope; &", 100),
            "A & B <i> 中文 &nope; &"
        );
        assert_eq!(text_of("a\n\tb\u{200B}c", 100), "a bc");
        assert_eq!(text_of(&"x".repeat(50), 10).chars().count(), 10);
    }
}
