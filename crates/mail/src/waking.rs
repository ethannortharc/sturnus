//! Waking: a question to a session (an idle Codex one queued into its thread, an idle Cursor one answered from a copy of
//! its chat), and being told when another session stops or gets somewhere (a watch sturnus keeps).

use crate::{
    Fields, Held, Obj, deck, git, guard, mail_text, now, path, put, py, pyjson, rows, send_guarded,
    take, uid,
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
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

/// The folder of a Cursor chat, in whichever of Cursor's workspaces it is.
pub fn cursor_chat_dir(chat: &str) -> Option<PathBuf> {
    let root = crate::cursor_chats();
    for ws in crate::listdir(&root).ok()? {
        let d = root.join(ws).join(chat);
        if d.is_dir() {
            return Some(d);
        }
    }
    None
}

fn copy_tree(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)? {
        let e = e?;
        let to = dst.join(e.file_name());
        if e.path().is_dir() {
            copy_tree(&e.path(), &to)?;
        } else {
            std::fs::copy(e.path(), to)?;
        }
    }
    Ok(())
}

/// Ask a copy of a Cursor session's chat, read-only: the session's own chat is never written (a second writer on an
/// open chat loses turns). ponytail: relies on Cursor's chat store layout (meta key '0' holds the agentId, hex JSON);
/// when that changes this answers None and the mail still waits in its inbox.
pub fn ask_cursor_copy(e: &Obj, question: &str) -> Option<String> {
    let src = cursor_chat_dir(&e.str_or("session", ""))?;
    let new = crate::uuid4();
    let dst = src.parent()?.join(&new);
    let r = (|| -> anyhow::Result<Option<String>> {
        copy_tree(&src, &dst)?;
        let c = rusqlite::Connection::open(dst.join("store.db"))?;
        let hex: String = c.query_row("select value from meta where key='0'", [], |r| r.get(0))?;
        let bytes = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(hex.get(i..i + 2).unwrap_or("x"), 16))
            .collect::<Result<Vec<u8>, _>>()?;
        let mut m: Value = serde_json::from_slice(&bytes)?;
        let Some(o) = m.as_object_mut() else {
            anyhow::bail!("not a dict")
        };
        o.insert("agentId".into(), json!(new));
        let back: String = pyjson::dumps(&m, pyjson::COMPACT_ASCII)
            .bytes()
            .map(|b| format!("{b:02x}"))
            .collect();
        c.execute("update meta set value=? where key='0'", [back])?;
        drop(c);
        let mut cmd = std::process::Command::new("cursor-agent");
        cmd.args([
            "--resume",
            &new,
            "-p",
            "--trust",
            "--mode",
            "ask",
            "--output-format",
            "text",
        ]);
        cmd.arg(format!("(A side question from amail, answered from your chat so far; do not run anything.) {question}"));
        cmd.env("AMAIL_SKIP", "1");
        if let Some(cwd) = e.get("cwd").filter(|v| py::truthy(v)) {
            cmd.current_dir(py::py_str(cwd));
        }
        let r = git::run(cmd, None, Duration::from_secs(240))?;
        let out = py::strip(&String::from_utf8_lossy(&r.stdout)).to_string();
        Ok((!out.is_empty()).then_some(out))
    })();
    let _ = std::fs::remove_dir_all(&dst);
    r.ok().flatten()
}

/// Be told when ON stops, or once UNTIL holds by its progress (sturnus judges and wakes me).
pub fn watch(me: &str, on: &str, until: Option<&str>, about: Option<&str>) -> std::io::Result<Obj> {
    let id = uid(10);
    let w = json!({"id": id, "by": me, "on": on, "until": until, "about": about, "at": now()});
    put(&path(&["watches", &format!("{id}.json")])?, &w, None)?;
    Ok(w.as_object().cloned().unwrap_or_default())
}

/// A question to TO; I am told when it next stops, unless it answers first. What I am told now. One the guards hold
/// (`guard`) is not queued or asked of a copy, and nobody watches for its answer: what I am told is why. Exit: a
/// guard refuses it.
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
    if e.s("kind") == Some("cursor") && !working {
        if let Some(a) = ask_cursor_copy(&e, text) {
            return Ok(format!(
                "{to} is {st}; answered from a copy of its chat (the mail also waits for it):\n{a}"
            ));
        }
        return Ok(format!(
            "mailed {to} ({st}); it reads the mail when it next works"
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
