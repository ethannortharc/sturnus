//! Installing: amail's hooks into (out of) Claude Code and Codex; Claude Code's status line run through
//! `amail statusline`; the pre-push hook of the push lock. Cursor is no agent of Sturnus's any more: what an earlier
//! version put into its hooks is taken out, by an install as by an uninstall.
//!
//! The commands written name the stable path (~/.local/bin/amail) and nothing in front of it: this program is run as
//! it is, where the Python's commands put its interpreter first. A command the Python wrote is written again in this
//! program's way when it installs (`without_python`): on a machine that came from the Python version, a new session
//! then starts the program itself, not an interpreter that starts it.
//!
//! The status line the person had is run through amail's as `exec AMAIL statusline CMD`: four words, as the Python's
//! `PYTHON AMAIL statusline CMD` is, so that either program takes back what the other put there (the Python's
//! `statusline_back` knows its own by the count of words and the places of two of them); and the shell that runs the
//! line becomes amail, with no process left waiting above it.

use crate::{Fields, Obj, exit, get, git, path_str, put, py, pyjson, stable};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn user(rest: &str) -> PathBuf {
    sturnus_base::paths::user(rest)
}

/// The command a hook of KIND runs.
pub fn cmd(kind: &str) -> String {
    format!("{} hook {kind}", path_str(&stable()))
}

/// `shutil.copy2`: the file and its times.
fn copy2(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::copy(from, to)?;
    let m = std::fs::metadata(from)?;
    let f = std::fs::File::options().write(true).open(to)?;
    f.set_times(
        std::fs::FileTimes::new()
            .set_accessed(m.accessed()?)
            .set_modified(m.modified()?),
    )
}

fn backup(f: &Path) -> std::io::Result<()> {
    let bak = PathBuf::from(format!("{}.amail-bak", f.display()));
    if !bak.exists() && f.exists() {
        copy2(f, &bak)?;
    }
    Ok(())
}

/// `d.setdefault(k, default)`, as a mutable value.
fn setdefault<'a>(d: &'a mut Obj, k: &str, default: Value) -> &'a mut Value {
    d.entry(k).or_insert(default)
}

fn command_of(h: &Value) -> String {
    h.get("command").map(py::py_str).unwrap_or_default()
}

/// A command the Python amail wrote, as this program writes it: `PYTHON ME rest` without its first word, where ME is
/// the stable path and PYTHON a word whose name begins with `python` (`/usr/bin/python3`, `python3.12`). None for
/// any other command: the person's own, this program's, one that names another amail.
pub fn without_python(command: &str, me: &str) -> Option<String> {
    let (first, rest) = command.split_once(' ')?;
    let name = first.rsplit('/').next().unwrap_or(first);
    let tail = rest.strip_prefix(me)?;
    (name.starts_with("python") && !me.is_empty() && (tail.is_empty() || tail.starts_with(' ')))
        .then(|| format!("{me}{tail}"))
}

/// The status line the Python wrote, as this program writes it: `exec` in front where it runs the person's own
/// through amail's (see the top of this file); amail's alone is the path and the word.
pub fn statusline_ours(command: &str, me: &str) -> Option<String> {
    let ours = without_python(command, me)?;
    let through = ours[me.len()..].starts_with(" statusline ");
    Some(if through {
        format!("exec {ours}")
    } else {
        ours
    })
}

/// The command of a hook, written again where the Python wrote it.
fn rewritten(h: &mut Value) {
    if let Some(c) = h.get("command").and_then(Value::as_str)
        && let Some(ours) = without_python(c, &path_str(&stable()))
    {
        h["command"] = json!(ours);
    }
}

/// The hooks of every group in GROUPS (`[{hooks: [{command}]}]`, as Claude Code and Codex keep them), each written
/// again where the Python wrote it.
fn rewritten_in(groups: &mut [Value]) {
    for g in groups {
        if let Some(hs) = g.get_mut("hooks").and_then(Value::as_array_mut) {
            hs.iter_mut().for_each(rewritten);
        }
    }
}

/// Hooks into (out of) the tools on this machine; what was done, a line each.
pub fn install() -> anyhow::Result<String> {
    let mut done = Vec::new();
    // (a tool not on this machine gets no hooks)
    let has = |d: &str| user(d).is_dir();
    for f in [".claude/settings.json", ".codex/hooks.json"] {
        let f = user(f);
        if f.exists() && get(&f).is_none() {
            // (never write over a file we cannot read)
            return Err(exit(format!(
                "amail: {} is not valid JSON; fix it first, nothing was changed",
                f.display()
            )));
        }
    }
    let f = user(".claude/settings.json");
    let s = if has(".claude") {
        Some(if f.exists() { get(&f) } else { Some(json!({})) })
    } else {
        None
    };
    match s.flatten().filter(|v| !v.is_null()) {
        None => done.push("Claude Code: not here".to_string()),
        Some(s) => {
            let mut s = crate::obj_or_empty(Some(&s))?;
            install_claude(&f, &mut s)?;
            let sl = statusline_of(&s);
            done.push(format!(
                "Claude Code: ~/.claude/settings.json{}",
                if sl == "on" {
                    " (its status line also notes the account's limits)"
                } else {
                    " (no status line set, so its 5-hour and 7-day limits are not read: set statusLine, or use `amail statusline` as one)"
                }
            ));
        }
    }
    if has(".codex") {
        install_codex()?;
        done.push(format!("Codex: ~/.codex/hooks.json ({})", trust_codex()));
    } else {
        done.push("Codex: not here".into());
    }
    // (said only when there was something of amail's there; what goes wrong with it holds up no install)
    match cursor_out() {
        Ok(false) => {}
        Ok(true) => done.push(
            "Cursor: no longer supported; amail's hooks taken out of ~/.cursor/hooks.json".into(),
        ),
        Err(e) => done.push(format!(
            "Cursor: no longer supported; amail's hooks could not be taken out of ~/.cursor/hooks.json ({e})"
        )),
    }
    Ok(done.join("\n"))
}

/// Whether a hook's command is one amail put there.
fn mine(c: &str) -> bool {
    c.contains("amail") && c.contains(" hook ")
}

/// Whether a hook's command is the one amail put into Cursor's: `…/amail hook cursor`, with a Python before it or not.
/// (By all of it: a command of the person's own that names amail, and a hook, or that has this one's words behind its
/// own, is theirs.)
fn ran_for_cursor(c: &str) -> bool {
    let c = c.trim();
    let python = |w: &str| {
        w.rsplit('/')
            .next()
            .is_some_and(|w| w.starts_with("python"))
    };
    let words: Vec<&str> = c.split_whitespace().collect();
    let run = match words[..] {
        [run, "hook", "cursor"] => run,
        [py, run, "hook", "cursor"] if python(py) => run,
        // (a home folder with a space in its name)
        _ => return c == cmd("cursor"),
    };
    run == "amail" || run.ends_with("/amail")
}

/// The hooks an earlier version put into Cursor's `hooks.json` taken out: whether there were any. The rest of the file
/// is left as it is, and nothing is written, no copy of it either, where there was nothing of amail's.
fn cursor_out() -> anyhow::Result<bool> {
    let f = user(".cursor/hooks.json");
    let Some(Value::Object(mut s)) = get(&f) else {
        return Ok(false);
    };
    let Some(hooks) = s.get_mut("hooks").and_then(Value::as_object_mut) else {
        return Ok(false);
    };
    let mut took = false;
    let evs: Vec<String> = hooks.keys().cloned().collect();
    for ev in evs {
        let Some(groups) = hooks.get_mut(&ev).and_then(Value::as_array_mut) else {
            continue;
        };
        let before = groups.len();
        groups.retain(|g| !ran_for_cursor(&command_of(g)));
        if groups.len() == before {
            continue;
        }
        took = true;
        if groups.is_empty() {
            hooks.shift_remove(&ev);
        }
    }
    if took {
        // (a link to a file kept elsewhere stays one: that file is written)
        put(
            &std::fs::canonicalize(&f).unwrap_or(f),
            &Value::Object(s),
            Some(2),
        )?;
    }
    Ok(took)
}

/// Claude Code's hooks and status line into its settings F (read as S), for the Claude Code here
/// (`stops::claude_version_here`).
pub fn install_claude(f: &Path, s: &mut Obj) -> anyhow::Result<()> {
    install_claude_for(f, s, crate::stops::claude_version_here().as_deref())
}

/// `install_claude` for a Claude Code of VERSION (None: not known), asking nothing of the machine for it.
pub fn install_claude_for(f: &Path, s: &mut Obj, version: Option<&str>) -> anyhow::Result<()> {
    backup(f)?;
    let hooks = setdefault(s, "hooks", json!({}));
    let Some(hooks) = hooks.as_object_mut() else {
        anyhow::bail!("hooks is not a dict")
    };
    // (a turn ended on an API error runs StopFailure in the place of Stop: given only to a Claude Code known to have
    // it, `stops::knows_stop_failure`. It takes no matcher of `*`; with none it runs for every error.
    // Notification has no matcher either: Claude Code's notices of its own going on after a usage limit reach it)
    let failure = crate::stops::knows_stop_failure(version).then_some(("StopFailure", None));
    // (and taken out, where it stands, for a Claude Code known to be older than the first that has it: such a one
    // ignores the whole settings file. A version not known leaves what is there)
    if version
        .is_some_and(|v| crate::stops::at_least(v, crate::stops::STOP_FAILURE_FROM) == Some(false))
    {
        stop_failure_of_ours_out(hooks);
    }
    for (ev, matcher) in [
        ("SessionStart", None),
        ("UserPromptSubmit", None),
        ("PreToolUse", Some("*")),
        ("PostToolUse", Some("*")),
        ("PermissionRequest", Some("*")),
        ("Notification", None),
        ("Stop", None),
        ("SessionEnd", None),
    ]
    .into_iter()
    .chain(failure)
    {
        let Some(groups) = setdefault(hooks, ev, json!([])).as_array_mut() else {
            anyhow::bail!("{ev} is not a list")
        };
        rewritten_in(groups);
        let ours = groups.iter().any(|g| {
            g.get("hooks").and_then(Value::as_array).is_some_and(|hs| {
                hs.iter().any(|h| {
                    command_of(h).contains("hook claude") && command_of(h).contains("amail")
                })
            })
        });
        if !ours {
            let mut g =
                json!({"hooks": [{"type": "command", "command": cmd("claude"), "timeout": 10}]});
            if let Some(m) = matcher {
                g["matcher"] = json!(m);
            }
            groups.push(g);
        }
    }
    if statusline_of(s) == "on"
        && let Some(sl) = s.get_mut("statusLine")
        && let Some(c) = sl.get("command").and_then(Value::as_str)
        && let Some(ours) = statusline_ours(c, &path_str(&stable()))
    {
        sl["command"] = json!(ours);
    }
    // (the limits of the account are given to the status line only: the person's own runs through amail's, and shows what it showed)
    if statusline_of(s) == "off"
        && let Some(sl) = s.get_mut("statusLine").and_then(Value::as_object_mut)
    {
        let mine = sl.str_or("command", "");
        sl.insert(
            "command".into(),
            json!(format!(
                "exec {} statusline {}",
                path_str(&stable()),
                py::quote(&mine)
            )),
        );
    }
    put(f, &Value::Object(s.clone()), Some(2))?;
    Ok(())
}

/// Claude Code's `StopFailure` hook of amail's taken out of its settings F again, where the Claude Code here is of
/// VERSION and that is older than the first that has the event (`stops::STOP_FAILURE_FROM`): such a one ignores the
/// whole settings file for an event name it does not know, every hook and the status line with it. Whether it was
/// there and was taken out (the file backed up first, as an install does). A later install for a newer one puts it
/// back. A file that is not there, or cannot be read, is left as it is.
pub fn stop_failure_out(f: &Path, version: &str) -> anyhow::Result<bool> {
    if crate::stops::at_least(version, crate::stops::STOP_FAILURE_FROM) != Some(false) {
        return Ok(false);
    }
    let Some(Value::Object(mut s)) = get(f) else {
        return Ok(false);
    };
    let Some(hooks) = s.get_mut("hooks").and_then(Value::as_object_mut) else {
        return Ok(false);
    };
    if !stop_failure_of_ours_out(hooks) {
        return Ok(false);
    }
    backup(f)?;
    put(f, &Value::Object(s), Some(2))?;
    Ok(true)
}

/// amail's groups taken out of the hooks' `StopFailure` (the event gone with them where nothing else is left in it):
/// whether there were any.
fn stop_failure_of_ours_out(hooks: &mut Obj) -> bool {
    let Some(groups) = hooks.get_mut("StopFailure").and_then(Value::as_array_mut) else {
        return false;
    };
    let ours = |g: &Value| {
        g.get("hooks").and_then(Value::as_array).is_some_and(|hs| {
            hs.iter()
                .any(|h| command_of(h).contains("hook claude") && command_of(h).contains("amail"))
        })
    };
    let before = groups.len();
    groups.retain(|g| !ours(g));
    if groups.len() == before {
        return false;
    }
    if groups.is_empty() {
        hooks.shift_remove("StopFailure");
    }
    true
}

/// How Claude Code's status line stands, by its settings: 'on' (run through amail's, or amail's alone), 'off' (the
/// person's own, as they set it), 'none' (no status line command).
pub fn statusline_of(s: &Obj) -> &'static str {
    let c = s
        .get("statusLine")
        .and_then(Value::as_object)
        .filter(|sl| sl.get("type").is_none_or(|t| t.as_str() == Some("command")))
        .and_then(|sl| sl.s("command"));
    match c {
        Some(c) if !py::strip(c).is_empty() => {
            if c.contains("amail") && c.contains(" statusline") {
                "on"
            } else {
                "off"
            }
        }
        _ => "none",
    }
}

/// The status line command as the person had it, in front of which amail's was put: taken back out. Whether it was.
/// (Put in front by this program: `exec AMAIL statusline CMD`; by the Python one: `PYTHON AMAIL statusline CMD`; by
/// hand, or by this program before it was released: `AMAIL statusline CMD`.)
pub fn statusline_back(s: &mut Obj) -> bool {
    if statusline_of(s) != "on" {
        return false;
    }
    let Some(sl) = s.get_mut("statusLine").and_then(Value::as_object_mut) else {
        return false;
    };
    let Ok(parts) = py::shlex_split(&sl.str_or("command", "")) else {
        return false;
    };
    let mine = match parts.len() {
        4 if parts[2] == "statusline" && parts[1].ends_with("amail") => &parts[3],
        3 if parts[1] == "statusline" && parts[0].ends_with("amail") => &parts[2],
        _ => return false, // (amail's alone, as the person set it: theirs to keep)
    };
    sl.insert("command".into(), json!(mine));
    true
}

pub fn install_codex() -> anyhow::Result<()> {
    let f = user(".codex/hooks.json");
    let mut s = crate::obj_or_empty(get(&f).as_ref())?;
    backup(&f)?;
    let Some(hooks) = setdefault(&mut s, "hooks", json!({})).as_object_mut() else {
        anyhow::bail!("hooks is not a dict")
    };
    for ev in [
        "SessionStart",
        "UserPromptSubmit",
        "PreToolUse",
        "PostToolUse",
        "PermissionRequest",
        "Stop",
        "SessionEnd",
    ] {
        let Some(groups) = setdefault(hooks, ev, json!([])).as_array_mut() else {
            anyhow::bail!("{ev} is not a list")
        };
        rewritten_in(groups);
        let ours = groups.iter().any(|g| {
            g.get("hooks").and_then(Value::as_array).is_some_and(|hs| {
                hs.iter().any(|h| {
                    command_of(h).contains("hook codex") && command_of(h).contains("amail")
                })
            })
        });
        if !ours {
            groups.push(
                json!({"hooks": [{"type": "command", "command": cmd("codex"), "timeout": 10}]}),
            );
        }
    }
    put(&f, &Value::Object(s), Some(2))?;
    Ok(())
}

/// A talk with `codex app-server`: the lines sent, then each line it answers handed to ON until ON says what to say
/// (Some) or nothing more comes.
fn app_server(
    on: &mut dyn FnMut(&Obj, &mut dyn std::io::Write) -> Option<String>,
) -> anyhow::Result<Option<String>> {
    use std::io::{BufRead, Write};
    use std::process::{Command, Stdio};
    let home = sturnus_base::paths::home().to_string_lossy().into_owned();
    let reqs = [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"clientInfo": {"name": "amail", "version": "1"}}}),
        json!({"jsonrpc": "2.0", "method": "initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "hooks/list", "params": {"cwds": [home]}}),
    ];
    let mut p = Command::new("codex")
        .arg("app-server")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let r = (|| -> anyhow::Result<Option<String>> {
        let mut w = p.stdin.take().ok_or_else(|| anyhow::anyhow!("no stdin"))?;
        for r in &reqs {
            w.write_all((pyjson::dumps(r, pyjson::ASCII) + "\n").as_bytes())?;
        }
        w.flush()?;
        let out = p
            .stdout
            .take()
            .ok_or_else(|| anyhow::anyhow!("no stdout"))?;
        for line in std::io::BufReader::new(out).lines() {
            let Ok(Value::Object(m)) = serde_json::from_str::<Value>(&line?) else {
                continue;
            };
            if let Some(said) = on(&m, &mut w) {
                return Ok(Some(said));
            }
        }
        Ok(None)
    })();
    let _ = p.kill();
    let _ = p.wait();
    r
}

/// amail's own hooks of Codex's list (key → hook).
fn our_hooks(m: &Obj, want: impl Fn(&Obj) -> bool) -> Vec<(String, Obj)> {
    let mut out = Vec::new();
    let data = m
        .get("result")
        .and_then(|r| r.get("data"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for e in data {
        for h in e
            .get("hooks")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
        {
            if let Value::Object(h) = h
                && want(&h)
            {
                out.push((h.str_or("key", "None"), h));
            }
        }
    }
    out
}

/// Codex runs a new hook only once it is trusted: trust amail's own (and only those), as its Review hooks screen does.
pub fn trust_codex() -> String {
    let mut mine: Vec<(String, Obj)> = Vec::new();
    let r = app_server(&mut |m, w| {
        if m.get("id").is_some_and(|i| py::eq(i, &json!(2))) {
            mine = our_hooks(m, |h| {
                py::text_opt(h.get("command")).contains("amail")
                    && matches!(h.s("trustStatus"), Some("untrusted" | "modified"))
            });
            if mine.is_empty() {
                return Some("its hooks trusted".into());
            }
            let mut state = crate::Obj::new();
            for (k, h) in &mine {
                state.insert(
                    k.clone(),
                    json!({"trusted_hash": h.get("currentHash").cloned().unwrap_or(Value::Null)}),
                );
            }
            let req = json!({"jsonrpc": "2.0", "id": 3, "method": "config/batchWrite", "params": {
                "edits": [{"keyPath": "hooks.state", "mergeStrategy": "upsert", "value": state}]}});
            if w.write_all((pyjson::dumps(&req, pyjson::ASCII) + "\n").as_bytes())
                .and_then(|_| w.flush())
                .is_err()
            {
                return Some(
                    "trust them in a Codex window (/hooks): BrokenPipeError(32, 'Broken pipe')"
                        .into(),
                );
            }
            None
        } else if m.get("id").is_some_and(|i| py::eq(i, &json!(3))) {
            Some(if m.contains_key("result") {
                format!("trusted its {} hooks", mine.len())
            } else {
                format!(
                    "trust them in a Codex window: {}",
                    m.get("error")
                        .map(py::py_str)
                        .unwrap_or_else(|| "None".into())
                )
            })
        } else {
            None
        }
    });
    match r {
        Ok(Some(s)) => s,
        Ok(None) => "trust them in a Codex window (/hooks)".into(),
        Err(e) => match e
            .downcast_ref::<std::io::Error>()
            .and_then(std::io::Error::raw_os_error)
        {
            Some(32) => {
                "trust them in a Codex window (/hooks): BrokenPipeError(32, 'Broken pipe')".into()
            }
            _ => format!("trust them in a Codex window (/hooks): {e}"),
        },
    }
}

/// amail's Codex hooks as Codex lists them: {key: (trust status, current hash)}.
pub fn codex_hook_keys() -> Vec<(String, Value, Value)> {
    let mut keys = Vec::new();
    let _ = app_server(&mut |m, _| {
        if m.get("id").is_some_and(|i| py::eq(i, &json!(2))) {
            keys = our_hooks(m, |h| {
                let c = py::text_opt(h.get("command"));
                c.contains("amail") && c.contains("hook codex")
            })
            .into_iter()
            .map(|(k, h)| {
                (
                    k,
                    h.get("trustStatus").cloned().unwrap_or(Value::Null),
                    h.get("currentHash").cloned().unwrap_or(Value::Null),
                )
            })
            .collect();
            return Some(String::new());
        }
        None
    });
    keys
}

/// Take amail's hooks out of Claude Code and Codex (and Codex's trust of them), and those an earlier version put into
/// Cursor; nothing else is touched.
pub fn uninstall() -> anyhow::Result<String> {
    let mut done = Vec::new();
    let f = user(".claude/settings.json");
    if let Some(Value::Object(mut s)) = get(&f).filter(py::truthy)
        && (s.t("hooks") || statusline_of(&s) == "on")
    {
        if let Some(hooks) = s.get_mut("hooks").and_then(Value::as_object_mut) {
            let evs: Vec<String> = hooks.keys().cloned().collect();
            for ev in evs {
                if let Some(groups) = hooks.get_mut(&ev).and_then(Value::as_array_mut) {
                    groups.retain(|g| {
                        !g.get("hooks")
                            .and_then(Value::as_array)
                            .is_some_and(|hs| hs.iter().any(|h| mine(&command_of(h))))
                    });
                    if groups.is_empty() {
                        hooks.shift_remove(&ev);
                    }
                }
            }
        }
        let back = statusline_back(&mut s);
        put(&f, &Value::Object(s), Some(2))?;
        done.push(format!(
            "Claude Code hooks removed{}",
            if back {
                ", its status line as it was"
            } else {
                ""
            }
        ));
    }
    let f = user(".codex/hooks.json");
    if let Some(Value::Object(mut s)) = get(&f).filter(py::truthy)
        && s.t("hooks")
    {
        let keys = codex_hook_keys();
        if let Some(hooks) = s.get_mut("hooks").and_then(Value::as_object_mut) {
            let evs: Vec<String> = hooks.keys().cloned().collect();
            for ev in evs {
                if let Some(groups) = hooks.get_mut(&ev).and_then(Value::as_array_mut) {
                    groups.retain(|g| {
                        !g.get("hooks")
                            .and_then(Value::as_array)
                            .is_some_and(|hs| hs.iter().any(|h| mine(&command_of(h))))
                    });
                    if groups.is_empty() {
                        hooks.shift_remove(&ev);
                    }
                }
            }
        }
        put(&f, &Value::Object(s), Some(2))?;
        let cf = user(".codex/config.toml");
        if !keys.is_empty() && cf.exists() {
            let mut t = std::fs::read_to_string(&cf)?;
            for (k, _, _) in &keys {
                let re = regex::Regex::new(&format!(
                    r#"\n*\[hooks\.state\."{}"\]\ntrusted_hash = "[^"]*"\n"#,
                    regex::escape(k)
                ))?;
                t = re.replace_all(&t, "\n").into_owned();
            }
            std::fs::write(&cf, t)?;
        }
        done.push(format!(
            "Codex hooks removed (and {} trust entries)",
            keys.len()
        ));
    }
    if cursor_out()? {
        done.push("Cursor hooks removed".to_string());
    }
    Ok(if done.is_empty() {
        "no hooks found".into()
    } else {
        done.join("\n")
    })
}

pub fn uninstall_git(repo: &str) -> anyhow::Result<String> {
    let (_, common) = crate::repo_key(repo)?;
    let f = Path::new(&common).join("hooks").join("pre-push");
    if f.exists() && std::fs::read_to_string(&f)?.contains("amail") {
        std::fs::remove_file(&f)?;
        return Ok(format!("removed {}", f.display()));
    }
    Ok(format!("no amail pre-push in {repo}"))
}

/// The pre-push hook of the push lock (ME: the stable path of this program).
pub fn git_hook(me: &str) -> String {
    format!(
        "#!/bin/sh\n# amail: refuse a push to a branch another session holds the lock on (amail lock). Without amail: no-op.\n[ -e \"{me}\" ] || exit 0\nexec \"{me}\" prepush \"$@\"\n"
    )
}

pub fn install_git(repo: &str) -> anyhow::Result<String> {
    use std::os::unix::fs::PermissionsExt;
    let (_, common) = crate::repo_key(repo)?;
    let f = Path::new(&common).join("hooks").join("pre-push");
    if f.exists() && !std::fs::read_to_string(&f)?.contains("amail") {
        return Err(exit(format!(
            "amail: {} exists and is not amail's; not replacing it",
            f.display()
        )));
    }
    let mut c = std::process::Command::new("git");
    c.args(["-C", repo, "config", "--get", "core.hooksPath"]);
    let out = git::run(c, None, Duration::from_secs(60))?;
    let hooks_path = py::strip(&String::from_utf8_lossy(&out.stdout)).to_string();
    if !hooks_path.is_empty() {
        return Err(exit(format!(
            "amail: {repo} uses core.hooksPath={hooks_path}; add \"amail prepush\" to its pre-push yourself"
        )));
    }
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d)?;
    }
    // (a new file put in the place of the one that is there: macOS kills a script that was written over after it had been
    // run, and the push with it. A link to it stays one)
    let at = f.canonicalize().unwrap_or_else(|_| f.clone());
    let new = at.with_extension(format!("{}.new", std::process::id()));
    std::fs::write(&new, git_hook(&path_str(&stable())))?;
    std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755))?;
    std::fs::rename(&new, &at)?;
    Ok(format!("installed {}", f.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_person_s_status_line_runs_through_amail_s_and_is_put_back() {
        let mine = "/usr/bin/python3 $HOME/.claude/statusline.py --wide 'a b'";
        let st = json!({"statusLine": {"type": "command", "command": mine, "padding": 0}});
        let mut st = st.as_object().unwrap().clone();
        assert_eq!(statusline_of(&st), "off");
        assert_eq!(statusline_of(&Obj::new()), "none");
        assert_eq!(
            statusline_of(
                json!({"statusLine": {"type": "command", "command": " "}})
                    .as_object()
                    .unwrap()
            ),
            "none"
        );
        for front in ["exec /x/.local/bin/amail", "/x/.local/bin/amail"] {
            st["statusLine"]["command"] = json!(format!("{front} statusline {}", py::quote(mine)));
            assert_eq!(statusline_of(&st), "on");
            assert!(
                statusline_back(&mut st)
                    && st["statusLine"]["command"] == json!(mine)
                    && !statusline_back(&mut st)
            );
        }
        // (as the Python program put it in front)
        st["statusLine"]["command"] = json!(format!(
            "/usr/bin/python3 /x/.local/bin/amail statusline {}",
            py::quote(mine)
        ));
        assert!(statusline_back(&mut st) && st["statusLine"]["command"] == json!(mine));
        let mut own =
            json!({"statusLine": {"type": "command", "command": "/x/.local/bin/amail statusline"}})
                .as_object()
                .unwrap()
                .clone();
        assert!(statusline_of(&own) == "on" && !statusline_back(&mut own)); // (amail's alone, as the person set it: theirs to keep)
    }

    /// Fixed after 0.65: the hook was written over in place, and macOS kills a script that was changed after it had been
    /// run, so that every push after a second `install-git` ended with "died of signal 9".
    #[test]
    fn a_hook_installed_again_is_a_new_file() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
        let d = tempfile::tempdir().unwrap();
        let repo = d.path().join("repo");
        let git = |args: &[&str]| {
            let mut c = std::process::Command::new("git");
            c.arg("-C").arg(d.path()).args(args);
            assert!(c.output().unwrap().status.success(), "{args:?}");
        };
        git(&["init", "-q", "repo"]);
        git(&["-C", "repo", "config", "core.hooksPath", ""]); // (whatever this machine's own settings say)
        let (hooks, at) = (repo.join(".git/hooks"), repo.join(".git/hooks/pre-push"));
        let install = || install_git(&repo.to_string_lossy());
        install().unwrap();
        let was = std::fs::metadata(&at).unwrap();
        // (held, so that its number is not given to the next one)
        let _held = std::fs::File::open(&at).unwrap();
        install().unwrap();
        let now = std::fs::metadata(&at).unwrap();
        assert!(was.ino() != now.ino() && now.permissions().mode() & 0o777 == 0o755);
        // one kept elsewhere, with a link to it here
        let kept = d.path().join("kept");
        std::fs::rename(&at, &kept).unwrap();
        symlink(&kept, &at).unwrap();
        install().unwrap();
        assert!(at.symlink_metadata().unwrap().is_symlink());
        assert!(std::fs::read_to_string(&kept).unwrap().contains("prepush"));
        // (and nothing is left beside it)
        let beside = |d: &Path| {
            let all = std::fs::read_dir(d).unwrap().flatten();
            all.filter(|e| e.file_name().to_string_lossy().ends_with(".new"))
                .count()
        };
        assert_eq!((beside(&hooks), beside(d.path())), (0, 0));
        // the person's own is not replaced
        std::fs::remove_file(&at).unwrap();
        std::fs::write(&at, "#!/bin/sh\nmake check\n").unwrap();
        assert!(install().is_err());
        assert!(std::fs::read_to_string(&at).unwrap().contains("make check"));
    }
}
