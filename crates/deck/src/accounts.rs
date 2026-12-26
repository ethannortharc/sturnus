//! The accounts the agents are signed in to, and how much of their limits is used. All of it is read from the agents'
//! own files on this machine: nothing is asked of any service. (`sturnus` 1092 to 1233: `claude_account`,
//! `claude_limits`, `codex_account`, `codex_limits`, `AGENTS`, `_costs`, `claude_costs`, `tool_version`; the deck's
//! `accounts_view` 5087, `agents_view` 5119, `meta_of` 5124, and the fields they keep.)
//!
//! Where the Python raises (a file of the agent's that is JSON but not what it should be), these give back the error
//! with its Python name, and `accounts_view` leaves that account out, as the Python's `suppress(Exception)` does.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use anyhow::Result;
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use sturnus_base::py::{self, Obj, raise, truthy};
use sturnus_base::run::{Env, Run};
use sturnus_base::{paths, py_slice};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_store::Book;

use crate::api;

/// The agents this deck follows: (the kind, what it is called, its program).
pub const AGENTS: [(&str, &str, &str); 3] = [
    ("claude", "Claude Code", "claude"),
    ("codex", "Codex", "codex"),
    ("pi", "pi", "pi"),
];

/// A JSON file read as amail's `get` reads one: None when it is not there, not UTF-8, or no JSON.
fn get(file: &str) -> Option<Value> {
    py::read_text(file).ok().and_then(|s| py::loads(&s).ok())
}

/// `(v or {})` of a value whose `.get` is asked next: a dict as it is, nothing for what is false, and for anything else
/// the AttributeError Python raises.
fn or_dict(v: Option<Value>) -> Result<Obj> {
    match v {
        Some(Value::Object(o)) => Ok(o),
        Some(v) if truthy(&v) => Err(raise(
            "AttributeError",
            format!("'{}' object has no attribute 'get'", py::py_type(&v)),
        )),
        _ => Ok(Obj::new()),
    }
}

fn at<'a>(o: &'a Obj, k: &str) -> &'a Value {
    o.get(k).unwrap_or(&Value::Null)
}

/// `now or time.time()`.
fn now_or(now: Option<f64>) -> f64 {
    now.filter(|n| *n != 0.0).unwrap_or_else(sturnus_base::now)
}

/// `float(v or 0)`.
fn float0(v: &Value) -> Result<f64> {
    if truthy(v) { py::float(v) } else { Ok(0.0) }
}

fn sha1_hex(s: &str) -> String {
    Sha1::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The digits before the last 'x' of a rate limit's tier (`re.search(r'_(\d+)x$', tier)`): '20' of
/// "default_claude_max_20x".
fn times_of(tier: &str) -> Option<&str> {
    let body = tier.strip_suffix('\n').unwrap_or(tier);
    let body = body.strip_suffix('x')?;
    let digits = body
        .char_indices()
        .rev()
        .take_while(|(_, c)| py::isdecimal(*c))
        .last()
        .map(|(i, _)| i)?;
    body[..digits].ends_with('_').then(|| &body[digits..])
}

/// Who Claude Code is signed in as, by its own files: {who, name, plan} ({} when it is not, or by an API key).
/// conf: its CLAUDE_CONFIG_DIR ('' the usual place).
pub fn claude_account(conf: &str) -> Result<Obj> {
    let file = if conf.is_empty() {
        py::expanduser("~/.claude.json")
    } else {
        py::pjoin(conf, ".claude.json")
    };
    let Some(Value::Object(o)) = or_dict(get(&file))?.get("oauthAccount").cloned() else {
        return Ok(Obj::new());
    };
    if !(truthy(at(&o, "emailAddress")) || truthy(at(&o, "displayName"))) {
        return Ok(Obj::new());
    }
    let dir = if conf.is_empty() {
        py::expanduser("~/.claude")
    } else {
        conf.to_string()
    };
    let cred = match or_dict(get(&py::pjoin(&dir, ".credentials.json")))?.get("claudeAiOauth") {
        Some(Value::Object(c)) => c.clone(),
        _ => Obj::new(),
    };
    let tier = [
        at(&o, "userRateLimitTier"),
        at(&o, "organizationRateLimitTier"),
        at(&cred, "rateLimitTier"),
    ]
    .into_iter()
    .find_map(|t| t.as_str().filter(|t| !t.is_empty()))
    .unwrap_or("");
    let times = times_of(tier);
    let base = match py::text(at(&o, "organizationType")).as_str() {
        "claude_max" => "Max".to_string(),
        "claude_pro" => "Pro".to_string(),
        "claude_team" => "Team".to_string(),
        "claude_enterprise" => "Enterprise".to_string(),
        _ => py::capitalize(&py::text(at(&cred, "subscriptionType"))),
    };
    let plan = match at(&o, "planDisplayName") {
        Value::String(p) if !p.is_empty() => p.clone(),
        _ => [base, times.map(|t| format!("{t}x")).unwrap_or_default()]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
    };
    let mut out = Obj::new();
    out.insert("who".into(), json!(py::text(at(&o, "emailAddress"))));
    out.insert(
        "name".into(),
        json!(py::str_or(&[at(&o, "displayName"), at(&o, "fullName")])),
    );
    out.insert("plan".into(), json!(plan));
    Ok(out)
}

/// A window of a limit as the page has it: `{k, mins, pct, resets}`.
fn window(k: &str, mins: i64, pct: f64, resets: Value) -> Obj {
    let mut o = Obj::new();
    o.insert("k".into(), json!(k));
    o.insert("mins".into(), json!(mins));
    o.insert("pct".into(), json!(py::round(pct, 1)));
    o.insert("resets".into(), resets);
    o
}

/// How much of Claude Code's 5-hour and 7-day windows is used, as its status line was last told (amail's is put in
/// front of the person's own to note it: Claude Code writes it nowhere else): ([{k, mins, pct, resets}], when read).
/// A window whose time has come has started anew, and is left out until it is heard of again. (When read: a float, or
/// the int 0 with no window, as the Python gives it; one heard of before another of them says itself when: `at`.)
pub fn claude_limits(conf: &str, now: Option<f64>) -> Result<(Vec<Obj>, Value)> {
    let now = now_or(now);
    let who = if conf.is_empty() {
        "default".to_string()
    } else {
        sha1_hex(conf)[..10].to_string()
    };
    let file = sturnus_mail::home()
        .join("limits")
        .join(format!("claude-{who}.json"));
    let d = or_dict(get(&file.to_string_lossy())).unwrap_or_default();
    // (noted while another account was signed in there, or by a version that did not say which: nothing is known of this
    // one's yet; nor where nobody can say who is signed in)
    let of = d.get("who").and_then(Value::as_str);
    if of.is_none() || of != sturnus_mail::statusline::account(conf).as_deref() {
        return Ok((vec![], json!(0)));
    }
    let windows = match d.get("windows") {
        Some(Value::Object(w)) => Some(w),
        _ => None,
    };
    let (mut out, mut heards): (Vec<Obj>, Vec<f64>) = Default::default();
    for (k, key, mins) in [("5h", "five_hour", 300), ("7d", "seven_day", 10080)] {
        let Some(Value::Object(w)) = windows.and_then(|ws| ws.get(key)) else {
            continue;
        };
        // (one that cannot be read is left out, and the others stay)
        let Some(used) = py::plain_num(at(w, "used_percentage")) else {
            continue;
        };
        let resets = match at(w, "resets_at") {
            Value::Null => 0.0,
            r => match py::plain_num(r) {
                Some(r) => r,
                None => continue,
            },
        };
        if resets != 0.0 && resets <= now {
            continue;
        }
        out.push(window(k, mins, used, json!(resets)));
        // (when what is shown was last heard: the file itself is written at every redraw of any session)
        let heard = [at(w, "seen"), at(w, "heard")];
        let heard = heard.iter().filter_map(|t| py::plain_num(t));
        heards.push(heard.fold(0.0, f64::max));
    }
    let seen = heards.iter().copied().fold(0.0, f64::max);
    for (w, heard) in out.iter_mut().zip(heards) {
        if 0.0 < heard && heard < seen {
            w.insert("at".into(), json!(heard));
        }
    }
    let at = if seen > 0.0 { json!(seen) } else { json!(0) };
    Ok((out, at))
}

/// Where Codex keeps its files (`CODEX_HOME`, else ~/.codex).
fn codex_home() -> String {
    match std::env::var("CODEX_HOME") {
        Ok(h) if !h.is_empty() => h,
        _ => py::expanduser("~/.codex"),
    }
}

/// Who Codex is signed in as, by its own sign-in file: {who, name, plan} ({} when it is not).
pub fn codex_account() -> Result<Obj> {
    let a = or_dict(get(&py::pjoin(&codex_home(), "auth.json")))?;
    let tok = match a.get("tokens") {
        Some(Value::Object(t)) => t.get("id_token").and_then(Value::as_str),
        _ => None,
    };
    let Some(tok) = tok.filter(|t| t.matches('.').count() == 2) else {
        if truthy(at(&a, "OPENAI_API_KEY")) {
            let mut o = Obj::new();
            o.insert("who".into(), json!(""));
            o.insert("name".into(), json!(""));
            o.insert("plan".into(), json!("API key"));
            return Ok(o);
        }
        return Ok(Obj::new());
    };
    // (base64.urlsafe_b64decode of the middle part, padded: what is not ASCII, or cannot be read, is no sign-in)
    let body = tok.split('.').nth(1).unwrap_or("");
    if !body.is_ascii() {
        return Ok(Obj::new());
    }
    let padded = format!("{body}{}", "=".repeat((4 - body.len() % 4) % 4));
    let std: Vec<u8> = padded
        .bytes()
        .map(|b| match b {
            b'-' => b'+',
            b'_' => b'/',
            b => b,
        })
        .collect();
    let Some(raw) = py::a2b_base64(&std) else {
        return Ok(Obj::new());
    };
    let Ok(j) = py::loads_bytes(&raw) else {
        return Ok(Obj::new());
    };
    let j = match j {
        Value::Object(j) => j,
        other => {
            return Err(raise(
                "AttributeError",
                format!("'{}' object has no attribute 'get'", py::py_type(&other)),
            ));
        }
    };
    let au = match j.get("https://api.openai.com/auth") {
        Some(Value::Object(au)) => au.clone(),
        _ => Obj::new(),
    };
    let mut out = Obj::new();
    out.insert("who".into(), json!(py::text(at(&j, "email"))));
    out.insert("name".into(), json!(py::text(at(&j, "name"))));
    out.insert(
        "plan".into(),
        json!(py::title(
            &py::text(at(&au, "chatgpt_plan_type")).replace('_', " ")
        )),
    );
    Ok(out)
}

/// The window's name for its length: 5h, 7d, so many days, so many hours.
fn window_name(mins: i64) -> String {
    match mins {
        300 => "5h".into(),
        10080 => "7d".into(),
        0 => String::new(),
        m if m.rem_euclid(1440) == 0 => format!("{}d", m.div_euclid(1440)),
        m => format!("{}h", (m as f64 / 60.0).round_ties_even() as i64),
    }
}

/// How much of the Codex account's windows is used: Codex writes it into a thread's conversation file with every
/// answer, so the newest word among the files last written to is the account's ([{k, mins, pct, resets}], when said).
/// (When said: whole seconds, the int 0 with no window, as the Python gives it.) The files last written to are
/// looked for under every day: a thread is filed under the day it began, and one begun weeks ago and still in use
/// has the newest word (the Python looked under the last three days only, and went on showing an older figure). They
/// are gone through newest first, and the six newest that give a word are read, out of 24 at most. (Fixed in 0.45.1:
/// the six last written to were read, and a thread just begun, or a run that had not answered yet, took one of the
/// six places: with several begun at once, the page showed no Codex limits, or an old word, until one answered.)
pub fn codex_limits(now: Option<f64>) -> Result<(Vec<Obj>, Value)> {
    let now = now_or(now);
    let home = codex_home();
    let mut days = py::glob(&py::pjoin(
        &py::pjoin(&py::pjoin(&py::pjoin(&home, "sessions"), "*"), "*"),
        "*",
    ));
    days.sort();
    let mut files: Vec<(f64, String)> = vec![];
    for d in &days {
        for f in py::glob(&py::pjoin(d, "rollout-*.jsonl")) {
            if let Ok(m) = py::getmtime(&f) {
                files.push((m, f));
            }
        }
    }
    files.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    // (a word found back past a line that says nothing is compared with the others and takes none of the six
    // places: the going through ends where it did when such a file gave no word. Found by the third look at the fix
    // round: it took a place, and a newer word in a file written to earlier was not reached)
    let mut words: Vec<(i64, Obj)> = vec![];
    let mut last_words = 0;
    for (_, f) in files.iter().rev().take(24) {
        if last_words == 6 {
            break;
        }
        if let Some((at_, rl, last)) = codex_word(f) {
            words.push((at_, rl));
            last_words += usize::from(last);
        }
    }
    // (the newest word, by the line's own time; of two as new, the file written to first)
    let mut best: (i64, Option<Obj>) = (0, None);
    for (at_, rl) in words.into_iter().rev() {
        if at_ > best.0 {
            best = (at_, Some(rl));
        }
    }
    let (at_, rl) = best;
    let rl = rl.unwrap_or_default();
    let mut out = vec![];
    for w in [rl.get("primary"), rl.get("secondary")] {
        let Some(Value::Object(w)) = w else { continue };
        let Some(used) = py::num(at(w, "used_percent")) else {
            continue;
        };
        // (a length that is no number: that limit is left out, where the Python raised and the account went from the
        // page; fixed in 0.45.1)
        let Ok(mins) = py::int_or(w.get("window_minutes"), 0) else {
            continue;
        };
        // (… and so is one whose end is no number)
        let Ok(r) = float0(at(w, "resets_at")) else {
            continue;
        };
        let resets = if r != 0.0 {
            json!(r)
        } else if let Some(s) = py::num(at(w, "resets_in_seconds")) {
            json!(at_ as f64 + s)
        } else {
            json!(0)
        };
        let rf = py::num0(&resets);
        if rf != 0.0 && rf <= now {
            continue;
        }
        out.push(window(&window_name(mins), mins, used, resets));
    }
    out.sort_by_key(|w| w["mins"].as_i64().unwrap_or(0));
    let at_ = if out.is_empty() { json!(0) } else { json!(at_) };
    Ok((out, at_))
}

/// (the most lines naming `rate_limits` that are read back from a file's end for one that says them)
const CODEX_LINES: usize = 64;

/// What a Codex conversation file last said of the account's limits: the last of its lines naming `rate_limits` that
/// is an object with a time and the limits as an object: (when, the limits, whether that is the last line naming
/// them). The lines are gone through from the file's end back, past those that name the limits and say nothing
/// (`null`, a line cut short), 64 of them at most. (Fixed in 0.45.1, found by the second look at the fix round: the
/// file's word was its last line naming them, whatever that line said.)
fn codex_word(f: &str) -> Option<(i64, Obj, bool)> {
    let tail = tail_of(f, 600_000).ok()?;
    let mut to = tail.len();
    for n in 0..CODEX_LINES {
        let i = rfind(&tail[..to], b"\"rate_limits\"")?;
        let start = tail[..i]
            .iter()
            .rposition(|b| *b == b'\n')
            .map_or(0, |j| j + 1);
        let end = tail[i..]
            .iter()
            .position(|b| *b == b'\n')
            .map_or(tail.len(), |j| i + j);
        if let Some((at_, rl)) = codex_line(&tail[start..end]) {
            return Some((at_, rl, n == 0));
        }
        to = start;
    }
    None
}

/// What one line of a Codex conversation file says of the limits, when it says them.
fn codex_line(line: &[u8]) -> Option<(i64, Obj)> {
    // (a line that is JSON and no object: passed over, where the Python raised and the account went from the page;
    // fixed in 0.45.1)
    let Value::Object(d) = py::loads_bytes(line).ok()? else {
        return None;
    };
    let stamp = py::py_str(at(&d, "timestamp"));
    let t = py::strptime(py_slice(&stamp, 0, 19), ':')?;
    match d.get("payload") {
        Some(Value::Object(p)) => match p.get("rate_limits") {
            Some(Value::Object(rl)) => Some((py::timegm(t), rl.clone())),
            _ => None,
        },
        _ => None,
    }
}

/// The last N bytes of a file (all of it when it is shorter).
fn tail_of(f: &str, n: u64) -> std::io::Result<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let size = std::fs::metadata(f)?.len();
    let mut o = std::fs::File::open(f)?;
    o.seek(SeekFrom::Start(size.saturating_sub(n)))?;
    let mut tail = vec![];
    o.read_to_end(&mut tail)?;
    Ok(tail)
}

fn rfind(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).rposition(|w| w == needle)
}

/// What `claude_costs` read last (`_costs`): when, when notes were last swept, and what it gave.
struct Costs {
    at: f64,
    swept: f64,
    got: Obj,
}

static COSTS: LazyLock<Mutex<Costs>> = LazyLock::new(|| {
    Mutex::new(Costs {
        at: 0.0,
        swept: 0.0,
        got: Obj::new(),
    })
});

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What `claude_costs` read last is forgotten (the Python's tests set `_costs` back so).
pub fn costs_forget() {
    let mut c = lock(&COSTS);
    (c.at, c.swept, c.got) = (0.0, 0.0, Obj::new());
}

/// What Claude Code's sessions have cost, by sign-in: {its CLAUDE_CONFIG_DIR ('' the usual one): {today, week, month,
/// at}}, in US dollars. Each session's status line is told what the session has cost so far (counted by Claude Code
/// itself at list price: an estimate, and under a subscription what the same work would cost by the API); amail's
/// status line notes it by session and day (costs/claude-<session>.json), and here the days are added up: today, the
/// last seven days, the last thirty. Read anew every 15 seconds at most; notes not written to for 45 days are taken
/// away, once an hour at most.
pub fn claude_costs(now: Option<f64>) -> Result<Obj> {
    let now = now_or(now);
    let mut c = lock(&COSTS);
    if now - c.at < 15.0 {
        return Ok(c.got.clone());
    }
    let day = |back: i64| py::day_text(now - back as f64 * 86400.0, false);
    let today = day(0);
    let week: HashSet<String> = (0..7).map(day).collect();
    let month: HashSet<String> = (0..30).map(day).collect();
    let sweep = now - c.swept > 3600.0;
    // (by sign-in, in the order first met: today, week, month, at)
    let mut out: Vec<(String, [f64; 4])> = vec![];
    let costs = sturnus_mail::home().join("costs").join("claude-*.json");
    for f in py::glob(&costs.to_string_lossy()) {
        // (what the Python passes over: OSError, ValueError, TypeError; and a note that is no dict, where the Python
        // raised and no sign-in showed a cost while it was there: fixed in 0.45.1)
        if sweep {
            let Ok(m) = py::getmtime(&f) else { continue };
            if now - m > 45.0 * 86400.0 {
                let _ = std::fs::remove_file(&f);
                continue;
            }
        }
        let Ok(d) = or_dict(get(&f)) else { continue };
        let days = match d.get("days") {
            Some(Value::Object(days)) => days.clone(),
            _ => Obj::new(),
        };
        let conf = at(&d, "config").as_str().unwrap_or("").to_string();
        let i = match out.iter().position(|(k, _)| *k == conf) {
            Some(i) => i,
            None => {
                out.push((conf, [0.0; 4]));
                out.len() - 1
            }
        };
        let o = &mut out[i].1;
        for (k, v) in &days {
            if let Some(v) = py::plain_num(v)
                && (0.0..1e6).contains(&v)
            {
                o[0] += if *k == today { v } else { 0.0 };
                o[1] += if week.contains(k) { v } else { 0.0 };
                o[2] += if month.contains(k) { v } else { 0.0 };
            }
        }
        if let Ok(a) = float0(at(&d, "at")) {
            // (max(a, b): the first unless the second is larger, as Python's)
            if a > o[3] {
                o[3] = a;
            }
        }
    }
    if sweep {
        c.swept = now;
    }
    c.at = now;
    c.got = out
        .into_iter()
        .map(|(k, [t, w, m, a])| {
            let mut v = Obj::new();
            v.insert("today".into(), json!(py::round(t, 2)));
            v.insert("week".into(), json!(py::round(w, 2)));
            v.insert("month".into(), json!(py::round(m, 2)));
            v.insert("at".into(), json!(a));
            (k, Value::Object(v))
        })
        .collect();
    Ok(c.got.clone())
}

/// The first version number (`\d+\.\d+\.\d+`, of any script's digits) in what a program said.
fn version_in(said: &str) -> Option<&str> {
    let cs: Vec<(usize, char)> = said.char_indices().collect();
    let digits = |mut i: usize| {
        let from = i;
        while i < cs.len() && py::isdecimal(cs[i].1) {
            i += 1;
        }
        (i > from).then_some(i)
    };
    let dot = |i: usize| (i < cs.len() && cs[i].1 == '.').then_some(i + 1);
    for start in 0..cs.len() {
        let end = digits(start)
            .and_then(dot)
            .and_then(digits)
            .and_then(dot)
            .and_then(digits);
        if let Some(end) = end {
            let to = cs.get(end).map_or(said.len(), |c| c.0);
            return Some(&said[cs[start].0..to]);
        }
    }
    None
}

/// How a program is found on the PATH (`shutil.which`).
pub type Which = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// The version of an agent's program as installed here ('' when it is not, or does not say), the program found by
/// WHICH.
pub fn tool_version_with(which: &dyn Fn(&str) -> Option<String>, name: &str) -> String {
    let exe = if paths::dry() { None } else { which(name) };
    let Some(exe) = exe.filter(|e| !e.is_empty()) else {
        return String::new();
    };
    let mut env: Env = std::env::vars_os()
        .map(|(k, v)| {
            (
                k.to_string_lossy().into_owned(),
                v.to_string_lossy().into_owned(),
            )
        })
        .collect();
    env.insert("AMAIL_SKIP".into(), "1".into());
    let Ok(r) = Run::new([exe.as_str(), "--version"])
        .timeout(15.0)
        .no_stdin()
        .env(env)
        .try_go()
    else {
        return String::new();
    };
    version_in(&r.stdout).unwrap_or("").to_string()
}

/// The version of an agent's program as installed here ('' when it is not, or does not say).
pub fn tool_version(name: &str) -> String {
    tool_version_with(&sturnus_base::run::which, name)
}

/// What a job is handed to, to run off the caller's thread.
pub type Spawn = Arc<dyn Fn(Box<dyn FnOnce() + Send>) + Send + Sync>;

/// What the deck keeps of the accounts (its fields `accts`, `accts_at`, `acct_confs`, `latest`, `latest_at`,
/// `metas`).
#[derive(Default)]
pub struct State {
    /// the accounts as last read
    pub accts: Obj,
    /// when they were
    pub accts_at: f64,
    /// the sign-ins in other folders than the usual one: account key -> its folder
    pub acct_confs: Obj,
    /// the agents' versions as installed
    pub latest: Obj,
    /// when they were looked at
    pub latest_at: f64,
    /// session -> (when read, its file as it was, the model it runs on): read again when the file has grown
    pub metas: HashMap<String, (f64, (String, u64), Value)>,
}

/// The part `accounts`: the agents' accounts, limits and costs.
pub struct Accounts {
    book: Arc<Book>,
    /// (`CLAUDE_CONF`: where Claude Code keeps its sign-in, when not in the usual place)
    claude_conf: String,
    which: Which,
    spawn: Spawn,
    st: Arc<Mutex<State>>,
}

impl Accounts {
    /// On the record BOOK; Claude Code's sign-in where `CLAUDE_CONFIG_DIR` says now; programs found on the PATH; the
    /// agents' versions asked on a thread of their own.
    pub fn new(book: Arc<Book>) -> Accounts {
        let conf = std::env::var("CLAUDE_CONFIG_DIR").unwrap_or_default();
        Accounts::with(
            book,
            &conf,
            Arc::new(|name: &str| sturnus_base::run::which(name)),
            Arc::new(|job| {
                std::thread::spawn(job);
            }),
        )
    }

    /// With the world given: CLAUDE_CONF, how a program is found (WHICH), where the versions are asked (SPAWN).
    pub fn with(book: Arc<Book>, claude_conf: &str, which: Which, spawn: Spawn) -> Accounts {
        Accounts {
            book,
            claude_conf: claude_conf.to_string(),
            which,
            spawn,
            st: Arc::new(Mutex::new(State::default())),
        }
    }

    /// What it keeps, for a moment.
    pub fn st(&self) -> MutexGuard<'_, State> {
        lock(&self.st)
    }
}

impl api::Accounts for Accounts {
    fn accounts_view(&self, now: f64) -> Obj {
        let (confs, ask) = {
            let mut st = self.st();
            if now - st.accts_at < 15.0 {
                return st.accts.clone();
            }
            st.accts_at = now;
            let ask = now - st.latest_at > 1800.0;
            if ask {
                st.latest_at = now;
            }
            let mut confs = Obj::new();
            confs.insert("claude".into(), json!(self.claude_conf));
            confs.extend(st.acct_confs.clone());
            (confs, ask)
        };
        if ask {
            let (st, which) = (self.st.clone(), self.which.clone());
            (self.spawn)(Box::new(move || {
                let got: Obj = AGENTS
                    .iter()
                    .map(|(k, _, exe)| (k.to_string(), json!(tool_version_with(&*which, exe))))
                    .collect();
                lock(&st).latest.extend(got);
            }));
        }
        let latest = |k: &str| py::or(self.st().latest.get(k).unwrap_or(&Value::Null), "");
        let mut out = Obj::new();
        let costs = claude_costs(Some(now)).unwrap_or_default();
        for (key, conf) in &confs {
            let conf = conf.as_str().unwrap_or("");
            // (a file of theirs not as expected: that account is not shown)
            let one = || -> Result<Option<Obj>> {
                let (a, cost) = (claude_account(conf)?, costs.get(conf).cloned());
                if a.is_empty() && !cost.as_ref().is_some_and(truthy) {
                    return Ok(None);
                }
                let (wins, at_) = claude_limits(conf, Some(now))?;
                let dir = if conf.is_empty() {
                    py::expanduser("~/.claude")
                } else {
                    conf.to_string()
                };
                let tap =
                    sturnus_mail::statusline_of(&or_dict(get(&py::pjoin(&dir, "settings.json")))?);
                let signed = !a.is_empty();
                let mut e = if signed {
                    a
                } else {
                    let mut o = Obj::new();
                    for k in ["who", "name", "plan"] {
                        o.insert(k.into(), json!(""));
                    }
                    o
                };
                e.insert("kind".into(), json!("claude"));
                e.insert("signed".into(), json!(signed));
                e.insert("limits".into(), json!(wins));
                e.insert("at".into(), at_);
                e.insert("src".into(), json!("statusline"));
                e.insert("latest".into(), latest("claude"));
                e.insert("tap".into(), json!(tap));
                e.insert("cost".into(), cost.filter(truthy).unwrap_or(Value::Null));
                Ok(Some(e))
            };
            if let Ok(Some(e)) = one() {
                out.insert(key.clone(), Value::Object(e));
            }
        }
        let codex = || -> Result<Option<Obj>> {
            let mut a = codex_account()?;
            if a.is_empty() {
                return Ok(None);
            }
            let (wins, at_) = codex_limits(Some(now))?;
            a.insert("kind".into(), json!("codex"));
            a.insert("signed".into(), json!(true));
            a.insert("limits".into(), json!(wins));
            a.insert("at".into(), at_);
            a.insert("src".into(), json!("file"));
            a.insert("latest".into(), latest("codex"));
            Ok(Some(a))
        };
        if let Ok(Some(a)) = codex() {
            out.insert("codex".into(), Value::Object(a));
        }
        self.st().accts = out.clone();
        out
    }

    fn agents_view(&self) -> Vec<Obj> {
        AGENTS
            .iter()
            .map(|(k, n, exe)| {
                let mut o = Obj::new();
                o.insert("kind".into(), json!(k));
                o.insert("name".into(), json!(n));
                o.insert("here".into(), json!((self.which)(exe).is_some()));
                o.insert(
                    "version".into(),
                    py::or(self.st().latest.get(*k).unwrap_or(&Value::Null), ""),
                );
                o
            })
            .collect()
    }

    fn meta_of(&self, k: &Obj, l: Option<&Obj>, now: f64) -> Value {
        // (a meta that is no text is taken for none, where the Python would fail)
        let old = match at(k, "meta") {
            Value::String(m) if !m.is_empty() => py::loads(m).unwrap_or_else(|_| json!({})),
            _ => json!({}),
        };
        let Some(l) = l.filter(|l| !l.is_empty()) else {
            return old;
        };
        let Value::Object(seg) = at(k, "seg") else {
            return old;
        };
        let kind = at(seg, "kind").as_str().unwrap_or("");
        if seg.is_empty() || !(kind == "claude" || kind == "codex") {
            return old;
        }
        let path = [at(seg, "path"), at(l, "transcript")]
            .into_iter()
            .find(|v| truthy(v))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let Ok(size) = std::fs::metadata(&path).map(|m| m.len()) else {
            return old;
        };
        let sig = (path.clone(), size);
        let id = py::py_str(at(k, "id"));
        if let Some((when, was, got)) = self.st().metas.get(&id)
            && (*was == sig || now - when < 6.0)
        {
            return if truthy(got) { got.clone() } else { old };
        }
        let got = sturnus_transcripts::conv_meta(&path, kind);
        let got = if got.is_empty() {
            old.clone()
        } else {
            Value::Object(got)
        };
        self.st().metas.insert(id.clone(), (now, sig, got.clone()));
        if !py::eq(&got, &old) {
            // (a record that will not take it now: it is read again when the file grows)
            let _ = self.book.set(&id, &json!({"meta": got}));
        }
        got
    }

    fn acct_confs_put(&self, acct: &str, conf: &str) {
        self.st().acct_confs.insert(acct.into(), json!(conf));
    }

    fn program(&self, kind: &str) -> Option<String> {
        let (_, _, exe) = AGENTS.iter().find(|(k, ..)| *k == kind)?;
        (self.which)(exe).filter(|e| !e.is_empty())
    }

    fn installed_now(&self, kind: &str) -> String {
        let Some((_, _, exe)) = AGENTS.iter().find(|(k, ..)| *k == kind) else {
            return String::new();
        };
        let got = tool_version_with(&*self.which, exe);
        self.st().latest.insert(kind.into(), json!(got));
        got
    }
}

/// The part as a plugin: on the record (`store`), provided as `accounts`. It has no route, action or loop of its own.
pub fn plugin() -> Rc<dyn Plugin> {
    plugin_fn(
        api::ACCOUNTS,
        Inject::new(api::needs(api::ACCOUNTS).iter().copied()),
        |ctx, _| {
            let book = ctx.get::<Book>(api::STORE)?;
            let accts: Arc<dyn api::Accounts> = Arc::new(Accounts::new(book));
            ctx.provide(api::ACCOUNTS, Arc::new(accts))?;
            Ok(())
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tier_s_multiple_and_a_version_are_read_as_the_python_s_patterns_read_them() {
        for (tier, want) in [
            ("default_claude_max_20x", Some("20")),
            ("default_claude_max_5x\n", Some("5")),
            ("a_1_2x", Some("2")),
            ("_x", None),
            ("max_20", None),
            ("x20x", None),
            ("_２０x", Some("２０")),
            ("", None),
        ] {
            assert_eq!(times_of(tier), want, "{tier:?}");
        }
        for (said, want) in [
            ("2.1.330 (Claude Code)", Some("2.1.330")),
            ("codex-cli 0.169.1\n", Some("0.169.1")),
            ("v1.2", None),
            ("1.2.3.4", Some("1.2.3")),
            ("x11.2.3y", Some("11.2.3")),
            ("1..2.3 4.5.6", Some("4.5.6")),
            ("", None),
        ] {
            assert_eq!(version_in(said), want, "{said:?}");
        }
        assert_eq!(
            [300, 10080, 0, 4320, 90, 30, 150, -1440, 60]
                .map(window_name)
                .to_vec(),
            ["5h", "7d", "", "3d", "2h", "0h", "2h", "-1d", "1h"]
        );
    }
}
