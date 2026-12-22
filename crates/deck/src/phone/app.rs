//! The Sturnus phone app: this machine's sessions, small enough to merge with other machines' on a phone. (`sturnus`
//! 7089 to 7348: `app_attention`, `app_standing`, `app_title`, `APP_RANK`, `app_view`, `no_stir`, `APP_PROJECTS`,
//! `APP_WORKS`, `APP_KEPT`, `app_lasting`, `app_places`, `app_session`, `app_kept_page`, `app_state`.)

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};
use sha1::{Digest, Sha1};
use sturnus_base::{now, py, py_slice, tx};

use super::items::{larger_first, phone_items};
use super::{PhoneSide, list_of, obj_of};
use crate::api::Obj;
use crate::config::defaults;
use crate::sessions::{ME_NAME, at, has, over, text_at};
use crate::util::{busy_back, needs_person, say_how, tilde};

/// `(v or '')[:n]`: a text cut to N characters (a list to N items); '' for what is none.
fn cut(v: &Value, n: usize) -> Value {
    match v {
        _ if !py::truthy(v) => "".into(),
        Value::String(s) => py_slice(s, 0, n).into(),
        Value::Array(a) => Value::Array(a.iter().take(n).cloned().collect()),
        // (the Python cannot cut a number: it raises, and the view fails)
        v => v.clone(),
    }
}

/// `x.get(k) or ''`
fn or_text(o: &Obj, k: &str) -> Value {
    py::or(at(o, k), "")
}

/// `x.get(k) or 0`
fn or_zero(o: &Obj, k: &str) -> Value {
    py::or(at(o, k), 0)
}

/// `bool(x.get(k))`
fn flag(o: &Obj, k: &str) -> Value {
    Value::Bool(has(o, k))
}

fn obj(v: Value) -> Obj {
    match v {
        Value::Object(o) => o,
        _ => Obj::new(),
    }
}

/// "As the page's attention(): what a session needs of the person, or None." (7091)
pub fn app_attention(s: &Obj) -> Option<&'static str> {
    if over(s)
        || has(s, "stale")
        || (has(s, "unknown") && !has(s, "starting") && !has(s, "summary"))
    {
        return None;
    }
    needs_person(s).then_some("decide")
}

/// "As the page's standing(): waiting (stopped at a prompt) · working · idle." (7098)
pub fn app_standing(s: &Obj) -> String {
    if over(s) {
        return text_at(s, "state").to_string();
    }
    if app_attention(s).is_some() {
        "waiting"
    } else if at(s, "state") == "working" || busy_back(s) {
        "working"
    } else {
        "idle"
    }
    .to_string()
}

/// A session's title on the phone: its own, else the first words of its summary, else its name. (7105; no docstring.)
pub fn app_title(s: &Obj) -> Value {
    if has(s, "title") {
        return at(s, "title").clone();
    }
    let summary = py::text(at(s, "summary"));
    let first = summary
        .split(['，', '。', '；', ',', ';', '：', ':'])
        .next()
        .unwrap_or("");
    let first = py_slice(first, 0, 18);
    if !first.is_empty() {
        return first.into();
    }
    if has(s, "unknown") {
        tx("还认不出在做什么", "Can’t tell yet what it is doing").into()
    } else {
        at(s, "name").clone()
    }
}

/// `APP_RANK.get(standing, 9)`
fn app_rank(standing: &str) -> i64 {
    match standing {
        "waiting" => 0,
        "working" => 4,
        "idle" => 5,
        _ => 9,
    }
}

/// "A view without its times of the last stir ('at') and of the last change of state ('since'), at every depth."
/// (7158)
pub fn no_stir(v: &Value) -> Value {
    match v {
        Value::Object(o) => Value::Object(
            o.iter()
                .filter(|(k, _)| *k != "at" && *k != "since")
                .map(|(k, x)| (k.clone(), no_stir(x)))
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(no_stir).collect()),
        v => v.clone(),
    }
}

/// (a workspace's projects on the phone, those with sessions first; a project's work items besides its main)
pub const APP_PROJECTS: usize = 30;
pub const APP_WORKS: usize = 6;
/// (the sessions that last on the phone: the pinned and running ones, then the latest; all of them are at /api/kept)
pub const APP_KEPT: usize = 150;

/// `int((t or 0) // 3600)`: the hour a time is in.
fn hour(t: &Value) -> i64 {
    py::floordiv_of(&py::or(t, 0), 3600)
        .map(|h| py::int(&h))
        .unwrap_or(0)
}

/// `str(x).lower()` as a key to sort by.
fn lower(v: &Value) -> String {
    py::lower(&py::py_str(v))
}

/// Numbers compared as Python compares them (the keys of a sort).
fn cmp_num(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

/// `p == x['path'] or p.startswith(x['path'].rstrip('/') + '/')` for one of a workspace's folders.
fn inside(sp: &Obj, p: &Value) -> bool {
    let Some(p) = p.as_str().filter(|p| !p.is_empty()) else {
        return false;
    };
    list_of(at(sp, "places"))
        .iter()
        .filter_map(Value::as_object)
        .any(|x| {
            let path = text_at(x, "path");
            p == path || p.starts_with(&format!("{}/", path.trim_end_matches('/')))
        })
}

/// "The sessions that last as the phone lists them, and the workspaces the person keeps: each session with how it
/// stands (its running row's standing, or stopped) and the title the page gives it; each workspace with its folders and
/// the keys its tasks and channels are kept under (its own, and those of the projects and old workspaces in its
/// folders). Also what runs by the clock, the sessions a restart ended (offered once, to go on), and the agents a new
/// session can be. In the order they were made, so that one at work moving up the record wakes no phone." (7169)
pub fn app_lasting(st: &Obj, rows: &[Obj]) -> Obj {
    let by: HashMap<&str, &Obj> = rows
        .iter()
        .filter_map(|r| Some((at(r, "id").as_str()?, r)))
        .collect();
    let mut out: Vec<Obj> = Vec::new();
    for k in list_of(at(st, "kept"))
        .iter()
        .take(APP_KEPT)
        .filter_map(Value::as_object)
    {
        let live = py::or(at(k, "live"), "");
        let r = live.as_str().and_then(|l| by.get(l).copied());
        let (t, e) = (obj_of(at(k, "term")), obj_of(at(k, "ended")));
        let title = [
            at(k, "title"),
            r.map_or(&Value::Null, |r| at(r, "title")),
            at(k, "name"),
        ]
        .into_iter()
        .find(|v| py::truthy(v))
        .cloned()
        .unwrap_or_else(|| tx("还没有名字", "Not named yet").into());
        let standing = match r {
            Some(r) => at(r, "standing").clone(),
            None if has(k, "live") => "idle".into(),
            None => "stopped".into(),
        };
        let term = if t.is_empty() {
            Value::Null
        } else {
            json!({"mux": or_text(t, "mux"), "grp": or_text(t, "grp"), "origin": or_text(t, "origin")})
        };
        let ended = if e.is_empty() {
            Value::Null
        } else {
            json!({"at": or_zero(e, "at"), "why": or_text(e, "why")})
        };
        out.push(obj(json!({
            "id": at(k, "id"),
            "title": title,
            "kind": or_text(k, "kind"),
            "space": or_text(k, "space"),
            "spaced": flag(k, "spaced"),
            "show": or_text(k, "show"),
            "branch": or_text(k, "branch"),
            "name": or_text(k, "name"),
            "made": or_zero(k, "made"),
            "at": or_zero(k, "at"),
            "pinned": flag(k, "pinned"),
            "live": r.map_or(Value::from(""), |r| at(r, "id").clone()),
            "standing": standing,
            "note": cut(at(k, "note"), 300),
            "model": py::or(at(k, "model"), json!({})),
            "acct": or_text(k, "acct"),
            "wt": flag(k, "wt"),
            "term": term,
            "ended": ended,
        })));
    }
    out.sort_by(|a, b| {
        larger_first(at(a, "made"), at(b, "made"))
            .then_with(|| py::py_str(at(a, "id")).cmp(&py::py_str(at(b, "id"))))
    });
    let (projects, olds) = (obj_of(at(st, "projects")), list_of(at(st, "workspaces")));
    let spaces: Vec<Value> = list_of(at(st, "spaces"))
        .iter()
        .filter_map(Value::as_object)
        .filter(|sp| !has(sp, "archived"))
        .map(|sp| {
            let places: Vec<Value> = list_of(at(sp, "places"))
                .iter()
                .filter_map(Value::as_object)
                .map(|x| {
                    let show = py::or(at(x, "show"), tilde(text_at(x, "path")));
                    let there = x.get("there").is_none_or(py::truthy);
                    json!({"path": at(x, "path"), "show": show, "main": flag(x, "main"), "there": there})
                })
                .collect();
            let mut inner: Vec<&String> = projects
                .iter()
                .filter(|(_, p)| inside(sp, at(obj_of(p), "path")))
                .map(|(k, _)| k)
                .collect();
            inner.sort();
            let mut scopes: Vec<Value> = vec![at(sp, "id").clone()];
            scopes.extend(inner.into_iter().map(|k| Value::from(k.as_str())));
            scopes.extend(
                olds.iter()
                    .filter_map(Value::as_object)
                    .filter(|w| inside(sp, at(w, "path")))
                    .map(|w| at(w, "key").clone()),
            );
            // (`list(dict.fromkeys(…))`: each once, where it first came)
            let mut seen: Vec<Value> = Vec::new();
            for k in scopes {
                if !seen.iter().any(|x| py::eq(x, &k)) {
                    seen.push(k);
                }
            }
            let dash = olds
                .iter()
                .filter_map(Value::as_object)
                .any(|w| py::eq(at(w, "key"), at(sp, "id")));
            json!({
                "id": at(sp, "id"),
                "name": py::or_ref(at(sp, "name"), at(sp, "id")),
                "n": or_zero(sp, "n"),
                "live": or_zero(sp, "live"),
                "group": or_text(sp, "group"),
                "places": places,
                "scopes": seen,
                "dash": dash,
            })
        })
        .collect();
    let plans: Vec<Value> = list_of(at(st, "plans"))
        .iter()
        .filter_map(Value::as_object)
        .map(|p| {
            let runs: Vec<Value> = list_of(at(p, "runs"))
                .iter()
                .filter_map(Value::as_object)
                .map(|r| json!({"kept": or_text(r, "kept"), "at": or_zero(r, "at")}))
                .take(5)
                .collect();
            json!({
                "id": at(p, "id"),
                "title": or_text(p, "title"),
                "prompt": cut(at(p, "prompt"), 400),
                "kind": or_text(p, "kind"),
                "folder": tilde(&py::text(at(p, "folder"))),
                "space": or_text(p, "space"),
                "every": or_text(p, "every"),
                "live": flag(p, "live"),
                "next": if has(p, "live") { at(p, "next").clone() } else { Value::Null },
                "runs": runs,
            })
        })
        .collect();
    let launch = match at(st, "launch") {
        v if py::truthy(v) => v.clone(),
        _ => defaults()["launch"].clone(),
    };
    let kinds: Vec<Value> = match &launch {
        Value::Object(o) => o.keys().map(|k| Value::from(k.as_str())).collect(),
        Value::Array(a) => a.clone(),
        _ => vec![],
    }
    .into_iter()
    .filter(|k| matches!(k.as_str(), Some("claude" | "codex")))
    .collect();
    obj(json!({
        "kept": out,
        "spaces": spaces,
        "plans": plans,
        "recover": list_of(at(st, "recover")),
        "accounts": obj_of(at(st, "accounts")),
        "kinds": kinds,
        "terminal": or_text(obj_of(at(st, "terminal")), "way"),
    }))
}

/// "Where the work is, for the phone: each workspace with the overview its dashboard keeps, its projects (each with its
/// work items: the main checkout and its newest worktrees) and how much is new in their channels; the tasks; the
/// channels; mail to the person; push locks left behind. `on` is the sessions the phone is shown: an overview names no
/// other." (7205)
pub fn app_places(st: &Obj, on: &HashSet<String>) -> Obj {
    let (projects, digests, boards) = (
        obj_of(at(st, "projects")),
        obj_of(at(st, "digests")),
        obj_of(at(st, "boards")),
    );
    let board = |k: &str| -> Value {
        match boards.get(k).filter(|b| py::truthy(b)) {
            Some(b) => {
                let b = obj_of(b);
                let open = list_of(at(b, "topics"))
                    .iter()
                    .filter(|t| !has(obj_of(t), "closed"))
                    .count();
                json!({"unread": or_zero(b, "unread"), "calls": or_zero(b, "calls"), "open": open})
            }
            None => Value::Null,
        }
    };
    let project = |k: &str| -> Value {
        let p = obj_of(&projects[k]);
        let f = obj_of(at(p, "facts"));
        let works: Vec<Obj> = list_of(at(f, "works"))
            .iter()
            .filter_map(Value::as_object)
            .map(|w| {
                obj(json!({
                    "branch": or_text(w, "branch"),
                    "main": flag(w, "main"),
                    "dirty": or_zero(w, "dirty"),
                    "ahead": at(w, "ahead"),
                    "behind": at(w, "behind"),
                    "subject": or_text(w, "subject"),
                    "at": or_zero(w, "at"),
                }))
            })
            .collect();
        let (main, mut others): (Vec<Obj>, Vec<Obj>) =
            works.into_iter().partition(|w| at(w, "main") == true);
        others.sort_by(|a, b| larger_first(at(a, "at"), at(b, "at")));
        others.truncate(APP_WORKS);
        let works: Vec<Obj> = main.into_iter().chain(others).collect();
        json!({
            "key": k,
            "name": py::or(at(p, "name"), k),
            "path": tilde(&py::text(at(p, "path"))),
            "git": flag(p, "git"),
            "live": or_zero(p, "live"),
            "at": or_zero(p, "at"),
            "main": or_text(f, "main"),
            "tag": or_text(f, "tag"),
            "ahead": at(f, "ahead"),
            "behind": at(f, "behind"),
            "works": works,
            "board": board(k),
        })
    };

    let mut spaces: Vec<Obj> = Vec::new();
    for w in list_of(at(st, "workspaces"))
        .iter()
        .filter_map(Value::as_object)
    {
        let wkey = py::py_str(at(w, "key"));
        let d = obj_of(digests.get(&wkey).unwrap_or(&Value::Null));
        let mut keys: Vec<&str> = list_of(at(w, "projects"))
            .iter()
            .filter_map(Value::as_str)
            .filter(|k| projects.contains_key(*k))
            .collect();
        let pk = |k: &str| obj_of(&projects[k]).clone();
        keys.sort_by(|a, b| {
            let (pa, pb) = (pk(a), pk(b));
            larger_first(at(&pa, "live"), at(&pb, "live"))
                .then_with(|| hour(at(&pb, "at")).cmp(&hour(at(&pa, "at"))))
                .then_with(|| lower(at(&pa, "name")).cmp(&lower(at(&pb, "name"))))
        });
        let things: Vec<Value> = list_of(at(d, "items"))
            .iter()
            .filter_map(Value::as_object)
            .map(|x| {
                let sessions: Vec<Value> = list_of(at(x, "sessions"))
                    .iter()
                    .filter(|i| i.as_str().is_some_and(|i| on.contains(i)))
                    .cloned()
                    .collect();
                json!({"thing": or_text(x, "thing"), "now": or_text(x, "now"), "sessions": sessions})
            })
            .filter(|x| !list_of(&x["sessions"]).is_empty())
            .collect();
        let projects: Vec<Value> = keys.into_iter().take(APP_PROJECTS).map(&project).collect();
        spaces.push(obj(json!({
            "key": at(w, "key"),
            "name": py::or_ref(at(w, "name"), at(w, "key")),
            "live": or_zero(w, "live"),
            "at": or_zero(w, "at"),
            "headline": or_text(d, "headline"),
            "things": things,
            "projects": projects,
            "board": board(&wkey),
        })));
    }
    spaces.sort_by(|a, b| {
        larger_first(at(a, "live"), at(b, "live"))
            .then_with(|| hour(at(b, "at")).cmp(&hour(at(a, "at"))))
            .then_with(|| lower(at(a, "name")).cmp(&lower(at(b, "name"))))
    });

    let brief = |t: &Obj| -> Value {
        let sessions: Vec<Value> = list_of(at(t, "sessions"))
            .iter()
            .filter_map(Value::as_object)
            .map(|x| {
                json!({"name": or_text(x, "name"), "sid": or_text(x, "sid"), "live": flag(x, "live"), "st": or_text(x, "st")})
            })
            .take(6)
            .collect();
        json!({
            "id": at(t, "id"),
            "scope": or_text(t, "scope"),
            "scope_name": or_text(t, "scope_name"),
            "title": or_text(t, "title"),
            "status": or_text(t, "status"),
            "shown": py::or(py::or_ref(at(t, "shown"), at(t, "status")), ""),
            "now": cut(at(t, "now"), 300),
            "next": cut(at(t, "next"), 300),
            "at": or_zero(t, "at"),
            "closed": at(t, "closed"),
            "orphan": flag(t, "orphan"),
            "sessions": sessions,
        })
    };
    let all: Vec<&Obj> = list_of(at(st, "tasks"))
        .iter()
        .filter_map(Value::as_object)
        .collect();
    let status = |t: &Obj| at(t, "status").as_str().map(str::to_string);
    let closed = |t: &Obj| matches!(status(t).as_deref(), Some("done" | "dropped"));
    let mut shut: Vec<&Obj> = all.iter().copied().filter(|t| closed(t)).collect();
    shut.sort_by(|a, b| larger_first(at(a, "closed"), at(b, "closed")));
    // (still to do; then what was put aside; then what ended lately)
    let mut tasks: Vec<Value> = all
        .iter()
        .filter(|t| !closed(t) && status(t).as_deref() != Some("backlog"))
        .take(150)
        .map(|t| brief(t))
        .collect();
    tasks.extend(
        all.iter()
            .filter(|t| status(t).as_deref() == Some("backlog"))
            .take(60)
            .map(|t| brief(t)),
    );
    tasks.extend(shut.iter().take(30).map(|t| brief(t)));

    let mut chans: Vec<Obj> = boards
        .iter()
        .map(|(k, b)| {
            let b = obj_of(b);
            let last = if has(b, "last") {
                let l = obj_of(at(b, "last"));
                json!({"from": or_text(l, "from"), "text": cut(at(l, "text"), 200), "at": or_zero(l, "at")})
            } else {
                Value::Null
            };
            let topics: Vec<Value> = list_of(at(b, "topics"))
                .iter()
                .filter_map(Value::as_object)
                .filter(|t| !has(t, "closed"))
                .map(|t| {
                    json!({"id": or_text(t, "id"), "title": or_text(t, "title"), "n": or_zero(t, "n"), "at": or_zero(t, "at")})
                })
                .take(8)
                .collect();
            obj(json!({
                "key": k,
                "name": py::or(at(b, "name"), k.as_str()),
                "kind": py::or(at(b, "kind"), "project"),
                "unread": or_zero(b, "unread"),
                "calls": or_zero(b, "calls"),
                "last": last,
                "topics": topics,
            }))
        })
        .collect();
    // (newest post first: the time of a post, not a stir, so it moves only when someone writes)
    chans.sort_by(|a, b| {
        let unread = |c: &Obj| py::num0(at(c, "unread")) > 0.0;
        unread(b).cmp(&unread(a)).then_with(|| {
            let when = |c: &Obj| py::or(at(obj_of(at(c, "last")), "at"), 0);
            larger_first(&when(a), &when(b))
        })
    });
    chans.truncate(60);
    let inbox = list_of(at(st, "inbox"));
    // (oldest first: the newest 30)
    let mail: Vec<Value> = inbox[inbox.len().saturating_sub(30)..]
        .iter()
        .filter_map(Value::as_object)
        .map(|m| {
            json!({"id": or_text(m, "id"), "from": or_text(m, "from"), "text": cut(at(m, "text"), 1500), "at": or_zero(m, "at")})
        })
        .collect();
    let locks: Vec<Value> = list_of(at(st, "lock_issues"))
        .iter()
        .filter_map(Value::as_object)
        .map(|l| {
            json!({
                "key": or_text(l, "key"),
                "holder": or_text(l, "holder"),
                "branch": or_text(l, "branch"),
                "repo": py::basename(&py::text(at(l, "repo"))),
                "since": or_zero(l, "since"),
                "why": or_text(l, "why"),
                "waiters": list_of(at(l, "waiters")),
            })
        })
        .collect();
    obj(
        json!({"workspaces": spaces, "tasks": tasks, "boards": chans, "mail": mail, "locks": locks}),
    )
}

impl PhoneSide {
    /// The machine as the phone names it: its tailnet name's first part (else its own name), this program's version,
    /// and who the person is on amail.
    pub fn machine(&self) -> Value {
        let name = self
            .tailnet
            .this()
            .0
            .filter(|n| !n.is_empty())
            .unwrap_or_else(py::gethostname);
        json!({"name": name.split('.').next().unwrap_or(""), "version": self.version, "me": ME_NAME})
    }

    /// "What the phone app shows of this machine: its live sessions with how each stands (a sub-agent another session
    /// started names it as `parent`), and what waits on the person with the answers a phone may give. `rev` changes
    /// whenever any of it does, except a session's last stir alone." (7115)
    pub fn app_view(&self) -> Obj {
        // (each collect puts new values in: these stay as they are while read)
        let state = self.sessions.state();
        let sessions = list_of(at(&state, "sessions"));
        let groups = obj_of(at(&state, "groups"));
        let spaces: HashMap<String, Value> = list_of(at(&state, "workspaces"))
            .iter()
            .filter_map(Value::as_object)
            .filter_map(|w| Some((at(w, "key").as_str()?.to_string(), at(w, "name").clone())))
            .collect();
        let dirs: Vec<Value> = list_of(at(&state, "dirs"))
            .iter()
            .take(30)
            .cloned()
            .collect();
        // (the task each session is on: the one it touched last)
        let current = self.tasks.tasks_current();
        let pname = |s: &Obj| self.pname(s);
        // (a session that lasts stays in the list however long it has been quiet: its row with it)
        let live: Vec<&Obj> = sessions
            .iter()
            .filter_map(Value::as_object)
            .filter(|s| {
                !(has(s, "hidden") || over(s))
                    && (!has(s, "stale") || (has(s, "kept") && !has(s, "parent_id")))
            })
            .collect();
        let mut kids: HashMap<String, i64> = HashMap::new();
        for s in &live {
            if has(s, "parent_id") {
                *kids.entry(py::py_str(at(s, "parent_id"))).or_default() += 1;
            }
        }
        let mut rows: Vec<Obj> = Vec::new();
        for s in &live {
            let st = app_standing(s);
            // ('need': the prompt it is stopped at; 'asked': what a summary reads its last words to want of the person,
            // as words only; 'unseen': its last turn's words are not read yet)
            let need = if st == "waiting" {
                py::or(at(s, "waiting_for"), "")
            } else {
                "".into()
            };
            let loc = obj_of(at(s, "loc"));
            let task = at(s, "name")
                .as_str()
                .and_then(|n| current.get(n))
                .map_or("".into(), |t| py::or(t, ""));
            let workspace = at(s, "workspace")
                .as_str()
                .and_then(|w| spaces.get(w))
                .map_or("".into(), |n| py::or(n, ""));
            let mut row = obj(json!({
                "id": at(s, "id"),
                "name": at(s, "name"),
                "kind": at(s, "kind"),
                "title": app_title(s),
                "summary": cut(at(s, "summary"), 400),
                "standing": st,
                "need": py_slice(&py::py_str(&need), 0, 400),
                "asked": py_slice(&py::text(at(s, "needs_you")), 0, 400),
                "unseen": flag(s, "unseen"),
                "project": pname(s),
                "workspace": workspace,
                "pkey": or_text(s, "project"),
                "wkey": or_text(s, "workspace"),
                "task": task,
                "branch": or_text(s, "branch"),
                "since": at(s, "since"),
                "at": at(s, "at"),
                "born": at(s, "born"),
                "say": say_how(s),
                "pane": has(loc, "pane"),
                "kids": kids.get(&py::py_str(at(s, "id"))).copied().unwrap_or(0),
                // (a tmux group's name carries its tmux: already)
                "group": or_text(loc, "session"),
                "parent": or_text(s, "parent_id"),
                "kept": if has(s, "parent_id") { "".into() } else { or_text(s, "kept") },
            }));
            // (why its turn ended on an error, and whether it goes on: one line in the asker's language, only where
            // there is one: `sessions::go_on`)
            if let Some(line) = at(s, "stop").get("line") {
                let words = tx(
                    py::get(line, "zh").as_str().unwrap_or(""),
                    py::get(line, "en").as_str().unwrap_or(""),
                );
                row.insert("stop".into(), json!(words));
            }
            rows.push(row);
        }
        // (within a standing, by when it began: rows keep their places)
        rows.sort_by(|a, b| {
            app_rank(text_at(a, "standing"))
                .cmp(&app_rank(text_at(b, "standing")))
                .then_with(|| cmp_num(py::num0(at(a, "born")), py::num0(at(b, "born"))))
        });
        let items = phone_items(sessions, &pname, groups);
        // (and where a new session can start: the groups there are, the folders sessions ran in lately)
        let mut made: Vec<&String> = groups.keys().collect();
        made.sort();
        let on: HashSet<String> = rows
            .iter()
            .filter_map(|r| at(r, "id").as_str().map(str::to_string))
            .collect();
        let mut view = obj(json!({
            "machine": self.machine(),
            "sessions": rows,
            "inbox": items,
            "groups": made,
            "dirs": dirs,
        }));
        view.extend(app_places(&state, &on));
        view.extend(app_lasting(&state, &rows));
        // (a working session stirs every few seconds, and the project and workspace it is in with it; a window no hook
        // saw has its file's time as `since`; the recent folders reorder as sessions take turns: none of that is news
        // worth waking every phone for. A phone gets it with the next news, or at the end of its wait.)
        let shown: Map<String, Value> = view
            .iter()
            .filter(|(k, _)| *k != "dirs")
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let text = py::dumps(&py::sort_keys(&no_stir(&Value::Object(shown))), false);
        let digest: String = Sha1::digest(text.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        view.insert("rev".into(), digest[..16].into());
        view
    }

    /// "One session as its page on the phone shows it beyond the list: what it asked of the person (each to tick off),
    /// its report, the tasks it is on, the sub-agents it started, and the messages to and from it. None when it is
    /// gone." (7259)
    pub fn app_session(&self, sid: &str) -> Option<Obj> {
        let s = self.sessions.find(sid).filter(|s| !s.is_empty())?;
        let st = self.sessions.state();
        let rep = obj_of(obj_of(at(&st, "reports")).get(sid).unwrap_or(&Value::Null));
        let reporting = list_of(at(&st, "reporting"))
            .iter()
            .any(|x| x.as_str() == Some(sid));
        let name = at(&s, "name");
        let mail: Vec<&Obj> = list_of(at(&st, "inbox"))
            .iter()
            .filter_map(Value::as_object)
            .filter(|m| py::eq(at(m, "from"), name))
            .collect();
        let mine: Vec<&Obj> = list_of(at(&st, "tasks"))
            .iter()
            .filter_map(Value::as_object)
            .filter(|t| {
                list_of(at(t, "sessions"))
                    .iter()
                    .filter_map(Value::as_object)
                    .any(|x| {
                        if has(x, "sid") {
                            at(x, "sid") == sid
                        } else {
                            py::eq(at(x, "name"), name)
                        }
                    })
            })
            .collect();
        let kids: Vec<Value> = list_of(at(&st, "sessions"))
            .iter()
            .filter_map(Value::as_object)
            .filter(|k| at(k, "parent_id") == sid)
            .map(|k| {
                json!({
                    "id": at(k, "id"),
                    "name": at(k, "name"),
                    "kind": at(k, "kind"),
                    "title": app_title(k),
                    "standing": app_standing(k),
                    "running": has(k, "pid") && !over(k),
                })
            })
            .collect();
        let mut msgs: Vec<Obj> = list_of(at(&st, "talk"))
            .iter()
            .filter_map(Value::as_object)
            .filter(|m| py::eq(name, at(m, "from")) || py::eq(name, at(m, "to")))
            .map(|m| {
                obj(json!({"from": or_text(m, "from"), "to": or_text(m, "to"), "text": cut(at(m, "text"), 2000), "at": or_zero(m, "at")}))
            })
            .collect();
        msgs.sort_by(|a, b| cmp_num(py::num0(at(a, "at")), py::num0(at(b, "at"))));
        let msgs = msgs[msgs.len().saturating_sub(80)..].to_vec();
        let pick = |o: &Obj, keys: &[&str]| -> Value {
            Value::Object(
                keys.iter()
                    .map(|k| (k.to_string(), at(o, k).clone()))
                    .collect(),
            )
        };
        let asks: Vec<Value> = list_of(at(&s, "asks"))
            .iter()
            .filter_map(Value::as_object)
            .map(|a| pick(a, &["id", "what", "quote", "at"]))
            .collect();
        let tasks: Vec<Value> = mine
            .iter()
            .map(|t| {
                pick(
                    t,
                    &[
                        "id",
                        "title",
                        "status",
                        "shown",
                        "now",
                        "next",
                        "scope",
                        "scope_name",
                        "at",
                    ],
                )
            })
            .take(20)
            .collect();
        let mail: Vec<Value> = mail
            .iter()
            .map(
                |m| json!({"id": at(m, "id"), "text": cut(at(m, "text"), 1500), "at": at(m, "at")}),
            )
            .collect();
        let cwd = py::or_ref(at(&s, "home"), at(&s, "cwd"));
        Some(obj(json!({
            "ok": true,
            "id": sid,
            "asks": asks,
            "report": at(rep, "r"),
            "report_at": or_zero(rep, "at"),
            "reporting": reporting,
            "tasks": tasks,
            "kids": kids,
            "msgs": msgs,
            "mail": mail,
            "cwd": tilde(&py::text(cwd)),
            "pane": or_text(obj_of(at(&s, "loc")), "pane"),
        })))
    }

    /// "One session that lasts as its page on the phone shows it beyond the list: what it is, the terminals it has run in
    /// and its conversations; its report and its story (of the row that runs it, else of its latest conversation, as the
    /// page reads them); and while it runs, what app_session says of that row, with Claude Code's own sub-agents. None
    /// when the record has no such session." (7282)
    pub fn app_kept_page(&self, kid: &str) -> anyhow::Result<Option<Obj>> {
        let Some(page) = self.kept.kept_page(kid)?.filter(|p| !p.is_empty()) else {
            return Ok(None);
        };
        let k = obj_of(at(&page, "kept"));
        let lid = py::py_str(&py::or(at(k, "live"), ""));
        let s = if lid.is_empty() {
            None
        } else {
            self.sessions.find(&lid).filter(|s| !s.is_empty())
        };
        let base = s
            .as_ref()
            .and_then(|_| self.app_session(&lid))
            .unwrap_or_else(|| {
                obj(json!({"ok": true, "id": "", "asks": [], "tasks": [], "kids": [], "msgs": [], "mail": [],
                           "cwd": or_text(k, "show"), "pane": ""}))
            });
        let segs = list_of(at(k, "segs"));
        let conv = segs
            .last()
            .map_or("".into(), |x| or_text(obj_of(x), "conv"));
        let conv = py::py_str(&conv);
        // (a stopped one's report and story were kept under its last conversation)
        let rid = if !lid.is_empty() {
            lid.clone()
        } else if !conv.is_empty() {
            format!("{}:{conv}", py::py_str(at(k, "kind")))
        } else {
            String::new()
        };
        let st = self.sessions.state();
        let rep = obj_of(obj_of(at(&st, "reports")).get(&rid).unwrap_or(&Value::Null));
        let reporting = list_of(at(&st, "reporting"))
            .iter()
            .any(|x| x.as_str() == Some(rid.as_str()));
        let stories = self.summaries.stories();
        if s.is_some() && !stories.data().contains_key(&rid) {
            // (as /api/story: asking for one it lacks makes the deck build it)
            stories.asked_add(&rid);
        }
        let meta = self.kept.kept_of(kid).unwrap_or_default();
        let par = s
            .as_ref()
            .filter(|s| has(s, "parent_id"))
            .and_then(|s| self.sessions.find(&py::py_str(at(s, "parent_id"))))
            .filter(|p| !p.is_empty());
        let none = Obj::new();
        let sv = s.as_ref().unwrap_or(&none);
        let subs: Vec<Value> = list_of(at(sv, "subs"))
            .iter()
            .filter_map(Value::as_object)
            .map(|x| {
                json!({
                    "id": or_text(x, "id"),
                    "what": py::or(py::or_ref(at(x, "task"), at(x, "type")), ""),
                    "state": or_text(x, "state"),
                    "at": or_zero(x, "at"),
                })
            })
            .take(40)
            .collect();
        let mut kept = Obj::new();
        for f in [
            "id", "title", "kind", "space", "show", "branch", "name", "note",
        ] {
            kept.insert(f.into(), or_text(k, f));
        }
        let terms: Vec<Value> = list_of(at(k, "terms"))
            .iter()
            .filter_map(Value::as_object)
            .map(|t| {
                let grp = py::text(at(t, "grp"));
                json!({
                    "n": at(t, "n"),
                    "mux": or_text(t, "mux"),
                    "grp": grp.strip_prefix("tmux:").unwrap_or(&grp),
                    "pane": or_text(t, "pane"),
                    "origin": or_text(t, "origin"),
                    "began": or_zero(t, "began"),
                    "ended": at(t, "ended"),
                    "why": or_text(t, "why"),
                    "words": or_text(t, "words"),
                })
            })
            .collect();
        let segs: Vec<Value> = segs
            .iter()
            .filter_map(Value::as_object)
            .map(|x| json!({"n": at(x, "n"), "kind": or_text(x, "kind"), "how": or_text(x, "how")}))
            .collect();
        kept.extend(obj(json!({
            "made": or_zero(k, "made"),
            "at": or_zero(k, "at"),
            "spaced": flag(k, "spaced"),
            "pinned": flag(k, "pinned"),
            "archived": flag(k, "archived"),
            "live": lid,
            "conv": conv,
            "wt": flag(k, "wt"),
            "model": py::or(at(&meta, "model"), json!({})),
            "terms": terms,
            "segs": segs,
        })));
        let summary = py::or(py::or_ref(at(sv, "summary"), at(k, "note")), "");
        let mut out = base;
        out.extend(obj(json!({
            "report": at(rep, "r"),
            "report_at": or_zero(rep, "at"),
            "reporting": reporting,
            "rid": rid,
            "story": if rid.is_empty() { Value::Null } else { Value::Object(stories.view(&rid)) },
            "summary": cut(&summary, 1500),
            "origin": or_text(sv, "origin"),
            "started_by": par.map_or(Value::Null, |p| json!({"id": at(&p, "id"), "title": app_title(&p)})),
            "subs": subs,
            "kept": kept,
        })));
        Ok(Some(out))
    }

    /// "app_view as soon as it differs from the one the phone has (`after`), or after `wait` seconds as it is." (7339)
    pub fn app_state(&self, after: &str, wait: f64) -> Obj {
        let end = now() + wait.clamp(0.0, 25.0);
        loop {
            let v = self.app_view();
            let left = end - now();
            if at(&v, "rev") != after || left <= 0.0 {
                return v;
            }
            self.sessions.changed_wait(left.min(5.0));
        }
    }
}
