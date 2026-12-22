//! The board as it is read: each session's state (Claude Code keeps its own, always current), how much mail waits for
//! it, and the lines `amail status` prints (sturnus's view when it runs).

use crate::{Fields, Obj, claude_sessions, entries, name_str, now, py, unread};
use serde_json::{Value, json};

/// How long ago T was, shortly: 42s, 7m, 3h05m.
pub fn ago(t: f64) -> String {
    ago_at(t, now())
}

/// `ago(t)` with the clock at NOW (a part given a clock of its own: `time.time` put in its place).
pub fn ago_at(t: f64, now: f64) -> String {
    let s = ((now - t).trunc() as i64).max(0);
    if s < 90 {
        format!("{s}s")
    } else if s < 5400 {
        format!("{}m", s / 60)
    } else {
        format!("{}h{:02}m", s / 3600, s % 3600 / 60)
    }
}

/// `ago(x or 0)` of a field.
fn ago_of(v: Option<&Value>) -> String {
    ago(v.filter(|v| py::truthy(v)).and_then(py::num).unwrap_or(0.0))
}

/// `x or y` of two numbers, as Python keeps the one it takes.
fn or_v(a: Option<&Value>, b: Value) -> Value {
    a.filter(|v| py::truthy(v)).cloned().unwrap_or(b)
}

/// The board, with Claude Code's own word on its sessions, those that have exited marked gone, and how much unread
/// mail each has.
pub fn rows() -> std::io::Result<Obj> {
    let mut b = crate::board()?;
    let live_sessions = claude_sessions();
    for s in &live_sessions {
        // (Claude Code keeps its own: busy / idle, always current)
        let name = name_str(s.get("name"));
        // (an entry of that name that tells of another live session's conversation is that session's word, not this
        // one's: two sessions of one name wrote into one entry until 0.49.0, and a session Claude Code has renamed
        // since leaves its last word under the old name. This one is shown by what its own line says)
        let anothers = b.get(&name).and_then(Value::as_object).is_some_and(|e| {
            e.s("session") != s.s("sessionId")
                && crate::of_another(
                    e,
                    s.get("pid").and_then(py::num).map(|p| p as i64),
                    &live_sessions,
                )
        });
        if anothers || !b.contains_key(&name) {
            let sid = s.get("sessionId").cloned().unwrap_or(Value::Null);
            b.insert(name.clone(), json!({"name": s.get("name").cloned().unwrap_or(Value::Null), "kind": "claude", "session": sid}));
        }
        let Some(Value::Object(e)) = b.get_mut(&name) else {
            continue;
        };
        // (Claude Code's own word: busy is work; a prompt waiting on the person, waiting; idle is idle, and so is shell:
        // its turn is over, it takes words, and a command or a Monitor it started goes on, which `bg` says)
        let st = match s.s("status") {
            Some("idle") | Some("shell") => "idle",
            Some("waiting") | Some("permission") => "waiting",
            _ => "working",
        };
        if e.s("state") != Some(st) {
            e.insert("state".into(), json!(st));
            let since = or_v(s.get("statusUpdatedAt"), json!(0));
            e.insert(
                "since".into(),
                json!(py::num(&since).unwrap_or(0.0) / 1000.0),
            );
        }
        if s.s("status") == Some("shell") {
            e.insert("bg".into(), json!(true));
        } else {
            e.shift_remove("bg");
        }
        let cwd = or_v(e.get("cwd"), s.get("cwd").cloned().unwrap_or(Value::Null));
        e.insert("cwd".into(), cwd);
        e.insert("pid".into(), s.get("pid").cloned().unwrap_or(Value::Null));
        let was = or_v(e.get("at"), json!(0));
        let upd = json!(py::num(&or_v(s.get("updatedAt"), json!(0))).unwrap_or(0.0) / 1000.0);
        let at = if py::num(&upd).unwrap_or(0.0) > py::num(&was).unwrap_or(0.0) {
            upd
        } else {
            was
        };
        e.insert("at".into(), at);
    }
    let live: Vec<String> = live_sessions
        .iter()
        .map(|s| name_str(s.get("name")))
        .collect();
    for e in b.values_mut().filter_map(Value::as_object_mut) {
        // (one session started by another: alive while its process is)
        let child = e.t("parent") && e.t("pid");
        let ended = e.s("state") == Some("ended");
        let gone = (child && !crate::alive_of(e.get("pid")) && !ended)
            || (e.s("kind") == Some("claude")
                && !live.contains(&name_str(e.get("name")))
                && !ended
                && !child)
            // (one an earlier version kept of a Cursor session: no hook writes in it any more)
            || (e.s("kind") == Some("cursor") && !ended);
        if gone {
            e.insert("state".into(), json!("gone"));
        }
        e.insert("unread".into(), json!(unread(&name_str(e.get("name")))?));
    }
    Ok(b)
}

/// A field shown as an f-string shows it, padded to WIDTH characters on the left (`{x:<w}`) or the right (`{x:>w}`).
fn pad(s: &str, width: usize, right: bool) -> String {
    if right {
        format!("{s:>width$}")
    } else {
        format!("{s:<width$}")
    }
}

fn field(e: &Obj, k: &str) -> String {
    e.str_or(k, "None")
}

fn sessions_of(d: &Obj) -> Obj {
    d.get("sessions")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// sturnus's view, as `amail status` prints it: everyone (ONLY: one in full, or None when sturnus does not know it).
pub fn deck_status(d: &Obj, only: Option<&str>) -> Option<String> {
    let ss = sessions_of(d);
    if let Some(only) = only.filter(|o| !o.is_empty()) {
        let e = ss
            .get(only)
            .and_then(Value::as_object)
            .filter(|e| !e.is_empty())?;
        let mut first = format!(
            "{only} ({}): {} for {}, last stir {} ago",
            field(e, "kind"),
            field(e, "label"),
            ago_of(e.get("since")),
            ago_of(e.get("at"))
        );
        if e.t("back") {
            first += " · its own turn is over: what it started goes on in the background";
        }
        if e.t("where") {
            first += &format!(" · {}", field(e, "where"));
        }
        if e.t("parent") {
            first += &format!(" · started by {}", field(e, "parent"));
        }
        if e.t("origin") {
            first += &format!(" · started from: {}", field(e, "origin"));
        }
        let mut out = vec![first];
        for c in entries(&ss).filter(|c| c.s("parent") == Some(only)) {
            let what = c
                .get("title")
                .filter(|v| py::truthy(v))
                .or(c.get("summary").filter(|v| py::truthy(v)))
                .map(py::py_str)
                .unwrap_or_default();
            out.push(format!(
                "  child: {} ({}) {} — {what}",
                field(c, "name"),
                field(c, "kind"),
                field(c, "label")
            ));
        }
        for (k, f) in [
            ("task", "title"),
            ("progress", "summary"),
            ("needs the person", "needs_you"),
        ] {
            if e.t(f) {
                out.push(format!("  {k}: {}", field(e, f)));
            }
        }
        let r = d
            .get("reports")
            .and_then(Value::as_object)
            .and_then(|r| r.get(only))
            .and_then(Value::as_object)
            .filter(|r| !r.is_empty());
        if let Some(r) = r {
            let goal = r
                .get("goal")
                .filter(|v| py::truthy(v))
                .map(py::py_str)
                .unwrap_or_default();
            out.push(format!("  report ({} ago): {goal}", ago_of(r.get("at"))));
            out.extend(
                items(r.get("done"))
                    .iter()
                    .map(|x| format!("    done: {}", py::py_str(x))),
            );
            for x in items(r.get("decisions")) {
                let x = x.as_object().cloned().unwrap_or_default();
                let by = if x.s("by") == Some("user") {
                    "the person"
                } else {
                    "agent"
                };
                out.push(format!("    decided ({by}): {}", field(&x, "what")));
            }
            if r.t("now") {
                out.push(format!("    now: {}", field(r, "now")));
            }
            out.extend(
                items(r.get("next"))
                    .iter()
                    .map(|x| format!("    next: {}", py::py_str(x))),
            );
            out.extend(
                items(r.get("refs"))
                    .iter()
                    .map(|x| format!("    ref: {}", py::py_str(x))),
            );
        }
        return Some(out.join("\n"));
    }
    let order = |st: Option<&str>| match st {
        Some("waiting") => Some(0),
        Some("blocked") => Some(1),
        Some("review") => Some(2),
        Some("working") => Some(3),
        Some("idle") => Some(4),
        _ => None,
    };
    let line = |e: &Obj, pre: &str| {
        let mut l = format!(
            "{} {} {} {}  {}",
            pad(&format!("{pre}{}", field(e, "name")), 22, false),
            pad(&e.str_or("kind", "?"), 6, false),
            pad(&e.str_or("label", ""), 14, false),
            pad(&ago_of(e.get("since")), 6, true),
            e.get("title")
                .filter(|v| py::truthy(v))
                .map(py::py_str)
                .unwrap_or_default()
        );
        if e.t("summary") {
            l += &format!(" — {}", field(e, "summary"));
        }
        if e.t("origin") {
            l += &format!("  [started from: {}]", field(e, "origin"));
        }
        if e.t("back") {
            l += "  [its turn is over; what it started goes on in the background]";
        }
        l
    };
    let mut live: Vec<&Obj> = entries(&ss)
        .filter(|e| order(e.s("state")).is_some() && !e.t("parent"))
        .collect();
    live.sort_by_key(|a| (order(a.s("state")), field(a, "name")));
    let mut out = Vec::new();
    for e in live {
        out.push(line(e, ""));
        let name = e.get("name").cloned().unwrap_or(Value::Null);
        for c in entries(&ss).filter(|c| c.get("parent").is_some_and(|p| py::eq(p, &name))) {
            out.push(line(c, "  ↳ "));
        }
    }
    let mut quiet: Vec<String> = entries(&ss)
        .filter(|e| e.s("state") == Some("quiet"))
        .map(|e| field(e, "name"))
        .collect();
    quiet.sort();
    if !quiet.is_empty() {
        out.push(format!("(no stir for a day: {})", quiet.join(", ")));
    }
    Some(out.join("\n") + "\n(sturnus's view; amail status NAME for one in full)")
}

/// What `for x in v or []` goes through: a list's items, a string's characters, a dict's keys.
pub fn items(v: Option<&Value>) -> Vec<Value> {
    match v {
        Some(Value::Array(a)) => a.clone(),
        Some(Value::String(s)) => s.chars().map(|c| json!(c.to_string())).collect(),
        Some(Value::Object(o)) => o.keys().map(|k| json!(k)).collect(),
        _ => Vec::new(),
    }
}

/// Who is doing what: state, task, progress (sturnus's view when it runs); ONLY: its report.
pub fn status_text(only: Option<&str>) -> std::io::Result<String> {
    let only = only.filter(|o| !o.is_empty());
    if let Some(d) = crate::deck()
        && let Some(t) = deck_status(&d, only).filter(|t| !t.is_empty())
    {
        return Ok(t);
    }
    let b = rows()?;
    let mut es: Vec<&Obj> = entries(&b).collect();
    // (its turn over, and a command it started going on: at work, as the deck says it)
    let back = |e: &Obj| {
        let stirred = [e.f("at"), e.f("since")]
            .into_iter()
            .flatten()
            .fold(0.0, f64::max);
        e.s("state") == Some("idle") && e.t("bg") && now() - stirred < 24.0 * 3600.0
    };
    let rank = |e: &Obj| match e.s("state") {
        _ if back(e) => 0,
        Some("working") => 0,
        Some("idle") => 1,
        _ => 2,
    };
    es.sort_by_key(|a| (rank(a), field(a, "name")));
    let home = sturnus_base::paths::home().to_string_lossy().into_owned();
    let mut out = Vec::new();
    for e in es {
        let name = field(e, "name");
        if only.is_some_and(|o| o != name) {
            continue;
        }
        let gone = matches!(e.s("state"), Some("gone") | Some("ended"));
        if only.is_none()
            && gone
            && now() - e.f("at").filter(|_| e.t("at")).unwrap_or(0.0) > 6.0 * 3600.0
        {
            continue;
        }
        let st = e
            .get("state")
            .filter(|v| py::truthy(v))
            .map(py::py_str)
            .unwrap_or_else(|| "?".into());
        let st = if back(e) { "working".into() } else { st };
        let since = e
            .get("since")
            .filter(|v| py::truthy(v))
            .or(e.get("at").filter(|v| py::truthy(v)));
        let mut line = format!(
            "{} {} {} {}",
            pad(&name, 22, false),
            pad(&e.str_or("kind", "?"), 6, false),
            pad(&st, 7, false),
            pad(&ago_of(since), 6, true)
        );
        if st == "working" && e.t("tool") && !back(e) {
            line += &format!("  in {} {}", field(e, "tool"), ago_of(e.get("tool_at")));
        } else if e.t("bg") {
            line += "  (its turn is over; something it started goes on in the background)";
        } else if e.t("at") {
            line += &format!("  last seen {} ago", ago_of(e.get("at")));
        }
        if e.t("unread") {
            line += &format!("  [{} unread]", field(e, "unread"));
        }
        if e.t("cwd") {
            line += &format!("  {}", field(e, "cwd").replace(&home, "~"));
        }
        out.push(line);
        if e.t("said") {
            out.push(format!(
                "{} said: {}",
                pad("", 22, false),
                py::head(&py::squash(&field(e, "said")), 200)
            ));
        }
    }
    Ok(if out.is_empty() {
        "(nobody on the board yet)".into()
    } else {
        out.join("\n")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_long_ago_is_said_shortly() {
        assert_eq!(ago(now() - 5.5), "5s");
        assert_eq!(ago(now() + 100.0), "0s");
        assert_eq!(ago(now() - 600.0), "10m");
        assert_eq!(ago(now() - 3.0 * 3600.0 - 5.0 * 60.0 - 3.0), "3h05m");
    }

    #[test]
    fn sturnus_s_view_is_printed_as_the_python_prints_it() {
        let d = json!({"at": now(), "sessions": {
            "b-one": {"name": "b-one", "kind": "claude", "label": "working", "state": "working", "since": now() - 120.0, "title": "the release", "summary": "tests pass"},
            "a-two": {"name": "a-two", "kind": "codex", "label": "needs you", "state": "waiting", "since": now() - 30.0, "origin": "a card"},
            "kid": {"name": "kid", "kind": "codex", "label": "working", "state": "working", "parent": "b-one", "since": now()},
            "old": {"name": "old", "state": "quiet"}
        }, "reports": {"b-one": {"at": now() - 60.0, "goal": "ship", "done": ["built"], "decisions": [{"by": "user", "what": "sqlite"}], "now": "testing", "next": "tag", "refs": []}}});
        let d = d.as_object().unwrap();
        let all = deck_status(d, None).unwrap();
        assert_eq!(
            all,
            "a-two                  codex  needs you         30s    [started from: a card]\n\
             b-one                  claude working            2m  the release — tests pass\n  \
             ↳ kid                codex  working            0s  \n\
             (no stir for a day: old)\n\
             (sturnus's view; amail status NAME for one in full)"
        );
        let one = deck_status(d, Some("b-one")).unwrap();
        assert!(
            one.starts_with("b-one (claude): working for 2m, last stir "),
            "{one}"
        );
        assert!(one.contains("\n  child: kid (codex) working — \n  task: the release\n  progress: tests pass\n  report (60s ago): ship\n    done: built\n    decided (the person): sqlite\n    now: testing\n    next: t\n    next: a\n    next: g"), "{one}");
        assert!(deck_status(d, Some("nobody")).is_none());
    }
}
