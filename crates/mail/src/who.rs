//! Who is who: the live Claude Code sessions (from Claude Code's own registry), the board (one JSON file per session),
//! a session's name, and who this program is running for.

use crate::{Fields, Obj, get, listdir, path, py};
use serde_json::Value;

/// Whether a Claude Code conversation entered this way is a person's own: at a terminal ('cli'), in the desktop app
/// or an editor; not a run a program made ('sdk-cli' is `claude -p`, the others of that family the SDKs'). One that
/// does not say how it was entered is taken as a person's.
pub fn own_entry(entry: Option<&Value>) -> bool {
    !py::text_opt(entry).starts_with("sdk")
}

/// The Python's `alive(pid)`: `os.kill(int(pid), 0)` succeeds (whatever `int()` makes of what was written).
pub fn alive_of(pid: Option<&Value>) -> bool {
    let n = match pid {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f.trunc() as i64)),
        Some(Value::Bool(b)) => Some(*b as i64),
        Some(Value::String(s)) => py::py_int(s),
        _ => None,
    };
    match n.and_then(|n| libc::pid_t::try_from(n).ok()) {
        // SAFETY: signal 0 sends nothing; it only asks whether the process could be signalled.
        Some(p) => unsafe { libc::kill(p, 0) == 0 },
        None => false,
    }
}

/// The live Claude Code sessions, from Claude Code's own registry.
pub fn claude_sessions() -> Vec<Obj> {
    let dir = sturnus_base::paths::claude_sessions();
    let Ok(names) = listdir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for n in names {
        let Some(stem) = n.strip_suffix(".json") else {
            continue;
        };
        if stem.is_empty() || !stem.bytes().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let Some(Value::Object(s)) = get(&dir.join(&n)) else {
            continue;
        };
        // (a person's own only: a `claude -p` run — a summary, a script, another program's call — is not a session
        // anyone talks to. Claude Code writes such a run down as 'interactive' too: how it was entered tells them apart)
        let kind_ok = s
            .get("kind")
            .is_none_or(|k| k.as_str() == Some("interactive"));
        if s.t("name") && alive_of(s.get("pid")) && kind_ok && own_entry(s.get("entrypoint")) {
            out.push(s);
        }
    }
    out
}

/// A session's name as the board keys it.
pub fn name_str(v: Option<&Value>) -> String {
    v.map(py::py_str).unwrap_or_default()
}

/// The board: each session's entry, by its name.
pub fn board() -> std::io::Result<Obj> {
    let d = crate::dir(&["board"])?;
    let mut out = Obj::new();
    for n in listdir(&d)? {
        if n.ends_with(".json")
            && let Some(Value::Object(e)) = get(&d.join(&n))
            && e.t("name")
        {
            out.insert(name_str(e.get("name")), Value::Object(e));
        }
    }
    Ok(out)
}

/// The entries of a board, as objects.
pub fn entries(b: &Obj) -> impl Iterator<Item = &Obj> {
    b.values().filter_map(Value::as_object)
}

pub fn name_of_session(kind: &str, session: &str) -> std::io::Result<Option<String>> {
    if session.is_empty() {
        return Ok(None);
    }
    if kind == "claude" {
        for s in claude_sessions() {
            if s.s("sessionId") == Some(session) {
                return Ok(Some(name_str(s.get("name"))));
            }
        }
    }
    for e in entries(&board()?) {
        if e.s("session") == Some(session) {
            return Ok(Some(name_str(e.get("name"))));
        }
    }
    Ok(None)
}

pub fn default_name(kind: &str, session: &str) -> String {
    // (a Codex id starts with its time)
    format!(
        "{kind}-{}",
        if kind == "codex" {
            py::tail(session, 6)
        } else {
            py::head(session, 6)
        }
    )
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

/// Who I am: --as NAME, else $AMAIL_NAME, else the session this runs in (a Claude session's own name, codex-...,
/// cursor-...).
pub fn whoami(argv_as: Option<&str>) -> std::io::Result<Option<String>> {
    if let Some(a) = argv_as.filter(|a| !a.is_empty()) {
        return Ok(Some(a.to_string()));
    }
    let t = env("CODEX_THREAD_ID");
    if let Some(n) = env("AMAIL_NAME")
        && !(t.is_some() && sturnus_base::procs::codex_shared())
    {
        // (a name Codex's shared service inherited is not this thread's)
        return Ok(Some(n));
    }
    if let Some(t) = t {
        return Ok(Some(
            name_of_session("codex", &t)?.unwrap_or_else(|| default_name("codex", &t)),
        ));
    }
    if let Some(c) = env("CURSOR_CONVERSATION_ID").or_else(|| env("CURSOR_AGENT_CHAT_ID")) {
        return Ok(Some(
            name_of_session("cursor", &c)?.unwrap_or_else(|| default_name("cursor", &c)),
        ));
    }
    let mut by_pid = std::collections::HashMap::new();
    for s in claude_sessions() {
        by_pid.insert(
            py::py_str(s.get("pid").unwrap_or(&Value::Null)),
            name_str(s.get("name")),
        );
    }
    let up = sturnus_base::procs::ancestors(None);
    for (pid, _) in &up {
        if let Some(n) = by_pid.get(&pid.to_string()) {
            return Ok(Some(n.clone()));
        }
    }
    for e in entries(&board()?) {
        // (a Cursor shell: its agent's pid, as its hook saw it)
        if e.s("kind") == Some("cursor")
            && e.t("pid")
            && up
                .iter()
                .any(|(p, _)| py::eq(&Value::from(*p), e.get("pid").unwrap_or(&Value::Null)))
        {
            return Ok(Some(name_str(e.get("name"))));
        }
    }
    Ok(None)
}

/// A file's records under HOME/p…: path() of it, for writing.
pub fn board_file(name: &str) -> std::io::Result<std::path::PathBuf> {
    path(&["board", &format!("{name}.json")])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn names_and_entries() {
        assert_eq!(default_name("codex", "019a-abcdef123456"), "codex-123456");
        assert_eq!(default_name("cursor", "abcdef12-0000"), "cursor-abcdef");
        assert_eq!(default_name("codex", "abc"), "codex-abc");
        assert!(
            own_entry(None)
                && own_entry(Some(&json!("cli")))
                && !own_entry(Some(&json!("sdk-cli")))
        );
        let me = std::process::id();
        assert!(
            alive_of(Some(&json!(me)))
                && alive_of(Some(&json!(me.to_string())))
                && alive_of(Some(&json!(me as f64 + 0.5)))
        );
        assert!(!alive_of(None) && !alive_of(Some(&json!("x"))) && !alive_of(Some(&json!([1]))));
    }
}
