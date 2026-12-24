//! `amail app check NAME`: a running app tried against the contract of tools for agents (`docs/apps-for-agents.md`,
//! "The contract"), a line for each thing tried. The deck does it, since it has the app's key: the command leaves a
//! question of the kind `app-check` in the mail home and waits for the answer, as `tools` and `call` do.
//!
//! Before anything is sent, what holds a call holds the check: the session's name is one mail takes, the app exists,
//! anything may go to it (`may_send`), one of its call slots is taken for as long as the check runs, and it counts as
//! one of the session's calls a minute. Then one request after another, each given `ONE_WAIT`, all within
//! `ALL_WAIT` (what was not reached by then is said as not tried); every one goes where `agent::where_to` says, or to
//! the same app's page, with the client of `agent` (no redirect, no proxy, https off this machine). No tool is
//! called, and nothing of the check is kept among the calls.
//!
//! Of what the app answered, only statuses, error codes and the names of its tools are said (a name that is not a
//! tool's name cut and quoted): no body, no header's value, and never the key, which is also taken out of whatever is
//! read back. The sentences are the deck's own, in English: they reach a session through `amail`.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use sturnus_mail::answered::Asked;

use super::agent::{self, Fail, Got, cut};
use super::store;
use super::{A_MINUTE, AT_ONCE, Apps, keys, tools};

/// Seconds the command waits for the deck's answer once it was taken.
pub const CHECK_WAIT: f64 = 40.0;
/// Each request of the check is given this long, and the whole of it this long.
pub const ONE_WAIT: Duration = Duration::from_secs(5);
pub const ALL_WAIT: Duration = Duration::from_secs(30);
/// How long a port is given to take a connection on another address of this machine, and on how many at most.
pub const LISTEN_WAIT: Duration = Duration::from_millis(300);
pub const ADDRESSES_MOST: usize = 8;
/// The most a body may be under the contract (bytes): the check sends one byte more.
pub const BODY_MOST: usize = 1 << 20;
/// Tools of one list looked at.
pub const TOOLS_LOOKED_AT: usize = super::TOOLS_MOST;
/// Bytes read of an answer that is a refusal (its error code is all that is wanted of it).
const REFUSAL_READ: usize = 64 << 10;
/// What the check asks for that no app has.
const NO_SUCH_METHOD: &str = "sturnus/no-such-method";
/// The origin of a page in a browser, as the check sends it (a name of a domain kept for examples: never looked up).
const A_BROWSER_S: &str = "https://example.invalid";

/// The answer to the command when it is refused (2) or nothing answers (3), with the sentence why.
fn refused(code: i32, msg: impl Into<String>) -> Value {
    json!({"code": code, "msg": msg.into()})
}

/// One of the app's call slots, held for as long as the check runs.
struct Slot<'a> {
    apps: &'a Apps,
    id: String,
}

impl<'a> Slot<'a> {
    /// A slot of the app ID, when one of its `AT_ONCE` is free.
    fn taken(apps: &'a Apps, id: &str) -> Option<Slot<'a>> {
        let free = apps.with(id, |l| {
            let free = l.calls < AT_ONCE;
            if free {
                l.calls += 1;
            }
            free
        });
        free.then(|| Slot {
            apps,
            id: id.to_string(),
        })
    }
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        self.apps
            .with(&self.id, |l| l.calls = l.calls.saturating_sub(1));
    }
}

/// What a request that had no answer means, in the check's own words (nothing of what the app said).
fn unanswered(f: &Fail) -> String {
    match f {
        Fail::NotSent(n) => n.en.clone(),
        Fail::NoAnswer(_) => "nothing answered".into(),
        Fail::NoHost => "its host is not known by its name".into(),
        Fail::Late => format!("no answer within {} seconds", ONE_WAIT.as_secs()),
        Fail::Large => "an answer over 1 MB".into(),
        Fail::Tls(_) => "https did not hold (its certificate, or the handshake)".into(),
        _ => "no answer".into(),
    }
}

/// Whether the request had no answer at all (as against an answer of whatever kind).
fn none_came(f: &Fail) -> bool {
    matches!(
        f,
        Fail::NotSent(_) | Fail::NoAnswer(_) | Fail::NoHost | Fail::Late | Fail::Tls(_)
    )
}

/// The JSON-RPC error code of an answer, where it has one.
fn error_code(g: &Got) -> Option<i64> {
    serde_json::from_slice::<Value>(&g.body)
        .ok()?
        .get("error")?
        .get("code")?
        .as_i64()
}

/// A status as a line says it, with the error code where the answer has one.
fn answered_as(g: &Got) -> String {
    match error_code(g) {
        Some(c) => format!("answered {} (error {c})", g.status),
        None => format!("answered {}", g.status),
    }
}

/// Whether the answer G is of the Content-Type KIND.
fn of_kind(g: &Got, kind: &str) -> bool {
    g.head("content-type")
        .is_some_and(|k| k.trim_start().to_ascii_lowercase().starts_with(kind))
}

/// The result of the response G to the request ID, or what it is instead, in the check's words (read with the KEY
/// taken out of every string, as the deck reads an answer).
fn result_of(g: &Got, id: u64, key: &str) -> Result<Map<String, Value>, String> {
    if of_kind(g, "text/event-stream") {
        return Err(format!(
            "answered {} with an event stream; an app answers with one JSON object",
            g.status
        ));
    }
    if g.status != 200 {
        return Err(answered_as(g));
    }
    let v: Value = agent::parsed(&g.body, key)
        .ok_or_else(|| "the answer is no JSON-RPC response to it".to_string())?;
    if v.get("id") != Some(&json!(id)) || v.get("jsonrpc") != Some(&json!("2.0")) {
        return Err("the answer is no JSON-RPC response to it".into());
    }
    if let Some(c) = v.pointer("/error/code").and_then(Value::as_i64) {
        return Err(format!("answered the error {c}"));
    }
    let r = v
        .get("result")
        .and_then(Value::as_object)
        .ok_or_else(|| "the answer has no result".to_string())?;
    if r.get("resultType") != Some(&json!("complete")) {
        return Err(
            "its result does not say resultType \"complete\", as the revision has it".into(),
        );
    }
    Ok(r.clone())
}

/// A tool's name as a line says it: the name, when it is a tool's name (“status”); else how the tool is called, cut
/// and quoted (`called "a b…"`), or that it has none.
fn name_shown(v: Option<&Value>) -> (Option<String>, String) {
    match v.and_then(Value::as_str) {
        Some(n) if tools::a_tool_name(n) => (Some(n.to_string()), format!("“{n}”")),
        Some(n) => (
            None,
            format!(
                "called {}",
                serde_json::to_string(&cut(n, 40)).unwrap_or_default()
            ),
        ),
        None => (None, "with no name".into()),
    }
}

/// Whether a tool's annotations say its kind: `readOnlyHint` true, or `readOnlyHint` false with `destructiveHint`
/// true or false.
fn says_its_kind(annotations: Option<&Value>) -> bool {
    let hint = |k: &str| annotations.and_then(|a| a.get(k)).and_then(Value::as_bool);
    matches!(
        (hint("readOnlyHint"), hint("destructiveHint")),
        (Some(true), _) | (Some(false), Some(_))
    )
}

/// The addresses of this machine other than its loopback, of its interfaces that are up: IPv4 first, each once, at
/// most `ADDRESSES_MOST`. (IPv6 addresses of the link are left out: they need their interface, and a program that
/// listens on every address answers on the others too.)
pub fn other_addresses() -> Vec<IpAddr> {
    let mut out: Vec<IpAddr> = Vec::new();
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs fills LIST with a list of the system's, given back below with freeifaddrs.
    if unsafe { libc::getifaddrs(&mut list) } != 0 {
        return out;
    }
    let mut p = list;
    while !p.is_null() {
        // SAFETY: P is a node of the list getifaddrs gave, not yet given back.
        let one = unsafe { &*p };
        p = one.ifa_next;
        if one.ifa_addr.is_null() || one.ifa_flags & (libc::IFF_UP as libc::c_uint) == 0 {
            continue;
        }
        // SAFETY: ifa_addr points at a socket address of the family it begins with.
        let ip = match i32::from(unsafe { (*one.ifa_addr).sa_family }) {
            libc::AF_INET => {
                // SAFETY: of the family AF_INET, it is a sockaddr_in.
                let a = unsafe { &*(one.ifa_addr as *const libc::sockaddr_in) };
                IpAddr::V4(Ipv4Addr::from(u32::from_be(a.sin_addr.s_addr)))
            }
            libc::AF_INET6 => {
                // SAFETY: of the family AF_INET6, it is a sockaddr_in6.
                let a = unsafe { &*(one.ifa_addr as *const libc::sockaddr_in6) };
                IpAddr::V6(Ipv6Addr::from(a.sin6_addr.s6_addr))
            }
            _ => continue,
        };
        let link = matches!(ip, IpAddr::V6(v6) if (v6.segments()[0] & 0xffc0) == 0xfe80);
        if ip.is_loopback() || ip.is_unspecified() || link || in_a_tailnet(&ip) || out.contains(&ip)
        {
            continue;
        }
        out.push(ip);
    }
    // SAFETY: the list getifaddrs gave, given back once.
    unsafe { libc::freeifaddrs(list) };
    out.sort_by_key(IpAddr::is_ipv6);
    out.truncate(ADDRESSES_MOST);
    out
}

/// The lines of a check, and their counts.
#[derive(Default)]
struct Said {
    lines: Vec<Value>,
    counts: [usize; 3],
}

impl Said {
    fn line(&mut self, is: usize, what: &str, said: String) {
        self.counts[is] += 1;
        let is = ["ok", "failed", "note"][is];
        self.lines
            .push(json!({"what": what, "is": is, "said": said}));
    }
    fn ok(&mut self, what: &str, said: String) {
        self.line(0, what, said);
    }
    fn failed(&mut self, what: &str, said: String) {
        self.line(1, what, said);
    }
    fn note(&mut self, what: &str, said: String) {
        self.line(2, what, said);
    }
}

/// One check under way: where its requests go, the key, the time it has, and what it found.
struct Run<'a> {
    apps: &'a Apps,
    key: String,
    until: Instant,
    said: Said,
    id: u64,
}

impl Run<'_> {
    /// The time the next request has: `ONE_WAIT`, or what is left of `ALL_WAIT`; none once that is spent (WHAT is
    /// then said as not tried).
    fn time_for(&mut self, what: &str) -> Option<Duration> {
        let left = self.until.saturating_duration_since(Instant::now());
        // (switched off, the plugin has answered the command already: what is found from then on is said to nobody)
        if left < Duration::from_millis(50) || self.apps.is_off() {
            self.said.note(
                what,
                format!(
                    "{what}: not tried: the check's {} seconds ran out",
                    ALL_WAIT.as_secs()
                ),
            );
            return None;
        }
        Some(left.min(ONE_WAIT))
    }

    /// A right request of METHOD: its body (with a new id) and the headers the transport asks for, with the key.
    fn right(&mut self, method: &str, key: bool) -> (Vec<u8>, Vec<(String, String)>) {
        self.id += 1;
        let body = agent::body(self.id, method, &Map::new())
            .to_string()
            .into_bytes();
        let mut h: Vec<(String, String)> = [
            ("Content-Type", "application/json"),
            ("Accept", "application/json, text/event-stream"),
            ("MCP-Protocol-Version", agent::PROTOCOL),
            ("Mcp-Method", method),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        if key {
            h.push(("Authorization".into(), format!("Bearer {}", self.key)));
        }
        (body, h)
    }

    /// The header K of a request set to V, in place of what it was.
    fn set(h: &mut Vec<(String, String)>, k: &str, v: &str) {
        h.retain(|(n, _)| !n.eq_ignore_ascii_case(k));
        h.push((k.to_string(), v.to_string()));
    }

    /// One request, sent if there is time for it (WHAT is said as not tried where there is not).
    #[allow(clippy::too_many_arguments)]
    fn send(
        &mut self,
        what: &str,
        url: &str,
        method: &str,
        heads: &[(String, String)],
        body: &[u8],
        most: usize,
    ) -> Option<Result<Got, Fail>> {
        let wait = self.time_for(what)?;
        Some(agent::sent(url, method, heads, body, &self.key, most, wait))
    }

    /// A request the contract has the app refuse with WANT: said ok when it does, else failed.
    fn refusal(&mut self, what: &str, r: Result<Got, Fail>, want: u16) {
        match r {
            Ok(g) if g.status == want => self.said.ok(what, format!("{what}: refused ({want})")),
            Ok(g) => self.said.failed(
                what,
                format!("{what}: {}; an app refuses it with {want}", answered_as(&g)),
            ),
            Err(f) => self
                .said
                .failed(what, format!("{what}: {}", unanswered(&f))),
        }
    }
}

impl Apps {
    /// `amail app check NAME`: the rules a call is held to, then the app tried against the contract, a line for each
    /// thing tried. Code 0 nothing failed, 1 something did, 2 refused, 3 the app's tools did not answer.
    pub fn check(&self, q: &Asked) -> Value {
        let name = q.body.get("app").and_then(Value::as_str).unwrap_or("");
        let Some(app) = store::named(&self.book, name).ok().flatten() else {
            return refused(
                2,
                format!(
                    "there is no app called “{}” (amail app list)",
                    cut(name, 60)
                ),
            );
        };
        let Some(from) = super::routes::a_session(&q.from).filter(|f| !f.is_empty()) else {
            return refused(
                2,
                format!(
                    "who asks did not give a session's name ({})",
                    sturnus_deck::matters::asker::name_rule().1
                ),
            );
        };
        // ---------- the limits, as a call's (the check counts as one) ----------
        let now = self.now();
        let over = {
            let mut m = self.asking.minute.lock().unwrap_or_else(|e| e.into_inner());
            if m.len() > 1000 {
                m.retain(|_, t| t.back().is_some_and(|t| now - *t < 60.0));
            }
            let mine = m.entry(from).or_default();
            while mine.front().is_some_and(|t| now - *t >= 60.0) {
                mine.pop_front();
            }
            let over = mine.len() >= A_MINUTE;
            if !over {
                mine.push_back(now);
            }
            over
        };
        if over {
            return refused(
                2,
                format!("a session makes {A_MINUTE} calls a minute at most: try again in a while"),
            );
        }
        let Some(_slot) = Slot::taken(self, &app.id) else {
            return refused(
                2,
                format!(
                    "the app “{}” is busy: {AT_ONCE} calls of it are under way; try again in a while",
                    app.name
                ),
            );
        };
        // ---------- where it may go ----------
        if let Err(n) = self.may_send(&app) {
            return refused(2, n.en);
        }
        let host = self.with(&app.id, |l| l.host);
        // (an app whose tools' path nobody said is tried at /mcp, as the deck does; one with none, at its page alone)
        let mut tried = app.clone();
        let unknown = app.agent == "?";
        if unknown || app.agent.is_empty() {
            tried.agent = "/mcp".into();
        }
        let tools_url = match agent::where_to(&tried, host) {
            Ok(u) => u,
            Err(n) => return refused(2, n.en),
        };
        let page_url = if app.runs() {
            let at = if host == "localhost" {
                "[::1]"
            } else {
                "127.0.0.1"
            };
            format!("http://{at}:{}{}", app.port, app.path)
        } else {
            app.url.clone()
        };
        let has_tools = !app.agent.is_empty();
        let key = if has_tools {
            match keys::get(&app.id) {
                Some(k) => k,
                None => return refused(2, tools::no_key(&app).en),
            }
        } else {
            String::new()
        };
        let mut run = Run {
            apps: self,
            key,
            until: Instant::now() + ALL_WAIT,
            said: Said::default(),
            id: 0,
        };
        // ---------- the page ----------
        let page_heads = vec![("Accept".to_string(), "text/html, */*".to_string())];
        let page_none = match run.send("the page", &page_url, "GET", &page_heads, b"", 0) {
            Some(Ok(g)) if g.status < 500 => {
                run.said
                    .ok("the page", format!("the page answers ({})", g.status));
                false
            }
            Some(Ok(g)) => {
                run.said
                    .failed("the page", format!("the page: answered {}", g.status));
                false
            }
            Some(Err(f)) => {
                run.said
                    .failed("the page", format!("the page: {}", unanswered(&f)));
                none_came(&f)
            }
            None => false,
        };
        if has_tools {
            if unknown {
                run.said.note(
                    "the tools' path",
                    "nobody said its tools' path: they were tried at /mcp".into(),
                );
            }
            if let Some(down) = run.tools(&tools_url) {
                return refused(
                    3,
                    format!(
                        "the app “{}” does not answer at its tools' address: {down}",
                        app.name
                    ),
                );
            }
        } else {
            if page_none {
                return refused(3, format!("the app “{}” does not answer", app.name));
            }
            run.said.note(
                "tools",
                "it offers no tools to agents: it has no address for them".into(),
            );
        }
        // ---------- where it listens ----------
        if app.runs() && app.port > 0 && run.time_for("where it listens").is_some() {
            listens(&mut run.said, app.port, &other_addresses());
        }
        let Run { said, .. } = run;
        let [ok, failed, notes] = said.counts;
        json!({"code": if failed > 0 { 1 } else { 0 }, "app": app.name, "lines": said.lines,
               "ok": ok, "failed": failed, "notes": notes})
    }
}

impl Run<'_> {
    /// The tools' address at URL tried, one request after another. Why not, when nothing answered the first.
    fn tools(&mut self, url: &str) -> Option<String> {
        // ---------- refused before the body is read ----------
        let what = "no key";
        let (body, mut h) = self.right("tools/list", false);
        let bearer = |g: &Got| {
            g.head("www-authenticate")
                .is_some_and(|v| v.trim_start().to_ascii_lowercase().starts_with("bearer"))
        };
        match self.send(what, url, "POST", &h, &body, REFUSAL_READ) {
            // (nothing answers at the tools' address at all: the app is down, and the rest would say the same)
            Some(Err(f)) if none_came(&f) => return Some(unanswered(&f)),
            Some(Ok(g)) if g.status == 401 && !bearer(&g) => self.said.failed(
                what,
                format!("{what}: refused (401), without the header WWW-Authenticate: Bearer"),
            ),
            Some(r) => self.refusal(what, r, 401),
            None => {}
        }
        let wrong = loop {
            match keys::made() {
                Ok(k) if k != self.key => break k,
                Ok(_) => continue,
                Err(_) => break String::new(),
            }
        };
        let what = "a wrong key";
        if !wrong.is_empty() {
            Self::set(&mut h, "Authorization", &format!("Bearer {wrong}"));
            if let Some(r) = self.send(what, url, "POST", &h, &body, REFUSAL_READ) {
                self.refusal(what, r, 401);
            }
        } else {
            self.said
                .note(what, format!("{what}: not tried: no key could be made"));
        }
        let what = "a browser's Origin";
        let (body, mut h) = self.right("tools/list", true);
        Self::set(&mut h, "Origin", A_BROWSER_S);
        if let Some(r) = self.send(what, url, "POST", &h, &body, REFUSAL_READ) {
            self.refusal(what, r, 403);
        }
        let what = "GET";
        let (_, h) = self.right("tools/list", true);
        if let Some(r) = self.send(what, url, "GET", &h, b"", REFUSAL_READ) {
            let allow = |g: &Got| {
                g.head("allow")
                    .is_some_and(|a| a.split(',').any(|m| m.trim().eq_ignore_ascii_case("POST")))
            };
            match r {
                Ok(g) if g.status == 405 && !allow(&g) => self.said.note(
                    what,
                    format!("{what}: refused (405), without the header Allow: POST"),
                ),
                r => self.refusal(what, r, 405),
            }
        }
        let what = "not JSON (text/plain)";
        let (body, mut h) = self.right("tools/list", true);
        Self::set(&mut h, "Content-Type", "text/plain");
        if let Some(r) = self.send(what, url, "POST", &h, &body, REFUSAL_READ) {
            self.refusal(what, r, 415);
        }
        let what = "a body over 1 MB";
        let (mut body, mut h) = self.right("tools/list", true);
        // (the right request, with spaces after it, which JSON allows; sent only once the app says it takes it, so
        // that one which refuses it at once is heard rather than cut off while the body goes)
        body.resize(BODY_MOST + 1, b' ');
        Self::set(&mut h, "Expect", "100-continue");
        match self.send(what, url, "POST", &h, &body, REFUSAL_READ) {
            Some(Err(Fail::NoAnswer(_))) => self.said.note(
                what,
                format!(
                    "{what}: could not be tried: the app closed the connection while the body was sent"
                ),
            ),
            Some(r) => self.refusal(what, r, 413),
            None => {}
        }
        // ---------- the protocol ----------
        let what = "server/discover";
        let (body, h) = self.right(what, true);
        let id = self.id;
        if let Some(r) = self.send(what, url, "POST", &h, &body, super::ANSWER_MOST) {
            let r = r
                .map_err(|f| unanswered(&f))
                .and_then(|g| result_of(&g, id, &self.key));
            let versions = |r: &Map<String, Value>| {
                r.get("supportedVersions")
                    .and_then(Value::as_array)
                    .is_some_and(|v| v.contains(&json!(agent::PROTOCOL)))
            };
            let with_tools = |r: &Map<String, Value>| {
                r.get("capabilities")
                    .and_then(Value::as_object)
                    .is_some_and(|c| c.contains_key("tools"))
            };
            match r {
                Ok(r) if !versions(&r) => self.said.failed(
                    what,
                    format!(
                        "{what}: the versions it speaks (supportedVersions) do not name {}",
                        agent::PROTOCOL
                    ),
                ),
                Ok(r) if !with_tools(&r) => self
                    .said
                    .failed(what, format!("{what}: its capabilities do not say tools")),
                Ok(_) => self.said.ok(
                    what,
                    format!("{what}: speaks {}, with tools", agent::PROTOCOL),
                ),
                Err(why) => self.said.failed(what, format!("{what}: {why}")),
            }
        }
        let what = "tools/list";
        let (body, h) = self.right(what, true);
        let id = self.id;
        if let Some(r) = self.send(what, url, "POST", &h, &body, super::ANSWER_MOST) {
            self.listed(r, id);
        }
        let what = "a header that differs";
        let (body, mut h) = self.right("tools/list", true);
        Self::set(&mut h, "Mcp-Method", "tools/call");
        if let Some(r) = self.send(what, url, "POST", &h, &body, REFUSAL_READ) {
            self.rpc_refusal(
                what,
                "a header that differs from the body (Mcp-Method)",
                r,
                400,
                -32020,
            );
        }
        let what = "a method it does not have";
        let (body, h) = self.right(NO_SUCH_METHOD, true);
        if let Some(r) = self.send(what, url, "POST", &h, &body, REFUSAL_READ) {
            self.rpc_refusal(what, what, r, 404, -32601);
        }
        None
    }

    /// A request the contract has the app refuse with STATUS and the JSON-RPC error CODE.
    fn rpc_refusal(
        &mut self,
        what: &str,
        label: &str,
        r: Result<Got, Fail>,
        status: u16,
        code: i64,
    ) {
        match r {
            Ok(g) if g.status == status && error_code(&g) == Some(code) => self
                .said
                .ok(what, format!("{label}: refused ({status}, error {code})")),
            Ok(g) => self.said.failed(
                what,
                format!(
                    "{label}: {}; an app refuses it with {status} and the error {code}",
                    answered_as(&g)
                ),
            ),
            Err(f) => self
                .said
                .failed(what, format!("{label}: {}", unanswered(&f))),
        }
    }

    /// What `tools/list` answered: the answer itself, then each tool and the kind it says.
    fn listed(&mut self, r: Result<Got, Fail>, id: u64) {
        let what = "tools/list";
        let g = match r {
            Ok(g) => g,
            Err(f) => {
                return self
                    .said
                    .failed(what, format!("{what}: {}", unanswered(&f)));
            }
        };
        let mut fine = of_kind(&g, "application/json");
        if !fine {
            self.said.failed(
                what,
                format!("{what}: the answer is not of the Content-Type application/json"),
            );
        }
        if g.heads
            .iter()
            .any(|(k, _)| k.starts_with("access-control-"))
        {
            fine = false;
            self.said.failed(
                what,
                format!("{what}: the answer has an Access-Control-… header; an app sends none"),
            );
        }
        if of_kind(&g, "text/event-stream") {
            // (said already, as not application/json: what a stream holds is not looked at)
            return;
        }
        let list = match result_of(&g, id, &self.key) {
            Ok(r) => r,
            Err(why) => return self.said.failed(what, format!("{what}: {why}")),
        };
        let Some(tools) = list.get("tools").and_then(Value::as_array) else {
            return self
                .said
                .failed(what, format!("{what}: its result has no list of tools"));
        };
        if fine {
            self.said.ok(
                what,
                format!(
                    "{what}: {} {}, in one JSON answer",
                    tools.len(),
                    if tools.len() == 1 { "tool" } else { "tools" }
                ),
            );
        }
        if list
            .get("nextCursor")
            .and_then(Value::as_str)
            .is_some_and(|c| !c.is_empty())
        {
            self.said.note(
                what,
                format!("{what}: it gives its tools in pages: only the first was looked at"),
            );
        }
        if tools.is_empty() {
            return self.said.note("the tools", "it lists no tools".into());
        }
        let (mut good, mut seen) = (0usize, std::collections::HashSet::new());
        for t in tools.iter().take(TOOLS_LOOKED_AT) {
            let what = "a tool";
            let (name, shown) = name_shown(t.get("name"));
            let Some(name) = name else {
                self.said.failed(
                    what,
                    format!("a tool {shown}: a tool's name is 1 to 64 letters, digits, _ - or ."),
                );
                continue;
            };
            if !seen.insert(name.clone()) {
                self.said
                    .failed(what, format!("the tool {shown} is listed twice"));
                continue;
            }
            let mut fits = true;
            if t.get("description")
                .and_then(Value::as_str)
                .is_none_or(|d| d.trim().is_empty())
            {
                fits = false;
                self.said.failed(
                    what,
                    format!("the tool {shown} has no sentence (description)"),
                );
            }
            if t.get("inputSchema").and_then(|s| s.get("type")) != Some(&json!("object")) {
                fits = false;
                self.said.failed(
                    what,
                    format!(
                        "the tool {shown} does not declare its arguments as a schema of an object (inputSchema)"
                    ),
                );
            }
            if !says_its_kind(t.get("annotations")) {
                self.said.note(
                    "a tool's kind",
                    format!("the tool {shown} says no kind: it is held as cannot be undone"),
                );
            }
            if fits {
                good += 1;
            }
        }
        let looked = tools.len().min(TOOLS_LOOKED_AT);
        if good > 0 {
            let said = if good == looked && good == 1 {
                "its one tool has a name, a sentence and its arguments declared".to_string()
            } else if good == looked {
                format!(
                    "each of its {good} tools has a name, a sentence and its arguments declared"
                )
            } else {
                format!(
                    "{good} of its {looked} tools have a name, a sentence and their arguments declared"
                )
            };
            self.said.ok("the tools", said);
        }
        if tools.len() > looked {
            self.said.note(
                "the tools",
                format!(
                    "it lists {} tools: the first {looked} were looked at",
                    tools.len()
                ),
            );
        }
    }
}

/// Whether IP is an address in a tailnet (Tailscale's ranges, IPv4 and IPv6).
fn in_a_tailnet(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            a == 100 && (b & 0xc0) == 64
        }
        IpAddr::V6(v6) => v6.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0],
    }
}

/// Whether PORT takes a connection on another address of this machine than its loopback (OTHERS, as `other_addresses`): an app listens on
/// `127.0.0.1` alone. Not tried on an address in a tailnet: the deck has Tailscale answer there on the app's own port
/// and hand on to the loopback, which is not the app listening. One that listens on every address answers on the others.
fn listens(said: &mut Said, port: u16, others: &[IpAddr]) {
    let what = "where it listens";
    // (a program that listens on every address may do so for IPv4 alone: with none of those to try, nothing is known)
    if !others.iter().any(IpAddr::is_ipv4) {
        return said.note(
            what,
            "where it listens: could not be tried: this machine has no IPv4 address but its loopback's and its tailnet's".into(),
        );
    }
    for ip in others {
        let at = SocketAddr::new(*ip, port);
        if TcpStream::connect_timeout(&at, LISTEN_WAIT).is_ok() {
            return said.failed(
                what,
                format!(
                    "where it listens: it answered on {at}, an address others can reach; an app listens on 127.0.0.1 only"
                ),
            );
        }
    }
    said.ok(
        what,
        format!(
            "it listens on this machine only: none of its other addresses answered ({} tried)",
            others.len()
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_is_said_or_it_is_not() {
        for yes in [
            json!({"readOnlyHint": true}),
            json!({"readOnlyHint": false, "destructiveHint": false}),
            json!({"readOnlyHint": false, "destructiveHint": true}),
        ] {
            assert!(says_its_kind(Some(&yes)), "{yes}");
        }
        for not in [
            json!({}),
            json!({"readOnlyHint": false}),
            json!({"destructiveHint": true}),
            json!({"readOnlyHint": "true"}),
            json!({"readOnlyHint": false, "destructiveHint": "no"}),
        ] {
            assert!(!says_its_kind(Some(&not)), "{not}");
        }
        assert!(!says_its_kind(None));
    }

    #[test]
    fn a_name_that_is_none_is_cut_and_quoted() {
        assert_eq!(
            name_shown(Some(&json!("status"))),
            (Some("status".into()), "“status”".into())
        );
        let (none, shown) = name_shown(Some(&json!(format!("a b\n{}", "x".repeat(100)))));
        assert!(none.is_none());
        assert!(
            shown.starts_with("called \"a b ") && shown.ends_with("…\""),
            "{shown}"
        );
        assert!(shown.chars().count() <= 50, "{shown}");
        assert_eq!(name_shown(Some(&json!(3))).1, "with no name");
    }

    #[test]
    fn an_address_in_a_tailnet_is_known() {
        for (ip, is) in [
            ("100.64.0.1", true),
            ("100.127.255.254", true),
            ("fd7a:115c:a1e0::7", true),
            ("100.63.255.255", false),
            ("100.128.0.1", false),
            ("192.168.1.7", false),
            ("10.0.0.4", false),
            ("fd7a:115c:a1e1::7", false),
        ] {
            assert_eq!(in_a_tailnet(&ip.parse().unwrap()), is, "{ip}");
        }
    }

    #[test]
    fn where_it_listens_is_not_known_with_no_ipv4_address_to_try() {
        for others in [vec![], vec!["2001:db8::4".parse().unwrap()]] {
            let mut said = Said::default();
            listens(&mut said, 1, &others);
            assert_eq!(said.counts, [0, 0, 1], "{others:?}");
        }
    }

    #[test]
    fn other_addresses_are_not_the_loopback() {
        let all = other_addresses();
        assert!(all.len() <= ADDRESSES_MOST);
        assert!(
            all.iter()
                .all(|a| !a.is_loopback() && !a.is_unspecified() && !in_a_tailnet(a))
        );
    }
}
