//! Search services as files (`sturnus.news.search/1`): adding a service adds a file, no code.
//!
//! Two layers, as the publish plugin's platforms have them (`sturnus_publish::platforms`, whose careful reading of the
//! person's folder is used here: `Folder`, no link followed, bounded size, faults said one by one, unknown fields
//! kept): what the program **ships** (`crates/news/search/*.json`, carried in the program) and the person's **own**
//! (`news/search/*.json` beside the deck's settings), which take the place of a shipped one of their id. The file
//! that would be used and has a fault is listed with its faults and used for nothing.
//!
//! **A file of the person's own is used only after the person switched it on** at the page, signed in, having been
//! shown where it sends and what: the switch holds for the file's bytes (their SHA-256, `nw_trust`), so a file changed
//! since is off again, and its key is read from the secrets for nothing until it is switched on again (any session can
//! write the person's files, and such a file names an address the deck calls with a secret). A shipped file is the
//! program's words and needs only its key.
//!
//! No file may have the id of an agent's own search (`claude`, `codex`): a newsletter's source of that name is that
//! agent's search, never a file's.
//!
//! A request is built from the file's blanks, which stand only in values, never in the address (`{{q}}` the search
//! words, `{{n}}` how many are asked for, a value that is exactly `"{{n}}"` in `json` going as a number; `{{fresh}}`
//! the service's own word for how recent, from `fresh` by the days covered, the pair left out where the file has no
//! word; `{{since}}` the first day covered; `{{lang}}`; `{{key}}`; `{{model}}`, for a service that is a model given a
//! search tool, the model the person chose for it, else the one its file names), and sent by the program's own
//! client: 20 seconds, no redirect followed (one could carry the key elsewhere), at most 2 MB of an answer read as
//! JSON. A file with a key must have an `https` address. What the answer holds is read by the file's dotted paths
//! (`a.b.0.c`): at most 20 finds a call, a find's link a whole http(s) address, its texts cut to bounds. Why a service
//! refused reaches the page in one line, the key taken out. The sending itself is a function (`Send`): the deck's own,
//! or a test's.
//!
//! What a send file (`send`) reads and does the same way is shared with it (`files`): the two layers, the blanks, the
//! call, a reason with its secrets taken out.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Map, Value, json};
use sturnus_publish::platforms::{Folder, quoted};

use super::files::{self, Fill, Layer};
use super::{Why, why};

pub use super::files::{
    ANSWER_MOST, Built, CLIENT, PAIRS_MOST, VALUE_MOST, blanks_in, pct, sha256_hex,
};

/// The format a search file says it is in.
pub const FORMAT: &str = "sturnus.news.search/1";
/// The blanks a request may hold.
pub const BLANKS: [&str; 7] = ["q", "n", "fresh", "since", "lang", "key", "model"];
/// What the program ships: (the id, the file). Each only after its service's current documentation was read (the file's
/// `docs` names the page).
pub const SHIPPED: [(&str, &str); 4] = [
    ("brave", include_str!("../search/brave.json")),
    ("deepseek", include_str!("../search/deepseek.json")),
    ("tavily", include_str!("../search/tavily.json")),
    ("openrouter", include_str!("../search/openrouter.json")),
];
/// How long a call is given.
pub const WAIT: Duration = Duration::from_secs(20);
/// Finds of a call at most, and characters of a find's title, text, date and site.
pub const FINDS_MOST: usize = 20;
pub const TITLE_MOST: usize = 300;
pub const TEXT_MOST: usize = 600;
pub const WHEN_MOST: usize = 40;
pub const SITE_MOST: usize = 80;
/// Characters of a name, a line about a service, a label, a word of `fresh`, a dotted path.
pub const NAME_MOST: usize = 60;
pub const ABOUT_MOST: usize = 300;
pub const PATH_MOST: usize = 200;

/// The person's own search files: `news/search` beside the deck's settings.
pub fn own_folder() -> PathBuf {
    sturnus_base::paths::conf()
        .parent()
        .map(|p| p.join("news").join("search"))
        .unwrap_or_else(|| PathBuf::from("news/search"))
}

/// Whether ID may be a search service's id (`letter::a_service_id`): 28 characters at most, so that the name of its
/// key among the secrets (`news_search_ID`) is one.
pub fn an_id(id: &str) -> bool {
    super::letter::a_service_id(id)
}

/// The secret a service's key is kept under: `news_search_` and its id, `-` as `_`.
pub fn secret_name(id: &str) -> String {
    format!("news_search_{}", id.replace('-', "_"))
}

/// Where an answer's parts are, as dotted paths.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paths {
    pub items: String,
    pub title: String,
    pub url: String,
    pub text: String,
    pub when: String,
    pub image: String,
    pub site: String,
}

/// A search service as its file says it, with where the file is, the SHA-256 of its bytes, and its faults.
#[derive(Clone, Debug, Default)]
pub struct Service {
    pub id: String,
    pub name: String,
    pub about: String,
    /// The same line in Chinese, where the file gives one (the page in Chinese shows it).
    pub about_zh: String,
    pub docs: String,
    /// The label of its key, where it takes one.
    pub key: Option<String>,
    /// Where it is a model given a search tool (`{{model}}`): the label of the person's choice of model, and the model
    /// used where none is chosen.
    pub model: Option<(String, String)>,
    /// The same label in Chinese, where the file gives one (`model.label_zh`; the page in Chinese shows it).
    pub model_label_zh: String,
    pub method: String,
    pub url: String,
    pub query: Vec<(String, String)>,
    pub headers: Vec<(String, String)>,
    pub json: Option<Value>,
    pub form: Vec<(String, String)>,
    /// Its words for how recent: (`day` | `week` | `month`, the word).
    pub fresh: Vec<(String, String)>,
    pub read: Paths,
    /// The file as it was read.
    pub raw: Map<String, Value>,
    /// `shipped` or `own`, and the file's path (for one shipped: none, it is carried in the program).
    pub layer: String,
    pub path: String,
    pub sha: String,
    pub faults: Vec<String>,
}

impl Service {
    /// Whether its file has no fault.
    pub fn usable(&self) -> bool {
        self.faults.is_empty()
    }

    pub fn own(&self) -> bool {
        self.layer == "own"
    }

    /// Every blank its request holds, wherever it stands.
    pub fn blanks(&self) -> Vec<String> {
        let mut texts: Vec<&str> = vec![];
        for (_, v) in self.query.iter().chain(&self.headers).chain(&self.form) {
            texts.push(v);
        }
        let mut json_texts = vec![];
        if let Some(j) = &self.json {
            files::strings(j, &mut json_texts);
        }
        let mut out = vec![];
        for t in texts
            .into_iter()
            .chain(json_texts.iter().map(String::as_str))
        {
            for b in blanks_in(t) {
                if !out.contains(&b) {
                    out.push(b);
                }
            }
        }
        out
    }

    /// Where it sends: the scheme, the host and the path of its address.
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
        own_one(f, name, file_id, shown)
    }
}

/// Whether P is a dotted path: 1 to 8 parts of letters, digits, `_` and `-`.
fn a_path(p: &str) -> bool {
    !p.is_empty()
        && p.len() <= PATH_MOST
        && p.split('.').count() <= 8
        && p.split('.').all(|s| {
            !s.is_empty()
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        })
}

/// What a search file says, read: the service, with every fault of it (none: it can be used). FILE_ID is the id its
/// file's name gives it; BYTES the file's bytes (their SHA-256 is what the person's switch holds for).
pub fn read_doc(doc: &Value, file_id: &str, layer: &str, path: &str, bytes: &[u8]) -> Service {
    let mut faults: Vec<String> = vec![];
    let mut s = Service {
        id: file_id.to_string(),
        layer: layer.to_string(),
        path: path.to_string(),
        sha: sha256_hex(bytes),
        ..Service::default()
    };
    let Some(o) = doc.as_object() else {
        s.faults = vec!["the file is not a JSON object".into()];
        return s;
    };
    s.raw = o.clone();
    match o.get("format").and_then(Value::as_str) {
        Some(FORMAT) => {}
        Some(f) if f.starts_with("sturnus.news.search/") => faults.push(format!(
            "format {} is not one this version reads ({FORMAT})",
            quoted(f)
        )),
        _ => faults.push(format!("format is \"{FORMAT}\"")),
    }
    if !an_id(file_id) {
        faults.push(
            "the file's name is an id: a small letter or digit, then small letters, digits and -, 28 at most".into(),
        );
    }
    if super::letter::agent_search(file_id) {
        faults.push(format!(
            "the file's name {file_id} is an agent's own search (Claude Code's or Codex's): a search file has another id"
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
    let docs_ok = docs.starts_with("https://") && sturnus_publish::a_link(&docs).is_some();
    if docs.is_empty() || docs_ok {
        s.docs = docs;
    } else {
        faults.push("docs is the https address of the service's documentation".into());
    }
    match o.get("key") {
        None | Some(Value::Null) | Some(Value::Bool(false)) => {}
        Some(Value::Object(k)) => {
            let label = k.get("label").and_then(Value::as_str).unwrap_or("API key");
            match sturnus_publish::one_line(label, NAME_MOST) {
                Some(l) if !l.is_empty() => s.key = Some(l),
                _ => faults.push(format!(
                    "key.label is one line of at most {NAME_MOST} characters"
                )),
            }
        }
        Some(_) => faults.push("key is an object: {\"label\": …}, or left out".into()),
    }
    // (a service that is a model given a search tool: which model, the person's choice or the file's own)
    let says_model = matches!(o.get("model"), Some(Value::Object(_)));
    match o.get("model") {
        None | Some(Value::Null) | Some(Value::Bool(false)) => {}
        Some(Value::Object(m)) => {
            let label = m.get("label").and_then(Value::as_str).unwrap_or("Model");
            let default = m.get("default").and_then(Value::as_str).unwrap_or("");
            match sturnus_publish::one_line(label, NAME_MOST) {
                Some(l) if !l.is_empty() && super::letter::a_model_name(default) => {
                    s.model = Some((l, default.to_string()));
                    s.model_label_zh = m
                        .get("label_zh")
                        .and_then(Value::as_str)
                        .and_then(|z| sturnus_publish::one_line(z, NAME_MOST))
                        .unwrap_or_default();
                }
                Some(l) if !l.is_empty() => faults.push(format!(
                    "model.default is the model used where none is chosen: letters, digits and . _ - / :, {} at most",
                    super::letter::MODEL_NAME_MOST
                )),
                _ => faults.push(format!(
                    "model.label is one line of at most {NAME_MOST} characters"
                )),
            }
        }
        Some(_) => {
            faults.push("model is an object: {\"label\": …, \"default\": …}, or left out".into())
        }
    }
    match o.get("request") {
        Some(Value::Object(r)) => {
            s.method = match r.get("method").and_then(Value::as_str) {
                Some("GET") => "GET".into(),
                Some("POST") => "POST".into(),
                _ => {
                    faults.push("request.method is GET or POST".into());
                    String::new()
                }
            };
            let url = r.get("url").and_then(Value::as_str).unwrap_or("");
            match sturnus_publish::a_link(url).filter(|u| u.is_ascii()) {
                Some(u) if u.contains("{{") => {
                    faults.push("request.url holds a blank: blanks stand only in values".into())
                }
                Some(u) if u.contains('#') => faults.push("request.url has no #".into()),
                Some(u) => s.url = u,
                None => faults.push("request.url is a whole http or https address".into()),
            }
            s.query = files::pairs(r.get("query"), "query", &mut faults);
            s.headers = files::pairs(r.get("headers"), "headers", &mut faults);
            s.form = files::pairs(r.get("form"), "form", &mut faults);
            files::headers_judged(&s.headers, &mut faults);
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
            if s.json.is_some() && !s.form.is_empty() {
                faults.push("request has json or form, not both".into());
            }
            if s.method == "GET" && (s.json.is_some() || !s.form.is_empty()) {
                faults.push("a GET request has no json and no form".into());
            }
        }
        _ => faults
            .push("request is an object: method, url, and query, headers, json or form".into()),
    }
    match o.get("fresh") {
        None | Some(Value::Null) => {}
        Some(Value::Object(f)) => {
            for (k, v) in f {
                match (k.as_str(), v.as_str()) {
                    ("day" | "week" | "month", Some(w))
                        if sturnus_publish::one_line(w, NAME_MOST).as_deref() == Some(w)
                            && !w.is_empty() =>
                    {
                        s.fresh.push((k.clone(), w.to_string()))
                    }
                    _ => faults.push(format!(
                        "fresh.{} is the service's word for a day, a week or a month",
                        quoted(k)
                    )),
                }
            }
        }
        Some(_) => {
            faults.push("fresh is an object: {\"day\": …, \"week\": …, \"month\": …}".into())
        }
    }
    match o.get("read") {
        Some(Value::Object(r)) => {
            let path = |k: &str, needed: bool, faults: &mut Vec<String>| -> String {
                match r.get(k) {
                    Some(Value::String(p)) if a_path(p) => p.clone(),
                    None | Some(Value::Null) if !needed => String::new(),
                    _ => {
                        faults.push(format!(
                            "read.{k} is a dotted path into the answer (a.b.0.c){}",
                            if needed { ", needed" } else { "" }
                        ));
                        String::new()
                    }
                }
            };
            s.read = Paths {
                items: path("items", true, &mut faults),
                title: path("title", true, &mut faults),
                url: path("url", true, &mut faults),
                text: path("text", false, &mut faults),
                when: path("when", false, &mut faults),
                image: path("image", false, &mut faults),
                site: path("site", false, &mut faults),
            };
        }
        _ => {
            faults.push("read is an object: items, title, url, and text, when, image, site".into())
        }
    }
    // (the blanks: only those of a request, the key only where one is asked for, and used where it is)
    let used = s.blanks();
    for b in &used {
        if !BLANKS.contains(&b.as_str()) {
            faults.push(format!(
                "{{{{{}}}}} is no blank: the blanks are {}",
                quoted(b).trim_matches('"'),
                BLANKS.map(|b| format!("{{{{{b}}}}}")).join(", ")
            ));
        }
    }
    if s.key.is_some() && !used.iter().any(|b| b == "key") {
        faults.push("key is asked for and {{key}} stands nowhere in the request".into());
    }
    if s.key.is_none() && used.iter().any(|b| b == "key") {
        faults.push(
            "{{key}} stands in the request and no key is asked for (\"key\": {\"label\": …})"
                .into(),
        );
    }
    if !used.iter().any(|b| b == "q") {
        faults.push("{{q}}, the search words, stands nowhere in the request".into());
    }
    if says_model && !used.iter().any(|b| b == "model") {
        faults.push("model is said and {{model}} stands nowhere in the request".into());
    }
    if !says_model && used.iter().any(|b| b == "model") {
        faults.push(
            "{{model}} stands in the request and no model is said (\"model\": {\"label\": …, \"default\": …})"
                .into(),
        );
    }
    if s.key.is_some() && !s.url.is_empty() && !s.url.starts_with("https://") {
        faults.push("a service with a key is called by https only".into());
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

/// The file NAME of the person's folder F, read and judged as the service FILE_ID; SHOWN its path.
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

/// The person's own files in DIR, each read and judged; with the names of those left out.
pub fn own(dir: &Path) -> (Vec<Service>, Vec<String>) {
    files::own(dir)
}

/// Why the person's own folder DIR is not read, when it is there and is not: '' when it is read, or not there.
pub fn own_fault(dir: &Path) -> String {
    files::own_fault(dir)
}

/// Every service: the person's own in the place of a shipped one of its id; the shipped ones in their order, then the
/// person's own new ones by their ids. With the names of the files left out.
pub fn all(dir: &Path) -> (Vec<Service>, Vec<String>) {
    files::all(dir)
}

/// The service ID as it is used now (`all`); None when there is none.
pub fn one(dir: &Path, id: &str) -> Option<Service> {
    files::one(dir, id, an_id)
}

// ---------- a request ----------

/// The values the blanks stand for in one request.
#[derive(Clone, Debug, Default)]
pub struct Blanks {
    pub q: String,
    pub n: usize,
    /// How recent, as the program says it (`day`, `week`, `month`): the file's word for it, or the pair left out.
    pub fresh: String,
    pub since: String,
    pub lang: String,
    pub key: Option<String>,
    /// The model a service that is a model given a search tool runs on (`News::service_model`).
    pub model: String,
}

/// The request S makes for the blanks B: `{{fresh}}` the file's word for B's freshness (a pair that holds it left
/// out where the file has none); in `json` a text that is exactly `{{n}}` a number.
pub fn request(s: &Service, b: &Blanks) -> Built {
    let fresh = s
        .fresh
        .iter()
        .find(|(k, _)| *k == b.fresh)
        .map(|(_, w)| w.as_str());
    let n = b.n.to_string();
    let value = |name: &str| match name {
        "q" => Fill::Value(&b.q),
        "n" => Fill::Value(&n),
        "since" => Fill::Value(&b.since),
        "lang" => Fill::Value(&b.lang),
        "fresh" => fresh.map_or(Fill::Drop, Fill::Value),
        "key" => b.key.as_deref().map_or(Fill::Keep, Fill::Value),
        "model" => Fill::Value(&b.model),
        _ => Fill::Keep,
    };
    let filled = |t: &str| files::filled(t, &value);
    let encoded = |pairs: &[(String, String)]| -> String {
        pairs
            .iter()
            .filter_map(|(k, v)| filled(v).map(|v| format!("{}={}", pct(k), pct(&v))))
            .collect::<Vec<_>>()
            .join("&")
    };
    let mut url = s.url.clone();
    let q = encoded(&s.query);
    if !q.is_empty() {
        url.push(if url.contains('?') { '&' } else { '?' });
        url.push_str(&q);
    }
    let headers = s
        .headers
        .iter()
        .filter_map(|(k, v)| filled(v).map(|v| (k.clone(), v)))
        .collect();
    let whole = |t: &str| (t == "{{n}}").then(|| json!(b.n));
    let body = if let Some(j) = &s.json {
        files::filled_json(j, &value, &whole)
            .map(|j| ("application/json".to_string(), j.to_string().into_bytes()))
    } else if !s.form.is_empty() {
        Some((
            "application/x-www-form-urlencoded".to_string(),
            encoded(&s.form).into_bytes(),
        ))
    } else {
        None
    };
    Built {
        method: s.method.clone(),
        url,
        headers,
        body,
    }
}

// ---------- the answer ----------

/// One thing a search found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Find {
    pub title: String,
    pub url: String,
    pub text: String,
    pub when: String,
    pub image: String,
    pub site: String,
}

/// What stands at the dotted path P of V.
pub fn at_path<'a>(v: &'a Value, p: &str) -> Option<&'a Value> {
    let mut cur = v;
    for part in p.split('.') {
        cur = match cur {
            Value::Array(a) => a.get(part.parse::<usize>().ok()?)?,
            Value::Object(o) => o.get(part)?,
            _ => return None,
        };
    }
    Some(cur)
}

/// A text of V at P as one line of at most MOST characters (a number as its digits); '' for none.
fn text_at(v: &Value, p: &str, most: usize) -> String {
    if p.is_empty() {
        return String::new();
    }
    let t = match at_path(v, p) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => return String::new(),
    };
    let t: String = sturnus_base::py::squash(&t)
        .chars()
        .filter(|c| !c.is_control() && !sturnus_base::text::unseen(*c))
        .collect();
    sturnus_base::py_slice(&t, 0, most).to_string()
}

/// A whole http or https address, or none.
pub fn whole_link(u: &str) -> Option<String> {
    sturnus_publish::a_link(u.trim())
}

/// What an answer A holds, read by S's paths: at most `FINDS_MOST` finds, each with a title and a whole address.
pub fn finds(s: &Service, a: &Value) -> Vec<Find> {
    let Some(items) = at_path(a, &s.read.items).and_then(Value::as_array) else {
        return vec![];
    };
    items
        .iter()
        .filter_map(|x| {
            let url = whole_link(&text_at(x, &s.read.url, sturnus_publish::LINK_MOST))?;
            let title = text_at(x, &s.read.title, TITLE_MOST);
            if title.is_empty() {
                return None;
            }
            Some(Find {
                title,
                url,
                text: text_at(x, &s.read.text, TEXT_MOST),
                when: text_at(x, &s.read.when, WHEN_MOST),
                image: whole_link(&text_at(x, &s.read.image, sturnus_publish::LINK_MOST))
                    .unwrap_or_default(),
                site: text_at(x, &s.read.site, SITE_MOST),
            })
        })
        .take(FINDS_MOST)
        .collect()
}

// ---------- the call ----------

/// What a call came back with: the status and the body (at most `ANSWER_MOST` bytes), or why it could not be made.
pub type Sent = Result<(u16, Vec<u8>), String>;
/// How a request is sent: the deck's own client (`send`), or a test's.
pub type Send = std::sync::Arc<dyn Fn(&Built, Duration) -> Sent + std::marker::Send + Sync>;

/// The deck's own way of sending (`files::call`): the program's client, no redirect followed, no proxy, https held to
/// the system's roots (plain http only where the address is so written), WAIT for all of it, at most `ANSWER_MOST`
/// bytes read.
pub fn send(b: &Built, wait: Duration) -> Sent {
    files::call(b, wait).map_err(|f| f.why)
}

/// TEXT as a reason may be kept and shown: KEY taken out (also as a service says it back: percent-encoded in a query,
/// escaped in JSON), and anything else that looks like a secret (`files::hidden`).
pub fn hidden(text: &str, key: Option<&str>) -> String {
    files::hidden(text, &[(key.unwrap_or(""), "[the key]")])
}

/// One search by S with the blanks B, sent by SEND: what it found, or why not (the key taken out).
pub fn search(s: &Service, b: &Blanks, send: &Send, wait: Duration) -> Result<Vec<Find>, Why> {
    let key = b.key.as_deref();
    let hide = |t: &str| hidden(t, key);
    if !s.usable() {
        return Err(why(
            format!(
                "搜索服务 {} 的文件有错：{}",
                s.id,
                hide(&s.faults.join("; "))
            ),
            format!(
                "The search service {}'s file has faults: {}",
                s.id,
                hide(&s.faults.join("; "))
            ),
        ));
    }
    if s.key.is_some() && key.is_none() {
        return Err(why(
            format!("搜索服务 {} 还没有设密钥", s.name),
            format!("No key is set for the search service {}", s.name),
        ));
    }
    if key.is_some() && !s.url.starts_with("https://") {
        return Err(why(
            "带密钥的搜索服务只用 https",
            "A search service with a key is called by https only",
        ));
    }
    let built = request(s, b);
    let (status, body) = match send(&built, wait) {
        Ok(got) => got,
        Err(e) => {
            let e = hide(&e);
            return Err(why(
                format!("{} 没搜成：{e}", s.name),
                format!("{} failed: {e}", s.name),
            ));
        }
    };
    // (the key taken out before the line is cut: a cut could leave its first part standing)
    let line = hide(&files::body_line(
        &body,
        &[(key.unwrap_or(""), "[the key]")],
    ));
    let refused = |zh: String, en: String| -> Why {
        let (zh, en) = if line.is_empty() {
            (zh, en)
        } else {
            (format!("{zh}：{line}"), format!("{en}: {line}"))
        };
        why(hide(&zh), hide(&en))
    };
    match status {
        200..=299 => {}
        300..=399 => {
            return Err(why(
                format!(
                    "{} 回答 {status}，要转到别处：不跟过去（转过去可能把密钥带走）",
                    s.name
                ),
                format!(
                    "{} answered {status}, sending elsewhere: not followed (it could carry the key away)",
                    s.name
                ),
            ));
        }
        401 | 403 => {
            return Err(refused(
                format!("{} 拒绝了（{status}），看看密钥对不对", s.name),
                format!("{} refused ({status}): is the key right?", s.name),
            ));
        }
        429 => {
            return Err(refused(
                format!("{} 说搜得太多（429），暂时不收", s.name),
                format!("{} says too many for now (429)", s.name),
            ));
        }
        _ => {
            return Err(refused(
                format!("{} 回答 {status}", s.name),
                format!("{} answered {status}", s.name),
            ));
        }
    }
    let v: Value = serde_json::from_slice(&body).map_err(|_| {
        why(
            format!("{} 的回答不是 JSON", s.name),
            format!("{}'s answer is no JSON", s.name),
        )
    })?;
    Ok(finds(s, &v))
}

/// A service as the page is given it: what its file says of itself, whether it can be used, its key (set or not,
/// never its value), and for one of the person's own where it sends and what, and whether the person switched it on
/// for its bytes as they are (TRUSTED); for a model given a search tool, the label of its model, the file's own and the
/// one the person CHOSE ('' none).
pub fn view(s: &Service, key_set: bool, trusted: bool, chosen: &str) -> Value {
    let (scheme, host, path) = s.place();
    let key_in = if s.headers.iter().any(|(_, v)| v.contains("{{key}}")) {
        "header"
    } else if s.query.iter().any(|(_, v)| v.contains("{{key}}")) {
        "query"
    } else if s.key.is_some() {
        "body"
    } else {
        ""
    };
    json!({
        "id": s.id, "name": s.name, "about": s.about, "about_zh": s.about_zh, "docs": s.docs, "layer": s.layer,
        "path": s.path,
        "faults": s.faults, "usable": s.usable(), "sha": s.sha,
        "key": s.key.is_some(), "key_label": s.key.clone().unwrap_or_default(), "key_set": key_set,
        "sends": {"method": s.method, "scheme": scheme, "host": host, "path": path, "what": s.blanks(), "key_in": key_in},
        "trusted": !s.own() || trusted, "own": s.own(),
        "model": s.model.as_ref().map(|(label, default)| json!({"label": label, "label_zh": s.model_label_zh, "default": default, "chosen": chosen})),
        // (an own file with the id of a shipped one stands in its place, and is sent the key set for that one)
        "shadows": s.own() && shipped().iter().any(|x| x.id == s.id),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_files_are_without_fault() {
        for s in shipped() {
            assert!(s.usable(), "{}: {:?}", s.id, s.faults);
            assert!(s.docs.starts_with("https://"), "{}", s.id);
            assert!(s.key.is_some() && s.url.starts_with("https://"), "{}", s.id);
        }
    }

    #[test]
    fn a_dotted_path_reads_into_lists_and_objects() {
        let v = json!({"a": {"b": [{"c": 1}, {"c": "two"}]}});
        assert_eq!(at_path(&v, "a.b.1.c"), Some(&json!("two")));
        assert_eq!(at_path(&v, "a.b.9.c"), None);
        assert_eq!(at_path(&v, "a.x"), None);
        assert!(a_path("results") && a_path("a.0.b_c-d"));
        assert!(!a_path("") && !a_path("a..b") && !a_path("a/b") && !a_path(&"a.".repeat(9)));
    }
}
