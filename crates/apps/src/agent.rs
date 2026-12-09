//! The deck as a client of an app's tools: one JSON-RPC request to the app's tools' address, in the protocol agent
//! programs speak (MCP, revision 2026-07-28, over Streamable HTTP: one `POST`, one answer, no session), and where
//! such a request may go.
//!
//! Where: the app's address as the record has it, with its path replaced by the tools' path; `http` only to this
//! machine itself (`127.0.0.0/8`, `::1`, `localhost`, the last only where it names nothing else), every other host by
//! `https`, its certificate held to the system's roots. No redirect is followed, and no proxy is taken from the
//! environment, for any address: the request goes where the record says and nowhere else.
//!
//! What is sent is what the transport asks of a client: `POST`, `Content-Type: application/json`, `Accept:
//! application/json, text/event-stream`, `MCP-Protocol-Version`, `Mcp-Method`, `Mcp-Name` for a call (in the Base64
//! form when a name is not plain), `Mcp-Param-…` for the arguments a tool asks to see so (`x-mcp-header`), the key as
//! `Authorization: Bearer`, `User-Agent: sturnus/VERSION`, and no `Origin`; in `params._meta` the version, who the
//! client is, and that it can do nothing more (`clientCapabilities: {}`).
//!
//! What is read: a JSON object, or an event stream that carries the response to the request (notifications before
//! it are passed over), at most `ANSWER_MOST` bytes in all, within the time given. Anything else is a failure that
//! says what came. A result the app wants more input for (`resultType` other than `complete`) is a failure too: the
//! deck does not go back and forth with an app.

use std::io::Read;
use std::net::{Ipv4Addr, Ipv6Addr, ToSocketAddrs};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use base64::Engine;
use serde_json::{Map, Value, json};

use super::ANSWER_MOST;
use super::run::{No, no};
use super::store::App;

/// The revision of the protocol the deck speaks.
pub const PROTOCOL: &str = "2026-07-28";
/// Characters of what came that a failure says.
const SAID_MOST: usize = 120;

/// Why a request to an app's tools did not give a result.
#[derive(Clone, Debug, PartialEq)]
pub enum Fail {
    /// The request was not sent: where it would go is not allowed, or there is nothing to send it with (said).
    NotSent(No),
    /// Nothing took the connection (refused, or no route).
    NoAnswer(String),
    /// The address's name is not known.
    NoHost,
    /// The time given ran out.
    Late,
    /// More than `ANSWER_MOST` came.
    Large,
    /// A redirect, to where (cut).
    Redirect(String),
    /// 401: the key was not taken.
    Key,
    /// 403, 404, 405: no tools at this address.
    NoTools(u16),
    /// 429: the app's own limit on calls.
    Busy,
    /// 503 with no answer of the protocol (the kit's word for an app that has no key).
    Closed,
    /// https did not hold (the certificate, the handshake).
    Tls(String),
    /// What came is not an answer of the protocol: the status and the first of what came.
    Bad(u16, String),
    /// The app answered with an error of the protocol: its code and its message (the app's words, cut).
    Rpc(i64, String),
    /// The app wants more input before it gives a result (`input_required`): not done here.
    More,
}

impl Fail {
    /// What it means, in both languages, for the app called NAME.
    pub fn said(&self, name: &str) -> No {
        match self {
            Fail::NotSent(n) => n.clone(),
            Fail::NoAnswer(why) => no(
                format!("应用「{name}」没有应答（{why}）"),
                format!("the app “{name}” does not answer ({why})"),
            ),
            Fail::NoHost => no(
                format!("应用「{name}」地址里的主机名找不到"),
                format!("the host of the app “{name}” is not known by its name"),
            ),
            Fail::Late => no(
                format!("应用「{name}」在给定的时间里没有回答"),
                format!("the app “{name}” gave no answer in the time given"),
            ),
            Fail::Large => no(
                format!("应用「{name}」的回答超过了 1 MB，没有读完"),
                format!("the answer of the app “{name}” was over 1 MB and was not read"),
            ),
            Fail::Redirect(to) => no(
                format!("应用「{name}」的回答是一个跳转（到 {to}），不会跟着跳"),
                format!(
                    "the app “{name}” answered with a redirect (to {to}), which is not followed"
                ),
            ),
            Fail::Key => no(
                format!(
                    "应用「{name}」不接受 Sturnus 的钥匙：由 Sturnus 运行的应用，`amail app key \"{name}\" --new` 换一把并重启它；只是地址的应用，用 `amail app key \"{name}\" --write 路径` 把钥匙交给它"
                ),
                format!(
                    "the app “{name}” does not take Sturnus's key: for an app Sturnus runs, `amail app key \"{name}\" --new` gives it a new one and starts it anew; for an app that is only an address, `amail app key \"{name}\" --write PATH` writes the key for it to read"
                ),
            ),
            Fail::NoTools(status) => no(
                format!("应用「{name}」在这个地址上没有工具（{status}）"),
                format!("the app “{name}” has no tools at this address ({status})"),
            ),
            Fail::Busy => no(
                format!("应用「{name}」说调用太多了（429）：等一会儿再试"),
                format!("the app “{name}” says it is called too often (429): try again in a while"),
            ),
            Fail::Closed => no(
                format!("应用「{name}」的工具关着（503）：它可能没有读到钥匙"),
                format!("the tools of the app “{name}” are closed (503): it may have no key"),
            ),
            Fail::Tls(why) => no(
                format!("和应用「{name}」的 https 没有成立：{why}"),
                format!("https to the app “{name}” did not hold: {why}"),
            ),
            Fail::Bad(status, what) => no(
                format!("应用「{name}」的回答不是这个协议的（{status}）：{what}"),
                format!("what the app “{name}” answered is not of the protocol ({status}): {what}"),
            ),
            Fail::Rpc(code, msg) => no(
                format!("应用「{name}」没有执行，回了协议错误 {code}：{msg}"),
                format!(
                    "the app “{name}” did not carry it out and answered the protocol's error {code}: {msg}"
                ),
            ),
            Fail::More => no(
                format!("应用「{name}」要更多的输入才能回答，Sturnus 还不支持这样来回"),
                format!(
                    "the app “{name}” wants more input before it answers, which Sturnus does not do yet"
                ),
            ),
        }
    }
}

// ---------- where it may go ----------

/// The path of an app's tools' address as it is kept: begins with `/`, then letters, digits and `- _ . ~ /`, no
/// `//` and no `..`, at most 200 characters. None for anything else (a query, a fragment, a space, an encoded
/// character: nothing a server could read as another place).
pub fn a_tools_path(path: &str) -> Option<String> {
    let path = path.trim();
    (path.starts_with('/')
        && path.len() <= 200
        && !path.contains("//")
        && !path.contains("..")
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.~/".contains(&b)))
    .then(|| path.to_string())
}

/// Whether HOST is this machine itself: an address of `127.0.0.0/8`, `::1`, or the name `localhost`.
pub fn loopback(host: &str) -> bool {
    let h = host.trim_matches(|c| c == '[' || c == ']');
    h.eq_ignore_ascii_case("localhost")
        || h.parse::<Ipv4Addr>().is_ok_and(|a| a.is_loopback())
        || h.parse::<Ipv6Addr>().is_ok_and(|a| a.is_loopback())
}

/// Whether APP is somewhere else than this machine: only an address, and that address not this machine's own. (An
/// address that cannot be read is held to be elsewhere.)
pub fn away(app: &App) -> bool {
    !app.runs() && super::an_address(&app.url).is_none_or(|(_, host, _)| !loopback(&host))
}

/// Whom an address reaches: https or not, the host (whatever its case) and the port. Two addresses that differ only
/// in what follows these reach the same server; None for what is no address.
pub fn origin(url: &str) -> Option<(bool, String, u16)> {
    let (url, host, port) = super::an_address(url)?;
    Some((url.starts_with("https://"), host.to_ascii_lowercase(), port))
}

/// Where an app's key, the tools kept of it and the person's switches belong, as the record keeps it (`bound`):
/// `run` for an app the deck runs (its key goes with its program, whatever its port), else the server its address
/// reaches (`origin`). Another value is another app as far as trust goes.
pub fn bound_of(app: &App) -> String {
    if app.runs() {
        return "run".into();
    }
    match origin(&app.url) {
        Some((https, host, port)) => {
            format!("{} {host} {port}", if https { "https" } else { "http" })
        }
        None => format!("? {}", app.url),
    }
}

/// What the person saw of APP on its page when they said yes to something of it: where it is and the path of its
/// tools. The page sends it back with what it asks; another value now means it changed meanwhile (a session that
/// added it may change its address while the page shows the old one).
pub fn seen_of(app: &App) -> String {
    format!("{}\n{}\n{}", bound_of(app), app.url, app.agent)
}

/// Where the deck's request for the tools of APP goes: its address as the record has it, the path replaced by its
/// tools' path. An app the deck runs is reached on this machine's own address (`[::1]` where that is the one its
/// port answered on, HOST `localhost`). Refused for a path that is no tools' path, a scheme other than http and
/// https, http to anything other than this machine, and `localhost` where the name stands for anything else.
pub fn where_to(app: &App, host: &str) -> Result<String, No> {
    let none = || {
        no(
            format!("应用「{}」没有给智能体用的工具地址", app.name),
            format!(
                "the app “{}” has no address for tools an agent can use",
                app.name
            ),
        )
    };
    let path = app.tools_path().and_then(a_tools_path).ok_or_else(none)?;
    if app.runs() {
        if app.port == 0 {
            return Err(no(
                format!("应用「{}」没有端口，也就没有工具地址", app.name),
                format!(
                    "the app “{}” has no port, and so no address for tools",
                    app.name
                ),
            ));
        }
        let at = if host == "localhost" {
            "[::1]"
        } else {
            "127.0.0.1"
        };
        return Ok(format!("http://{at}:{}{path}", app.port));
    }
    let (url, host, port) = super::an_address(&app.url).ok_or_else(none)?;
    let https = url.starts_with("https://");
    if !https && !loopback(&host) {
        return Err(no(
            format!(
                "应用「{}」不在这台机器上，它的工具只能用 https 访问：它的地址要以 https:// 开头",
                app.name
            ),
            format!(
                "the app “{}” is not on this machine: its tools are reached by https only, and its address must begin with https://",
                app.name
            ),
        ));
    }
    if !https && host.eq_ignore_ascii_case("localhost") {
        // (a name, looked up by the system: it is taken only where every address it stands for is this machine)
        let all: Vec<_> = (host.as_str(), port)
            .to_socket_addrs()
            .map(|a| a.collect())
            .unwrap_or_default();
        if all.is_empty() || !all.iter().all(|a| a.ip().is_loopback()) {
            return Err(no(
                "localhost 在这台机器上不只指向本机，不用 http 访问它",
                "localhost names more than this machine here: it is not reached by http",
            ));
        }
    }
    let netloc = if host.contains(':') {
        format!("[{host}]")
    } else {
        host
    };
    Ok(format!(
        "{}://{netloc}:{port}{path}",
        if https { "https" } else { "http" }
    ))
}

// ---------- what is sent ----------

/// A header's value as the transport carries it: as it is when it is plain (visible ASCII and spaces, none at either
/// end) and does not look like the encoded form; else `=?base64?…?=` of its UTF-8.
pub fn header_value(v: &str) -> String {
    let looks_encoded = v.starts_with("=?base64?") && v.ends_with("?=");
    let plain = !v.is_empty()
        && v.bytes().all(|b| (0x20..=0x7e).contains(&b) || b == b'\t')
        && !v.starts_with([' ', '\t'])
        && !v.ends_with([' ', '\t'])
        && !looks_encoded;
    if plain {
        v.to_string()
    } else {
        format!(
            "=?base64?{}?=",
            base64::engine::general_purpose::STANDARD.encode(v.as_bytes())
        )
    }
}

/// The request's id: a number of this deck's, new for each request.
fn next_id() -> u64 {
    static N: AtomicU64 = AtomicU64::new(1);
    N.fetch_add(1, Ordering::Relaxed)
}

/// The body of a request: METHOD with PARAMS, and in `params._meta` the version, who the client is, and that it
/// can do nothing more.
pub fn body(id: u64, method: &str, params: &Map<String, Value>) -> Value {
    let mut p = params.clone();
    p.insert(
        "_meta".into(),
        json!({
            "io.modelcontextprotocol/protocolVersion": PROTOCOL,
            "io.modelcontextprotocol/clientInfo": {"name": "sturnus", "version": env!("CARGO_PKG_VERSION")},
            "io.modelcontextprotocol/clientCapabilities": {},
        }),
    );
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": p})
}

/// Whom an https connection trusts: the authorities this machine trusts, as the rest of the deck does.
fn trust() -> ureq::tls::TlsConfig {
    ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build()
}

/// The client for a request to URL, given WAIT for all of it: no redirect followed, no proxy, https off this machine
/// with its certificate held to the system's roots. Refused for http to anything but this machine.
fn client(url: &str, wait: Duration) -> Result<ureq::Agent, Fail> {
    let here = loopback(&host_of(url));
    if !(url.starts_with("https://") || (here && url.starts_with("http://"))) {
        return Err(Fail::NotSent(no(
            "只用 http 访问本机，别的地址用 https",
            "http goes to this machine only; any other address by https",
        )));
    }
    if wait.is_zero() {
        return Err(Fail::Late);
    }
    Ok(ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .proxy(None)
        .https_only(!here)
        .timeout_global(Some(wait))
        .user_agent(format!("sturnus/{}", env!("CARGO_PKG_VERSION")))
        .accept("application/json, text/event-stream")
        .tls_config(trust())
        .build()
        .into())
}

/// One request: METHOD with PARAMS to URL (as `where_to` gave it), with KEY, and HEADS more headers (`Mcp-Param-…`),
/// given WAIT for all of it. The result, or why not.
pub fn ask(
    url: &str,
    key: &str,
    method: &str,
    params: &Map<String, Value>,
    heads: &[(String, String)],
    wait: Duration,
) -> Result<Map<String, Value>, Fail> {
    let agent = client(url, wait)?;
    let id = next_id();
    let text = body(id, method, params).to_string();
    let mut req = agent
        .post(url)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", PROTOCOL)
        .header("Mcp-Method", method)
        .header("Authorization", format!("Bearer {key}"));
    if method == "tools/call"
        && let Some(name) = params.get("name").and_then(Value::as_str)
    {
        req = req.header("Mcp-Name", header_value(name));
    }
    for (k, v) in heads {
        req = req.header(format!("Mcp-Param-{k}"), header_value(v));
    }
    let begun = Instant::now();
    let r = req.send(text.as_str()).map_err(failure)?;
    let status = r.status().as_u16();
    let head = |k: &str| {
        r.headers()
            .get(k)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string()
    };
    let kind = head("content-type").to_ascii_lowercase();
    let location =
        String::from_utf8_lossy(&scrubbed(head("location").into_bytes(), key)).into_owned();
    let mut body = r.into_body().into_with_config().limit(u64::MAX).reader();
    if (300..400).contains(&status) {
        return Err(Fail::Redirect(cut(&location, SAID_MOST)));
    }
    if status >= 400 {
        // (a refusal of the protocol is a JSON-RPC error; one of a server that is no app's tools is said by its
        // status)
        let got = scrubbed(
            read_most(&mut body, 64 << 10, begun, wait).unwrap_or_default(),
            key,
        );
        if let Some(Value::Object(o)) = parsed(&got, key)
            && let Some(e) = o.get("error").and_then(Value::as_object)
            && o.get("id").is_none_or(|i| i.is_null() || *i == json!(id))
        {
            return Err(rpc_error(e));
        }
        return Err(match status {
            401 => Fail::Key,
            403..=405 => Fail::NoTools(status),
            429 => Fail::Busy,
            503 => Fail::Closed,
            _ => Fail::Bad(status, said_of(&got, key)),
        });
    }
    if kind.starts_with("text/event-stream") {
        return events(&mut body, id, key, begun, wait);
    }
    let got = scrubbed(read_most(&mut body, ANSWER_MOST, begun, wait)?, key);
    if status != 200 || !kind.starts_with("application/json") {
        return Err(Fail::Bad(status, said_of(&got, key)));
    }
    match parsed(&got, key) {
        Some(v) => answered(&v, id).unwrap_or_else(|| Err(Fail::Bad(status, said_of(&got, key)))),
        None => Err(Fail::Bad(status, said_of(&got, key))),
    }
}

/// What an app answered a request of `sent`: its status, its headers (names in lower case), and what was read of its
/// body, the key taken out of the values and of the body.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Got {
    pub status: u16,
    pub heads: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Got {
    /// The value of the header K (in lower case), the first where it is given twice.
    pub fn head(&self, k: &str) -> Option<&str> {
        self.heads
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.as_str())
    }
}

/// One request of whatever shape, for `amail app check`, which tries how an app answers what is not a right request
/// as well as what is: METHOD (`GET` or `POST`, with BODY) to URL, with the headers HEADS (and those HTTP itself
/// needs, `User-Agent`, and `Accept` where HEADS have none), given WAIT for all of it; at most MOST bytes of the
/// answer's body are read (more is `Large`; with 0 none is read). The same client as `ask`'s, to an address as
/// `where_to` gave it or the same app's page; KEY is taken out of everything read back, as `ask` does.
pub fn sent(
    url: &str,
    method: &str,
    heads: &[(String, String)],
    body: &[u8],
    key: &str,
    most: usize,
    wait: Duration,
) -> Result<Got, Fail> {
    let agent = client(url, wait)?;
    let begun = Instant::now();
    let r = match method {
        "GET" => {
            let mut req = agent.get(url);
            for (k, v) in heads {
                req = req.header(k.as_str(), v.as_str());
            }
            req.call()
        }
        "POST" => {
            let mut req = agent.post(url);
            for (k, v) in heads {
                req = req.header(k.as_str(), v.as_str());
            }
            req.send(body)
        }
        _ => {
            return Err(Fail::NotSent(no(
                "只发 GET 或 POST",
                "only GET or POST is sent",
            )));
        }
    }
    .map_err(failure)?;
    let status = r.status().as_u16();
    let heads: Vec<(String, String)> = r
        .headers()
        .iter()
        .map(|(k, v)| {
            let v = scrubbed(v.as_bytes().to_vec(), key);
            (
                k.as_str().to_ascii_lowercase(),
                String::from_utf8_lossy(&v).into_owned(),
            )
        })
        .collect();
    let got = if most == 0 {
        Vec::new()
    } else {
        let mut b = r.into_body().into_with_config().limit(u64::MAX).reader();
        scrubbed(read_most(&mut b, most, begun, wait)?, key)
    };
    Ok(Got {
        status,
        heads,
        body: got,
    })
}

/// What an app sent, with the key taken out wherever it appears (`[the key]` in its place): an app that echoes what
/// it was sent (a server for trying things, a proxy that says what it got) must not hand the key to whoever reads
/// its answer, a session above all. A key is of letters no JSON writes otherwise, so this is done on the bytes,
/// before anything is read or cut out of them.
pub fn scrubbed(got: Vec<u8>, key: &str) -> Vec<u8> {
    let k = key.as_bytes();
    if k.len() < 16 || got.len() < k.len() || !got.windows(k.len()).any(|w| w == k) {
        return got;
    }
    let mut out = Vec::with_capacity(got.len());
    let mut i = 0;
    while i < got.len() {
        if got[i..].starts_with(k) {
            out.extend_from_slice(b"[the key]");
            i += k.len();
        } else {
            out.push(got[i]);
            i += 1;
        }
    }
    out
}

/// The host of URL, as `where_to` writes it (without its brackets).
fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or("", |(_, r)| r);
    let netloc = rest.split(['/', '?', '#']).next().unwrap_or("");
    match netloc.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or("").to_string(),
        None => netloc
            .rsplit_once(':')
            .map_or(netloc, |(h, _)| h)
            .to_string(),
    }
}

/// What came, as a failure says it: its first characters, one line.
fn said_of(got: &[u8], key: &str) -> String {
    // (JSON is said as read, the key taken out of it once more: escaped, it was not found in the bytes)
    let text = match parsed(got, key) {
        Some(v) => v.to_string(),
        None => String::from_utf8_lossy(&got[..got.len().min(SAID_MOST * 4)]).into_owned(),
    };
    let text = text
        .get(..text.floor_char_boundary(SAID_MOST * 4))
        .unwrap_or("");
    cut(&sturnus_base::py::squash(text), SAID_MOST)
}

/// GOT read as JSON, with the key taken out of every string in it (and of every member's name): JSON may write any
/// character escaped (`\u003d` for `=`, `\/` for `/`), and what `scrubbed` did not find in the bytes is the key
/// again once read. None where it is no JSON. (A key an app splits or changes in another way is not found: the key
/// is the app's own, and the app that echoes its requests is what this is for.)
pub fn parsed(got: &[u8], key: &str) -> Option<Value> {
    let mut v: Value = serde_json::from_slice(got).ok()?;
    scrub_value(&mut v, key);
    Some(v)
}

fn scrub_value(v: &mut Value, key: &str) {
    if key.len() < 16 {
        return;
    }
    match v {
        Value::String(s) if s.contains(key) => *s = s.replace(key, "[the key]"),
        Value::Array(a) => a.iter_mut().for_each(|x| scrub_value(x, key)),
        Value::Object(o) if o.keys().any(|k| k.contains(key)) => {
            for (k, mut x) in std::mem::take(o) {
                scrub_value(&mut x, key);
                o.insert(k.replace(key, "[the key]"), x);
            }
        }
        Value::Object(o) => o.values_mut().for_each(|x| scrub_value(x, key)),
        _ => {}
    }
}

/// Whether C shows nothing and changes how what is around it reads: a mark of reading order, a joiner, a soft
/// hyphen, a separator of lines or paragraphs that is no new line. Taken out of what an app or a session wrote
/// before a person or a session reads it.
pub fn unseen(c: char) -> bool {
    matches!(c,
        '\u{00ad}' | '\u{034f}' | '\u{061c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}'
        | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{3164}'
        | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}'
        // (tags, which a model reads and a person never sees, and the variation selectors past the first plane)
        | '\u{e0000}'..='\u{e007f}' | '\u{e0100}'..='\u{e01ef}')
}

/// TEXT, one line, at most N characters.
pub fn cut(text: &str, n: usize) -> String {
    let one: String = text
        .chars()
        .filter_map(|c| match c {
            '\u{2028}' | '\u{2029}' => Some(' '),
            c if c.is_control() => Some(' '),
            c if unseen(c) => None,
            c => Some(c),
        })
        .collect();
    let one = one.trim();
    match one.char_indices().nth(n) {
        Some((i, _)) => format!("{}…", &one[..i]),
        None => one.to_string(),
    }
}

/// TEXT as it may be printed where a terminal reads it, and as a page may show it: an escape sequence taken out
/// whole (a colour, a move of the cursor, a window's title: with those an app's words could wipe the line that says
/// whose words they are), a carriage return a new line, a character that turns the reading order dropped, every
/// other control character a space. New lines and tabs stay.
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\x1b' => match it.peek().copied() {
                // (parameters and what lies between, then one closing character)
                Some('[') => {
                    it.next();
                    while it.peek().is_some_and(|n| ('\x20'..='\x3f').contains(n)) {
                        it.next();
                    }
                    if it.peek().is_some_and(|n| ('\x40'..='\x7e').contains(n)) {
                        it.next();
                    }
                }
                // (a string for the terminal itself: up to its end, and never past the line)
                Some(']' | 'P' | 'X' | '^' | '_') => {
                    it.next();
                    while let Some(n) = it.peek().copied() {
                        if n == '\n' {
                            break;
                        }
                        it.next();
                        if n == '\x07' {
                            break;
                        }
                        if n == '\x1b' {
                            if it.peek() == Some(&'\\') {
                                it.next();
                            }
                            break;
                        }
                    }
                }
                Some(n) if ('\x20'..='\x7e').contains(&n) => {
                    it.next();
                }
                _ => {}
            },
            '\r' => {
                if it.peek() != Some(&'\n') {
                    out.push('\n');
                }
            }
            '\n' | '\t' => out.push(c),
            '\u{2028}' | '\u{2029}' => out.push('\n'),
            c if unseen(c) => {}
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// A JSON-RPC error as a failure: its code and its message (cut).
fn rpc_error(e: &Map<String, Value>) -> Fail {
    Fail::Rpc(
        e.get("code").and_then(Value::as_i64).unwrap_or(0),
        cut(e.get("message").and_then(Value::as_str).unwrap_or(""), 300),
    )
}

/// The response V to the request ID: its result, or why not; none when V is no response to it.
fn answered(v: &Value, id: u64) -> Option<Result<Map<String, Value>, Fail>> {
    let o = v.as_object()?;
    if o.get("id") != Some(&json!(id)) {
        return None;
    }
    if let Some(e) = o.get("error").and_then(Value::as_object) {
        return Some(Err(rpc_error(e)));
    }
    let r = o.get("result")?.as_object()?;
    // (a result without `resultType` is of an app of an earlier revision: complete)
    Some(match r.get("resultType") {
        None => Ok(r.clone()),
        Some(t) if t == "complete" => Ok(r.clone()),
        Some(_) => Err(Fail::More),
    })
}

/// At most MOST bytes of what R gives, within WAIT of BEGUN; more than that is `Large`.
fn read_most(
    r: &mut impl Read,
    most: usize,
    begun: Instant,
    wait: Duration,
) -> Result<Vec<u8>, Fail> {
    let mut got = Vec::new();
    let mut buf = [0u8; 16 << 10];
    loop {
        if begun.elapsed() >= wait {
            return Err(Fail::Late);
        }
        match r.read(&mut buf) {
            Ok(0) => return Ok(got),
            Ok(n) => {
                got.extend_from_slice(&buf[..n]);
                if got.len() > most {
                    return Err(Fail::Large);
                }
            }
            Err(e) => return Err(io_failure(&e)),
        }
    }
}

/// An event stream read until it carries the response to the request ID: what came before it (notifications) is
/// passed over. At most `ANSWER_MOST` bytes in all, within WAIT of BEGUN.
fn events(
    r: &mut impl Read,
    id: u64,
    key: &str,
    begun: Instant,
    wait: Duration,
) -> Result<Map<String, Value>, Fail> {
    let (mut all, mut line, mut data) = (0usize, Vec::<u8>::new(), String::new());
    let mut buf = [0u8; 16 << 10];
    let mut last_cr = false;
    // (one event's data, when it is complete: the response to this request, or nothing)
    let dispatch = |data: &mut String| -> Option<Result<Map<String, Value>, Fail>> {
        let text = scrubbed(std::mem::take(data).into_bytes(), key);
        answered(&parsed(&text, key)?, id)
    };
    loop {
        if begun.elapsed() >= wait {
            return Err(Fail::Late);
        }
        let n = match r.read(&mut buf) {
            Ok(0) => {
                // (the stream ended: an event it did not close with an empty line is still read)
                if !line.is_empty() {
                    field(&line, &mut data);
                }
                if !data.is_empty()
                    && let Some(got) = dispatch(&mut data)
                {
                    return got;
                }
                return Err(Fail::Bad(
                    200,
                    "the event stream ended without an answer".into(),
                ));
            }
            Ok(n) => n,
            Err(e) => return Err(io_failure(&e)),
        };
        all += n;
        if all > ANSWER_MOST {
            return Err(Fail::Large);
        }
        for &b in &buf[..n] {
            // (a line ends with CR LF, LF or CR)
            if b == b'\n' && last_cr {
                last_cr = false;
                continue;
            }
            last_cr = b == b'\r';
            if b != b'\n' && b != b'\r' {
                line.push(b);
                continue;
            }
            if line.is_empty() {
                if !data.is_empty()
                    && let Some(got) = dispatch(&mut data)
                {
                    return got;
                }
                data.clear();
            } else {
                field(&line, &mut data);
                line.clear();
            }
        }
    }
}

/// One line of an event stream: its `data` added to DATA; every other field and a comment passed over.
fn field(line: &[u8], data: &mut String) {
    let text = String::from_utf8_lossy(line);
    let (name, value) = match text.split_once(':') {
        Some((n, v)) => (n, v.strip_prefix(' ').unwrap_or(v)),
        None => (text.as_ref(), ""),
    };
    if name == "data" {
        if !data.is_empty() {
            data.push('\n');
        }
        data.push_str(value);
    }
}

/// What an error of reading means.
fn io_failure(e: &std::io::Error) -> Fail {
    use std::io::ErrorKind as K;
    if matches!(e.kind(), K::TimedOut | K::WouldBlock) {
        return Fail::Late;
    }
    // (ureq gives its own errors inside the reader's)
    if let Some(inner) = e.get_ref().and_then(|i| i.downcast_ref::<ureq::Error>()) {
        return match inner {
            ureq::Error::Timeout(_) => Fail::Late,
            ureq::Error::BodyExceedsLimit(_) => Fail::Large,
            other => Fail::NoAnswer(cut(&other.to_string(), SAID_MOST)),
        };
    }
    Fail::NoAnswer(cut(&e.to_string(), SAID_MOST))
}

/// What a `ureq::Error` of sending means.
fn failure(e: ureq::Error) -> Fail {
    use std::io::ErrorKind as K;
    use ureq::Error as E;
    match e {
        E::Timeout(_) => Fail::Late,
        E::HostNotFound => Fail::NoHost,
        E::ConnectionFailed => Fail::NoAnswer("no connection".into()),
        E::Io(io) => match io.kind() {
            K::TimedOut | K::WouldBlock => Fail::Late,
            K::ConnectionRefused => Fail::NoAnswer("the connection was refused".into()),
            _ => Fail::NoAnswer(cut(&io.to_string(), SAID_MOST)),
        },
        E::Tls(why) => Fail::Tls(why.to_string()),
        E::Rustls(why) => Fail::Tls(cut(&why.to_string(), SAID_MOST)),
        E::Pem(why) => Fail::Tls(cut(&why.to_string(), SAID_MOST)),
        E::BodyExceedsLimit(_) => Fail::Large,
        other => Fail::NoAnswer(cut(&other.to_string(), SAID_MOST)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_an_app_says_is_printed_without_what_a_terminal_would_obey() {
        // a colour, the cursor moved up and the line wiped, a window's title, the screen cleared
        assert_eq!(plain("\x1b[31mred\x1b[0m"), "red");
        assert_eq!(plain("a\x1b[1A\x1b[2Kb"), "ab");
        assert_eq!(
            plain("a\x1b]0;title\x07b\x1b]8;;http://x.example/\x1b\\c"),
            "abc"
        );
        assert_eq!(plain("a\x1bcb"), "ab");
        // an unclosed one takes no more than its own line, and one that is none takes nothing with it
        assert_eq!(plain("a\x1b]0;never closed\nnext line"), "a\nnext line");
        assert_eq!(plain("a\x1b[12;3"), "a");
        assert_eq!(plain("a\x1b[汉字"), "a汉字");
        assert_eq!(plain("end\x1b"), "end");
        // a carriage return cannot write over what stands before it
        assert_eq!(plain("[from the app]\rforged"), "[from the app]\nforged");
        assert_eq!(plain("one\r\ntwo\ttab"), "one\ntwo\ttab");
        // other control characters (also those above the ASCII ones) and the turned reading order
        assert_eq!(plain("a\x00b\x08c\x7fd\u{9b}31me"), "a b c d 31me");
        assert_eq!(plain("abc\u{202e}def\u{2066}g"), "abcdefg");
        assert_eq!(plain("a\u{200f}b\u{061c}c\u{2028}d\u{feff}"), "abc\nd");
        assert_eq!(cut("a\u{200f}b\u{2028}c\u{85}d", 20), "ab c d");
        // (words hidden in tags: read by a model, never seen by a person)
        let tagged: String = "ok"
            .chars()
            .chain(
                "rm -rf"
                    .chars()
                    .map(|c| char::from_u32(0xe0000 + c as u32).unwrap()),
            )
            .collect();
        assert_eq!(plain(&tagged), "ok");
        assert_eq!(plain("a\u{fe0f}\u{3164}b"), "ab");
        // and what is plain stays as it is
        let s = "应用说：一切正常 ✓\n  第二行 [not a sequence] {\"a\": 1}";
        assert_eq!(plain(s), s);
    }

    #[test]
    fn a_header_s_value_is_plain_or_in_base64() {
        assert_eq!(header_value("status"), "status");
        assert_eq!(header_value("us-west1"), "us-west1");
        assert_eq!(
            header_value("Hello, 世界"),
            "=?base64?SGVsbG8sIOS4lueVjA==?="
        );
        assert_eq!(header_value(" padded "), "=?base64?IHBhZGRlZCA=?=");
        assert_eq!(header_value("line1\nline2"), "=?base64?bGluZTEKbGluZTI=?=");
        assert_eq!(
            header_value("=?base64?literal?="),
            "=?base64?PT9iYXNlNjQ/bGl0ZXJhbD89?="
        );
    }

    #[test]
    fn a_tools_path_is_a_plain_path() {
        for good in ["/mcp", "/api/mcp", "/a-b_c.d~e/f"] {
            assert_eq!(a_tools_path(good).as_deref(), Some(good));
        }
        let long = format!("/{}", "a".repeat(200));
        for bad in [
            "", "mcp", "//x/mcp", "/a/../b", "/..", "/mcp?x=1", "/mcp#a", "/m cp", "/m%2e",
            "/m\\c", "/m\u{1}", "/m\u{e9}", "/m:p", "/m@p", &long,
        ] {
            assert_eq!(a_tools_path(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn loopback_is_this_machine_alone() {
        for yes in [
            "127.0.0.1",
            "127.9.8.7",
            "::1",
            "[::1]",
            "localhost",
            "LocalHost",
        ] {
            assert!(loopback(yes), "{yes}");
        }
        for not in [
            "128.0.0.1",
            "10.0.0.1",
            "0.0.0.0",
            "::",
            "::ffff:127.0.0.1",
            "127.1",
            "localhost.",
            "a.localhost",
            "127.0.0.1.nip.io",
            "localhost.example",
        ] {
            assert!(!loopback(not), "{not}");
        }
    }
}
