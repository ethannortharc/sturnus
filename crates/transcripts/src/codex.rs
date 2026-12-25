//! Codex's threads: a thread's first line, the sub-agent threads among a session's, the window a thread began with,
//! and what a codex command line asks for.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use regex::Regex;
use serde_json::Value;

use crate::py::{
    Obj, TextFile, at, basename, eq, glob, head, lock, mktime, num0, or_ref, py_str, strptime,
    truthy, under_home,
};

static SEEN: LazyLock<Mutex<HashMap<String, Obj>>> = LazyLock::new(Default::default);

pub(crate) fn forget() {
    lock(&SEEN).clear();
}

/// A Codex thread's first line's payload (what the thread is: its id, folder, source, who started it), or {}.
/// Read once for each file whose first line is whole. A file with no whole first line yet (not there, empty, half
/// written, or not to be read as text) is read as {} and read again when next asked: fixed in 0.45.1, the Python kept
/// that {} for the life of the deck, and a thread met before its first line was written was never a sub-agent, had no
/// folder and was never listed by `codex_convs`.
pub fn codex_meta(path: &str) -> Obj {
    if let Some(m) = lock(&SEEN).get(path) {
        return m.clone();
    }
    // (read as text, its first line; a payload that is no object is taken as none: in the Python it would raise at
    // its first use)
    let line = TextFile::open(path)
        .ok()
        .and_then(|mut f| f.readline().ok())
        .flatten();
    let whole = line.as_ref().is_some_and(|l| l.ends_with('\n'));
    let m = line
        .and_then(|l| crate::py::loads(&l))
        .and_then(|d| d.as_object().map(|d| at(d, "payload").clone()))
        .and_then(|p| p.as_object().cloned())
        .unwrap_or_default();
    if whole {
        lock(&SEEN).insert(path.into(), m.clone());
    }
    m
}

/// What `codex_sub` says of a sub-agent's thread: the thread that started it (None when the file does not name
/// one) and what to call it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodexSub {
    pub parent: Option<String>,
    pub role: String,
}

/// Whether a Codex thread is a sub-agent's — one that another thread spawned, a review, its guardian — as its file's
/// first line says: {parent: the thread that started it (None when the file does not name one), role: what to call it}.
/// None for a thread of the person's own. (Each such thread fires the hooks of a session, so it would pass for one.)
pub fn codex_sub(meta: &Obj) -> Option<CodexSub> {
    let src = at(meta, "source");
    let sub = src
        .as_object()
        .map_or(&crate::py::NULL, |s| at(s, "subagent"));
    let thread_source = at(meta, "thread_source").as_str();
    if sub.is_null()
        && !truthy(at(meta, "parent_thread_id"))
        && !matches!(thread_source, Some("subagent" | "guardian_review"))
    {
        return None;
    }
    let spawn = sub
        .as_object()
        .and_then(|s| at(s, "thread_spawn").as_object())
        .cloned()
        .unwrap_or_default();
    let parent = or_ref(at(meta, "parent_thread_id"), at(&spawn, "parent_thread_id"));
    let path = crate::py::str_or(&[at(&spawn, "agent_path")]);
    let place = basename(path.trim_end_matches('/'));
    let names = [
        at(&spawn, "agent_nickname").as_str(),
        at(&spawn, "agent_role").as_str(),
        Some(place.as_str()),
    ];
    let name = names
        .into_iter()
        .flatten()
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let what = match sub {
        Value::String(s) => s.as_str(),
        Value::Object(o) => at(o, "other").as_str().unwrap_or(""),
        _ => "",
    };
    let role = if !name.is_empty() {
        name
    } else {
        let named = match what {
            "review" => sturnus_base::tx("审查", "review").to_owned(),
            "guardian" => sturnus_base::tx("守护检查", "guardian check").to_owned(),
            w => w.to_owned(),
        };
        if named.is_empty() {
            sturnus_base::tx("子 agent", "sub-agent").to_owned()
        } else {
            named
        }
    };
    Some(CodexSub {
        parent: parent.as_str().filter(|p| !p.is_empty()).map(str::to_owned),
        role: head(&role, 60).to_owned(),
    })
}

/// Whether a Codex thread keeps no conversation: its hooks named no file for it (their transcript_path is null
/// then) and there is none on disk. The desktop app starts such threads of its own beside the person's — short runs
/// that leave nothing behind — and each fires a session's hooks. A thread the person talks in always has a file.
/// FILE_OF finds a session's file (the deck's `transcript_of`).
pub fn codex_fileless(s: &Obj, file_of: &dyn Fn(&Obj) -> Option<String>) -> bool {
    at(s, "kind").as_str() == Some("codex")
        && !truthy(at(s, "transcript"))
        && file_of(s).is_none_or(|f| f.is_empty())
}

/// Codex's sub-agent threads among its live ones, each given to the thread that started it: marked 'sub' (what to
/// call it) and, where that thread is among them, 'parent' (its name). One whose file names no parent (a review, a
/// guardian check of older Codex versions) is given to the thread of the person's in the same folder that stirred
/// last (a headless run started there is none of the person's); one with no such thread keeps the mark alone, and is
/// no session of its own. (A thread marked before it is
/// called — one that keeps no conversation — is left as it is: no thread's sub-agent, and no one's starter.)
/// Returns where the sub-agent threads are in CODEX.
pub fn codex_family(codex: &mut [Obj], meta_of: &dyn Fn(&Obj) -> Obj) -> Vec<usize> {
    let mut by: HashMap<String, usize> = HashMap::new();
    for (i, s) in codex.iter().enumerate() {
        let session = at(s, "session");
        if truthy(session) {
            by.insert(session.to_string(), i);
        }
    }
    let key = |p: &str| Value::from(p).to_string();
    let mut subs: Vec<(usize, CodexSub)> = vec![];
    for (i, s) in codex.iter_mut().enumerate() {
        if let Some(sub) = codex_sub(&meta_of(s)) {
            s.insert("sub".into(), sub.role.clone().into());
            subs.push((i, sub));
        }
    }
    // (the person's own threads: no sub-agent's, and no headless run's, which has the pane it was started from for
    // its origin (`from`). Fixed in 0.45.1: the Python took a run started in the folder for one of them, and a check
    // that names no parent was hung under it)
    let mine: Vec<usize> = (0..codex.len())
        .filter(|i| !truthy(at(&codex[*i], "sub")) && !truthy(at(&codex[*i], "from")))
        .collect();
    let home = |s: &Obj| {
        let m = meta_of(s);
        or_ref(at(&m, "cwd"), at(s, "cwd")).clone()
    };
    for (i, sub) in &subs {
        let mut p = sub.parent.as_deref().and_then(|x| by.get(&key(x)).copied());
        let mut seen = HashSet::new();
        // (a sub-agent's own sub-agent: shown with the thread at the top)
        while let Some(j) = p {
            if !truthy(at(&codex[j], "sub")) || !seen.insert(j) {
                break;
            }
            let up = codex_sub(&meta_of(&codex[j]));
            p = up
                .and_then(|u| u.parent)
                .and_then(|x| by.get(&key(&x)).copied());
        }
        if p.is_none() && sub.parent.is_none() {
            let here = home(&codex[*i]);
            let mut best: Option<(usize, f64)> = None;
            for &x in &mine {
                if eq(&home(&codex[x]), &here) {
                    let at = num0(or_ref(at(&codex[x], "at"), &Value::from(0)));
                    if best.is_none_or(|b| at > b.1) {
                        best = Some((x, at));
                    }
                }
            }
            p = best.map(|b| b.0);
        }
        if let Some(j) = p
            && j != *i
            && !truthy(at(&codex[j], "sub"))
        {
            let name = at(&codex[j], "name").clone();
            codex[*i].insert("parent".into(), name);
        }
    }
    subs.into_iter().map(|(i, _)| i).collect()
}

/// The options of the codex command that take a value: the word after one is its value, not what the command is
/// asked to do.
pub const CODEX_VALUED: &[&str] = &[
    "-c",
    "--config",
    "-C",
    "--cd",
    "-m",
    "--model",
    "-p",
    "--profile",
    "-s",
    "--sandbox",
    "-a",
    "--ask-for-approval",
    "-i",
    "--image",
    "--add-dir",
    "--remote",
    "--enable",
    "--disable",
    "--local-provider",
    "--listen",
];

/// The subcommands of codex that are no window.
pub const CODEX_NOT_TUI: &[&str] = &[
    "app-server",
    "exec",
    "e",
    "review",
    "queue",
    "archive",
    "unarchive",
    "delete",
    "mcp",
    "login",
    "logout",
    "agents",
    "plugin",
    "debug",
    "sandbox",
    "apply",
    "cloud",
    "features",
    "completion",
    "doctor",
    "update",
    "fork",
    "exec-server",
    "migrate-rollouts",
    "remote-control",
];

/// What a codex command line asks for: its subcommand (exec, app-server, resume …), or None for the plain window
/// (with or without a first ask). The value after an option that takes one is passed over: `codex -c x=1 exec-server`
/// asks for exec-server.
pub fn codex_asked(args: &[String]) -> Option<String> {
    let mut skip = false;
    for x in args.iter().skip(1) {
        if skip {
            skip = false;
        } else if CODEX_VALUED.contains(&x.as_str()) {
            skip = true;
        } else if !x.starts_with('-') {
            return Some(x.clone());
        }
    }
    None
}

/// Whether a Codex thread is run by an app of its own while a window shows it: its hooks come from a Codex service
/// that is not the one the windows share (the desktop app runs one for itself), and it has stirred since the window
/// opened. Codex lets one app run a thread at a time: such a window is locked ("open in another app") and sends
/// nothing, so it is not the thread's terminal, and nothing typed into it would reach the thread.
/// S is the session, T the window ({pid, start, …}), PS the processes ({pid, comm, args, …}).
pub fn codex_run_elsewhere(s: &Obj, t: &Obj, ps: &[Obj]) -> bool {
    let pid = at(s, "pid");
    let Some(p) = ps.iter().find(|x| eq(at(x, "pid"), pid)) else {
        return false;
    };
    let args: Vec<String> = at(p, "args")
        .as_array()
        .map_or(vec![], |a| a.iter().map(py_str).collect());
    let own_app = at(p, "comm").as_str() == Some("codex")
        && codex_asked(&args).as_deref() == Some("app-server")
        && !args.iter().any(|a| a == "--listen");
    own_app
        && !eq(pid, at(t, "pid"))
        && num0(or_ref(at(s, "at"), &Value::from(0))) >= num0(at(t, "start")) + 2.0
}

static ROLLOUT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"rollout-(\d{4}-\d\d-\d\dT\d\d-\d\d-\d\d)-(.+)\.jsonl\n?$").unwrap()
});

/// The thread a Codex window began with, for a window its hooks never saw (opened before they were installed):
/// Codex starts one as the window opens, in its folder: (its file, its id). Not one of those another window HAS.
/// ponytail: a later /new in that window is not followed.
pub fn codex_launch_thread(
    start: f64,
    cwd: Option<&str>,
    has: &HashSet<String>,
) -> Option<(String, String)> {
    use chrono::TimeZone;
    let day = chrono::Local
        .timestamp_opt(start.floor() as i64, 0)
        .earliest()?
        .format("%Y/%m/%d")
        .to_string();
    let mut best: Option<(f64, String, String)> = None;
    for f in glob(&under_home(&format!(
        ".codex/sessions/{day}/rollout-*.jsonl"
    ))) {
        let Some(m) = ROLLOUT.captures(&f).filter(|m| !has.contains(&m[2])) else {
            continue;
        };
        // (a name whose time is no time: the Python raises there)
        let Some(t) =
            strptime(&m[1], '-').and_then(|(y, mo, d, h, mi, s)| mktime(y, mo, d, h, mi, s))
        else {
            continue;
        };
        let gap = t - start;
        if (-5.0..=120.0).contains(&gap) && best.as_ref().is_none_or(|b| gap.abs() < b.0) {
            let meta = codex_meta(&f);
            let here = match (at(&meta, "cwd"), cwd) {
                (Value::Null, None) => true,
                (Value::String(a), Some(b)) => a == b,
                _ => false,
            };
            // (a sub-agent's source is not a word)
            if here && at(&meta, "source").is_string() {
                best = Some((gap.abs(), f.clone(), m[2].to_owned()));
            }
        }
    }
    best.map(|b| (b.1, b.2))
}
