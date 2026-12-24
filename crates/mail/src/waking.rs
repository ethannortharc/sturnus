//! Waking: a question to a session (an idle Codex one queued into its thread), and being told when another session
//! stops or gets somewhere (a watch sturnus keeps).

use crate::{
    Fields, Held, Obj, deck, git, guard, mail_text, now, path, put, py, rows, send_guarded, take,
    uid,
};
use serde_json::{Value, json};
use std::time::Duration;

/// Queue TEXT into an idle Codex session's thread: (it worked, what codex said).
pub fn wake_codex(e: &Obj, text: &str) -> anyhow::Result<(bool, String)> {
    let Some(session) = e.get("session") else {
        anyhow::bail!("KeyError: 'session'")
    };
    let mut cmd = std::process::Command::new("codex");
    cmd.args(["queue", "--thread", &py::py_str(session), "--message", text]);
    let r = git::run(cmd, None, Duration::from_secs(60))?;
    let out = String::from_utf8_lossy(&r.stdout).into_owned();
    let said = if out.is_empty() {
        String::from_utf8_lossy(&r.stderr).into_owned()
    } else {
        out
    };
    Ok((r.status.success(), py::strip(&said).to_string()))
}

/// Be told when ON stops, or once UNTIL holds by its progress (sturnus judges and wakes me).
pub fn watch(me: &str, on: &str, until: Option<&str>, about: Option<&str>) -> std::io::Result<Obj> {
    let id = uid(10);
    let w = json!({"id": id, "by": me, "on": on, "until": until, "about": about, "at": now()});
    put(&path(&["watches", &format!("{id}.json")])?, &w, None)?;
    Ok(w.as_object().cloned().unwrap_or_default())
}

/// `watch`, of a session the deck started at ME's word: kept by the session of the record BY_KEPT and on the one of
/// ON_KEPT (the deck's own ids of the two: whom it tells, and of whom, whatever they are called by then). (After the
/// third review of brief 68: it had their names alone, and a name goes to another session once it is free.)
pub fn watch_started(
    me: &str,
    by_kept: &str,
    on: &str,
    on_kept: &str,
    about: &str,
) -> std::io::Result<Obj> {
    let id = uid(10);
    let w = json!({"id": id, "by": me, "by_kept": by_kept, "on": on, "on_kept": on_kept, "until": null,
                   "about": about, "at": now()});
    put(&path(&["watches", &format!("{id}.json")])?, &w, None)?;
    Ok(w.as_object().cloned().unwrap_or_default())
}

/// A question to TO; I am told when it next stops, unless it answers first. What I am told now. One the guards hold
/// (`guard`) is not queued, and nobody watches for its answer: what I am told is why. Exit: a guard refuses it.
pub fn ask(me: &str, to: &str, text: &str) -> anyhow::Result<String> {
    let b = rows()?;
    let e = b
        .get(to)
        .and_then(Value::as_object)
        .filter(|e| !e.is_empty())
        .cloned();
    let sent = send_guarded(
        me,
        to,
        text,
        Some("question"),
        false,
        now(),
        &guard::limits(),
    )?;
    match &sent.said {
        Some(s) if !s.written() => return Err(crate::exit(format!("amail: {}", s.text(now())))),
        Some(s) => return Ok(s.text(now())),
        None => {}
    }
    let sent = sent.names;
    if !sent.is_empty() && deck().is_some() {
        watch(me, to, None, Some(py::head(text, 200)))?; // (told when it stops, unless it answers first)
    }
    if sent.is_empty() {
        return Ok("nothing sent".into());
    }
    let Some(e) = e else {
        return Ok(format!(
            "mailed {to} (not on the board yet: it reads mail when its hooks first run)"
        ));
    };
    let st = e.str_or("state", "None");
    let working = e.s("state") == Some("working");
    if e.s("kind") == Some("codex") && !working {
        let mails = take(to, false, false, None, Held::Leave)?;
        let (ok, msg) = wake_codex(&e, &mail_text(to, &mails))?;
        if ok {
            return Ok(format!(
                "{to} was {st}: queued in its Codex session (it answers by amail when that session runs; `amail wait` here)"
            ));
        }
        return Ok(format!(
            "mailed {to}; waking it failed ({}), so it reads the mail when it next works",
            py::head(&msg, 200)
        ));
    }
    if deck().is_some() {
        return Ok(format!(
            "mailed {to} ({st}); sturnus wakes it when idle, and tells you when it stops (unless it answers first)"
        ));
    }
    if e.s("kind") == Some("claude") && !working {
        return Ok(format!(
            "mailed {to} ({st}); a Claude session reads amail when it next works - from a Claude session, SendMessage wakes it"
        ));
    }
    Ok(format!(
        "mailed {to} ({st}): it sees the mail at its next step"
    ))
}
