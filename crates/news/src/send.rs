//! Send services as files (`sturnus.news.send/1`): an issue goes out by email or SMS through an HTTP service the file
//! describes; adding a service adds a file, no code.
//!
//! The same two layers and the same rules as a search service (`search`, what both share in `files`): what the program
//! **ships** (`crates/news/send/*.json`, carried in the program) and the person's **own** (`news/send/*.json` beside the
//! deck's settings), one of the person's own taking the place of a shipped one of its id; **a file of the person's own
//! is used only once the person switched it on** at the page, signed in, having been shown where it sends, and only for
//! its bytes as they are (their SHA-256, kept as `send:ID` among the switches), so that its key and its account are read
//! for nothing until then; a file with a key or an account is sent by https only; no redirect is followed.
//!
//! A file's request: `method` (`POST`), `url`, `headers`, `auth` (`{"basic": [user, password]}`, or left out), and a
//! body, `json` or `form`. Its blanks, and where each may stand:
//!
//! - `{{to}}` (one address or number: one request a recipient), `{{from}}`, `{{subject}}`, `{{html}}`, `{{text}}`: in
//!   the body;
//! - `{{once}}`, a random id made once for one message to one recipient and the same on a second try, for a service's
//!   idempotency header: in `headers` or the body;
//! - `{{key}}`: in `headers` and `auth` only, never in the address;
//! - `{{account}}` (a value of the service on this machine, kept as a secret like the key): in `headers`, `auth`, and
//!   in the **path** of `url`, never its host or query; it is letters, digits, `-` and `_` (64 at most) and goes in as
//!   it is.
//!
//! `ok`, where the file gives it, is the statuses that say the service took a message (each 200 to 299); left out, any
//! of 200 to 299 does. That a service took a message says nothing of its arriving.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Map, Value, json};
use sturnus_publish::platforms::{Folder, quoted};

use super::files::{self, Built, Fill, Layer, pct};

/// The format a send file says it is in.
pub const FORMAT: &str = "sturnus.news.send/1";
/// The blanks a request may hold.
pub const BLANKS: [&str; 8] = [
    "to", "from", "subject", "html", "text", "once", "key", "account",
];
/// What the program ships: (the id, the file). Each written against its service's documentation as it read on
/// 2026-12-17 (the file's `docs` names the page); none has been tried against its live service.
pub const SHIPPED: [(&str, &str); 3] = [
    ("postmark", include_str!("../send/postmark.json")),
    ("resend", include_str!("../send/resend.json")),
    ("twilio", include_str!("../send/twilio.json")),
];
/// How long a call is given.
pub const WAIT: Duration = Duration::from_secs(20);
/// Characters of an id: the name of its account among the secrets (`news_sendacct_ID`) is 40 at most.
pub const ID_MOST: usize = 22;
/// Characters of an account; of what a message is sent from; statuses in `ok`.
pub const ACCOUNT_MOST: usize = 64;
pub const FROM_MOST: usize = 200;
pub const OK_MOST: usize = 10;
/// Characters of a name, a line about a service, a label, a hint.
pub const NAME_MOST: usize = 60;
pub const ABOUT_MOST: usize = 300;
/// How many lines a file's request may be made of, and how many characters of them in all (`Service::written`): the
/// page shows every one whole before the file can be switched on, and a file with more is not usable.
pub const WRITTEN_MOST: usize = 40;
pub const WRITTEN_CHARS_MOST: usize = 4000;

/// The person's own send files: `news/send` beside the deck's settings.
pub fn own_folder() -> PathBuf {
    sturnus_base::paths::conf()
        .parent()
        .map(|p| p.join("news").join("send"))
        .unwrap_or_else(|| PathBuf::from("news/send"))
}

/// Whether ID may be a send service's id: a small letter or digit, then small letters, digits and `-`, `ID_MOST` at
/// most.
pub fn an_id(id: &str) -> bool {
    super::letter::a_service_id(id) && id.len() <= ID_MOST
}

/// The secret a service's key is kept under: `news_send_` and its id, `-` as `_`.
pub fn key_name(id: &str) -> String {
    format!("news_send_{}", id.replace('-', "_"))
}

/// The secret a service's account is kept under: `news_sendacct_` and its id, `-` as `_`. No id makes it the name of
/// a key (`news_send_...`): were it `news_send_ID_account`, a file named `ID-account` would have the account of ID
/// for its key, and send it wherever that file says.
pub fn account_name(id: &str) -> String {
    format!("news_sendacct_{}", id.replace('-', "_"))
}

/// What a service's switch is kept under among the switches (`nw_trust`), apart from the search services'.
pub fn switch_key(id: &str) -> String {
    format!("send:{id}")
}

/// Whether A may be a service's account: letters, digits, `-` and `_`, `ACCOUNT_MOST` at most.
pub fn an_account(a: &str) -> bool {
    !a.is_empty()
        && a.len() <= ACCOUNT_MOST
        && a.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// What a message is sent from, as it is kept: one line of at most `FROM_MOST` characters, nothing that shows nothing.
/// None for anything else ('' takes it away).
pub fn a_from(f: &str) -> Option<String> {
    sturnus_publish::one_line(f, FROM_MOST).filter(|t| !t.contains(['\r', '\n']))
}

/// A send service as its file says it, with where the file is, the SHA-256 of its bytes, and its faults.
#[derive(Clone, Debug, Default)]
pub struct Service {
    pub id: String,
    /// `email` or `sms`.
    pub kind: String,
    pub name: String,
    pub about: String,
    pub about_zh: String,
    pub docs: String,
    /// The labels of its key and its account, where it takes them; the label of what it sends from and a hint.
    pub key: Option<String>,
    pub account: Option<String>,
    pub from: Option<(String, String)>,
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    /// HTTP Basic: the user and the password, as the file writes them.
    pub auth: Option<(String, String)>,
    pub json: Option<Value>,
    pub form: Vec<(String, String)>,
    /// The statuses that say the service took a message (none given: any of 200 to 299).
    pub ok: Vec<u16>,
    pub raw: Map<String, Value>,
    pub layer: String,
    pub path: String,
    pub sha: String,
    pub faults: Vec<String>,
}

impl Service {
    pub fn usable(&self) -> bool {
        self.faults.is_empty()
    }

    pub fn own(&self) -> bool {
        self.layer == "own"
    }

    /// The blanks of its body, of its headers, of its `auth`, and of its address.
    fn blanks_by_place(&self) -> [(&'static str, Vec<String>); 4] {
        let mut body = vec![];
        if let Some(j) = &self.json {
            files::strings(j, &mut body);
        }
        body.extend(self.form.iter().map(|(_, v)| v.clone()));
        let names = |texts: &[String]| {
            let mut out: Vec<String> = vec![];
            for t in texts {
                for b in files::blanks_in(t) {
                    if !out.contains(&b) {
                        out.push(b);
                    }
                }
            }
            out
        };
        let heads: Vec<String> = self.headers.iter().map(|(_, v)| v.clone()).collect();
        let auth: Vec<String> = self
            .auth
            .iter()
            .flat_map(|(u, p)| [u.clone(), p.clone()])
            .collect();
        [
            ("body", names(&body)),
            ("headers", names(&heads)),
            ("auth", names(&auth)),
            ("url", files::blanks_in(&self.url)),
        ]
    }

    /// Every blank its request holds, wherever it stands, each once.
    pub fn blanks(&self) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for (_, bs) in self.blanks_by_place() {
            for b in bs {
                if !out.contains(&b) {
                    out.push(b);
                }
            }
        }
        out
    }

    /// Whether its request holds the blank B.
    pub fn uses(&self, b: &str) -> bool {
        self.blanks().iter().any(|x| x == b)
    }

    /// All that its request is made of, as the file writes it: `auth`, every header, pair of the form and value of
    /// the JSON, one line each and whole, a blank as it is written (`{{to}}`). First the lines the file writes out
    /// itself, wholly or beside a blank; then those that are nothing but one blank. This is what a person is shown
    /// before switching a file of their own on: a second recipient (`bcc`), an address the service calls back, a
    /// switch of the service's, the recipient sent under a second name too would otherwise ride along unseen beside
    /// an address that looks like the shipped file's. Nothing is cut or left out, so that nothing can hide behind a
    /// long value or a long list: a file whose request is more than `WRITTEN_MOST` lines or `WRITTEN_CHARS_MOST`
    /// characters of them is not usable at all (`read_doc`), and its address holds a host and a path and nothing
    /// more (`url_judged`: no query). A value with a control character, or one that begins or ends with a space, is
    /// shown as JSON writes it.
    pub fn written(&self) -> Vec<String> {
        fn one_blank(t: &str) -> bool {
            t.len() > 4
                && t.starts_with("{{")
                && t.ends_with("}}")
                && t[2..t.len() - 2].bytes().all(|b| b.is_ascii_lowercase())
        }
        fn shown(t: &str) -> String {
            if t.chars().any(char::is_control) || t != t.trim() || t.is_empty() {
                Value::String(t.to_string()).to_string()
            } else {
                t.to_string()
            }
        }
        // (each line, and whether it is nothing but one blank)
        fn leaves(v: &Value, at: &str, out: &mut Vec<(String, bool)>) {
            match v {
                Value::Object(o) if !o.is_empty() => {
                    for (k, x) in o {
                        let at = if at.is_empty() {
                            shown(k)
                        } else {
                            format!("{at}.{}", shown(k))
                        };
                        leaves(x, &at, out);
                    }
                }
                Value::Array(a) if !a.is_empty() => {
                    for (i, x) in a.iter().enumerate() {
                        leaves(x, &format!("{at}[{i}]"), out);
                    }
                }
                Value::String(t) => out.push((format!("{at} = {}", shown(t)), one_blank(t))),
                other => out.push((format!("{at} = {other}"), false)),
            }
        }
        let mut out: Vec<(String, bool)> = vec![];
        if let Some((u, p)) = &self.auth {
            out.push((
                format!("auth basic: {}:{}", shown(u), shown(p)),
                one_blank(u) && one_blank(p),
            ));
        }
        for (k, v) in &self.headers {
            out.push((format!("header {}: {}", shown(k), shown(v)), one_blank(v)));
        }
        for (k, v) in &self.form {
            out.push((format!("{} = {}", shown(k), shown(v)), one_blank(v)));
        }
        if let Some(j) = &self.json {
            leaves(j, "", &mut out);
        }
        // (what the file writes out itself first; the order kept otherwise)
        out.sort_by_key(|(_, blank)| *blank);
        out.into_iter().map(|(line, _)| line).collect()
    }

    /// Where it sends: the scheme, the host and the path of its address (`{{account}}` as it is written).
    pub fn place(&self) -> (String, String, String) {
        files::place(&self.url)
    }
}

impl Layer for Service {
    fn id(&self) -> &str {
        &self.id
    }

    fn shipped() -> Vec<Service> {
        shipped()
    }

    fn own_one(f: &Folder, name: &str, file_id: &str, shown: &str) -> Service {
        match files::read_json(f, name) {
            Ok((doc, b)) => read_doc(&doc, file_id, "own", shown, &b),
            Err(w) => Service {
                id: file_id.to_string(),
                layer: "own".into(),
                path: shown.to_string(),
                faults: files::kept_faults(vec![w]),
                ..Service::default()
            },
        }
    }
}

/// A label of the file's (`key`, `account`, `from`): None when it is left out; else its `label` (USUAL where none is
/// given) and its `hint`. Faults said at K.
fn labelled(
    o: &Map<String, Value>,
    k: &str,
    usual: &str,
    faults: &mut Vec<String>,
) -> Option<(String, String)> {
    match o.get(k) {
        None | Some(Value::Null) | Some(Value::Bool(false)) => None,
        Some(Value::Object(x)) => {
            let label = x.get("label").and_then(Value::as_str).unwrap_or(usual);
            let hint = x.get("hint").and_then(Value::as_str).unwrap_or("");
            match (
                sturnus_publish::one_line(label, NAME_MOST).filter(|l| !l.is_empty()),
                sturnus_publish::one_line(hint, FROM_MOST),
            ) {
                (Some(l), Some(h)) => Some((l, h)),
                _ => {
                    faults.push(format!(
                        "{k}.label is one line of at most {NAME_MOST} characters, {k}.hint of at most {FROM_MOST}"
                    ));
                    None
                }
            }
        }
        Some(_) => {
            faults.push(format!("{k} is an object: {{\"label\": …}}, or left out"));
            None
        }
    }
}

/// Where each blank may stand.
fn may_stand(blank: &str, place: &str) -> bool {
    match blank {
        "to" | "from" | "subject" | "html" | "text" => place == "body",
        "once" => place == "body" || place == "headers",
        "key" => place == "headers" || place == "auth",
        "account" => place == "headers" || place == "auth" || place == "url",
        _ => false,
    }
}

/// The address URL of a send file judged: a whole http or https address of ASCII, no `#`, no `?` (a query would be
/// a part of the request that the page does not show: what a request carries stands in its headers and its body, all
/// of which is shown, `Service::written`), and no blank but `{{account}}` in its path. The address, or why not.
fn url_judged(url: &str) -> Result<String, String> {
    let probe = url.replace("{{account}}", "account");
    let Some(whole) = sturnus_publish::a_link(&probe).filter(|u| u.is_ascii()) else {
        return Err("request.url is a whole http or https address".into());
    };
    if whole.contains('#') {
        return Err("request.url has no #".into());
    }
    if probe.contains("{{") || probe.contains("}}") {
        let other: Vec<String> = files::blanks_in(url)
            .into_iter()
            .filter(|b| b != "account")
            .collect();
        return Err(if other.iter().any(|b| b == "key") {
            "{{key}} never stands in request.url: put it in headers or auth".into()
        } else {
            "request.url holds no blank but {{account}}, in its path".into()
        });
    }
    let rest = url.split_once("://").map_or("", |(_, r)| r);
    let host_end = rest.find(['/', '?']).unwrap_or(rest.len());
    if rest[..host_end].contains("{{") {
        return Err("{{account}} stands only in the path of request.url".into());
    }
    if url.contains('?') {
        return Err(
            "request.url has no ? (no query): what a request carries stands in its headers and its body, where all of it is shown"
                .into(),
        );
    }
    Ok(url.to_string())
}

/// What a send file says, read: the service, with every fault of it (none: it can be used). FILE_ID is the id its
/// file's name gives it; BYTES the file's bytes (their SHA-256 is what the person's switch holds for).
pub fn read_doc(doc: &Value, file_id: &str, layer: &str, path: &str, bytes: &[u8]) -> Service {
    let mut faults: Vec<String> = vec![];
    let mut s = Service {
        id: file_id.to_string(),
        layer: layer.to_string(),
        path: path.to_string(),
        sha: files::sha256_hex(bytes),
        ..Service::default()
    };
    let Some(o) = doc.as_object() else {
        s.faults = vec!["the file is not a JSON object".into()];
        return s;
    };
    s.raw = o.clone();
    match o.get("format").and_then(Value::as_str) {
        Some(FORMAT) => {}
        Some(f) if f.starts_with("sturnus.news.send/") => faults.push(format!(
            "format {} is not one this version reads ({FORMAT})",
            quoted(f)
        )),
        _ => faults.push(format!("format is \"{FORMAT}\"")),
    }
    if !an_id(file_id) {
        faults.push(format!(
            "the file's name is an id: a small letter or digit, then small letters, digits and -, {ID_MOST} at most"
        ));
    }
    match o.get("id").and_then(Value::as_str) {
        Some(id) if id == file_id => {}
        Some(id) => faults.push(format!(
            "id {} is not the file's name ({file_id}.json)",
            quoted(id)
        )),
        None => faults.push("id is needed: the file's name without .json".into()),
    }
    match o.get("kind").and_then(Value::as_str) {
        Some(k @ ("email" | "sms")) => s.kind = k.to_string(),
        _ => faults.push("kind is \"email\" or \"sms\"".into()),
    }
    let one = |k: &str, most: usize, needed: bool, faults: &mut Vec<String>| -> String {
        match o.get(k) {
            Some(Value::String(t))
                if sturnus_publish::one_line(t, most).as_deref() == Some(t.trim()) =>
            {
                t.trim().to_string()
            }
            None | Some(Value::Null) if !needed => String::new(),
            _ => {
                faults.push(format!("{k} is one line of at most {most} characters"));
                String::new()
            }
        }
    };
    s.name = one("name", NAME_MOST, true, &mut faults);
    if s.name.is_empty() && !faults.iter().any(|f| f.starts_with("name ")) {
        faults.push("name is needed".into());
    }
    s.about = one("about", ABOUT_MOST, false, &mut faults);
    s.about_zh = one("about_zh", ABOUT_MOST, false, &mut faults);
    let docs = one("docs", sturnus_publish::LINK_MOST, false, &mut faults);
    if docs.is_empty() || (docs.starts_with("https://") && sturnus_publish::a_link(&docs).is_some())
    {
        s.docs = docs;
    } else {
        faults.push("docs is the https address of the service's documentation".into());
    }
    s.key = labelled(o, "key", "API key", &mut faults).map(|(l, _)| l);
    s.account = labelled(o, "account", "Account", &mut faults).map(|(l, _)| l);
    s.from = labelled(o, "from", "From", &mut faults);
    match o.get("request") {
        Some(Value::Object(r)) => {
            match r.get("method").and_then(Value::as_str) {
                Some("POST") => s.method = "POST".into(),
                _ => faults.push("request.method is POST".into()),
            }
            match url_judged(r.get("url").and_then(Value::as_str).unwrap_or("")) {
                Ok(u) => s.url = u,
                Err(f) => faults.push(f),
            }
            if r.get("query").is_some_and(|q| !q.is_null()) {
                faults.push(
                    "request.query is not read in a send file: a message goes in its body".into(),
                );
            }
            s.headers = files::pairs(r.get("headers"), "headers", &mut faults);
            files::headers_judged(&s.headers, &mut faults);
            s.form = files::pairs(r.get("form"), "form", &mut faults);
            match r.get("json") {
                None | Some(Value::Null) => {}
                Some(j) if j.is_object() || j.is_array() => {
                    if j.to_string().len() > 16 << 10 {
                        faults.push("request.json is 16 KB at most".into());
                    } else {
                        s.json = Some(j.clone());
                    }
                }
                Some(_) => faults.push("request.json is an object or a list".into()),
            }
            if s.json.is_some() != s.form.is_empty() {
                faults.push("request has a body: json or form, one of them".into());
            }
            match r.get("auth") {
                None | Some(Value::Null) => {}
                Some(Value::Object(a)) if a.len() == 1 && a.contains_key("basic") => {
                    let two: Vec<&str> = a["basic"]
                        .as_array()
                        .map(|l| l.iter().filter_map(Value::as_str).collect())
                        .unwrap_or_default();
                    let line = |t: &str| {
                        t.chars().count() <= files::VALUE_MOST && !t.chars().any(char::is_control)
                    };
                    match two.as_slice() {
                        [u, p]
                            if a["basic"].as_array().is_some_and(|l| l.len() == 2)
                                && line(u)
                                && line(p)
                                && !u.contains(':') =>
                        {
                            s.auth = Some((u.to_string(), p.to_string()));
                        }
                        _ => faults.push(
                            "auth.basic is two texts, the user (no :) and the password".into(),
                        ),
                    }
                    if s.headers
                        .iter()
                        .any(|(k, _)| k.eq_ignore_ascii_case("authorization"))
                    {
                        faults.push("request has auth or an Authorization header, not both".into());
                    }
                }
                Some(_) => faults.push("auth is {\"basic\": [user, password]}, or left out".into()),
            }
        }
        _ => {
            faults.push("request is an object: method, url, headers, auth, and json or form".into())
        }
    }
    match o.get("ok") {
        None | Some(Value::Null) => {}
        Some(Value::Array(a))
            if !a.is_empty()
                && a.len() <= OK_MOST
                && a.iter()
                    .all(|x| x.as_u64().is_some_and(|n| (200..=299).contains(&n))) =>
        {
            s.ok = a
                .iter()
                .filter_map(Value::as_u64)
                .map(|n| n as u16)
                .collect();
        }
        Some(_) => faults.push(format!(
            "ok is a list of 1 to {OK_MOST} statuses from 200 to 299, or left out (any of them)"
        )),
    }
    // (the blanks: only these, each where it may stand, and each asked for where it is used)
    for (place, names) in s.blanks_by_place() {
        for b in names {
            if !BLANKS.contains(&b.as_str()) {
                faults.push(format!(
                    "{{{{{}}}}} is no blank: the blanks are {}",
                    quoted(&b).trim_matches('"'),
                    BLANKS.map(|b| format!("{{{{{b}}}}}")).join(", ")
                ));
            } else if !may_stand(&b, place) && place != "url" {
                faults.push(format!(
                    "{{{{{b}}}}} does not stand in {}: {}",
                    if place == "body" {
                        "the body".to_string()
                    } else {
                        format!("request.{place}")
                    },
                    match b.as_str() {
                        "key" => "it stands in headers or auth only",
                        "account" => "it stands in headers, auth, or the path of url",
                        "once" => "it stands in headers or the body",
                        _ => "it stands in the body",
                    }
                ));
            }
        }
    }
    let used = s.blanks();
    let has = |b: &str| used.iter().any(|x| x == b);
    for (blank, asked, what) in [
        ("key", s.key.is_some(), "key"),
        ("account", s.account.is_some(), "account"),
        ("from", s.from.is_some(), "from"),
    ] {
        if asked && !has(blank) {
            faults.push(format!(
                "{what} is asked for and {{{{{blank}}}}} stands nowhere in the request"
            ));
        }
        if !asked && has(blank) {
            faults.push(format!(
                "{{{{{blank}}}}} stands in the request and no {what} is asked for (\"{what}\": {{\"label\": …}})"
            ));
        }
    }
    if !has("to") {
        faults.push("{{to}}, the recipient, stands nowhere in the request".into());
    }
    match s.kind.as_str() {
        "email" if !has("subject") || !(has("html") || has("text")) => faults
            .push("an email service's request holds {{subject}}, and {{html}} or {{text}}".into()),
        "sms" if !has("text") => faults.push("an SMS service's request holds {{text}}".into()),
        "sms" if has("subject") || has("html") => {
            faults.push("an SMS has no {{subject}} and no {{html}}".into())
        }
        _ => {}
    }
    if (s.key.is_some() || s.account.is_some())
        && !s.url.is_empty()
        && !s.url.starts_with("https://")
    {
        faults.push("a service with a key or an account is called by https only".into());
    }
    // (all its request is made of is shown whole before it can be switched on: little enough to be read)
    let written = s.written();
    let chars: usize = written.iter().map(|l| l.chars().count()).sum();
    if written.len() > WRITTEN_MOST || chars > WRITTEN_CHARS_MOST {
        faults.push(format!(
            "request is made of {} lines ({chars} characters): {WRITTEN_MOST} lines and {WRITTEN_CHARS_MOST} characters at most, so that all of them can be shown and read",
            written.len(),
        ));
    }
    s.faults = files::kept_faults(faults);
    s
}

/// What the program ships, read.
pub fn shipped() -> Vec<Service> {
    SHIPPED
        .iter()
        .map(|(id, text)| {
            let doc = sturnus_base::py::loads(text).unwrap_or(Value::Null);
            read_doc(&doc, id, "shipped", "", text.as_bytes())
        })
        .collect()
}

/// Every send service (`files::all`), with the names of the person's files left out.
pub fn all(dir: &Path) -> (Vec<Service>, Vec<String>) {
    files::all(dir)
}

/// The service ID as it is used now; None when there is none.
pub fn one(dir: &Path, id: &str) -> Option<Service> {
    files::one(dir, id, an_id)
}

/// Why the person's own folder DIR is not read, when it is there and is not.
pub fn own_fault(dir: &Path) -> String {
    files::own_fault(dir)
}

// ---------- a request ----------

/// One message to one recipient, as its blanks are filled: the recipient, what it is sent from, the subject, the
/// HTML and the plain text (an SMS has only the text), and the id made once for it (`{{once}}`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Message {
    pub to: String,
    pub from: String,
    pub subject: String,
    pub html: String,
    pub text: String,
    pub once: String,
}

/// A send service ready to send: the service, its key and account where it takes them, what it sends from.
#[derive(Clone, Debug)]
pub struct Ready {
    pub service: Service,
    pub key: Option<String>,
    pub account: Option<String>,
    pub from: String,
}

/// What a call came back with: the status and the body, or why it came to no answer and of what kind
/// (`files::Fault`).
pub type Posted = Result<(u16, Vec<u8>), files::Failed>;
/// How a message's request is sent: the deck's own client (`post`), or a test's.
pub type Post = std::sync::Arc<dyn Fn(&Built, Duration) -> Posted + Send + Sync>;

/// The deck's own way of sending a message's request (`files::call`).
pub fn post(b: &Built, wait: Duration) -> Posted {
    files::call(b, wait)
}

/// The value of HTTP Basic for USER and PASSWORD: `Basic` and their base64.
pub fn basic(user: &str, password: &str) -> String {
    use base64::Engine;
    format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(format!("{user}:{password}"))
    )
}

/// The request S makes for the message M with KEY and ACCOUNT (a blank of either left as written where none is
/// given): the `Authorization` of `auth` first, then the file's headers; the body as JSON, or as a form whose pairs
/// are percent-encoded. One request has one recipient, whatever the file does with `{{to}}`.
pub fn request(s: &Service, m: &Message, key: Option<&str>, account: Option<&str>) -> Built {
    let value = |name: &str| match name {
        "to" => Fill::Value(&m.to),
        "from" => Fill::Value(&m.from),
        "subject" => Fill::Value(&m.subject),
        "html" => Fill::Value(&m.html),
        "text" => Fill::Value(&m.text),
        "once" => Fill::Value(&m.once),
        "key" => key.map_or(Fill::Keep, Fill::Value),
        "account" => account.map_or(Fill::Keep, Fill::Value),
        _ => Fill::Keep,
    };
    let filled = |t: &str| files::filled(t, &value).unwrap_or_default();
    let mut headers: Vec<(String, String)> = vec![];
    if let Some((u, p)) = &s.auth {
        headers.push(("Authorization".into(), basic(&filled(u), &filled(p))));
    }
    headers.extend(s.headers.iter().map(|(k, v)| (k.clone(), filled(v))));
    let body = if let Some(j) = &s.json {
        files::filled_json(j, &value, &|_| None)
            .map(|j| ("application/json".to_string(), j.to_string().into_bytes()))
    } else {
        Some((
            "application/x-www-form-urlencoded".to_string(),
            s.form
                .iter()
                .map(|(k, v)| format!("{}={}", pct(k), pct(&filled(v))))
                .collect::<Vec<_>>()
                .join("&")
                .into_bytes(),
        ))
    };
    Built {
        method: s.method.clone(),
        url: filled(&s.url),
        headers,
        body,
    }
}

/// A service as the page is given it: what its file says of itself, whether it can be used, its key and its account
/// (set or not, never their values), for one of the person's own where it sends, the blanks, and whether it is
/// switched on for its bytes as they are (TRUSTED). And only to a browser signed in (SIGNED: what the service sends
/// from; None for any other reader, a paired phone say): what it sends from, and for one of the person's own all its
/// request is made of (`written`) and the path of its address (any other reader is given `/…`): a file may write out
/// a recipient or a token of its own, in a value or in the path.
pub fn view(
    s: &Service,
    key_set: bool,
    account_set: bool,
    signed: Option<&str>,
    trusted: bool,
) -> Value {
    let (scheme, host, path) = s.place();
    let shown = |b: &str| s.uses(b);
    let written = if s.own() && signed.is_some() {
        s.written()
    } else {
        vec![]
    };
    json!({
        "id": s.id, "kind": s.kind, "name": s.name, "about": s.about, "about_zh": s.about_zh, "docs": s.docs,
        "layer": s.layer, "path": s.path, "faults": s.faults, "usable": s.usable(), "sha": s.sha,
        "key": s.key.is_some(), "key_label": s.key.clone().unwrap_or_default(), "key_set": key_set,
        "account": s.account.is_some(), "account_label": s.account.clone().unwrap_or_default(),
        "account_set": account_set,
        "from": s.from.is_some(), "from_label": s.from.as_ref().map(|f| f.0.clone()).unwrap_or_default(),
        "from_hint": s.from.as_ref().map(|f| f.1.clone()).unwrap_or_default(),
        "from_value": signed, "from_set": signed.is_some_and(|f| !f.is_empty()),
        "sends": {"method": s.method, "scheme": scheme, "host": host,
                  "path": if signed.is_some() || !s.own() { path } else { "/…".to_string() }, "what": s.blanks(),
                  "written": written,
                  "key_in": if s.auth.is_some() && shown("key") { "auth" } else if shown("key") { "header" } else { "" }},
        "trusted": !s.own() || trusted, "own": s.own(),
        "shadows": s.own() && shipped().iter().any(|x| x.id == s.id),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_files_are_without_fault() {
        let all = shipped();
        assert_eq!(all.len(), 3);
        for s in all {
            assert!(s.usable(), "{}: {:?}", s.id, s.faults);
            assert!(
                s.docs.starts_with("https://") && s.url.starts_with("https://"),
                "{}",
                s.id
            );
            assert!(
                s.key.is_some() && s.from.is_some() && !s.about_zh.is_empty(),
                "{}",
                s.id
            );
            assert!(an_id(&s.id) && account_name(&s.id).len() <= 40);
            assert!(sturnus_publish::secrets::a_name(&account_name(
                &"z".repeat(ID_MOST)
            )));
        }
    }

    #[test]
    fn an_account_and_a_from_have_their_shapes() {
        assert!(an_account(concat!("AC", "0123456789abcdef")) && an_account("a-b_c"));
        for bad in ["", "a b", "a/b", "a%2F", "ä", &"a".repeat(65)] {
            assert!(!an_account(bad), "{bad}");
        }
        assert_eq!(
            a_from(" News <news@mail.example> ").as_deref(),
            Some("News <news@mail.example>")
        );
        assert_eq!(a_from(&"x".repeat(201)), None);
    }
}
