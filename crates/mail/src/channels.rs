//! Channels: a project's (or a workspace's) room.
//!
//! channels/<key>/meta.json {key, name, path, kind}; posts/<at>-<id>.json; topics/<id>.json (a discussion);
//! seen/<name>.json {at, ids}: what that session has been handed (all up to at, and ids beyond it) — having one makes
//! it a member.

use crate::{
    Fields, Obj, at, dir, get, get_obj, guard, hhmm, listdir, now, obj_or_empty, path, put, py,
    uid, value_error,
};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use std::path::PathBuf;

pub use crate::git::git_common;

pub const TOPIC_MAX: i64 = 24;
/// A session's @all wakes everyone only on a channel this small; on a bigger one it waits for their next turn.
pub const ALL_MAX: usize = 12;
/// Characters of plain posts handed over at a turn's start: the newest; the rest are counted, not shown.
pub const PLAIN: i64 = 2500;
/// Seconds a channel is read back past what was handed over: a post written a moment late is not lost.
pub const LOOK: f64 = 10.0;

/// A discussion's id: six hex digits (also its file's name, so nothing else is taken).
pub fn tid_ok(s: &str) -> bool {
    s.len() == 6
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn key_ok(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 14
        && matches!(b[0], b'p' | b'd' | b'w')
        && b[1] == b'-'
        && b[2..]
            .iter()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c))
}

static MENTION: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r"@([A-Za-z0-9][A-Za-z0-9_.-]{0,40}[A-Za-z0-9_]|[A-Za-z0-9])")
        .expect("the pattern")
});

/// The names @NAME calls in TEXT (`MENTION.findall`): ASCII around it, so 请@ws-61看 calls ws-61, and an address's
/// or a word's @ (a@b, @@x) calls nobody.
pub fn mentions(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(c) = MENTION.captures_at(text, pos) {
        let m = c.get(0).expect("a match");
        let before = text[..m.start()].chars().next_back();
        if before.is_some_and(|b| b.is_ascii_alphanumeric() || "_.@-".contains(b)) {
            pos = m.start() + 1;
            continue;
        }
        out.push(c[1].to_string());
        pos = m.end();
    }
    out
}

/// A channel's key: 'p-' a git repository's (by its common dir), 'd-' a plain folder project's, 'w-' a workspace's.
pub fn key_of(kind: &str, p: &str) -> String {
    let h = Sha1::digest(py::realpath(p).as_bytes());
    let hex: String = h.iter().map(|b| format!("{b:02x}")).collect();
    format!("{kind}-{}", &hex[..12])
}

/// The project folder P belongs to (its git repository, all worktrees one project) as a channel, or None.
pub fn project_of(p: &str) -> Option<Obj> {
    if p.is_empty() || !std::path::Path::new(p).is_dir() {
        return None;
    }
    let common = git_common(p)?;
    let root = if common.ends_with("/.git") {
        py::dirname(&common)
    } else {
        common.clone()
    };
    let mut o = Obj::new();
    o.insert("key".into(), json!(key_of("p", &common)));
    o.insert("name".into(), json!(py::basename(&root)));
    o.insert("path".into(), json!(root));
    o.insert("kind".into(), json!("project"));
    Some(o)
}

/// The channel CH (a project or a workspace, as sturnus or project_of gives it) is there: its key.
pub fn chan_ensure(ch: &Obj) -> std::io::Result<String> {
    let key = ch.str_or("key", "None");
    let f = path(&["channels", &key, "meta.json"])?;
    if !f.exists() {
        let name = ch
            .get("name")
            .filter(|v| py::truthy(v))
            .cloned()
            .unwrap_or(json!(key));
        let kind = ch
            .get("kind")
            .filter(|v| py::truthy(v))
            .cloned()
            .unwrap_or(json!("project"));
        let meta = json!({"key": key, "name": name, "path": ch.get("path").cloned().unwrap_or(Value::Null), "kind": kind, "at": now()});
        put(&f, &meta, None)?;
    }
    Ok(key)
}

/// Every channel's meta, by its key.
pub fn channels() -> std::io::Result<Obj> {
    let d = dir(&["channels"])?;
    let mut out = Obj::new();
    for k in listdir(&d)? {
        if let Some(m) = get_obj(&d.join(&k).join("meta.json")).filter(|m| !m.is_empty()) {
            out.insert(k, Value::Object(m));
        }
    }
    Ok(out)
}

/// A channel's meta from channels(), as an object.
pub fn chan<'a>(chs: &'a Obj, key: &str) -> Option<&'a Obj> {
    chs.get(key).and_then(Value::as_object)
}

/// A channel's name, as it is shown (`channels()[key]["name"]`).
pub fn chan_name(chs: &Obj, key: &str) -> String {
    chan(chs, key)
        .map(|m| m.str_or("name", "None"))
        .unwrap_or_else(|| key.to_string())
}

/// A channel's posts after SINCE, oldest first (only one discussion's: TOPIC; the last LIMIT).
pub fn posts(
    key: &str,
    since: f64,
    topic: Option<&str>,
    limit: Option<usize>,
) -> std::io::Result<Vec<Obj>> {
    let d = dir(&["channels", key, "posts"])?;
    let mut names: Vec<String> = listdir(&d)?
        .into_iter()
        .filter(|f| f.ends_with(".json"))
        .collect();
    names.sort();
    let limit = limit.filter(|&l| l > 0);
    if let (Some(l), None) = (limit, topic) {
        // (the last ones only: a long channel is not read whole)
        names = names.split_off(names.len().saturating_sub(l));
    }
    let mut out = Vec::new();
    for f in names {
        let Some(t) = py::float_of(f.split('-').next().unwrap_or("")) else {
            continue;
        };
        if t <= since {
            continue;
        }
        if let Some(Value::Object(m)) = get(&d.join(&f))
            && good_post(&m)
            && topic.is_none_or(|t| m.s("topic") == Some(t))
        {
            out.push(m);
        }
    }
    if let Some(l) = limit {
        out = out.split_off(out.len().saturating_sub(l));
    }
    Ok(out)
}

/// A post as amail writes it (anything else in the folder is passed over, never stops a hook).
pub fn good_post(m: &Obj) -> bool {
    m.s("id").is_some()
        && m.get("at").and_then(py::num).is_some()
        && m.s("from").is_some()
        && m.s("text").is_some()
        && (!m.t("to") || m.get("to").is_some_and(Value::is_array))
}

pub fn good_topic(t: &Obj) -> bool {
    t.s("id").is_some_and(tid_ok)
        && t.s("title").is_some()
        && t.get("at").and_then(py::num).is_some()
        && t.get("members").is_some_and(Value::is_array)
}

pub fn topic_get(key: &str, tid: &str) -> Option<Obj> {
    if !tid_ok(tid) || !key_ok(key) {
        return None;
    }
    get_obj(&at(&["channels", key, "topics", &format!("{tid}.json")])).filter(good_topic)
}

/// One writer at a time on a discussion — its count, its members, its closing: several sessions' hooks post at once.
/// Held until what this gives is dropped.
pub fn topic_lock(key: &str, tid: &str) -> std::io::Result<std::fs::File> {
    use std::os::fd::AsRawFd;
    let f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path(&["channels", key, "topics", &format!("{tid}.lock")])?)?;
    // SAFETY: flock on a file this holds open; it is let go when the file is closed.
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(f)
}

fn topic_file(key: &str, tid: &str) -> std::io::Result<PathBuf> {
    path(&["channels", key, "topics", &format!("{tid}.json")])
}

fn members_of(t: &Obj) -> Vec<String> {
    t.get("members")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(py::py_str).collect())
        .unwrap_or_default()
}

/// A discussion's posts: none is older than the discussion, so the channel is read from when it began.
pub fn topic_posts(key: &str, t: &Obj) -> std::io::Result<Vec<Obj>> {
    posts(
        key,
        t.f("at").unwrap_or(0.0) - LOOK,
        Some(t.s("id").unwrap_or("")),
        None,
    )
}

/// How many posts a discussion has: kept in it (one made before that is counted once, and the count kept).
pub fn topic_n(key: &str, t: &Obj) -> std::io::Result<i64> {
    if let Some(n) = t.get("n").and_then(py::as_int) {
        return Ok(n);
    }
    let id = t.s("id").unwrap_or("").to_string();
    let _lock = topic_lock(key, &id)?;
    let mut t = topic_get(key, &id).unwrap_or_else(|| t.clone());
    if let Some(n) = t.get("n").and_then(py::as_int) {
        return Ok(n);
    }
    let n = topic_posts(key, &t)?.len() as i64;
    t.insert("n".into(), json!(n));
    put(&topic_file(key, &id)?, &Value::Object(t), None)?;
    Ok(n)
}

/// How many posts a discussion has, only read: its kept count, else its posts counted, the count not kept and nothing
/// made (for what only reads the mailbox, as the deck's state does: `topic_n` keeps the count).
pub fn topic_count(key: &str, t: &Obj) -> std::io::Result<i64> {
    if let Some(n) = t.get("n").and_then(py::as_int) {
        return Ok(n);
    }
    if !at(&["channels", key, "posts"]).is_dir() {
        return Ok(0);
    }
    Ok(topic_posts(key, t)?.len() as i64)
}

/// A channel's discussions, the newest first.
pub fn topics(key: &str) -> std::io::Result<Vec<Obj>> {
    let d = dir(&["channels", key, "topics"])?;
    let mut ts: Vec<Obj> = listdir(&d)?
        .into_iter()
        .filter(|f| f.ends_with(".json"))
        .filter_map(|f| get_obj(&d.join(f)))
        .filter(good_topic)
        .collect();
    ts.sort_by(|a, b| {
        let (a, b) = (-a.f("at").unwrap_or(0.0), -b.f("at").unwrap_or(0.0));
        a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal)
    });
    Ok(ts)
}

/// (channel key, topic) of a discussion by its id, on any channel.
pub fn topic_find(tid: &str) -> std::io::Result<(Option<String>, Option<Obj>)> {
    if !tid_ok(tid) {
        return Ok((None, None));
    }
    for k in channels()?.keys() {
        if let Some(t) = topic_get(k, tid) {
            return Ok((Some(k.clone()), Some(t)));
        }
    }
    Ok((None, None))
}

pub fn seen_file(key: &str, name: &str) -> std::io::Result<PathBuf> {
    path(&["channels", key, "seen", &format!("{name}.json")])
}

/// NAME is on the channel from now on (or from AT): it is handed what is posted after. auto: put there for working
/// on its project (it steps off when it moves on); otherwise it posted, was called or invited, and stays. One back
/// within ten minutes (sturnus restarting, a flapping guess) goes on from where it was; later, from now.
pub fn join(name: &str, key: &str, at: Option<f64>, auto: bool) -> std::io::Result<()> {
    let f = seen_file(key, name)?;
    let now = now();
    match get(&f) {
        Some(Value::Object(s)) => {
            if s.t("off") || (s.t("auto") && !auto) {
                let mut back: Obj = s
                    .iter()
                    .filter(|(k, _)| *k != "off")
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                if s.t("off") && now - s.f("off").unwrap_or(0.0) > 600.0 {
                    back.insert("at".into(), json!(now));
                    back.insert("ids".into(), json!([]));
                }
                // (`s.get('auto') and auto`)
                let a = if s.t("auto") {
                    json!(auto)
                } else {
                    s.get("auto").cloned().unwrap_or(Value::Null)
                };
                back.insert("auto".into(), a);
                put(&f, &Value::Object(back), None)?;
            }
        }
        _ => {
            let at = at.map(|a| json!(a)).unwrap_or(json!(now));
            put(&f, &json!({"at": at, "ids": [], "auto": auto}), None)?;
        }
    }
    Ok(())
}

/// At a turn's start: on the channels of my project and my workspace (sturnus's view, else my folder's repository);
/// off the ones it was put on for a project it has left. Without sturnus running, nothing is taken away.
pub fn join_mine(me: &str, cwd: Option<&str>) -> std::io::Result<()> {
    let d = crate::deck();
    let mine = crate::deck_session(d.as_ref(), me);
    let mut chs: Vec<Obj> = ["project", "workspace"]
        .iter()
        .filter_map(|k| mine.get(*k).filter(|v| py::truthy(v)))
        .filter_map(|v| v.as_object().cloned())
        .collect();
    if chs.is_empty()
        && let Some(p) = project_of(cwd.unwrap_or(""))
    {
        chs.push(p);
    }
    let mut keys: Vec<String> = Vec::new();
    for c in &chs {
        let k = chan_ensure(c)?;
        if !keys.contains(&k) {
            keys.push(k);
        }
    }
    if d.is_some() && !mine.is_empty() {
        for k in member_of(me)? {
            let s = get_obj(&seen_file(&k, me)?).unwrap_or_default();
            if !keys.contains(&k) && s.t("auto") {
                // (moved on: its place kept a while, in case it comes back)
                let mut s = s;
                s.insert("off".into(), json!(now()));
                put(&seen_file(&k, me)?, &Value::Object(s), None)?;
            }
        }
    }
    for k in &keys {
        join(me, k, None, true)?;
    }
    Ok(())
}

pub fn on_channel(key: &str, name: &str) -> bool {
    get_obj(&at(&["channels", key, "seen", &format!("{name}.json")])).is_some_and(|s| !s.t("off"))
}

pub fn members(key: &str) -> std::io::Result<Vec<String>> {
    let d = dir(&["channels", key, "seen"])?;
    let mut out: Vec<String> = listdir(&d)?
        .into_iter()
        .filter_map(|f| f.strip_suffix(".json").map(str::to_string))
        .filter(|n| on_channel(key, n))
        .collect();
    out.sort();
    Ok(out)
}

pub fn member_of(name: &str) -> std::io::Result<Vec<String>> {
    Ok(channels()?
        .keys()
        .filter(|k| on_channel(k, name))
        .cloned()
        .collect())
}

/// A session renamed: its places on channels and in discussions go with it.
pub fn move_member(old: &str, new: &str) -> std::io::Result<()> {
    for k in channels()?.keys() {
        let f = at(&["channels", k, "seen", &format!("{old}.json")]);
        if f.exists() && !seen_file(k, new)?.exists() {
            std::fs::rename(&f, seen_file(k, new)?)?;
        }
        for t in topics(k)? {
            if members_of(&t).iter().any(|m| m == old) {
                let id = t.s("id").unwrap_or("").to_string();
                let _lock = topic_lock(k, &id)?;
                let mut t = topic_get(k, &id).unwrap_or(t);
                let mut m: Vec<String> = members_of(&t).into_iter().filter(|m| m != old).collect();
                m.push(new.to_string());
                m.sort();
                m.dedup();
                t.insert("members".into(), json!(m));
                put(&topic_file(k, &id)?, &Value::Object(t), None)?;
            }
        }
    }
    Ok(())
}

pub fn kind_of_name(name: &str) -> std::io::Result<Value> {
    if ["user", "sturnus", "amail"].contains(&name) {
        return Ok(json!(name));
    }
    let b = crate::board()?;
    if let Some(e) = b.get(name).filter(|e| py::truthy(e)) {
        return Ok(e
            .get("kind")
            .filter(|k| py::truthy(k))
            .cloned()
            .unwrap_or(json!("?")));
    }
    let claude = crate::claude_sessions()
        .iter()
        .any(|s| crate::name_str(s.get("name")) == name);
    Ok(json!(if claude { "claude" } else { "?" }))
}

/// Post TEXT on channel KEY (into discussion TOPIC); @NAME calls a session (it joins the channel), @all everyone
/// (a session's @all on a channel of more than ALL_MAX: nobody woken, it reaches them at their next turn). Through
/// the guards (`post_guarded`): what one of them says of the calls is not told here.
pub fn post(
    frm: &str,
    key: &str,
    text: &str,
    topic: Option<&str>,
    title: Option<&str>,
) -> anyhow::Result<Obj> {
    Ok(post_guarded(frm, key, text, topic, title, now(), &guard::limits())?.0)
}

/// `post` through the guards against mail that runs on (`guard`), NOW their clock and LIM their numbers: the post
/// and what the guards said of its calls (a call of a session over the limit is left out of the post). ValueError: a
/// guard refuses the post (the same text again, a burst).
pub fn post_guarded(
    frm: &str,
    key: &str,
    text: &str,
    topic: Option<&str>,
    title: Option<&str>,
    now: f64,
    lim: &guard::Limits,
) -> anyhow::Result<(Obj, Vec<guard::Said>)> {
    let topic = topic.filter(|t| !t.is_empty());
    if let Some(tid) = topic
        && topic_get(key, tid).is_some()
    {
        // (from its closed check to its count: one at a time)
        let _lock = topic_lock(key, tid)?;
        return post_(frm, key, text, topic, title, now, lim);
    }
    post_(frm, key, text, topic, title, now, lim)
}

fn post_(
    frm: &str,
    key: &str,
    text: &str,
    topic: Option<&str>,
    title: Option<&str>,
    clock: f64,
    lim: &guard::Limits,
) -> anyhow::Result<(Obj, Vec<guard::Said>)> {
    let mut t = None;
    if let Some(tid) = topic {
        let Some(found) = topic_get(key, tid) else {
            return Err(value_error(format!(
                "no discussion {tid} on this channel (amail topics)"
            )));
        };
        if found.t("closed") {
            return Err(value_error(format!(
                "discussion {tid} is closed: post without --topic, or start a new one"
            )));
        }
        t = Some(found);
    }
    let on = members(key)?;
    let mut known: std::collections::HashSet<String> = crate::board()?.keys().cloned().collect();
    known.extend(
        crate::claude_sessions()
            .iter()
            .map(|s| crate::name_str(s.get("name"))),
    );
    known.extend(on.iter().cloned());
    // (a session's name, not @dataclass)
    let mut to: Vec<String> = mentions(text)
        .into_iter()
        .filter(|n| n == "all" || known.contains(n))
        .collect();
    to.sort();
    to.dedup();
    if frm == "user" {
        // (the person calls a session, or all, in a post: the person spoke to it, as by mail (`guard::person_spoke`))
        for n in &to {
            guard::person_spoke(n, clock);
        }
    }
    let id = uid(10);
    let mut m = Obj::new();
    m.insert("id".into(), json!(id));
    m.insert("from".into(), json!(frm));
    m.insert("kind".into(), kind_of_name(frm)?);
    m.insert("text".into(), json!(py::head(py::strip(text), 8000)));
    m.insert(
        "topic".into(),
        topic.map(|t| json!(t)).unwrap_or(Value::Null),
    );
    let crowd = on
        .iter()
        .filter(|n| ![frm, "user", "amail", "sturnus"].contains(&n.as_str()))
        .count();
    let mut held = None;
    if to.iter().any(|n| n == "all") && frm != "user" && crowd > ALL_MAX {
        // (a hundred sessions are not woken by one of them)
        to.retain(|n| n != "all");
        held = Some(crowd);
    }
    // (the guards: the same text again or a burst is not posted; a call of a session on the channel is a mail to it,
    // and over the limit it is not made one: the post is one like any other for it. A call of all is one of the
    // poster's broadcasts, and over the limit left out the same way: a plain post for everyone. One that is not on
    // the channel is mailed below, and that mail is judged as any)
    let gate = guard::Gate::open(frm, clock, lim);
    let channel = format!("#{}", guard::key(key));
    let (mut said, mut calls, mut uncalled) = (vec![], vec![], vec![]);
    if let Some(g) = &gate {
        let name = get_obj(&at_meta(key))
            .map(|c| c.str_or("name", "None"))
            .unwrap_or_else(|| key.to_string());
        if let Some(no) = g.refused(&channel, &format!("the channel of {name}"), text) {
            return Err(value_error(no.text(clock)));
        }
        to.retain(|n| {
            if n == "all" {
                calls.push((guard::Kind::Call, "all".to_string()));
                return match g.hold_all() {
                    Some(h) => {
                        g.told(&h);
                        said.push(guard::Said::Uncalled(h));
                        uncalled.push(n.clone());
                        false
                    }
                    None => true,
                };
            }
            if n == frm || !on.contains(n) {
                return true;
            }
            calls.push((guard::Kind::Call, guard::key(n)));
            match g.hold(n) {
                Some(h) => {
                    g.told(&h);
                    said.push(guard::Said::Uncalled(h));
                    uncalled.push(n.clone());
                    false
                }
                None => true,
            }
        });
    }
    m.insert("to".into(), json!(to));
    if let Some(h) = held {
        m.insert("held".into(), json!(h));
    }
    if !uncalled.is_empty() {
        m.insert("held_calls".into(), json!(uncalled));
    }
    if let Some(title) = title.filter(|t| !t.is_empty()) {
        m.insert("title".into(), json!(title));
    }
    // (taken last, as its file name has it: what is handed over is compared by that)
    let at = py::round(now(), 6);
    m.insert("at".into(), json!(at));
    put(
        &path(&["channels", key, "posts", &format!("{at:.6}-{id}.json")])?,
        &Value::Object(m.clone()),
        None,
    )?;
    if let Some(g) = &gate {
        let mut lines = vec![(guard::Kind::Post, channel)];
        lines.extend(calls);
        g.sent(&lines, text);
    }
    join(frm, key, None, false)?;
    let text_kept = m.str_or("text", "");
    for n in &to {
        // (one called that is not on the channel gets it as a question by mail)
        if !on.contains(n) && n != "all" && n != frm {
            let name = get_obj(&at_meta(key))
                .map(|c| c.str_or("name", "None"))
                .unwrap_or_else(|| key.to_string());
            let body = format!(
                "(on the channel of {name}) {text_kept}\n— answer there: amail post --to {name} \"...\""
            );
            let sent = crate::send_guarded(frm, n, &body, Some("question"), false, clock, lim)?;
            said.extend(sent.said.map(|s| match s {
                // (the post stands; what was not sent is its mail to N)
                guard::Said::Same { .. } | guard::Said::Burst { .. } => guard::Said::Unmailed {
                    to: n.clone(),
                    why: Box::new(s),
                },
                s => s,
            }));
        }
    }
    if let (Some(_), Some(tid)) = (t, topic) {
        let Some(mut t) = topic_get(key, tid) else {
            anyhow::bail!("'NoneType' object is not subscriptable")
        };
        let mut ms = members_of(&t);
        if !ms.iter().any(|x| x == frm) && frm != "sturnus" && frm != "amail" {
            ms.push(frm.to_string());
            ms.sort();
            ms.dedup();
            t.insert("members".into(), json!(ms));
        }
        let n = match t.get("n").and_then(py::as_int) {
            Some(n) => n + 1,
            None => topic_posts(key, &t)?.len() as i64,
        };
        t.insert("n".into(), json!(n));
        let max = t.get("max").and_then(py::num).unwrap_or(TOPIC_MAX as f64);
        if n as f64 >= max && !t.t("closed") {
            t.insert("closed".into(), json!(true));
            t.insert("closed_at".into(), json!(now()));
            t.insert("closed_by".into(), json!("amail"));
            put(&topic_file(key, tid)?, &Value::Object(t.clone()), None)?;
            let title = t.str_or("title", "None");
            post(
                "amail",
                key,
                &format!(
                    "Discussion «{title}» reached {n} posts and is closed. A summary or a decision goes on the channel itself."
                ),
                None,
                None,
            )?;
        } else {
            put(&topic_file(key, tid)?, &Value::Object(t), None)?;
        }
    }
    Ok((m, said))
}

fn at_meta(key: &str) -> PathBuf {
    at(&["channels", key, "meta.json"])
}

/// Start a discussion on channel KEY: the invited are called in, it closes after MAXN posts (2 to 200; 24 when none).
pub fn topic_new(
    frm: &str,
    key: &str,
    title: &str,
    text: &str,
    invite: &[String],
    maxn: Option<i64>,
) -> anyhow::Result<Obj> {
    let tid = uid(6);
    let mut inv: Vec<String> = Vec::new();
    for n in invite {
        if !n.is_empty() && n != frm && !inv.contains(n) {
            inv.push(n.clone());
        }
    }
    let mut ms: Vec<String> = inv.clone();
    ms.push(frm.to_string());
    ms.sort();
    ms.dedup();
    let maxn = maxn.filter(|&m| m != 0).unwrap_or(TOPIC_MAX).clamp(2, 200);
    let kept = py::head(py::strip(title), 200).to_string();
    let at = now();
    let t = json!({"id": tid, "title": kept, "by": frm, "at": at, "members": ms, "max": maxn, "closed": false, "n": 0});
    put(&topic_file(key, &tid)?, &t, None)?;
    for n in &inv {
        join(n, key, Some(at - 0.001), false)?;
    }
    let opened = post(
        frm,
        key,
        if text.is_empty() { title } else { text },
        Some(&tid),
        Some(&kept),
    );
    if let Err(e) = opened {
        // (its opening post refused by a guard, or not written: no discussion is left with none)
        let _ = std::fs::remove_file(topic_file(key, &tid)?);
        return Err(e);
    }
    Ok(t.as_object().cloned().unwrap_or_default())
}

pub fn topic_close(by: &str, key: &str, tid: &str) -> anyhow::Result<Obj> {
    if topic_get(key, tid).is_none() {
        return Err(value_error(format!("no discussion {tid}")));
    }
    let _lock = topic_lock(key, tid)?;
    let Some(mut t) = topic_get(key, tid) else {
        anyhow::bail!("'NoneType' object has no attribute 'get'")
    };
    if !t.t("closed") {
        t.insert("closed".into(), json!(true));
        t.insert("closed_at".into(), json!(now()));
        t.insert("closed_by".into(), json!(by));
        put(&topic_file(key, tid)?, &Value::Object(t.clone()), None)?;
    }
    Ok(t)
}

/// Whether post P calls ME (by name, or @all): not when the guards left its call of ME out (`held_calls`), whatever
/// else the post calls.
pub fn calls(p: &Obj, me: &str) -> bool {
    let left_out = p
        .get("held_calls")
        .and_then(Value::as_array)
        .is_some_and(|h| h.iter().any(|x| x.as_str() == Some(me)));
    !left_out
        && p.get("to").and_then(Value::as_array).is_some_and(|to| {
            to.iter()
                .any(|x| x.as_str() == Some(me) || x.as_str() == Some("all"))
        })
}

fn seen_of(f: &std::path::Path) -> Obj {
    match get_obj(f) {
        Some(s) if s.get("at").and_then(py::num).is_some() => s,
        _ => {
            let mut s = Obj::new();
            s.insert("at".into(), json!(now()));
            s.insert("ids".into(), json!([]));
            s
        }
    }
}

/// The ids a seen file holds, each once, in its order.
fn ids_of(s: &Obj) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    if let Some(a) = s.get("ids").and_then(Value::as_array) {
        for x in a {
            if !out.iter().any(|y| py::eq(x, y)) {
                out.push(x.clone());
            }
        }
    }
    out
}

fn has_id(ids: &[Value], id: &str) -> bool {
    ids.iter().any(|x| x.as_str() == Some(id))
}

/// `max(a, b)` of two numbers as Python gives it: the first unless the second is greater.
fn max_v(a: &Value, b: &Value) -> Value {
    if py::num(b).unwrap_or(f64::NAN) > py::num(a).unwrap_or(f64::NAN) {
        b.clone()
    } else {
        a.clone()
    }
}

/// What my channels have for me, as [(channel, post)], oldest first: new posts, not mine; a discussion's posts only if I
/// am in it (its opening post goes to all). urgent: only calls (@me, @all) and my discussions' posts — those come
/// mid-work too; the rest waits for a turn's start. Taken (marked handed over) unless take is False.
pub fn news(
    me: &str,
    urgent: bool,
    take: bool,
    only: Option<&str>,
) -> std::io::Result<Vec<(Obj, Obj)>> {
    let mut out = Vec::new();
    for key in member_of(me)? {
        if only.is_some_and(|o| !o.is_empty() && o != key) {
            continue;
        }
        let f = seen_file(&key, me)?;
        let s = seen_of(&f);
        let s_at = s.get("at").cloned().unwrap_or(json!(0));
        let done = ids_of(&s);
        // (and a little before: one written late is caught; ids keep it once)
        let after = posts(&key, py::num(&s_at).unwrap_or(0.0) - LOOK, None, None)?;
        let new: Vec<&Obj> = after
            .iter()
            .filter(|p| p.s("from") != Some(me) && !has_id(&done, p.s("id").unwrap_or("")))
            .collect();
        if new.is_empty() {
            continue;
        }
        let mine: Vec<String> = topics(&key)?
            .iter()
            .filter(|t| members_of(t).iter().any(|m| m == me))
            .filter_map(|t| t.s("id").map(str::to_string))
            .collect();
        let in_mine = |p: &Obj| p.s("topic").is_some_and(|t| mine.iter().any(|m| m == t));
        let mut hit: Vec<&Obj> = new
            .into_iter()
            .filter(|p| calls(p, me) || in_mine(p) || (!urgent && (!p.t("topic") || p.t("title"))))
            .collect();
        if urgent {
            hit.retain(|p| calls(p, me) || in_mine(p));
        }
        if take && (!hit.is_empty() || !urgent) {
            let (at, ids): (Value, Vec<Value>) = if urgent {
                let mut ids = done.clone();
                for p in &hit {
                    let id = json!(p.s("id").unwrap_or(""));
                    if !ids.iter().any(|x| py::eq(x, &id)) {
                        ids.push(id);
                    }
                }
                (s_at.clone(), ids)
            } else {
                let mut last = after[0].get("at").cloned().unwrap_or(json!(0));
                for p in &after[1..] {
                    last = max_v(&last, p.get("at").unwrap_or(&json!(0)));
                }
                let at = max_v(&s_at, &last);
                let atf = py::num(&at).unwrap_or(0.0);
                let mut ids: Vec<Value> = after
                    .iter()
                    .filter(|p| p.f("at").unwrap_or(0.0) > atf - LOOK)
                    .map(|p| json!(p.s("id").unwrap_or("")))
                    .collect();
                let older: Vec<Value> = done
                    .iter()
                    .filter(|i| !after.iter().any(|p| i.as_str() == p.s("id")))
                    .cloned()
                    .collect();
                ids.extend(older[older.len().saturating_sub(100)..].iter().cloned());
                (at, ids)
            };
            let mut keep = obj_or_empty(get(&f).as_ref()).unwrap_or_default();
            keep.insert("at".into(), at);
            keep.insert("ids".into(), json!(ids[ids.len().saturating_sub(600)..]));
            put(&f, &Value::Object(keep), None)?;
        }
        let meta = get_obj(&at_meta(&key))
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| {
                let mut m = Obj::new();
                m.insert("key".into(), json!(key));
                m.insert("name".into(), json!(key));
                m
            });
        out.extend(hit.into_iter().map(|p| (meta.clone(), p.clone())));
    }
    Ok(out)
}

/// Posts handed to ME by another way (a wake): marked so, each by its id, as a taking mid-work marks them.
pub fn news_taken(me: &str, items: &[(Obj, Obj)]) -> std::io::Result<()> {
    let mut by: Vec<(String, Vec<Value>)> = Vec::new();
    for (meta, p) in items {
        let key = meta.str_or("key", "None");
        let id = p.get("id").cloned().unwrap_or(Value::Null);
        match by.iter_mut().find(|(k, _)| *k == key) {
            Some((_, ids)) => ids.push(id),
            None => by.push((key, vec![id])),
        }
    }
    for (key, ids) in by {
        let f = seen_file(&key, me)?;
        let mut s = seen_of(&f);
        let mut all: Vec<Value> = s
            .get("ids")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        all.extend(ids);
        s.insert("ids".into(), json!(all[all.len().saturating_sub(600)..]));
        put(&f, &Value::Object(s), None)?;
    }
    Ok(())
}

/// Posts as a session reads them: by channel, with how to answer. budget: what calls it, the person's posts and its
/// discussions whole; of the rest the newest, within PLAIN characters, each cut short when there are many — the others
/// counted (who wrote them), not shown: on a channel of a hundred sessions a turn would start with pages of it.
pub fn news_text(
    me: &str,
    items: &[(Obj, Obj)],
    intro: bool,
    budget: bool,
) -> std::io::Result<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut joined: Vec<(String, Obj, Vec<Obj>)> = Vec::new();
    let mut left: Vec<(String, Obj, Vec<Obj>)> = Vec::new();
    let mut clip: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut items: Vec<(Obj, Obj)> = items.to_vec();
    let key_of_ch = |ch: &Obj| ch.str_or("key", "None");
    if budget {
        let mut chans: Vec<String> = Vec::new();
        for (c, _) in &items {
            let k = key_of_ch(c);
            if !chans.contains(&k) {
                chans.push(k);
            }
        }
        let mut mine: Vec<(String, String)> = Vec::new();
        for k in &chans {
            for t in topics(k)? {
                if members_of(&t).iter().any(|m| m == me) {
                    mine.push((k.clone(), t.s("id").unwrap_or("").to_string()));
                }
            }
        }
        let whole = |ch: &Obj, p: &Obj| {
            calls(p, me)
                || p.s("from") == Some("user")
                || p.t("held")
                || p.t("title")
                || p.s("topic")
                    .is_some_and(|t| mine.iter().any(|(k, id)| *k == key_of_ch(ch) && id == t))
        };
        let plain: Vec<(Obj, Obj)> = items
            .iter()
            .filter(|(c, p)| !whole(c, p))
            .cloned()
            .collect();
        let cut: usize = if plain.len() <= 4 { 1500 } else { 400 };
        let mut keep: Vec<String> = Vec::new();
        let mut room: Option<i64> = Some(PLAIN);
        let mut order: Vec<&(Obj, Obj)> = plain.iter().collect();
        // (its project's first, the newest first)
        order.sort_by(|a, b| {
            let ka = (
                a.0.s("kind") == Some("workspace"),
                -a.1.f("at").unwrap_or(0.0),
            );
            let kb = (
                b.0.s("kind") == Some("workspace"),
                -b.1.f("at").unwrap_or(0.0),
            );
            ka.0.cmp(&kb.0)
                .then(ka.1.partial_cmp(&kb.1).unwrap_or(std::cmp::Ordering::Equal))
        });
        for (ch, p) in order {
            let size = sturnus_base::py_len(p.s("text").unwrap_or("")).min(cut) as i64 + 60;
            if room.is_none_or(|r| size > r && !keep.is_empty()) {
                // (full: this one and all older ones are counted)
                let k = key_of_ch(ch);
                match left.iter_mut().find(|(x, _, _)| *x == k) {
                    Some((_, _, ps)) => ps.push(p.clone()),
                    None => left.push((k, ch.clone(), vec![p.clone()])),
                }
                room = None;
                continue;
            }
            keep.push(p.s("id").unwrap_or("").to_string());
            room = room.map(|r| r - size);
        }
        items.retain(|(c, p)| whole(c, p) || keep.iter().any(|k| Some(k.as_str()) == p.s("id")));
        for (_, p) in &plain {
            clip.insert(p.s("id").unwrap_or("").to_string(), cut);
        }
    }
    for (ch, p) in &items {
        let k = key_of_ch(ch);
        match joined.iter_mut().find(|(x, _, _)| *x == k) {
            Some((_, _, ps)) => ps.push(p.clone()),
            None => joined.push((k, ch.clone(), vec![p.clone()])),
        }
    }
    for (k, ch, _) in &left {
        // (a channel whose posts were all left out still says so)
        if !joined.iter().any(|(x, _, _)| x == k) {
            joined.push((k.clone(), ch.clone(), Vec::new()));
        }
    }
    for (key, ch, ps) in &joined {
        let where_ = if ch.s("kind") == Some("workspace") {
            "workspace"
        } else {
            "project"
        };
        let more: &[Obj] = left
            .iter()
            .find(|(x, _, _)| x == key)
            .map(|(_, _, v)| v.as_slice())
            .unwrap_or(&[]);
        if intro {
            let n = ps.len() + more.len();
            lines.push(format!(
                "{} {n} new post{} on the channel of {where_} {} (every session on it reads it):",
                guard::MARK,
                if n > 1 { "s" } else { "" },
                ch.str_or("name", "None")
            ));
        }
        let ts = topics(key)?;
        let topic_of = |p: &Obj| {
            p.s("topic")
                .and_then(|id| ts.iter().find(|t| t.s("id") == Some(id)))
        };
        for p in ps {
            let t = topic_of(p);
            let tag = match t {
                Some(t) => format!(
                    " [discussion {} «{}»{}]",
                    t.str_or("id", ""),
                    t.str_or("title", ""),
                    if p.t("title") { " — opened" } else { "" }
                ),
                None => String::new(),
            };
            let call = if calls(p, me) && t.is_none() {
                " [calls you]"
            } else {
                ""
            };
            let n = clip.get(p.s("id").unwrap_or("")).copied().unwrap_or(1500);
            let text = p.s("text").unwrap_or("");
            let text = if sturnus_base::py_len(text) <= n {
                text.to_string()
            } else {
                format!(
                    "{} … (cut: amail read --all)",
                    py::rstrip(py::head(text, n))
                )
            };
            let from = if p.s("from") == Some("user") {
                "the person".to_string()
            } else {
                p.str_or("from", "None")
            };
            let kind = p
                .get("kind")
                .filter(|k| py::truthy(k))
                .map(py::py_str)
                .unwrap_or_else(|| "?".into());
            lines.push(format!(
                "- {from} ({kind}) at {}{tag}{call}: {text}",
                hhmm(p.f("at").unwrap_or(0.0))
            ));
        }
        if !more.is_empty() {
            // (the latest writers first)
            let mut by: Vec<String> = Vec::new();
            for p in more {
                let f = p.str_or("from", "None");
                if !by.contains(&f) {
                    by.push(f);
                }
            }
            let rest = if by.len() > 5 {
                format!(" and {} more", by.len() - 5)
            } else {
                String::new()
            };
            lines.push(format!(
                "- … and {} earlier post{} here from {}{rest} (not shown; amail read --all for the last 30)",
                more.len(),
                if more.len() > 1 { "s" } else { "" },
                by[..by.len().min(5)].join(", ")
            ));
        }
        for t in &ts {
            let id = t.s("id").unwrap_or("");
            if members_of(t).iter().any(|m| m == me)
                && !t.t("closed")
                && ps.iter().any(|p| p.s("topic") == Some(id))
            {
                let n = topic_n(key, t)?;
                lines.push(format!(
                    "  You are in discussion {id} «{}» ({}; {n}/{} posts). Take part: amail --as {me} post --topic {id} \"...\" — say something new or say you agree; it is read by all of them.",
                    t.str_or("title", ""),
                    members_of(t).join(", "),
                    t.get("max").map(py::py_str).unwrap_or_else(|| TOPIC_MAX.to_string()),
                ));
            }
        }
    }
    if !lines.is_empty() && intro {
        lines.push(format!("Post on the channel: amail --as {me} post \"...\" (@NAME calls a session). All of it: amail read --all"));
    }
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_session_s_name_after_an_at_calls() {
        assert_eq!(
            mentions("请@codex-456789看一下 the release, @helper too; not @dataclass."),
            ["codex-456789", "helper", "dataclass"]
        );
        assert_eq!(mentions("mail a@b.example, @@x, x@y and @all now"), ["all"]);
        assert_eq!(mentions("@a @a- @a.b. @ab_"), ["a", "a", "a.b", "ab_"]);
        let long = format!("@{}", "a".repeat(50));
        assert_eq!(mentions(&long), ["a".repeat(42)]);
        assert!(tid_ok("0a1b2c") && !tid_ok("0A1b2c") && !tid_ok("../x") && !tid_ok("0a1b2"));
        assert!(key_ok("p-0123456789ab") && !key_ok("x-0123456789ab") && !key_ok("p-0123"));
    }
}
