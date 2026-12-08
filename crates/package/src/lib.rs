//! A project's package: the format (`docs/package.md`) and the check of a document against it.
//!
//! The check is a port of the Python checker the format was written with (`docs/design/package-examples/check.py`):
//! the same rules in the same order, each fault said in the same words, and the same counts. Lengths are counted in
//! characters, as Python's `len` counts them. Beside it, a patch laid over a package, and the part a file belongs to
//! (`patch`). Nothing here reads or writes anything.

mod patch;
mod py;

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value, json};

pub use patch::{PATCH, apply, entry_id, item_id, place};
pub use py::{eq as py_eq, repr as py_repr, str_of as py_str, truthy as py_truthy};

/// The format a package document says it is in: the one written now.
pub const FORMAT: &str = "sturnus.package/2";

/// The formats a document is taken in: the first, which has not `guides`, `issues`, `choices` and the fields that came
/// with them, and the one written now.
pub const FORMATS: [&str; 2] = ["sturnus.package/1", FORMAT];

/// The format's document: how a package is written, for whoever writes one.
pub const DOC: &str = include_str!("../../../docs/package.md");

/// The lists a package holds, in the document's order. A document of the first format has the first six.
pub const LISTS: [&str; 9] = [
    "parts", "links", "features", "needs", "flows", "deploys", "guides", "issues", "choices",
];

// (`re.match(r'^…$', s)`: Python's `$` also matches before a newline that ends the text)
static ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A[a-z0-9][a-z0-9._-]{0,47}\n?\z").expect("ID"));
/// Whether a text is an id as the format says (the check's own rule): a model's new item named otherwise is left out
/// before the check would name it by its place.
pub fn is_id(s: &str) -> bool {
    ID.is_match(s)
}

static DATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A\d{4}-\d{2}-\d{2}\n?\z").expect("DATE"));
const STATES: [&str; 4] = ["done", "doing", "todo", "shelved"];
const FORMS: [&str; 5] = ["call", "http", "cli", "file", "event"];
const LINKS: [&str; 4] = ["call", "read", "write", "event"];
const DEPLOYS: [&str; 5] = ["service", "stack", "release", "app", "site"];
const ISSUES: [&str; 5] = ["bug", "limit", "debt", "risk", "question"];
const OPEN: [&str; 3] = ["open", "doing", "closed"];
/// Links with an end or a kind that is no text (each a fault already) that are held to find one written twice.
const ODD_LINKS: usize = 64;

static NONE: Value = Value::Null;
static EMPTY: Value = Value::Array(Vec::new());

/// `o.get(k)`, None as null.
fn get<'a>(o: &'a Map<String, Value>, k: &str) -> &'a Value {
    o.get(k).unwrap_or(&NONE)
}

/// `v in (a, b, …)` for a set of texts.
fn one_of(v: &Value, set: &[&str]) -> bool {
    v.as_str().is_some_and(|s| set.contains(&s))
}

/// The ids of a list, in the order first seen (`dict` keeps it), each with its row; and where each stands, so that a
/// name is found at once however long the list (a document handed in may hold tens of thousands).
#[derive(Default)]
struct Ids<'a> {
    rows: Vec<(&'a str, &'a Map<String, Value>)>,
    at: HashMap<&'a str, usize>,
}

impl<'a> Ids<'a> {
    fn push(&mut self, k: &'a str, r: &'a Map<String, Value>) {
        self.at.insert(k, self.rows.len());
        self.rows.push((k, r));
    }

    fn known(&self, k: &str) -> bool {
        self.at.contains_key(k)
    }

    fn len(&self) -> usize {
        self.rows.len()
    }

    fn iter(&self) -> std::slice::Iter<'_, (&'a str, &'a Map<String, Value>)> {
        self.rows.iter()
    }
}

impl<'a, 'b> IntoIterator for &'b Ids<'a> {
    type Item = &'b (&'a str, &'a Map<String, Value>);
    type IntoIter = std::slice::Iter<'b, (&'a str, &'a Map<String, Value>)>;
    fn into_iter(self) -> Self::IntoIter {
        self.rows.iter()
    }
}

fn has(ids: &Ids, k: &Value) -> bool {
    k.as_str().is_some_and(|k| ids.known(k))
}

fn row<'a>(ids: &Ids<'a>, k: &str) -> Option<&'a Map<String, Value>> {
    ids.at.get(k).map(|i| ids.rows[*i].1)
}

struct Faults(Vec<String>);

impl Faults {
    fn say(&mut self, s: String) {
        self.0.push(s);
    }

    /// A text field: there (when NEED), a text, and at most MOST characters long.
    fn text(&mut self, w: &str, o: &Map<String, Value>, k: &str, need: bool, most: usize) {
        let v = get(o, k);
        if v.is_null() || v.as_str() == Some("") {
            if need {
                self.say(format!("{w}: `{k}` is missing"));
            }
            return;
        }
        match v.as_str() {
            None => self.say(format!("{w}: `{k}` is no text")),
            Some(s) => {
                let n = s.chars().count();
                if most > 0 && n > most {
                    self.say(format!(
                        "{w}: `{k}` is {n} characters long (at most {most})"
                    ));
                }
            }
        }
    }

    /// A list of texts that are not empty, at most MOST of them (absent: none). The texts when they are so, else none.
    fn texts<'a>(
        &mut self,
        w: &str,
        o: &'a Map<String, Value>,
        k: &str,
        most: usize,
    ) -> &'a [Value] {
        let v = o.get(k).unwrap_or(&EMPTY);
        match v.as_array() {
            Some(a) if a.iter().all(|x| x.as_str().is_some_and(|s| !s.is_empty())) => {
                if a.len() > most {
                    self.say(format!(
                        "{w}: `{k}` has {} entries (at most {most})",
                        a.len()
                    ));
                } else {
                    return a;
                }
            }
            _ => self.say(format!("{w}: `{k}` is no list of texts")),
        }
        &[]
    }

    /// The `steps` of a deployment (NEED false: may be absent, MOST at most) or of a guide (NEED: one to MOST), each
    /// `{say, cmd}`.
    fn steps(&mut self, w: &str, o: &Map<String, Value>, need: bool, most: usize) {
        let st = get(o, "steps");
        let st = if need {
            match st.as_array().filter(|s| (1..=most).contains(&s.len())) {
                Some(st) => st,
                None => return self.say(format!("{w}: one to ten steps")),
            }
        } else if st.is_null() {
            return;
        } else {
            let Some(st) = st.as_array() else {
                return self.say(format!("{w}: `steps` is no list"));
            };
            if st.len() > most {
                self.say(format!(
                    "{w}: `steps` has {} entries (at most {most})",
                    st.len()
                ));
            }
            st
        };
        for (i, s) in st.iter().enumerate() {
            let Some(s) = s.as_object() else {
                self.say(format!("{w}.steps[{i}] is no object"));
                continue;
            };
            let ws = format!("{w}.steps[{i}]");
            self.text(&ws, s, "say", true, 160);
            self.text(&ws, s, "cmd", false, 200);
        }
    }

    /// The parts an issue or a choice is `at`: a list (absent: none) of at most four, each a part.
    fn named(&mut self, w: &str, o: &Map<String, Value>, parts: &Ids) {
        let Some(v) = o.get("at").unwrap_or(&EMPTY).as_array() else {
            return self.say(format!("{w}: `at` is no list"));
        };
        if v.len() > 4 {
            self.say(format!("{w}: `at` names {} parts (at most 4)", v.len()));
        }
        for b in v {
            if !has(parts, b) {
                self.say(format!("{w}: `at` names {}, which is no part", py::repr(b)));
            }
        }
    }

    /// The rows of a list by their ids: each an object with an id as the format says, used once.
    fn ids<'a>(&mut self, w: &str, rows: &'a [Value]) -> Ids<'a> {
        let mut seen: Ids<'a> = Ids::default();
        for (i, r) in rows.iter().enumerate() {
            let Some(r) = r.as_object() else {
                self.say(format!("{w}[{i}] is no object"));
                continue;
            };
            let k = get(r, "id");
            match k.as_str() {
                Some(s) if ID.is_match(s) => {
                    if seen.known(s) {
                        self.say(format!("{w}: id {} is used twice", py::repr(k)));
                    } else {
                        seen.push(s, r);
                    }
                }
                _ => self.say(format!(
                    "{w}[{i}]: id {} is not as the format says",
                    py::repr(k)
                )),
            }
        }
        seen
    }
}

/// `d.get(k, [])` once a list that is no list has been said and taken for an empty one.
fn list<'a>(d: &'a Map<String, Value>, k: &str) -> &'a [Value] {
    d.get(k)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// A package document checked against the format: every fault, one English sentence each (for the agent that wrote
/// it), and the counts of what it holds (`layers`, `parts`, `top-level modules`, `nested modules`, `stores`,
/// `outside`, `interfaces`, `links`, `features`, `needs`, `flows`, `deploys`, `guides`, `issues`, `choices`). No fault:
/// a document as the format says. A document that is no object: that one fault and no counts. A document of the first
/// format (`FORMATS`) has not the lists that came after it: one it holds is no part of its format, and is not looked
/// into.
pub fn check(doc: &Value) -> (Vec<String>, Value) {
    let Some(d) = doc.as_object() else {
        return (vec!["the document is no object".into()], json!({}));
    };
    let mut f = Faults(Vec::new());
    if !one_of(get(d, "format"), &FORMATS) {
        f.say(format!("`format` is not \"{FORMAT}\""));
    }
    let lists: &[&str] = if get(d, "format") == FORMATS[0] {
        &LISTS[..6]
    } else {
        &LISTS
    };
    for k in d.keys() {
        if !["format", "about"].contains(&k.as_str()) && !lists.contains(&k.as_str()) {
            f.say(format!("`{k}` is not a part of the format"));
        }
    }
    for k in lists {
        if d.get(*k).is_some_and(|v| !v.is_array()) {
            f.say(format!("`{k}` is no list"));
        }
    }
    // (`d.get(k, [])` of a list of its format, once one that is no list has been said and taken for an empty one)
    let list = |k: &str| if lists.contains(&k) { list(d, k) } else { &[] };

    // ---- about ----
    let none = Map::new();
    let a = match get(d, "about").as_object() {
        Some(a) => a,
        None => {
            f.say("`about` is missing".into());
            &none
        }
    };
    for (k, most) in [("title", 60), ("intro", 400), ("runs", 240), ("rev", 40)] {
        f.text("about", a, k, true, most);
    }
    f.texts("about", a, "aka", 8);
    f.texts("about", a, "stack", 8);
    match get(a, "langs").as_array() {
        Some(langs) if !langs.is_empty() => {
            for (i, x) in langs.iter().enumerate() {
                let o = x.as_object();
                if !o.is_some_and(|o| get(o, "name").is_string()) {
                    f.say(format!("about.langs[{i}] has no name"));
                } else if !o
                    .and_then(|o| get(o, "share").as_f64())
                    .is_some_and(|s| (0.0..=1.0).contains(&s))
                {
                    f.say(format!(
                        "about.langs[{i}]: `share` is no number from 0 to 1"
                    ));
                }
            }
            // (a bool is a number to this sum, as it is to Python's)
            let total: f64 = langs
                .iter()
                .filter_map(Value::as_object)
                .filter_map(|o| match get(o, "share") {
                    Value::Number(n) => n.as_f64(),
                    Value::Bool(b) => Some(f64::from(u8::from(*b))),
                    _ => None,
                })
                .sum();
            if total > 1.02 {
                f.say(format!("about.langs: the shares add up to {total:.2}"));
            }
        }
        _ => f.say("about: `langs` is missing".into()),
    }

    // ---- parts ----
    let parts = f.ids("parts", list("parts"));
    let mut gives: HashMap<&str, &str> = HashMap::new(); // (interface id: its part)
    let mut layers: Vec<&str> = Vec::new();
    let mut layer_seen: HashSet<&str> = HashSet::new();
    for (k, p) in &parts {
        let w = format!("parts[{k}]");
        let kind = get(p, "kind");
        if !one_of(kind, &["module", "store", "outside"]) {
            f.say(format!("{w}: kind {}", py::repr(kind)));
        }
        f.text(&w, p, "title", true, 40);
        f.text(&w, p, "does", true, 160);
        f.text(&w, p, "code", false, 120);
        for e in f.texts(&w, p, "also", 6) {
            let n = e.as_str().map_or(0, |e| e.chars().count());
            if n > 120 {
                f.say(format!(
                    "{w}: an entry of `also` is {n} characters long (at most 120)"
                ));
            }
        }
        f.texts(&w, p, "owns", 6);
        // (a `layer` that is there is a text wherever it stands: the page reads it of any part. One that is no text is
        // that fault alone, not also one of the rules below)
        let layer = get(p, "layer");
        let odd_layer = !layer.is_null() && !layer.is_string();
        if odd_layer {
            f.say(format!("{w}: `layer` is no text"));
        }
        let up = get(p, "in");
        if !up.is_null() {
            match up.as_str().and_then(|u| row(&parts, u)) {
                None => f.say(format!(
                    "{w}: `in` names {}, which is no part",
                    py::repr(up)
                )),
                Some(parent) => {
                    if get(parent, "kind") != "module" || kind != "module" {
                        f.say(format!("{w}: only a module is a piece of a module"));
                    } else {
                        let (mut depth, mut at) = (1, parent);
                        while depth < 5 {
                            match get(at, "in").as_str().and_then(|u| row(&parts, u)) {
                                Some(next) => {
                                    depth += 1;
                                    at = next;
                                }
                                None => break,
                            }
                        }
                        if depth > 2 {
                            f.say(format!("{w}: nested deeper than two levels"));
                        }
                    }
                }
            }
            if !odd_layer && py::truthy(layer) {
                f.say(format!("{w}: a nested part has no `layer` of its own"));
            }
        } else if kind == "module" {
            match layer.as_str() {
                Some(l) if !l.is_empty() => {
                    if layer_seen.insert(l) {
                        layers.push(l);
                    }
                }
                _ if odd_layer => {}
                _ => f.say(format!("{w}: a top-level module needs a `layer`")),
            }
        }
        let Some(g) = p.get("gives").unwrap_or(&EMPTY).as_array() else {
            f.say(format!("{w}: `gives` is no list"));
            continue;
        };
        if g.len() > 10 {
            f.say(format!(
                "{w}: {} interfaces (at most 10: group them)",
                g.len()
            ));
        }
        for (i, x) in g.iter().enumerate() {
            let wi = format!("{w}.gives[{i}]");
            let Some(x) = x.as_object() else {
                f.say(format!("{wi} is no object"));
                continue;
            };
            let gi = get(x, "id");
            match gi.as_str() {
                Some(s) if ID.is_match(s) => {
                    if gives.contains_key(s) {
                        f.say(format!(
                            "{wi}: id {} is used twice in the package",
                            py::repr(gi)
                        ));
                    } else {
                        gives.insert(s, k);
                    }
                }
                _ => f.say(format!(
                    "{wi}: id {} is not as the format says",
                    py::repr(gi)
                )),
            }
            let form = get(x, "form");
            if !one_of(form, &FORMS) {
                f.say(format!("{wi}: form {}", py::repr(form)));
            }
            f.text(&wi, x, "name", true, 80);
            f.text(&wi, x, "sig", true, 200);
            f.text(&wi, x, "does", true, 160);
            f.text(&wi, x, "eg", false, 200);
        }
    }
    let layers_v = Value::from(layers.clone());
    if !(3..=6).contains(&layers.len()) {
        f.say(format!(
            "the top-level modules are in {} layers (3 to 6): {}",
            layers.len(),
            py::repr(&layers_v)
        ));
    }

    // ---- links ----
    let links = list("links");
    // (links already seen, to find one written twice. Three texts, as every link the format allows is: found at once.
    // One with an end or a kind that is no text is a fault of its own already; such ones are held against each other
    // the Python's way (`==`), the first few dozen of them)
    let mut pairs: HashSet<[&str; 3]> = HashSet::new();
    let mut odd_pairs: Vec<[&Value; 3]> = Vec::new();
    for (i, x) in links.iter().enumerate() {
        let w = format!("links[{i}]");
        let Some(x) = x.as_object() else {
            f.say(format!("{w} is no object"));
            continue;
        };
        for k in ["from", "to"] {
            if !has(&parts, get(x, k)) {
                f.say(format!(
                    "{w}: `{k}` names {}, which is no part",
                    py::repr(get(x, k))
                ));
            }
        }
        let (from, to, kind) = (get(x, "from"), get(x, "to"), get(x, "kind"));
        if py::eq(from, to) {
            f.say(format!("{w}: a part linked to itself"));
        }
        if !one_of(kind, &LINKS) {
            f.say(format!("{w}: kind {}", py::repr(kind)));
        }
        f.text(&w, x, "what", true, 60);
        let via = get(x, "via");
        if !via.is_null() {
            let of = via
                .as_str()
                .and_then(|v| gives.get(v))
                .map_or(Value::Null, |p| Value::from(*p));
            if !py::eq(&of, to) {
                f.say(format!(
                    "{w}: `via` {} is no interface of {}",
                    py::repr(via),
                    py::repr(to)
                ));
            }
        }
        let key = [from, to, kind];
        let twice = match (from.as_str(), to.as_str(), kind.as_str()) {
            (Some(a), Some(b), Some(c)) => !pairs.insert([a, b, c]),
            _ => {
                let seen = odd_pairs
                    .iter()
                    .any(|p| p.iter().zip(key.iter()).all(|(a, b)| py::eq(a, b)));
                if !seen && odd_pairs.len() < ODD_LINKS {
                    odd_pairs.push(key);
                }
                seen
            }
        };
        if twice {
            f.say(format!(
                "{w}: ({}, {}, {}) is written twice",
                py::repr(from),
                py::repr(to),
                py::repr(kind)
            ));
        }
    }

    // ---- features ----
    let feats = f.ids("features", list("features"));
    for (k, x) in &feats {
        let w = format!("features[{k}]");
        f.text(&w, x, "title", true, 40);
        f.text(&w, x, "does", true, 160);
        f.text(&w, x, "since", false, 20);
        f.text(&w, x, "group", false, 24);
        let state = get(x, "state");
        if !one_of(state, &STATES) {
            f.say(format!("{w}: state {}", py::repr(state)));
        }
        match get(x, "by").as_array() {
            Some(by) if (1..=4).contains(&by.len()) => {
                for b in by {
                    if !has(&parts, b) {
                        f.say(format!("{w}: `by` names {}, which is no part", py::repr(b)));
                    }
                }
            }
            _ => f.say(format!("{w}: `by` names one to four parts")),
        }
    }

    // ---- needs ----
    let needs = f.ids("needs", list("needs"));
    for (k, x) in &needs {
        let w = format!("needs[{k}]");
        f.text(&w, x, "title", true, 80);
        f.text(&w, x, "from", true, 60);
        let state = get(x, "state");
        if !one_of(state, &STATES) {
            f.say(format!("{w}: state {}", py::repr(state)));
        }
        match x.get("met_by").unwrap_or(&EMPTY).as_array() {
            None => f.say(format!("{w}: `met_by` is no list")),
            Some(met) => {
                for m in met {
                    if !has(&feats, m) {
                        f.say(format!(
                            "{w}: `met_by` names {}, which is no feature",
                            py::repr(m)
                        ));
                    }
                }
                if state == "done" && met.is_empty() {
                    f.say(format!("{w}: done, and met by no feature"));
                }
            }
        }
    }
    if !list("needs").is_empty() && !(10..=40).contains(&needs.len()) {
        f.say(format!("{} needs (10 to 40)", needs.len()));
    }

    // ---- flows ----
    let flows = f.ids("flows", list("flows"));
    for (k, x) in &flows {
        let w = format!("flows[{k}]");
        f.text(&w, x, "title", true, 40);
        let Some(st) = get(x, "steps")
            .as_array()
            .filter(|s| (3..=9).contains(&s.len()))
        else {
            f.say(format!("{w}: three to nine steps"));
            continue;
        };
        for (i, s) in st.iter().enumerate() {
            match s.as_object() {
                Some(o) if has(&parts, get(o, "at")) => {
                    f.text(&format!("{w}.steps[{i}]"), o, "does", true, 120);
                    let via = get(o, "via");
                    if !via.is_null() && !via.as_str().is_some_and(|v| gives.contains_key(v)) {
                        f.say(format!(
                            "{w}.steps[{i}]: `via` {} is no interface of the package",
                            py::repr(via)
                        ));
                    }
                }
                o => {
                    let named = o.map_or(s, |o| get(o, "at"));
                    f.say(format!(
                        "{w}.steps[{i}]: `at` names {}, which is no part",
                        py::repr(named)
                    ));
                }
            }
        }
    }
    if !list("flows").is_empty() && !(3..=8).contains(&flows.len()) {
        f.say(format!("{} flows (3 to 8)", flows.len()));
    }

    // ---- deploys ----
    let deps = f.ids("deploys", list("deploys"));
    for (k, x) in &deps {
        let w = format!("deploys[{k}]");
        let kind = get(x, "kind");
        if !one_of(kind, &DEPLOYS) {
            f.say(format!("{w}: kind {}", py::repr(kind)));
        }
        f.text(&w, x, "title", true, 40);
        f.text(&w, x, "host", false, 40);
        f.text(&w, x, "where", true, 120);
        for k in ["url", "version", "how", "open", "check", "data", "logs"] {
            f.text(&w, x, k, false, 200);
        }
        f.steps(&w, x, false, 8);
        let at = get(x, "at");
        if !at.is_null() && !DATE.is_match(&py::str_of(at)) {
            f.say(format!("{w}: `at` is no YYYY-MM-DD"));
        }
    }

    // ---- guides, issues, choices ----
    let guides = f.ids("guides", list("guides"));
    for (k, x) in &guides {
        let w = format!("guides[{k}]");
        f.text(&w, x, "title", true, 40);
        f.text(&w, x, "when", true, 120);
        f.steps(&w, x, true, 10);
        f.text(&w, x, "note", false, 200);
    }
    if guides.len() > 8 {
        f.say(format!("{} guides (at most 8)", guides.len()));
    }
    let issues = f.ids("issues", list("issues"));
    for (k, x) in &issues {
        let w = format!("issues[{k}]");
        f.text(&w, x, "title", true, 80);
        let (kind, state) = (get(x, "kind"), get(x, "state"));
        if !one_of(kind, &ISSUES) {
            f.say(format!("{w}: kind {}", py::repr(kind)));
        }
        if !one_of(state, &OPEN) {
            f.say(format!("{w}: state {}", py::repr(state)));
        }
        f.named(&w, x, &parts);
        f.text(&w, x, "from", false, 60);
        f.text(&w, x, "since", false, 20);
        f.text(&w, x, "note", false, 240);
    }
    if issues.len() > 80 {
        f.say(format!("{} issues (at most 80)", issues.len()));
    }
    let choices = f.ids("choices", list("choices"));
    for (k, x) in &choices {
        let w = format!("choices[{k}]");
        f.text(&w, x, "title", true, 60);
        f.text(&w, x, "why", true, 240);
        f.text(&w, x, "instead", false, 120);
        f.named(&w, x, &parts);
    }
    if choices.len() > 12 {
        f.say(format!("{} choices (at most 12)", choices.len()));
    }

    // ---- the counts, and the parts no line touches ----
    let nested = |p: &Map<String, Value>| py::truthy(get(p, "in"));
    let of_kind = |kind: &str| parts.iter().filter(|(_, p)| get(p, "kind") == kind).count();
    let count = json!({
        "layers": layers_v,
        "parts": parts.len(),
        "top-level modules": parts.iter().filter(|(_, p)| !nested(p) && get(p, "kind") == "module").count(),
        "nested modules": parts.iter().filter(|(_, p)| nested(p)).count(),
        "stores": of_kind("store"),
        "outside": of_kind("outside"),
        "interfaces": gives.len(),
        "links": links.len(),
        "features": feats.len(),
        "needs": needs.len(),
        "flows": flows.len(),
        "deploys": deps.len(),
        "guides": guides.len(),
        "issues": issues.len(),
        "choices": choices.len(),
    });
    let parents: HashSet<&str> = parts
        .iter()
        .filter_map(|(_, q)| get(q, "in").as_str())
        .collect();
    let touched: HashMap<&str, ()> = links
        .iter()
        .filter_map(Value::as_object)
        .flat_map(|x| [get(x, "from"), get(x, "to")])
        .filter_map(Value::as_str)
        .map(|k| (k, ()))
        .collect();
    let lone: Vec<Value> = parts
        .iter()
        .filter(|(k, p)| !nested(p) && !touched.contains_key(k) && !parents.contains(k))
        .map(|(k, _)| Value::from(*k))
        .collect();
    if !lone.is_empty() {
        f.say(format!(
            "parts no link touches: {}",
            py::repr(&Value::Array(lone))
        ));
    }
    (f.0, count)
}

/// What the Python checker prints for a document: each fault on a line of its own after `- `, the counts as one line
/// of JSON (`json.dumps(count, ensure_ascii=False)`), and how many faults there are.
pub fn said(faults: &[String], counts: &Value) -> String {
    let mut out = String::new();
    for b in faults {
        out.push_str("- ");
        out.push_str(b);
        out.push('\n');
    }
    out.push_str(&dumps(counts));
    out.push('\n');
    out.push_str(&format!("faults: {}\n", faults.len()));
    out
}

/// `json.dumps(v, ensure_ascii=False)`: ", " between items and ": " after a key.
fn dumps(v: &Value) -> String {
    match v {
        Value::Array(a) => format!("[{}]", a.iter().map(dumps).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => format!(
            "{{{}}}",
            o.iter()
                .map(|(k, v)| format!("{}: {}", Value::from(k.as_str()), dumps(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        other => other.to_string(),
    }
}
