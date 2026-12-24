//! The tools of an app (`docs/design/briefs/45-apps-for-agents.md`): what the deck keeps of what an app offers
//! agents, the rules of what a session may call, the limits, the calls kept, and the small watcher that answers
//! sessions at once.
//!
//! **What is kept of a tool**: its name (1 to 64 characters of `A-Z a-z 0-9 _ - .`; another is not kept, and an
//! event says so), its sentence (one line, cut at 400 characters), the schema of its arguments (cut at 8 KB), the
//! kind it says now, and the kind it is **held** at: the strongest it ever said (reads < changes < cannot be undone).
//! An app whose tool said *cannot be undone* yesterday and says *reads* today is still held at the former, until the
//! person takes the new word on the page; a tool that is new is taken at its word. A tool the app no longer lists
//! keeps its row, so that what it is held at outlives its absence.
//!
//! **The rules**, decided before anything is sent, from the kind held: a tool that reads, yes; one that changes, yes
//! unless the person set the app to *sessions only read*; one that cannot be undone, no unless the person opened it
//! to sessions. A tool the deck does not know (not in the last list) is asked for once more, then refused. A
//! refusal says why in a sentence and how the person changes it, and is kept among the calls.
//!
//! **At once**: a session's `amail app call` and `amail app tools` leave a question in the mail home and wait for the
//! answer (`sturnus_mail::answered`); a watcher of the plugin's own takes them several times a second, apart from
//! the pass (which rests seconds), and hands each to a worker. Four calls of one app at a time, sixty a minute from
//! one session (by the name it gave), `CALL_WAIT` seconds a call unless it asks for more.
//!
//! The arguments of a call may be private: they are in the question and in the calls kept (their first
//! `CALL_ARGS_KEPT` characters), nowhere else: no event, no log line.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use sturnus_base::tx;
use sturnus_mail::answered::{self, Asked};

use super::agent::{self, Fail, cut};
use super::run::{No, no};
use super::store::{self, App, Call, Tool};
use super::{
    A_MINUTE, ARGS_MOST, AT_ONCE, Apps, CALL_ARGS_KEPT, CALL_WAIT, CALL_WAIT_MOST, CALLS_SHOWN,
    LIST_EVERY, LIST_WAIT, SHOWN_MOST, TOOL_ABOUT_MOST, TOOL_ARGS_KEPT, TOOL_NAME_MOST, TOOLS_KEPT,
    TOOLS_MOST, WORKERS_AN_APP, WORKERS_MOST, keys,
};

/// The kinds of question the apps answer at once.
pub const ASKED: [&str; 3] = ["app-call", "app-tools", "app-check"];

/// What a tool does, as its annotations say it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// Gives data, changes nothing.
    Reads = 0,
    /// Changes something that can be changed back.
    Changes = 1,
    /// What it does cannot be undone.
    CannotBeUndone = 2,
}

impl Kind {
    /// The kind ANNOTATIONS say, read as everyone reads them: `readOnlyHint: true` reads; `readOnlyHint: false` with
    /// `destructiveHint: false` changes; anything else (also nothing said, a hint that is no true or false, or a
    /// `destructiveHint: false` without `readOnlyHint: false`) cannot be undone.
    pub fn of(annotations: Option<&Value>) -> Kind {
        let a = annotations.and_then(Value::as_object);
        let hint = |k: &str| a.and_then(|a| a.get(k)).and_then(Value::as_bool);
        match (hint("readOnlyHint"), hint("destructiveHint")) {
            (Some(true), _) => Kind::Reads,
            (Some(false), Some(false)) => Kind::Changes,
            _ => Kind::CannotBeUndone,
        }
    }

    pub fn from_i64(n: i64) -> Kind {
        match n {
            ..=0 => Kind::Reads,
            1 => Kind::Changes,
            _ => Kind::CannotBeUndone,
        }
    }

    /// In the words sessions read.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Reads => "reads",
            Kind::Changes => "changes",
            Kind::CannotBeUndone => "cannot be undone",
        }
    }

    /// In the page's words, in the reader's language.
    pub fn said(self) -> &'static str {
        match self {
            Kind::Reads => tx("读", "reads"),
            Kind::Changes => tx("改", "changes"),
            Kind::CannotBeUndone => tx("不可恢复", "cannot be undone"),
        }
    }
}

/// Whether NAME is a tool's name as it is kept: 1 to 64 characters of `A-Z a-z 0-9 _ - .`.
pub fn a_tool_name(name: &str) -> bool {
    (1..=TOOL_NAME_MOST).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
}

// ---------- what an app says of its tools ----------

/// A character of a header's name (`tchar`).
fn tchar(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b)
}

/// The arguments a tool asks to see as headers of a call (`x-mcp-header` in its schema), each with the path of
/// properties it is at; or why the tool is not to be kept. The transport's rules: on a property reached from the
/// root by `properties` alone, of the type text, whole number or true or false, a name of a header's characters,
/// each once whatever its case. One anywhere else makes the tool one a client must not keep.
pub fn heads_of(schema: &Value) -> Result<Vec<(String, Vec<String>)>, No> {
    fn walk(
        node: &Value,
        reached: bool,
        path: &mut Vec<String>,
        out: &mut Vec<(String, Vec<String>)>,
    ) -> Result<(), No> {
        let o = match node {
            Value::Object(o) => o,
            Value::Array(a) => {
                for v in a {
                    walk(v, false, path, out)?;
                }
                return Ok(());
            }
            _ => return Ok(()),
        };
        if let Some(h) = o.get("x-mcp-header") {
            let bad = |zh: &str, en: &str| {
                Err(no(
                    format!("x-mcp-header {zh}"),
                    format!("x-mcp-header {en}"),
                ))
            };
            if !reached || path.is_empty() {
                return bad("用在了不允许的地方", "stands where it may not");
            }
            let Some(h) = h.as_str().filter(|h| !h.is_empty() && h.bytes().all(tchar)) else {
                return bad("不是一个可用的头名", "is no name a header can have");
            };
            if !matches!(
                o.get("type").and_then(Value::as_str),
                Some("string" | "integer" | "boolean")
            ) {
                return bad(
                    "只能用在文字、整数或真假的参数上",
                    "is only for an argument of text, a whole number, or true or false",
                );
            }
            out.push((h.to_string(), path.clone()));
        }
        for (k, v) in o {
            match k.as_str() {
                "properties" => match v {
                    Value::Object(props) => {
                        for (name, p) in props {
                            path.push(name.clone());
                            walk(p, reached, path, out)?;
                            path.pop();
                        }
                    }
                    other => walk(other, false, path, out)?,
                },
                // (data, not schemas)
                "x-mcp-header" | "default" | "const" | "enum" | "examples" => {}
                _ => walk(v, false, path, out)?,
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(schema, true, &mut Vec::new(), &mut out)?;
    let mut seen = HashSet::new();
    for (h, _) in &out {
        if !seen.insert(h.to_ascii_lowercase()) {
            return Err(no(
                format!("x-mcp-header {h} 出现了两次"),
                format!("x-mcp-header {h} is given twice"),
            ));
        }
    }
    Ok(out)
}

/// The schema of a tool's arguments as it is kept: as JSON text up to `TOOL_ARGS_KEPT` bytes; past that its types and
/// what is needed alone; past that too, cut (no longer JSON).
fn schema_kept(s: &Value) -> String {
    let t = s.to_string();
    if t.len() <= TOOL_ARGS_KEPT {
        return t;
    }
    let mut small = Map::new();
    small.insert("type".into(), json!("object"));
    if let Some(props) = s.get("properties").and_then(Value::as_object) {
        let p: Map<String, Value> = props
            .iter()
            .map(|(k, v)| {
                let ty = v.get("type").cloned().unwrap_or(Value::Null);
                (k.clone(), json!({"type": ty}))
            })
            .collect();
        small.insert("properties".into(), Value::Object(p));
    }
    if let Some(r) = s.get("required") {
        small.insert("required".into(), r.clone());
    }
    let t = Value::Object(small).to_string();
    if t.len() <= TOOL_ARGS_KEPT {
        return t;
    }
    let mut end = TOOL_ARGS_KEPT;
    while !t.is_char_boundary(end) {
        end -= 1;
    }
    t[..end].to_string()
}

/// A tool as an app listed it, as the deck keeps it; or why it is not kept.
pub fn tool_from(v: &Value, at: f64) -> Result<Tool, No> {
    let Some(o) = v.as_object() else {
        return Err(no(
            "列出的一项不是对象",
            "an entry of the list is no object",
        ));
    };
    let name = o.get("name").and_then(Value::as_str).unwrap_or("");
    if !a_tool_name(name) {
        let shown = cut(name, TOOL_NAME_MOST);
        return Err(no(
            format!("一个叫「{shown}」的工具：名字要是 1 到 64 个字母、数字或 _ - ."),
            format!("a tool called “{shown}”: a name is 1 to 64 letters, digits, _ - or ."),
        ));
    }
    let schema = o
        .get("inputSchema")
        .cloned()
        .unwrap_or_else(|| json!({"type": "object"}));
    if !schema.is_object() {
        return Err(no(
            format!("工具「{name}」：参数没有用对象来描述"),
            format!("the tool “{name}”: its arguments are not described by an object"),
        ));
    }
    let heads = heads_of(&schema).map_err(|n| {
        no(
            format!("工具「{name}」：{}", n.zh),
            format!("the tool “{name}”: {}", n.en),
        )
    })?;
    let kind = Kind::of(o.get("annotations")) as i64;
    Ok(Tool {
        name: name.to_string(),
        about: cut(
            o.get("description").and_then(Value::as_str).unwrap_or(""),
            TOOL_ABOUT_MOST,
        ),
        args: schema_kept(&schema),
        heads: if heads.is_empty() {
            String::new()
        } else {
            json!(heads).to_string()
        },
        said: kind,
        held: kind,
        open: false,
        listed: true,
        at,
    })
}

/// The arguments of a tool in a line: each name, the kind of value, and `(needed)` for those it needs.
pub fn args_line(schema: &str) -> String {
    let Ok(Value::Object(s)) = serde_json::from_str::<Value>(schema) else {
        return if schema.is_empty() {
            String::new()
        } else {
            "(too large to show)".into()
        };
    };
    let needed: HashSet<&str> = s
        .get("required")
        .and_then(Value::as_array)
        .map(|r| r.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let Some(props) = s.get("properties").and_then(Value::as_object) else {
        return String::new();
    };
    let words: Vec<String> = props
        .iter()
        .map(|(k, v)| {
            let kind = match v.get("type").and_then(Value::as_str) {
                Some("string") => "text",
                Some("integer") => "a whole number",
                Some("number") => "a number",
                Some("boolean") => "true or false",
                Some("array") => "a list",
                Some("object") => "an object",
                _ => "any",
            };
            let need = if needed.contains(k.as_str()) {
                " (needed)"
            } else {
                ""
            };
            format!("{}: {kind}{need}", cut(k, 64))
        })
        .collect();
    cut(&words.join(", "), 400)
}

/// The headers a call of a tool carries for the arguments it asks to see so (HEADS, as kept): the value at each
/// path of ARGS, as text, a whole number or true or false; none where there is none there.
pub fn heads_for(heads: &str, args: &Value) -> Vec<(String, String)> {
    let Ok(list) = serde_json::from_str::<Vec<(String, Vec<String>)>>(heads) else {
        return vec![];
    };
    list.into_iter()
        .filter_map(|(name, path)| {
            let mut v = args;
            for p in &path {
                v = v.get(p)?;
            }
            let text = match v {
                Value::String(s) => s.clone(),
                Value::Bool(b) => b.to_string(),
                Value::Number(n) if n.is_i64() || n.is_u64() => n.to_string(),
                Value::Number(n) => {
                    let f = n.as_f64()?;
                    (f.fract() == 0.0 && f.abs() < 9_007_199_254_740_992.0)
                        .then(|| format!("{}", f as i64))?
                }
                _ => return None,
            };
            Some((name, text))
        })
        .collect()
}

// ---------- the questions under way ----------

/// A worker held for a question about the app named (as names are compared) .1: given back however the question
/// ends, a panic too.
struct Held(Apps, String);

impl Drop for Held {
    fn drop(&mut self) {
        self.0.asking.workers.fetch_sub(1, Ordering::SeqCst);
        let mut m = self
            .0
            .asking
            .an_app
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(n) = m.get_mut(&self.1) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                m.remove(&self.1);
            }
        }
    }
}

/// What the deck keeps of the questions sessions ask while they wait.
#[derive(Clone, Default)]
pub struct Asking {
    /// The questions taken and not yet answered, by id: answered as refused when the plugin is switched off.
    pub under_way: Arc<Mutex<HashSet<String>>>,
    /// The calls each session asked for in the last minute (by the deck's clock), and when one of it refused for
    /// that was last kept.
    pub minute: Arc<Mutex<HashMap<String, VecDeque<f64>>>>,
    pub limit_kept: Arc<Mutex<HashMap<String, f64>>>,
    /// Questions being answered now, all apps together, and of each app (by its name as names are compared).
    pub workers: Arc<AtomicUsize>,
    pub an_app: Arc<Mutex<HashMap<String, usize>>>,
    /// One list of an app's tools at a time: by app.
    pub lists: Arc<Mutex<HashMap<String, Arc<Mutex<()>>>>>,
    /// Lists of each app's tools that came to an end (seen by one who waited for another's).
    pub lists_done: Arc<Mutex<HashMap<String, u64>>>,
    /// When what nobody came for was last swept.
    pub swept: Arc<Mutex<Option<Instant>>>,
}

/// Why a list of an app's tools did not go: the sentence, and the exit status a session's command ends with (2: the
/// app offers none, or it was not asked; 3: it did not answer).
#[derive(Clone, Debug)]
pub struct NotListed {
    pub no: No,
    pub code: i32,
}

fn not_listed(no: No, code: i32) -> NotListed {
    NotListed { no, code }
}

/// One fewer call of an app under way when it is dropped.
struct UnderWay<'a> {
    apps: &'a Apps,
    id: String,
}

impl Drop for UnderWay<'_> {
    fn drop(&mut self) {
        self.apps
            .with(&self.id, |l| l.calls = l.calls.saturating_sub(1));
    }
}

/// An answer to a session's command that refused (2) or that the app did not answer (3), with the sentence why.
fn refusal(code: i32, msg: &str) -> Value {
    json!({"code": code, "msg": msg})
}

impl Apps {
    // ---------- the tools listed ----------

    fn list_lock(&self, id: &str) -> Arc<Mutex<()>> {
        self.asking
            .lists
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(id.to_string())
            .or_default()
            .clone()
    }

    fn lists_done(&self, id: &str) -> u64 {
        *self
            .asking
            .lists_done
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .unwrap_or(&0)
    }

    /// The tools of the app ID asked for now and kept: how many it lists, or why not. One list of an app at a time:
    /// one asked for while another is under way waits for it and takes its outcome.
    pub fn list_now(&self, id: &str) -> Result<usize, NotListed> {
        let lock = self.list_lock(id);
        let before = self.lists_done(id);
        let _one = lock.lock().unwrap_or_else(|e| e.into_inner());
        if self.lists_done(id) != before {
            // (an app tried at /mcp keeps no path until something answered there: one still without is one that
            // offers nothing, whatever was said of the try)
            if let Some(a) = self.app_by_id(id).filter(|a| a.agent == "?") {
                return Err(not_listed(
                    no(
                        format!("应用「{}」没有给智能体用的工具", a.name),
                        format!("the app “{}” offers no tools to agents", a.name),
                    ),
                    2,
                ));
            }
            return match self.with(id, |l| l.list_why.clone()) {
                None => Ok(self.listed_count(id)),
                Some(n) => Err(not_listed(n, 3)),
            };
        }
        self.list_held(id)
    }

    /// The tools of the app ID asked for on a thread of its own, unless a list of it is under way: never on the
    /// pass's own thread, which a slow app must not hold.
    pub fn list_soon(&self, id: &str) {
        self.with(id, |l| l.lists += 1);
        self.list_counted(id);
    }

    /// `list_soon` for a list already counted in the app's `lists`.
    fn list_counted(&self, id: &str) {
        let lock = self.list_lock(id);
        let me = self.clone();
        let id = id.to_string();
        // (counted until it is in, kept or not: the page asks again while one is on its way)
        struct OnItsWay(Apps, String);
        impl Drop for OnItsWay {
            fn drop(&mut self) {
                self.0
                    .with(&self.1, |l| l.lists = l.lists.saturating_sub(1));
            }
        }
        let on_its_way = OnItsWay(self.clone(), id.clone());
        std::thread::spawn(move || {
            let _on_its_way = on_its_way;
            let _one = match lock.try_lock() {
                Ok(one) => one,
                // (a list that panicked leaves the lock as it was: it is still one at a time)
                Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) => return,
            };
            let _ = me.list_held(&id);
        });
    }

    fn listed_count(&self, id: &str) -> usize {
        store::tools(&self.book, id)
            .map(|t| t.iter().filter(|t| t.listed).count())
            .unwrap_or(0)
    }

    /// A list of the app's tools, with its lock held: asked, kept, and what came of it noted.
    fn list_held(&self, id: &str) -> Result<usize, NotListed> {
        let app = self
            .app_by_id(id)
            .ok_or_else(|| not_listed(no("没有这个应用", "No such app"), 2))?;
        let host = self.with(id, |l| l.host);
        let r = self.list_of(&app, host);
        let now = self.now();
        let trying = app.agent == "?";
        self.with(id, |l| {
            l.listed_at = now;
            // (an app tried at /mcp that has nothing there is most apps: nothing is said of it)
            l.list_why = match &r {
                Err(n) if !trying => Some(n.no.clone()),
                _ => None,
            };
        });
        *self
            .asking
            .lists_done
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(id.to_string())
            .or_default() += 1;
        r
    }

    fn app_by_id(&self, id: &str) -> Option<App> {
        store::get(&self.book, id).ok().flatten()
    }

    /// The app's tools asked of it (every page of the list, until `TOOLS_MOST` are kept) and kept. An app nobody
    /// said a tools' path of is tried at `/mcp`, which is kept as its path once it answers as the protocol does.
    fn list_of(&self, app: &App, host: &str) -> Result<usize, NotListed> {
        if app.agent.is_empty() {
            return Err(not_listed(
                no(
                    format!("应用「{}」没有给智能体用的工具", app.name),
                    format!("the app “{}” offers no tools to agents", app.name),
                ),
                2,
            ));
        }
        self.may_send(app).map_err(|n| not_listed(n, 2))?;
        let trying = app.agent == "?";
        let mut a = app.clone();
        if trying {
            a.agent = "/mcp".into();
        }
        let url = agent::where_to(&a, host).map_err(|n| not_listed(n, 2))?;
        let key = keys::get(&app.id).ok_or_else(|| not_listed(no_key(app), 2))?;
        let until = Instant::now() + Duration::from_secs_f64(LIST_WAIT);
        let (mut said, mut cursor) = (Vec::<Value>::new(), None::<String>);
        for _ in 0..8 {
            let mut p = Map::new();
            if let Some(c) = &cursor {
                p.insert("cursor".into(), json!(c));
            }
            let r = agent::ask(
                &url,
                &key,
                "tools/list",
                &p,
                &[],
                until.saturating_duration_since(Instant::now()),
            )
            .map_err(|f| {
                let code = match f {
                    Fail::NoTools(_) | Fail::Redirect(_) | Fail::Bad(..) | Fail::Rpc(..)
                        if trying =>
                    {
                        2
                    }
                    _ => 3,
                };
                not_listed(f.said(&app.name), code)
            })?;
            let Some(tools) = r.get("tools").and_then(Value::as_array) else {
                return Err(not_listed(
                    Fail::Bad(200, "no list of tools".into()).said(&app.name),
                    if trying { 2 } else { 3 },
                ));
            };
            said.extend(tools.iter().cloned());
            cursor = r
                .get("nextCursor")
                .and_then(Value::as_str)
                .filter(|c| !c.is_empty())
                .map(String::from);
            if cursor.is_none() || said.len() >= TOOLS_MOST * 2 {
                break;
            }
        }
        if trying
            && !store::found_agent(&self.book, &app.id, "/mcp").map_err(|e| {
                not_listed(
                    no(
                        format!("记录写不进去：{e}"),
                        format!("the record could not be written: {e}"),
                    ),
                    3,
                )
            })?
        {
            // (somebody said another path meanwhile: what was found at /mcp is not this app's)
            return Err(not_listed(
                no("工具地址刚被改了", "the tools' path was changed meanwhile"),
                3,
            ));
        }
        self.keep_tools(app, &said).map_err(|e| {
            not_listed(
                no(
                    format!("记录写不进去：{e}"),
                    format!("the record could not be written: {e}"),
                ),
                3,
            )
        })
    }

    /// What an app listed, kept: each tool as it says it now, the kind it is held at raised where it says more, those
    /// it no longer lists marked so. Those that cannot be kept are said in an event; so is a tool that now says it is
    /// weaker than it is held at. How many are listed.
    fn keep_tools(&self, app: &App, said: &[Value]) -> anyhow::Result<usize> {
        let now = self.now();
        let (mut kept, mut refused, mut seen) =
            (Vec::<Tool>::new(), Vec::<No>::new(), HashSet::new());
        let mut over = 0;
        for v in said {
            match tool_from(v, now) {
                // (a name listed twice is held at the strongest it was said as: one word of it cannot weaken another)
                Ok(t) if !seen.insert(t.name.clone()) => {
                    if let Some(k) = kept.iter_mut().find(|k| k.name == t.name) {
                        k.said = k.said.max(t.said);
                        k.held = k.held.max(t.held);
                    }
                }
                Ok(t) if kept.len() >= TOOLS_MOST => {
                    let _ = t;
                    over += 1;
                }
                Ok(t) => kept.push(t),
                Err(n) => refused.push(n),
            }
        }
        let old: HashMap<String, Tool> = store::tools(&self.book, &app.id)?
            .into_iter()
            .map(|t| (t.name.clone(), t))
            .collect();
        let names: Vec<String> = kept.iter().map(|t| t.name.clone()).collect();
        let skipped = self.book.tx(|c| {
            for t in kept.iter().filter(|t| old.contains_key(&t.name)) {
                store::tool_said(c, &app.id, t)?;
            }
            store::tools_unlisted(c, &app.id, &names)?;
            let new: Vec<&Tool> = kept.iter().filter(|t| !old.contains_key(&t.name)).collect();
            let have = store::tools_thinned(c, &app.id, TOOLS_KEPT.saturating_sub(new.len()))?;
            let room = TOOLS_KEPT.saturating_sub(have);
            for t in new.iter().take(room) {
                store::tool_said(c, &app.id, t)?;
            }
            Ok(new.len().saturating_sub(room))
        })?;
        let say = |zh: String, en: String| {
            let _ = store::event(&self.book, &app.id, now, "warn", &zh, &en, "", false);
        };
        for n in &refused {
            say(
                format!("它列出的工具有一个没有收下：{}", n.zh),
                format!("A tool it lists was not kept: {}", n.en),
            );
        }
        if over + skipped > 0 {
            say(
                format!(
                    "它列出的工具太多，有 {} 个没有收下（最多 {TOOLS_MOST} 个）",
                    over + skipped
                ),
                format!(
                    "It lists too many tools: {} were not kept ({TOOLS_MOST} at most)",
                    over + skipped
                ),
            );
        }
        for t in &kept {
            if let Some(o) = old.get(&t.name)
                && t.said < o.held
                && t.said != o.said
            {
                let (said, held) = (Kind::from_i64(t.said), Kind::from_i64(o.held));
                say(
                    format!(
                        "工具「{}」现在说自己是「{}」，但仍按「{}」对待，直到你在应用页上采纳它的新说法",
                        t.name,
                        with_zh(said),
                        with_zh(held)
                    ),
                    format!(
                        "The tool “{}” now says it {}, and is still held at “{}” until the person takes its new word on the app's page",
                        t.name,
                        said.word(),
                        held.word()
                    ),
                );
            }
        }
        Ok(kept.len() - skipped.min(kept.len()))
    }

    /// The app's tools for the page: each as it is kept, the kind said and held, whether it is open to sessions and
    /// whether it was in the last list.
    pub fn tools_view(&self, id: &str) -> Vec<Value> {
        store::tools(&self.book, id)
            .unwrap_or_default()
            .into_iter()
            .map(|t| {
                let args = serde_json::from_str::<Value>(&t.args).unwrap_or(Value::String(t.args.clone()));
                json!({"name": t.name, "sentence": t.about, "args": args, "args_line": args_line(&t.args),
                       "said": Kind::from_i64(t.said).word(), "held": Kind::from_i64(t.held).word(),
                       "open": t.open, "listed": t.listed, "at": t.at})
            })
            .collect()
    }

    /// The app's newest calls for the page.
    pub fn calls_view(&self, id: &str) -> Vec<Value> {
        store::calls(&self.book, id, CALLS_SHOWN)
            .unwrap_or_default()
            .into_iter()
            .map(|k| {
                json!({"at": k.at, "by": k.by, "tool": k.tool, "kind": Kind::from_i64(k.kind).word(),
                       "args": k.args, "ran": k.ran, "failed": k.failed,
                       "why": if k.en.is_empty() { k.why.clone() } else { tx(&k.why, &k.en).to_string() },
                       "ms": k.ms})
            })
            .collect()
    }

    // ---------- the questions of sessions ----------

    /// The watcher's look, several times a second and apart from the pass: the questions of its kinds taken and each
    /// handed to a worker; what nobody came for swept about once a minute. The seconds to rest.
    pub fn asked_pass(&self) -> f64 {
        if self.is_off() {
            return 1.0;
        }
        {
            let mut swept = self.asking.swept.lock().unwrap_or_else(|e| e.into_inner());
            if swept.is_none_or(|t| t.elapsed() >= Duration::from_secs(60)) {
                *swept = Some(Instant::now());
                answered::sweep();
            }
        }
        for q in answered::take(&ASKED, 16) {
            if self.asking.workers.load(Ordering::SeqCst) >= WORKERS_MOST {
                let _ = answered::answer(
                    &q.id,
                    &refusal(
                        2,
                        "sturnus is answering many questions just now: try again in a moment",
                    ),
                );
                continue;
            }
            {
                // (under the lock the switch-off answers what is under way with: either that sees this one, or this
                // sees that the plugin is off)
                let mut under_way = self
                    .asking
                    .under_way
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                if self.is_off() {
                    let _ = answered::answer(&q.id, &switched_off());
                    continue;
                }
                under_way.insert(q.id.clone());
            }
            // (one app's questions hold at most a few workers, whoever asks: names are a session's own word)
            let of = super::name_key(q.body.get("app").and_then(Value::as_str).unwrap_or(""));
            let room = {
                let mut m = self.asking.an_app.lock().unwrap_or_else(|e| e.into_inner());
                let n = m.entry(of.clone()).or_default();
                let room = *n < WORKERS_AN_APP;
                if room {
                    *n += 1;
                }
                room
            };
            if !room {
                self.answer_once(
                    &q.id,
                    &refusal(
                        2,
                        &format!(
                            "{WORKERS_AN_APP} questions about this app are being answered already: try again in a while"
                        ),
                    ),
                );
                continue;
            }
            self.asking.workers.fetch_add(1, Ordering::SeqCst);
            let held = Held(self.clone(), of);
            std::thread::spawn(move || {
                let me = &held.0;
                let v = match q.kind.as_str() {
                    "app-call" => me.call(&q),
                    "app-check" => me.check(&q),
                    _ => me.tools_asked(&q),
                };
                me.answer_once(&q.id, &v);
            });
        }
        0.2
    }

    /// The answer to the question ID, unless it was answered already (as refused, by the switch-off).
    fn answer_once(&self, id: &str, v: &Value) {
        let mine = self
            .asking
            .under_way
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id);
        if mine && let Err(e) = answered::answer(id, v) {
            tracing::warn!("apps: an answer could not be written: {e}");
        }
    }

    /// The plugin is switched off: every question under way is answered as refused now (a call that went to the app
    /// may still run there: that is said).
    pub fn refuse_under_way(&self) {
        let ids: Vec<String> = self
            .asking
            .under_way
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain()
            .collect();
        for id in ids {
            let _ = answered::answer(&id, &switched_off());
        }
    }

    /// `amail app tools NAME`: the app's tools asked for now, as the deck then keeps them.
    pub fn tools_asked(&self, q: &Asked) -> Value {
        let name = q.body.get("app").and_then(Value::as_str).unwrap_or("");
        let Some(app) = store::named(&self.book, name).ok().flatten() else {
            return refusal(
                2,
                &format!(
                    "there is no app called “{}” (amail app list)",
                    cut(name, 60)
                ),
            );
        };
        if app.agent.is_empty() {
            return refusal(
                2,
                &format!(
                    "the app “{}” offers no tools to agents: it has no address for them (the person or its adder gives one with `amail app add --name \"{}\" --agent /PATH`)",
                    app.name, app.name
                ),
            );
        }
        if let Err(n) = self.may_send(&app) {
            return refusal(2, &n.en);
        }
        if let Err(n) = self.list_now(&app.id) {
            let msg = if n.code == 2 && app.agent == "?" {
                format!(
                    "the app “{}” offers no tools to agents: nothing answered as the protocol does at its address's /mcp",
                    app.name
                )
            } else {
                n.no.en.clone()
            };
            return refusal(n.code, &msg);
        }
        let app = self.app_by_id(&app.id).unwrap_or(app);
        let tools: Vec<Value> = store::tools(&self.book, &app.id)
            .unwrap_or_default()
            .into_iter()
            .filter(|t| t.listed)
            .map(|t| {
                let held = Kind::from_i64(t.held);
                let person = match held {
                    Kind::Reads => false,
                    Kind::Changes => app.only_read,
                    Kind::CannotBeUndone => !t.open,
                };
                json!({"name": t.name, "sentence": t.about, "kind": held.word(),
                       "said": Kind::from_i64(t.said).word(), "open": t.open, "only_the_person": person,
                       "args": args_line(&t.args)})
            })
            .collect();
        json!({"code": 0, "app": app.name, "only_read": app.only_read, "tools": tools})
    }

    /// `amail app call NAME TOOL`: decided by the rules before anything is sent, then sent, kept, and answered.
    pub fn call(&self, q: &Asked) -> Value {
        self.call_by(q, None)
    }

    /// A call, by a session (PERSON none) or by the person from the app's page (whether they said once more that
    /// they mean it, which a tool that cannot be undone asks of them). The person may use every tool; where a
    /// request may go, the app's key, the calls of an app under way at once and what is kept hold for both.
    pub(crate) fn call_by(&self, q: &Asked, person: Option<bool>) -> Value {
        let begun = Instant::now();
        let b = &q.body;
        let name = b.get("app").and_then(Value::as_str).unwrap_or("");
        let tool = b.get("tool").and_then(Value::as_str).unwrap_or("");
        let args = b.get("args").cloned().unwrap_or_else(|| json!({}));
        let wait = b
            .get("timeout")
            .and_then(Value::as_f64)
            .filter(|w| w.is_finite())
            .unwrap_or(CALL_WAIT)
            .clamp(1.0, CALL_WAIT_MOST);
        let until = begun + Duration::from_secs_f64(wait);
        // (the person's call names the app by its id, which no rename moves to another app)
        let found = match (person, b.get("id").and_then(Value::as_str)) {
            (Some(_), Some(id)) if super::is_id(id) => store::get(&self.book, id),
            (Some(_), _) => Ok(None),
            (None, _) => store::named(&self.book, name),
        };
        let Some(app) = found.ok().flatten() else {
            return refusal(
                2,
                &format!(
                    "there is no app called “{}” (amail app list)",
                    cut(name, 60)
                ),
            );
        };
        let from = match person {
            // (the person: kept with no name, which the page shows as theirs)
            Some(_) => Some(String::new()),
            None => super::routes::a_session(&q.from).filter(|f| !f.is_empty()),
        };
        let args_text = cut(&args.to_string(), CALL_ARGS_KEPT);
        let mut kept = Call {
            at: self.now(),
            // (a name that is none is kept as none: never as '' , which is the person's)
            by: from
                .clone()
                .unwrap_or_else(|| format!("?{}", cut(&q.from, 60))),
            tool: cut(tool, TOOL_NAME_MOST),
            kind: Kind::CannotBeUndone as i64,
            args: args_text,
            ..Call::default()
        };
        let refuse = |kept: &mut Call, n: No, keep: bool| -> Value {
            if keep {
                kept.why = n.zh.clone();
                kept.en = n.en.clone();
                kept.ms = begun.elapsed().as_millis() as i64;
                let _ = store::call_kept(&self.book, &app.id, kept);
            }
            json!({"code": 2, "msg": n.en, "zh": n.zh, "app": app.name, "tool": kept.tool})
        };
        let Some(from) = from else {
            let (zh, en) = sturnus_deck::matters::asker::name_rule();
            return refuse(
                &mut kept,
                no(
                    format!("问的一方没有说出会话的名字（{zh}）"),
                    format!("who asks did not give a session's name ({en})"),
                ),
                true,
            );
        };
        if !a_tool_name(tool) {
            return refuse(
                &mut kept,
                no(
                    "工具名要是 1 到 64 个字母、数字或 _ - .",
                    "a tool's name is 1 to 64 letters, digits, _ - or .",
                ),
                true,
            );
        }
        if !args.is_object() {
            return refuse(
                &mut kept,
                no(
                    "参数要是一个 JSON 对象",
                    "the arguments are one JSON object",
                ),
                true,
            );
        }
        if args.to_string().len() > ARGS_MOST {
            return refuse(
                &mut kept,
                no("参数超过了 64 KB", "the arguments are over 64 KB"),
                true,
            );
        }
        // ---------- the limits ----------
        let now = self.now();
        // (a minute's calls are counted for a session; the person is held by the calls under way alone)
        let over = person.is_none() && {
            let mut m = self.asking.minute.lock().unwrap_or_else(|e| e.into_inner());
            // (names a question gives are its own word: those that asked nothing in the last minute are let go, so
            // that a flood of names does not grow this)
            if m.len() > 1000 {
                m.retain(|_, t| t.back().is_some_and(|t| now - *t < 60.0));
            }
            let mine = m.entry(from.clone()).or_default();
            while mine.front().is_some_and(|t| now - *t >= 60.0) {
                mine.pop_front();
            }
            let over = mine.len() >= A_MINUTE;
            if !over {
                mine.push_back(now);
            }
            over
        };
        // (a refusal for a limit is kept once a minute for a session: one that asks past it must not push the calls
        // that went out of what is kept)
        let keep_limit = || {
            let mut k = self
                .asking
                .limit_kept
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if k.len() > 1000 {
                k.retain(|_, t| now - *t < 60.0);
            }
            let due = k.get(&from).is_none_or(|t| now - *t >= 60.0);
            if due {
                k.insert(from.clone(), now);
            }
            due
        };
        if over {
            let keep = keep_limit();
            return refuse(
                &mut kept,
                no(
                    format!("一条会话一分钟最多调用 {A_MINUTE} 次：等一会儿再试"),
                    format!(
                        "a session makes {A_MINUTE} calls a minute at most: try again in a while"
                    ),
                ),
                keep,
            );
        }
        let taken = self.with(&app.id, |l| {
            let free = l.calls < AT_ONCE;
            if free {
                l.calls += 1;
            }
            free
        });
        if !taken {
            let keep = keep_limit();
            return refuse(
                &mut kept,
                no(
                    format!(
                        "应用「{}」正忙：已经有 {AT_ONCE} 个调用在进行，等一会儿再试",
                        app.name
                    ),
                    format!(
                        "the app “{}” is busy: {AT_ONCE} calls of it are under way; try again in a while",
                        app.name
                    ),
                ),
                keep,
            );
        }
        let _under_way = UnderWay {
            apps: self,
            id: app.id.clone(),
        };
        // ---------- the rules ----------
        if let Err(n) = self.may_send(&app) {
            return refuse(&mut kept, n, true);
        }
        if app.tools_path().is_none() && app.agent != "?" {
            return refuse(
                &mut kept,
                no(
                    format!("应用「{}」没有给智能体用的工具", app.name),
                    format!("the app “{}” offers no tools to agents", app.name),
                ),
                true,
            );
        }
        let known = |a: &App| {
            store::tool(&self.book, &a.id, tool)
                .ok()
                .flatten()
                .filter(|t| t.listed)
        };
        let mut t = known(&app);
        if t.is_none() {
            // (a tool not in the last list: the list is asked for once more)
            let _ = self.list_now(&app.id);
            t = known(&app);
        }
        let app = self.app_by_id(&app.id).unwrap_or_else(|| app.clone());
        // (the row as it is now: an address changed while the list was asked for is judged as the new one)
        if let Err(n) = self.may_send(&app) {
            return refuse(&mut kept, n, true);
        }
        if person.is_some()
            && b.get("seen").and_then(Value::as_str) != Some(agent::seen_of(&app).as_str())
        {
            return refuse(
                &mut kept,
                no(
                    format!(
                        "应用「{}」的地址或工具路径在你点之后变了：没有运行，再看一眼",
                        app.name
                    ),
                    format!(
                        "the address or the tools' path of the app “{}” changed after you asked: it did not run; look again",
                        app.name
                    ),
                ),
                true,
            );
        }
        let Some(t) = t else {
            return refuse(
                &mut kept,
                no(
                    format!(
                        "应用「{}」没有叫「{tool}」的工具（amail app tools）",
                        app.name
                    ),
                    format!(
                        "the app “{}” offers no tool “{tool}” (amail app tools \"{}\")",
                        app.name, app.name
                    ),
                ),
                true,
            );
        };
        let held = Kind::from_i64(t.held);
        kept.kind = held as i64;
        let page = |zh: &str, en: &str| no(zh.to_string(), en.to_string());
        match held {
            Kind::Reads => {}
            Kind::Changes if app.only_read && person.is_none() => {
                return refuse(
                    &mut kept,
                    page(
                        &format!(
                            "「{tool}」会改东西，而开发者把应用「{}」设成了会话只能读；要改的话，在应用页上把「会话只读」关掉",
                            app.name
                        ),
                        &format!(
                            "“{tool}” changes something, and the person set the app “{}” to sessions only read; the person can change that on the app's page",
                            app.name
                        ),
                    ),
                    true,
                );
            }
            Kind::Changes => {}
            Kind::CannotBeUndone if person == Some(false) => {
                // (the page asks once more and says so with its second request: nothing is kept of the first)
                return refuse(
                    &mut kept,
                    page(
                        &format!("「{tool}」做的事不可恢复：再确认一次才运行"),
                        &format!(
                            "what “{tool}” does cannot be undone: it runs once you say so once more"
                        ),
                    ),
                    false,
                );
            }
            Kind::CannotBeUndone if person.is_none() && !t.open => {
                return refuse(
                    &mut kept,
                    page(
                        &format!(
                            "「{tool}」做的事不可恢复，会话不能用它，除非开发者在应用「{}」的页面上为会话打开这个工具",
                            app.name
                        ),
                        &format!(
                            "what “{tool}” does cannot be undone, and only the person uses it unless they open it to sessions on the page of the app “{}”",
                            app.name
                        ),
                    ),
                    true,
                );
            }
            Kind::CannotBeUndone => {}
        }
        let host = self.with(&app.id, |l| l.host);
        let url = match agent::where_to(&app, host) {
            Ok(u) => u,
            Err(n) => return refuse(&mut kept, n, true),
        };
        let Some(key) = keys::get(&app.id) else {
            return refuse(&mut kept, no_key(&app), true);
        };
        if self.is_off() {
            return switched_off();
        }
        // ---------- sent ----------
        kept.sent = true;
        let mut p = Map::new();
        p.insert("name".into(), json!(tool));
        p.insert("arguments".into(), args.clone());
        let heads = heads_for(&t.heads, &args);
        let sent = Instant::now();
        let r = agent::ask(
            &url,
            &key,
            "tools/call",
            &p,
            &heads,
            until.saturating_duration_since(Instant::now()),
        );
        kept.ms = sent.elapsed().as_millis() as i64;
        match r {
            Ok(result) => {
                let failed = result.get("isError") == Some(&json!(true));
                kept.ran = true;
                kept.failed = failed;
                let _ = store::call_kept(&self.book, &app.id, &kept);
                let (text, cut_off) = shown(&result);
                json!({"code": if failed { 1 } else { 0 }, "app": app.name, "tool": tool, "text": text,
                       "cut": cut_off})
            }
            Err(f) => {
                let n = f.said(&app.name);
                kept.why = n.zh.clone();
                kept.en = n.en.clone();
                let _ = store::call_kept(&self.book, &app.id, &kept);
                json!({"code": 3, "msg": n.en, "zh": n.zh, "app": app.name, "tool": tool})
            }
        }
    }

    /// Whether the deck sends anything to APP at all: to an app on this machine, yes; to one elsewhere, once the
    /// person has opened it on its page. Any session can add an address and hand the deck a key file to take there
    /// (`amail app key --read`): without this a session that has no network of its own would have one through the
    /// deck, to any address it names, and a key of the person's could be carried along.
    pub(crate) fn may_send(&self, app: &App) -> Result<(), No> {
        // (its address changed where this program did not see it: nothing goes until the pass has made it begin
        // anew, its key taken away first)
        if !app.bound.is_empty() && app.bound != agent::bound_of(app) {
            return Err(no(
                format!(
                    "应用「{}」的地址在 Sturnus 之外被改过：它要从头开始（原来的钥匙和开关不再沿用），稍后再试",
                    app.name
                ),
                format!(
                    "the address of the app “{}” was changed outside Sturnus: it begins anew (the key and the switches it had do not carry over); try again in a moment",
                    app.name
                ),
            ));
        }
        if !agent::away(app) || app.away_open {
            return Ok(());
        }
        let at = super::an_address(&app.url)
            .map(|(_, host, _)| host)
            .unwrap_or_default();
        Err(no(
            format!(
                "应用「{}」不在这台电脑上（{at}）：开发者在它的页面上打开之前，Sturnus 不向它发任何请求",
                app.name
            ),
            format!(
                "the app “{}” is not on this machine ({at}): Sturnus sends it nothing until the person opens it, on the app's page",
                app.name
            ),
        ))
    }

    // ---------- the switches, the person's ----------

    /// Whether the deck sends anything to an app that is not on this machine. Opened, its tools are asked for.
    pub fn away_open(&self, id: &str, on: bool) -> Result<App, No> {
        let app = self.app_of(id)?;
        store::set_away_open(&self.book, id, on).map_err(of_record)?;
        if on {
            self.list_soon(id);
        }
        Ok(app)
    }

    /// Whether sessions only read the app's tools.
    pub fn only_read(&self, id: &str, on: bool) -> Result<App, No> {
        let app = self.app_of(id)?;
        store::set_only_read(&self.book, id, on).map_err(of_record)?;
        Ok(app)
    }

    /// Whether sessions may use the app's tool NAME (one that cannot be undone).
    pub fn tool_open(&self, id: &str, name: &str, on: bool) -> Result<App, No> {
        let app = self.app_of(id)?;
        if !store::tool_open(&self.book, id, name, on).map_err(of_record)? {
            return Err(no_tool(name));
        }
        Ok(app)
    }

    /// The person takes the weaker word of the app's tool NAME: it is held from now on at what it says now.
    pub fn kind_taken(&self, id: &str, name: &str) -> Result<App, No> {
        let app = self.app_of(id)?;
        if !store::kind_taken(&self.book, id, name).map_err(of_record)? {
            return Err(no_tool(name));
        }
        Ok(app)
    }

    /// The path of the app's tools' address ('' or `none`: it has none), and its tools asked for anew.
    pub fn agent_set(&self, id: &str, path: &str) -> Result<App, No> {
        let app = self.app_of(id)?;
        let agent = a_tools_given(path)?;
        store::set_agent(&self.book, id, &agent).map_err(of_record)?;
        if agent != app.agent {
            // (what answers at another path of the same server may be another app: what was kept of the tools at
            // the old one, and what the person opened to sessions there, go)
            self.book
                .tx(|c| store::tools_anew_in(c, id))
                .map_err(of_record)?;
        }
        self.with(id, |l| l.list_due = true);
        Ok(app)
    }

    /// A new key for an app the deck runs: written to its file, and its program started anew where it runs (through
    /// the gate, as a restart is), so that an app that read its key once reads the new one. The file's path, and
    /// whether the program is being started anew (not when a deploy or a restart has it in hand already: that one
    /// starts it with the new key).
    pub fn key_new(&self, id: &str) -> Result<(App, std::path::PathBuf, bool), No> {
        let app = self.app_of(id)?;
        if !app.runs() {
            return Err(no(
                "这个应用只是一个地址：它的钥匙用 amail app key 名字 --write 路径 或 --read 路径 来给",
                "This app is only an address: its key is given with amail app key NAME --write PATH or --read PATH",
            ));
        }
        let key = keys::made().map_err(|e| {
            no(
                format!("钥匙做不出来：{e}"),
                format!("No key could be made: {e}"),
            )
        })?;
        keys::put(&app.id, &key).map_err(|e| {
            no(
                format!("钥匙文件写不进去：{e}"),
                format!("The key file could not be written: {e}"),
            )
        })?;
        let anew = app.pid != 0 && self.restart(&app.id).is_ok();
        Ok((app, keys::path_of(id), anew))
    }

    /// `amail app key NAME --new | --write PATH | --read PATH`, handed in by BY: what to tell it (never the key).
    pub fn key_hand(&self, app: &App, by: &str, how: &str, path: &str) -> Result<String, No> {
        super::routes::adders_only(
            app,
            by,
            "它的钥匙由开发者或加它的会话来换",
            "its key is the person's to change, or its adder's",
        )?;
        // (a key Sturnus keeps for another app is not one a session may have given to, or taken for, this one: the
        // deck would carry it to the address this app names)
        let theirs = |k: &str| {
            store::all(&self.book)
                .unwrap_or_default()
                .iter()
                .any(|o| o.id != app.id && keys::get(&o.id).as_deref() == Some(k))
        };
        if matches!(how, "write" | "read") && keys::in_keys_folder(path) {
            return Err(no(
                "那是 Sturnus 自己存钥匙的目录：不能在那里读写",
                "That is Sturnus's own folder of keys: nothing is read or written there for a session",
            ));
        }
        let kept_failed = |e: std::io::Error| {
            no(
                format!("钥匙文件写不进去：{e}"),
                format!("Sturnus's key file could not be written: {e}"),
            )
        };
        match how {
            "new" => {
                let (app, file, anew) = self.key_new(&app.id)?;
                Ok(format!(
                    "app “{}”: a new key is kept in {} (0600){}",
                    app.name,
                    file.display(),
                    if anew {
                        " and the app is being started anew to read it"
                    } else {
                        "; the app reads it when it is next started"
                    }
                ))
            }
            "write" | "read" if app.runs() => Err(no(
                "Sturnus 运行的应用从 Sturnus 自己的文件里读钥匙：要换一把用 --new",
                "An app Sturnus runs reads its key from Sturnus's own file: --new gives it another",
            )),
            "write" => {
                let key = keys::made().map_err(|e| {
                    no(
                        format!("钥匙做不出来：{e}"),
                        format!("No key could be made: {e}"),
                    )
                })?;
                keys::write_to(path, &key, &theirs)?;
                keys::put(&app.id, &key).map_err(kept_failed)?;
                self.with(&app.id, |l| l.list_due = true);
                Ok(format!(
                    "app “{}”: a new key is written to {path} (0600) and kept by sturnus; the app reads it from there (a unit's EnvironmentFile=, a container's --env-file, or STURNUS_APP_KEY_FILE={path} for the kit), and sturnus puts it on every call",
                    app.name
                ))
            }
            "read" => {
                let (key, open) = keys::read_from(path)?;
                if theirs(&key) {
                    return Err(keys::another_s(path));
                }
                keys::put(&app.id, &key).map_err(kept_failed)?;
                self.with(&app.id, |l| l.list_due = true);
                Ok(format!(
                    "app “{}”: the key in {path} is now the one sturnus puts on its calls (kept in a file of sturnus's own, 0600){}",
                    app.name,
                    if open {
                        format!("; {path} can be read by others than you: chmod 600 it")
                    } else {
                        String::new()
                    }
                ))
            }
            _ => Err(no(
                "要说 --new、--write 路径 或 --read 路径",
                "Say --new, --write PATH or --read PATH",
            )),
        }
    }

    fn app_of(&self, id: &str) -> Result<App, No> {
        if !super::is_id(id) {
            return Err(no("没有这个应用", "No such app"));
        }
        store::get(&self.book, id)
            .map_err(of_record)?
            .ok_or_else(|| no("没有这个应用", "No such app"))
    }

    /// Whether an app's tools are to be asked for in a pass: due since it came up or something changed, or not asked
    /// for in `LIST_EVERY` (for an app with a tools' path). Whether a list was begun.
    pub fn list_if_due(&self, app: &App, now: f64, up: bool) -> bool {
        if app.agent.is_empty() || !up {
            return false;
        }
        let due = self.with(&app.id, |l| {
            let due = l.list_due
                || (app.tools_path().is_some()
                    && (l.listed_at == 0.0 || now - l.listed_at >= LIST_EVERY));
            if due {
                l.list_due = false;
                // (asked for at most this often, whatever came of it)
                l.listed_at = now;
                // (counted here, with the same hold: at no moment is it neither due nor on its way)
                l.lists += 1;
            }
            due
        });
        if due {
            self.list_counted(&app.id);
        }
        due
    }
}

/// A path given for an app's tools: '' or `none`, none; else a tools' path.
pub fn a_tools_given(path: &str) -> Result<String, No> {
    match path.trim() {
        "" | "none" => Ok(String::new()),
        p => agent::a_tools_path(p).ok_or_else(|| {
            no(
                "工具地址的路径以 / 开头，只用字母、数字和 - _ . ~ /，不带 .. 和 //",
                "The tools' path begins with / and holds letters, digits and - _ . ~ / only, no .. and no //",
            )
        }),
    }
}

fn of_record(e: anyhow::Error) -> No {
    no(
        format!("记录读写不了：{e}"),
        format!("The record could not be read or written: {e}"),
    )
}

fn no_tool(name: &str) -> No {
    no(
        format!("没有叫「{}」的工具", cut(name, 64)),
        format!("There is no tool called “{}”", cut(name, 64)),
    )
}

pub(crate) fn no_key(app: &App) -> No {
    if app.runs() {
        no(
            format!(
                "Sturnus 还没有应用「{}」的钥匙：它下次启动时会做一把",
                app.name
            ),
            format!(
                "sturnus has no key for the app “{}” yet: one is made when it is next started",
                app.name
            ),
        )
    } else {
        no(
            format!(
                "Sturnus 没有应用「{}」的钥匙：用 amail app key \"{}\" --write 路径 做一把交给它，或者 --read 路径 收下它已有的",
                app.name, app.name
            ),
            format!(
                "sturnus has no key for the app “{}”: `amail app key \"{}\" --write PATH` makes one to give it, `--read PATH` takes the one it has",
                app.name, app.name
            ),
        )
    }
}

/// The answer to a question under way when the plugin is switched off.
fn switched_off() -> Value {
    refusal(
        2,
        "apps were switched off while this was under way: nothing more is done (a call that had reached the app may still have run there)",
    )
}

fn with_zh(k: Kind) -> &'static str {
    match k {
        Kind::Reads => "读",
        Kind::Changes => "改",
        Kind::CannotBeUndone => "不可恢复",
    }
}

/// What a tool's result says, as a session is shown it: its text (several blocks one after the other), or its
/// structured content as JSON where it gave no text; what is no text named, not sent. Escape sequences and control
/// characters taken out (`agent::plain`). At most `SHOWN_MOST` bytes, and how many were not shown.
pub fn shown(result: &Map<String, Value>) -> (String, usize) {
    let short = |v: Option<&Value>| cut(v.and_then(Value::as_str).unwrap_or(""), 100);
    let mut parts: Vec<String> = Vec::new();
    for c in result
        .get("content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let kind = c.get("type").and_then(Value::as_str).unwrap_or("");
        parts.push(match kind {
            "text" => c
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            "image" => format!("[an image ({}), not sent]", short(c.get("mimeType"))),
            "audio" => format!("[a sound ({}), not sent]", short(c.get("mimeType"))),
            "resource_link" => format!("[a link to a resource: {}]", short(c.get("uri"))),
            "resource" => match c.pointer("/resource/text").and_then(Value::as_str) {
                Some(t) => t.to_string(),
                None => format!(
                    "[a resource ({}), not sent]",
                    short(c.pointer("/resource/mimeType"))
                ),
            },
            other => format!("[something of the kind “{}”, not sent]", cut(other, 40)),
        });
    }
    let has_text = result
        .get("content")
        .and_then(Value::as_array)
        .is_some_and(|a| {
            a.iter()
                .any(|c| c.get("type").and_then(Value::as_str) == Some("text"))
        });
    if !has_text && let Some(s) = result.get("structuredContent") {
        parts.insert(0, s.to_string());
    }
    // (its words reach a terminal and a page: nothing in them that a terminal would obey)
    let all = agent::plain(&parts.join("\n"));
    if all.len() <= SHOWN_MOST {
        return (all, 0);
    }
    let mut end = SHOWN_MOST;
    while !all.is_char_boundary(end) {
        end -= 1;
    }
    (all[..end].to_string(), all.len() - end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_is_read_from_the_annotations_as_everyone_reads_them() {
        let k = |v: Value| Kind::of(Some(&v));
        assert_eq!(k(json!({"readOnlyHint": true})), Kind::Reads);
        assert_eq!(
            k(json!({"readOnlyHint": true, "destructiveHint": true})),
            Kind::Reads
        );
        assert_eq!(
            k(json!({"readOnlyHint": false, "destructiveHint": false})),
            Kind::Changes
        );
        for v in [
            json!({}),
            json!({"readOnlyHint": false}),
            json!({"destructiveHint": false}),
            json!({"readOnlyHint": "true"}),
            json!({"readOnlyHint": false, "destructiveHint": "false"}),
            json!({"readOnlyHint": false, "destructiveHint": true}),
            json!([true]),
        ] {
            assert_eq!(k(v.clone()), Kind::CannotBeUndone, "{v}");
        }
        assert_eq!(Kind::of(None), Kind::CannotBeUndone);
        assert!(Kind::Reads < Kind::Changes && Kind::Changes < Kind::CannotBeUndone);
    }

    #[test]
    fn headers_asked_for_by_a_tool_are_held_to_the_transport_s_rules() {
        let s = json!({"type": "object", "properties": {
            "region": {"type": "string", "x-mcp-header": "Region"},
            "n": {"type": "integer", "x-mcp-header": "N"},
            "deep": {"type": "object", "properties": {"on": {"type": "boolean", "x-mcp-header": "On"}}},
            "query": {"type": "string", "default": {"x-mcp-header": "data, not a schema"}}}});
        assert_eq!(
            heads_of(&s).unwrap(),
            vec![
                ("Region".to_string(), vec!["region".to_string()]),
                ("N".to_string(), vec!["n".to_string()]),
                ("On".to_string(), vec!["deep".to_string(), "on".to_string()]),
            ]
        );
        for bad in [
            json!({"type": "object", "x-mcp-header": "Root"}),
            json!({"type": "object", "properties": {"a": {"type": "number", "x-mcp-header": "A"}}}),
            json!({"type": "object", "properties": {"a": {"x-mcp-header": "A"}}}),
            json!({"type": "object", "properties": {"a": {"type": "string", "x-mcp-header": ""}}}),
            json!({"type": "object", "properties": {"a": {"type": "string", "x-mcp-header": "A B"}}}),
            json!({"type": "object", "properties": {"a": {"type": "string", "x-mcp-header": "A\r\nX: y"}}}),
            json!({"type": "object", "properties": {"a": {"type": "string", "x-mcp-header": 3}}}),
            json!({"type": "object", "properties": {
                "a": {"type": "string", "x-mcp-header": "Same"}, "b": {"type": "string", "x-mcp-header": "same"}}}),
            json!({"type": "object", "properties": {"l": {"type": "array", "items": {"type": "string", "x-mcp-header": "I"}}}}),
            json!({"type": "object", "anyOf": [{"properties": {"a": {"type": "string", "x-mcp-header": "A"}}}]}),
            json!({"type": "object", "$defs": {"x": {"type": "string", "x-mcp-header": "X"}}}),
        ] {
            assert!(heads_of(&bad).is_err(), "{bad}");
        }
        let heads = json!(heads_of(&s).unwrap()).to_string();
        assert_eq!(
            heads_for(
                &heads,
                &json!({"region": "us-west1", "n": 42, "deep": {"on": true}, "query": "x"})
            ),
            vec![
                ("Region".to_string(), "us-west1".to_string()),
                ("N".to_string(), "42".to_string()),
                ("On".to_string(), "true".to_string())
            ]
        );
        assert_eq!(
            heads_for(&heads, &json!({"region": null, "n": 4.0})),
            vec![("N".to_string(), "4".to_string())]
        );
    }

    #[test]
    fn a_tool_is_kept_by_its_name_its_sentence_and_its_arguments() {
        let t = tool_from(
            &json!({"name": "look_now", "description": "Ask again.\nNow.", "annotations":
                {"readOnlyHint": false, "destructiveHint": false},
                "inputSchema": {"type": "object", "properties": {"only": {"type": "string"}, "n": {"type": "integer"}},
                                "required": ["n"]}}),
            1.0,
        )
        .unwrap();
        assert_eq!(
            (t.name.as_str(), t.about.as_str(), t.said, t.held),
            ("look_now", "Ask again. Now.", 1, 1)
        );
        assert_eq!(args_line(&t.args), "only: text, n: a whole number (needed)");
        for bad in [
            json!({"name": ""}),
            json!({"name": "a b"}),
            json!({"name": "a\nb"}),
            json!({"name": "x".repeat(65)}),
            json!({"name": "é"}),
            json!({"name": 3}),
            json!({"name": "ok", "inputSchema": "no"}),
            json!("a tool"),
        ] {
            assert!(tool_from(&bad, 1.0).is_err(), "{bad}");
        }
        let long = tool_from(&json!({"name": "a", "description": "w ".repeat(500)}), 1.0).unwrap();
        assert!(
            long.about.chars().count() <= TOOL_ABOUT_MOST + 1,
            "{}",
            long.about.len()
        );
        let big: Map<String, Value> = (0..200)
            .map(|i| {
                (
                    format!("arg{i}"),
                    json!({"type": "string", "description": "x".repeat(40)}),
                )
            })
            .collect();
        let t = tool_from(
            &json!({"name": "big", "inputSchema": {"type": "object", "properties": big}}),
            1.0,
        )
        .unwrap();
        // (too large as it was said: its types and what is needed alone)
        assert!(t.args.len() <= TOOL_ARGS_KEPT && !t.args.contains("description"));
        assert!(
            args_line(&t.args).starts_with("arg0: text"),
            "{}",
            args_line(&t.args)
        );
        // (too large even so: cut, and no longer shown)
        let huge: Map<String, Value> = (0..1000)
            .map(|i| (format!("argument{i}"), json!({"type": "string"})))
            .collect();
        let t = tool_from(
            &json!({"name": "huge", "inputSchema": {"type": "object", "properties": huge}}),
            1.0,
        )
        .unwrap();
        assert_eq!(t.args.len(), TOOL_ARGS_KEPT);
        assert_eq!(args_line(&t.args), "(too large to show)");
    }

    #[test]
    fn what_a_tool_gave_is_shown_as_text_and_what_is_no_text_named() {
        let r = |v: Value| v.as_object().unwrap().clone();
        assert_eq!(
            shown(&r(
                json!({"content": [{"type": "text", "text": "a"}, {"type": "image", "data": "AAAA",
                                         "mimeType": "image/png"}]})
            )),
            ("a\n[an image (image/png), not sent]".to_string(), 0)
        );
        assert_eq!(
            shown(&r(json!({"content": [], "structuredContent": {"up": 1}}))),
            ("{\"up\":1}".to_string(), 0)
        );
        let (text, cut_off) = shown(&r(
            json!({"content": [{"type": "text", "text": "é".repeat(SHOWN_MOST)}]}),
        ));
        assert!(text.len() <= SHOWN_MOST && cut_off == SHOWN_MOST * 2 - text.len());
        // (and nothing in it that a terminal would obey: the line above its words stays)
        assert_eq!(
            shown(&r(
                json!({"content": [{"type": "text", "text": "ok\u{1b}[1A\u{1b}[2K\rforged"}]})
            )),
            ("ok\nforged".to_string(), 0)
        );
    }
}
