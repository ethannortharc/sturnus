//! What the two kinds of service file share: a search service (`search`, `sturnus.news.search/1`) and a send service
//! (`send`, `sturnus.news.send/1`). Each is read in two layers, what the program ships and the person's own (`Layer`,
//! `own`, `all`, `one`: `sturnus_publish::platforms::Folder`'s careful reading, no link followed, bounded size, faults
//! said one by one); a file of the person's own is used only once switched on for its bytes (`sha256_hex`, the switch
//! itself in `News::switched`); its request is made of the file's own text with its blanks filled in one pass (`filled`,
//! `filled_json`: a value put in is never read again, so no value can make a blank), its pairs percent-encoded where they
//! go in a query or a form (`pct`); and it is sent by the program's own client (`call`): no redirect followed (one could
//! carry a secret elsewhere), no proxy, https held to the system's roots, the time given for all of it, at most
//! `ANSWER_MOST` of an answer read. Why it failed is said in a few plain words, never with the address, and with the
//! kind of failure (`Fault`): whether the request may have reached the service, which decides whether a message may be
//! tried again and what the page says became of it. That is known and not guessed: the client's connector is the
//! program's own with a mark set once a connection is made (`Marked`), and until then nothing of a request has left.
//! A reason is kept and shown with every secret taken out (`hidden`), also as a service may say it back.

use std::io::Read;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{Map, Value};
use sturnus_publish::platforms::{Folder, bounded, quoted};

/// The name requests go by: nothing of the person, nor the program's version.
pub const CLIENT: &str = "sturnus-news";
/// How much of an answer is read.
pub const ANSWER_MOST: u64 = 2 << 20;
/// Pairs of a `query`, `headers` or `form`, and characters of a value.
pub const PAIRS_MOST: usize = 30;
pub const VALUE_MOST: usize = 2000;

/// The SHA-256 of B, in hex.
pub fn sha256_hex(b: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

// ---------- the blanks ----------

/// Every text in V, wherever it stands (an object's values, a list's elements), in order.
pub fn strings(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|x| strings(x, out)),
        Value::Object(o) => o.values().for_each(|x| strings(x, out)),
        _ => {}
    }
}

/// The names of the blanks in T, in order, each once.
pub fn blanks_in(t: &str) -> Vec<String> {
    let mut out = vec![];
    let mut rest = t;
    while let Some(i) = rest.find("{{") {
        let after = &rest[i + 2..];
        match after.find("}}") {
            Some(j) => {
                let name = after[..j].to_string();
                if !out.contains(&name) {
                    out.push(name);
                }
                rest = &after[j + 2..];
            }
            None => break,
        }
    }
    out
}

/// Whether N may name a header: a token of HTTP's.
pub fn a_header(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 64
        && n.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

/// The headers the client sets itself, and those that would carry what is the client's to say: not the file's.
pub const HEADERS_NOT: [&str; 8] = [
    "host",
    "content-length",
    "transfer-encoding",
    "connection",
    "cookie",
    "user-agent",
    "accept-encoding",
    "content-type",
];

/// A flat object of texts (`query`, `headers`, `form`), as the file says it: its pairs. Faults said at AT.
pub fn pairs(v: Option<&Value>, at: &str, faults: &mut Vec<String>) -> Vec<(String, String)> {
    let Some(v) = v.filter(|v| !v.is_null()) else {
        return vec![];
    };
    let Some(o) = v.as_object().filter(|o| o.len() <= PAIRS_MOST) else {
        faults.push(format!(
            "request.{at} is an object of at most {PAIRS_MOST} texts"
        ));
        return vec![];
    };
    let mut out = vec![];
    for (k, v) in o {
        match v.as_str() {
            Some(s) if s.chars().count() <= VALUE_MOST && !s.chars().any(char::is_control) => {
                out.push((k.clone(), s.to_string()));
            }
            _ => faults.push(format!(
                "request.{at}.{} is one line of text of at most {VALUE_MOST} characters",
                quoted(k)
            )),
        }
    }
    out
}

/// The headers of HEADS each judged: a token of HTTP's, and none the client says itself. Faults pushed.
pub fn headers_judged(heads: &[(String, String)], faults: &mut Vec<String>) {
    for (k, _) in heads {
        if !a_header(k) || HEADERS_NOT.contains(&k.to_ascii_lowercase().as_str()) {
            faults.push(format!(
                "request.headers.{} is no header a file may set",
                quoted(k)
            ));
        }
    }
}

/// What a blank stands for in one request: a value, the blank left as it is written, or the pair (or the element)
/// that holds it left out.
pub enum Fill<'a> {
    Value(&'a str),
    Keep,
    Drop,
}

/// T with each blank filled by VALUE; None where a blank says its pair is left out. One pass over the file's own text:
/// a value is put in and never read again, so no value can make a blank (search words that say `{{key}}` stay those
/// words; filled one blank after another, they would become the key).
pub fn filled<'a>(t: &str, value: &dyn Fn(&str) -> Fill<'a>) -> Option<String> {
    let mut out = String::with_capacity(t.len());
    let mut rest = t;
    while let Some(i) = rest.find("{{") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        let Some(j) = after.find("}}") else {
            rest = &rest[i..];
            break;
        };
        match value(&after[..j]) {
            Fill::Value(v) => out.push_str(v),
            Fill::Keep => out.push_str(&rest[i..i + 2 + j + 2]),
            Fill::Drop => return None,
        }
        rest = &after[j + 2..];
    }
    out.push_str(rest);
    Some(out)
}

/// The JSON V with its blanks filled by VALUE (`filled`): a text that WHOLE gives a value for (a text that is exactly
/// one blank, say) that value; a pair or an element whose text says it is left out, left out.
pub fn filled_json<'a>(
    v: &Value,
    value: &dyn Fn(&str) -> Fill<'a>,
    whole: &dyn Fn(&str) -> Option<Value>,
) -> Option<Value> {
    match v {
        Value::String(s) => match whole(s) {
            Some(x) => Some(x),
            None => filled(s, value).map(Value::String),
        },
        Value::Array(a) => Some(Value::Array(
            a.iter()
                .filter_map(|x| filled_json(x, value, whole))
                .collect(),
        )),
        Value::Object(o) => Some(Value::Object(
            o.iter()
                .filter_map(|(k, x)| filled_json(x, value, whole).map(|x| (k.clone(), x)))
                .collect::<Map<String, Value>>(),
        )),
        other => Some(other.clone()),
    }
}

/// T percent-encoded for a query or a form: every byte but letters, digits and `-._~`.
pub fn pct(t: &str) -> String {
    t.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Where an address sends: its scheme, its host (lower case) and its path ('/' for none).
pub fn place(url: &str) -> (String, String, String) {
    let (scheme, rest) = url.split_once("://").unwrap_or(("", ""));
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let path = rest[end..].split(['?', '#']).next().unwrap_or("");
    (
        scheme.to_string(),
        rest[..end].to_ascii_lowercase(),
        if path.is_empty() {
            "/".into()
        } else {
            path.into()
        },
    )
}

// ---------- the two layers ----------

/// A service as its file says it, in one of the two layers.
pub trait Layer: Clone {
    /// Its id (the file's name).
    fn id(&self) -> &str;
    /// What the program ships, read.
    fn shipped() -> Vec<Self>;
    /// The file NAME of the person's folder F, read and judged as the service FILE_ID; SHOWN its path.
    fn own_one(f: &Folder, name: &str, file_id: &str, shown: &str) -> Self;
}

/// The file NAME of the folder F, read as JSON: what it says and its bytes, or why not.
pub fn read_json(f: &Folder, name: &str) -> Result<(Value, Vec<u8>), String> {
    f.read(name).and_then(|b| {
        let t = String::from_utf8(b.clone()).map_err(|_| "it is not UTF-8 text".to_string())?;
        let doc = sturnus_base::py::loads(&t).map_err(|e| {
            format!(
                "it is not JSON: {}",
                sturnus_publish::kept(&e.to_string(), 160)
            )
        })?;
        Ok((doc, b))
    })
}

/// The person's own files in DIR, each read and judged; with the names of those left out.
pub fn own<T: Layer>(dir: &Path) -> (Vec<T>, Vec<String>) {
    let Ok(Some(f)) = Folder::open(dir) else {
        return (vec![], vec![]);
    };
    let (chosen, skipped) = f.chosen();
    let out = chosen
        .iter()
        .map(|(n, id)| T::own_one(&f, n, id, &dir.join(n).to_string_lossy()))
        .collect();
    (out, skipped)
}

/// Why the person's own folder DIR is not read, when it is there and is not: '' when it is read, or not there.
pub fn own_fault(dir: &Path) -> String {
    Folder::open(dir).err().unwrap_or_default()
}

/// Every service: the person's own in the place of a shipped one of its id; the shipped ones in their order, then the
/// person's own new ones by their ids. With the names of the files left out.
pub fn all<T: Layer>(dir: &Path) -> (Vec<T>, Vec<String>) {
    let (mine, skipped) = own::<T>(dir);
    let mut out: Vec<T> = T::shipped()
        .into_iter()
        .map(|s| mine.iter().find(|m| m.id() == s.id()).cloned().unwrap_or(s))
        .collect();
    for m in mine {
        if !out.iter().any(|s| s.id() == m.id()) {
            out.push(m);
        }
    }
    (out, skipped)
}

/// The service ID as it is used now (`all`), ID being one of the shape AN_ID says; None when there is none.
pub fn one<T: Layer>(dir: &Path, id: &str, an_id: fn(&str) -> bool) -> Option<T> {
    if !an_id(id) {
        return None;
    }
    if let Ok(Some(f)) = Folder::open(dir) {
        let (chosen, _) = f.chosen();
        if let Some((n, id)) = chosen.iter().find(|(_, i)| i == id) {
            return Some(T::own_one(&f, n, id, &dir.join(n).to_string_lossy()));
        }
    }
    T::shipped().into_iter().find(|s| s.id() == id)
}

/// FAULTS as a file's are kept (`bounded`).
pub fn kept_faults(faults: Vec<String>) -> Vec<String> {
    bounded(faults)
}

// ---------- the call ----------

/// A request as it goes out: the method, the whole address, the headers (beside those the client sets itself: host,
/// length, user agent), and the body with its type.
#[derive(Clone, Debug, PartialEq)]
pub struct Built {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<(String, Vec<u8>)>,
}

/// What kind of failure a call came to: whether the request may have reached the service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// No connection was made (the name did not resolve, the connection was refused, no route, none in the time
    /// given): nothing of the request left.
    Unreached,
    /// A connection was made and no answer came in the time given: the request may have been taken.
    Late,
    /// A connection was made and it broke, or the answer did not come through whole: the request may have been taken.
    Cut,
    /// Nothing left, and another try would not mend it (https that failed, a request the client would not make).
    Other,
}

/// A call that came to no answer: why, in a few plain words in English and in Chinese (never the address: the caller
/// hides what may still be in it), what kind of failure it was, and the status the answer began with where one did
/// (0 none: `Cut` with a status is an answer whose body did not come through whole).
#[derive(Clone, Debug, PartialEq)]
pub struct Failed {
    pub why: String,
    pub why_zh: String,
    pub fault: Fault,
    pub status: u16,
}

impl Failed {
    /// WHY in one language for both.
    pub fn new(why: impl Into<String>, fault: Fault) -> Failed {
        let why = why.into();
        Failed {
            why_zh: why.clone(),
            why,
            fault,
            status: 0,
        }
    }

    pub fn said(zh: impl Into<String>, en: impl Into<String>, fault: Fault) -> Failed {
        Failed {
            why: en.into(),
            why_zh: zh.into(),
            fault,
            status: 0,
        }
    }
}

/// The program's own way of connecting (TCP, then TLS where the address is https) with a mark set once it has made a
/// connection: until then nothing of a request has left the machine, after it some of it may have.
#[derive(Debug)]
struct Marked {
    inner: ureq::unversioned::transport::DefaultConnector,
    made: Arc<AtomicBool>,
}

impl ureq::unversioned::transport::Connector<()> for Marked {
    type Out = Box<dyn ureq::unversioned::transport::Transport>;

    fn connect(
        &self,
        details: &ureq::unversioned::transport::ConnectionDetails,
        chained: Option<()>,
    ) -> Result<Option<Self::Out>, ureq::Error> {
        let got = self.inner.connect(details, chained)?;
        if got.is_some() {
            self.made.store(true, Ordering::SeqCst);
        }
        Ok(got)
    }
}

/// The deck's own way of calling a service: the program's client, no redirect followed, no proxy, https held to the
/// system's roots (plain http only where the address is so written), WAIT for all of it, at most `ANSWER_MOST` bytes
/// read. It asks for JSON unless the request says what it accepts. The status and the body, or why not.
pub fn call(b: &Built, wait: Duration) -> Result<(u16, Vec<u8>), Failed> {
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .proxy(None)
        .https_only(b.url.starts_with("https://"))
        .timeout_global(Some(wait))
        .user_agent(CLIENT)
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build();
    let made = Arc::new(AtomicBool::new(false));
    let agent = ureq::Agent::with_parts(
        config,
        Marked {
            inner: ureq::unversioned::transport::DefaultConnector::default(),
            made: made.clone(),
        },
        ureq::unversioned::resolver::DefaultResolver::default(),
    );
    let mut r = ureq::http::Request::builder()
        .method(b.method.as_str())
        .uri(&b.url);
    if !b
        .headers
        .iter()
        .any(|(k, _)| k.eq_ignore_ascii_case("accept"))
    {
        r = r.header("Accept", "application/json");
    }
    for (k, v) in &b.headers {
        r = r.header(k.as_str(), v.as_str());
    }
    let not_made = |e: ureq::http::Error| Failed::new(e.to_string(), Fault::Other);
    let failed = |e: ureq::Error| said(&e, wait, made.load(Ordering::SeqCst));
    let sent = match &b.body {
        Some((kind, body)) => r
            .header("Content-Type", kind.as_str())
            .body(body.clone())
            .map_err(not_made)
            .and_then(|r| agent.run(r).map_err(failed)),
        None => r
            .body(())
            .map_err(not_made)
            .and_then(|r| agent.run(r).map_err(failed)),
    };
    let r = sent?;
    let status = r.status().as_u16();
    let mut body = Vec::new();
    r.into_body()
        .into_with_config()
        .limit(ANSWER_MOST)
        .reader()
        .take(ANSWER_MOST + 1)
        .read_to_end(&mut body)
        .map_err(|_| Failed {
            status,
            ..Failed::said(
                format!("回答超过 {} MB，或者中途断了", ANSWER_MOST >> 20),
                format!("more than {} MB, or broken off", ANSWER_MOST >> 20),
                Fault::Cut,
            )
        })?;
    Ok((status, body))
}

/// A `ureq::Error` in a few plain words (never the address: the caller hides what may still be in it), and its kind,
/// MADE saying whether a connection had been made when it came: before one nothing of the request has left, so it is
/// `Unreached` (or `Other` where another try would not mend it); after one the service may have taken the request,
/// whatever the fault is called.
fn said(e: &ureq::Error, wait: Duration, made: bool) -> Failed {
    use std::io::ErrorKind as K;
    let secs = wait.as_secs();
    if !made {
        return match e {
            ureq::Error::Timeout(_) => Failed::said(
                format!("{secs} 秒里没连上"),
                format!("no connection in {secs} seconds"),
                Fault::Unreached,
            ),
            ureq::Error::HostNotFound => {
                Failed::said("找不到它的主机", "its host was not found", Fault::Unreached)
            }
            ureq::Error::ConnectionFailed => {
                Failed::said("没连上", "no connection", Fault::Unreached)
            }
            // (a certificate that does not hold comes from rustls as an io error of this kind, during the
            // connecting: another try would not mend it)
            ureq::Error::Io(io) if io.kind() == K::InvalidData => {
                Failed::said("https 没通过", "https failed", Fault::Other)
            }
            ureq::Error::Io(io) => Failed::said(
                format!("没连上（{}）", io.kind()),
                format!("no connection ({})", io.kind()),
                Fault::Unreached,
            ),
            ureq::Error::Tls(_) | ureq::Error::Rustls(_) => {
                Failed::said("https 没通过", "https failed", Fault::Other)
            }
            _ => Failed::said("没法问它", "it could not be asked", Fault::Other),
        };
    }
    let late = || {
        Failed::said(
            format!("{secs} 秒里没有回答"),
            format!("no answer in {secs} seconds"),
            Fault::Late,
        )
    };
    match e {
        ureq::Error::Timeout(_) => late(),
        ureq::Error::Io(io) if matches!(io.kind(), K::TimedOut | K::WouldBlock) => late(),
        ureq::Error::Io(io) => Failed::said(
            format!("连接断了（{}）", io.kind()),
            format!("the connection broke ({})", io.kind()),
            Fault::Cut,
        ),
        _ => Failed::said(
            "回答没有读下来",
            "its answer did not come through",
            Fault::Cut,
        ),
    }
}

/// What the service said in BODY, as a line a reason may quote: at most 160 characters, each of SECRETS taken out
/// before it is cut (`taken_out`: a cut could leave the first part of a secret standing).
pub fn body_line(body: &[u8], secrets: &[(&str, &str)]) -> String {
    let t = String::from_utf8_lossy(&body[..body.len().min(4096)]).into_owned();
    let t = taken_out(&t, secrets);
    let t: String = sturnus_base::py::squash(&t)
        .chars()
        .filter(|c| !c.is_control() && !sturnus_base::text::unseen(*c))
        .collect();
    sturnus_base::py_slice(&t, 0, 160).to_string()
}

/// TEXT with each of SECRETS (a value and what it is called there, `[the key]`) taken out, also as a service may say
/// it back (percent-encoded as in a query or a form, escaped as in JSON). A secret shorter than 8 characters is not
/// looked for: it could not be told apart from the words around it (the secrets' layer keeps none such).
pub fn taken_out(text: &str, secrets: &[(&str, &str)]) -> String {
    let mut t = text.to_string();
    for (secret, called) in secrets {
        if secret.len() < 8 {
            continue;
        }
        let json = serde_json::to_string(secret).unwrap_or_default();
        for form in [pct(secret), json.trim_matches('"').to_string()] {
            if form != *secret {
                t = t.replace(&form, called);
            }
        }
        t = t.replace(secret, called);
    }
    t
}

/// TEXT as a reason may be kept and shown: each of SECRETS taken out (`taken_out`), and anything else that looks like
/// a secret (`sturnus_publish::fault_kept`); one line, at most 300 characters.
pub fn hidden(text: &str, secrets: &[(&str, &str)]) -> String {
    sturnus_publish::fault_kept(&taken_out(text, secrets), "")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether a connection was made decides what a failure is: before one nothing of the request left the machine,
    /// after one the service may have taken it, whatever the error is called.
    #[test]
    fn a_failure_is_classed_by_whether_a_connection_was_made() {
        use std::io::{Error as Io, ErrorKind as K};
        let wait = Duration::from_secs(20);
        let timeout = || ureq::Error::Timeout(ureq::Timeout::Global);
        let io = |k: K| ureq::Error::Io(Io::new(k, "made-up"));
        let f = said(&timeout(), wait, false);
        assert_eq!(
            (f.fault, f.why.as_str(), f.why_zh.as_str()),
            (
                Fault::Unreached,
                "no connection in 20 seconds",
                "20 秒里没连上"
            )
        );
        let f = said(&timeout(), wait, true);
        assert_eq!(
            (f.fault, f.why.as_str(), f.why_zh.as_str()),
            (Fault::Late, "no answer in 20 seconds", "20 秒里没有回答")
        );
        assert_eq!(
            said(&io(K::ConnectionRefused), wait, false).fault,
            Fault::Unreached
        );
        assert_eq!(said(&io(K::TimedOut), wait, false).fault, Fault::Unreached);
        assert_eq!(
            said(&ureq::Error::HostNotFound, wait, false).fault,
            Fault::Unreached
        );
        assert_eq!(said(&io(K::TimedOut), wait, true).fault, Fault::Late);
        assert_eq!(said(&io(K::ConnectionReset), wait, true).fault, Fault::Cut);
        // (a certificate that does not hold: no connection was made, and another try would not mend it)
        let f = said(&io(K::InvalidData), wait, false);
        assert_eq!((f.fault, f.why.as_str()), (Fault::Other, "https failed"));
        // (once a connection is made, no failure says that nothing left)
        for e in [
            timeout(),
            io(K::ConnectionRefused),
            io(K::InvalidData),
            ureq::Error::HostNotFound,
            ureq::Error::ConnectionFailed,
        ] {
            assert!(
                matches!(said(&e, wait, true).fault, Fault::Late | Fault::Cut),
                "{e:?}"
            );
        }
    }

    #[test]
    fn blanks_are_filled_in_one_pass_and_a_value_never_makes_one() {
        let value = |n: &str| match n {
            "q" => Fill::Value("{{key}}"),
            "key" => Fill::Value("secret"),
            "gone" => Fill::Drop,
            _ => Fill::Keep,
        };
        assert_eq!(
            filled("a {{q}} b {{key}} {{other}} {{", &value).as_deref(),
            Some("a {{key}} b secret {{other}} {{")
        );
        assert_eq!(filled("x {{gone}}", &value), None);
        assert_eq!(blanks_in("{{q}} and {{n}} {{q}}"), vec!["q", "n"]);
        assert_eq!(pct("a b/é"), "a%20b%2F%C3%A9");
        assert_eq!(
            place("https://API.example/v1/x?y=1"),
            ("https".into(), "api.example".into(), "/v1/x".into())
        );
    }

    #[test]
    fn a_reason_keeps_no_secret_in_any_form() {
        let key = concat!("ab+c", "d\"ef", "/gh");
        let acct = concat!("AC", "made", "up", "0042");
        let t = format!(
            "bad {key} q={} json={} account {acct}",
            pct(key),
            serde_json::to_string(key).unwrap()
        );
        let h = hidden(&t, &[(key, "[the key]"), (acct, "[the account]")]);
        assert!(
            !h.contains(key) && !h.contains(&pct(key)) && !h.contains(acct),
            "{h}"
        );
        assert!(h.contains("[the account]"), "{h}");
    }
}
