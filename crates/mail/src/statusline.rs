//! Claude Code's status line command, in front of the person's own. Claude Code hands its account's limits (how
//! much of the 5-hour and the 7-day window is used, and when each starts anew) to its status line and writes them
//! nowhere: they are noted here, in limits/claude-<which sign-in>.json, for sturnus to show. Then this process becomes
//! the command it was put in front of, with the same input, so the status line is what it was, to the byte and the
//! exit code. It runs at every redraw: nothing else of amail is done for it, and whatever goes wrong with the
//! noting, the status line still runs.

use crate::{py, pyjson};
use serde_json::{Map, Value, json};
use sha1::{Digest, Sha1};
use std::path::{Path, PathBuf};

type Obj = Map<String, Value>;

fn read_obj(f: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(f).ok()?).ok()
}

fn write(f: &Path, v: &Value) -> std::io::Result<()> {
    if let Some(d) = f.parent() {
        crate::makedirs(d, 0o777)?;
    }
    let tmp = PathBuf::from(format!("{}.{}.tmp", f.display(), std::process::id()));
    std::fs::write(&tmp, pyjson::dumps(v, pyjson::ASCII))?;
    std::fs::rename(&tmp, f)
}

/// `float(x)` of what Claude Code wrote.
fn float(v: &Value) -> anyhow::Result<f64> {
    match v {
        Value::String(s) => {
            py::float_of(s).ok_or_else(|| anyhow::anyhow!("could not convert string to float"))
        }
        v => py::num(v)
            .ok_or_else(|| anyhow::anyhow!("float() argument must be a string or a number")),
    }
}

/// `x or 0` as a number.
fn or0(v: Option<&Value>) -> anyhow::Result<f64> {
    match v {
        Some(x) if py::truthy(x) => py::num(x).ok_or_else(|| anyhow::anyhow!("not a number")),
        _ => Ok(0.0),
    }
}

/// A session id as Claude Code gives one (letters, digits, `-` and `_`, of a sane length): a name fit for a file.
fn session_id(d: &Obj) -> Option<&str> {
    d.get("session_id").and_then(Value::as_str).filter(|s| {
        let n = sturnus_base::py_len(s);
        let bare: String = s.chars().filter(|c| *c != '-' && *c != '_').collect();
        (6..=80).contains(&n) && !bare.is_empty() && bare.chars().all(char::is_alphanumeric)
    })
}

/// What a session's own word on the limits is kept under: its id, or with none its conversation file's path (hashed).
fn said_key(d: &Obj) -> Option<String> {
    if let Some(s) = session_id(d) {
        return Some(s.to_string());
    }
    match d.get("transcript_path") {
        Some(Value::String(t)) if !t.is_empty() => Some(format!(
            "t{}",
            &Sha1::digest(t.as_bytes())
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()[..16]
        )),
        _ => None,
    }
}

/// The sessions' own words that are older than any window lasts are removed, once a day at most (a file `.swept`
/// in the folder says when). Whatever fails here is let go: the next day tries again.
fn sweep_said(dir: &Path, now: f64) {
    let age = |f: &Path| {
        std::fs::metadata(f)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|t| now - t.as_secs_f64())
    };
    let mark = dir.join(".swept");
    if age(&mark).is_some_and(|a| a < 86400.0) {
        return;
    }
    let _ = std::fs::write(&mark, b"");
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let (f, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
        if name.starts_with("claude-")
            && name.ends_with(".json")
            && age(&f).is_some_and(|a| a > 8.0 * 86400.0)
        {
            let _ = std::fs::remove_file(&f);
        }
    }
}

/// The limits and the cost noted, from what Claude Code handed over (D).
fn note(d: &Value) -> anyhow::Result<()> {
    let Value::Object(d) = d else {
        anyhow::bail!("'{}' object has no attribute 'get'", crate::type_name(d))
    };
    let mut got: Vec<(String, f64, f64)> = Vec::new();
    if let Some(Value::Object(rl)) = d.get("rate_limits") {
        for (k, w) in rl {
            let Value::Object(w) = w else { continue };
            if (k == "five_hour" || k == "seven_day")
                && w.get("used_percentage").and_then(py::num).is_some()
            {
                let used = float(&w["used_percentage"])?;
                let resets = match w.get("resets_at") {
                    Some(x) if py::truthy(x) => float(x)?,
                    _ => 0.0,
                };
                got.push((k.clone(), used, resets));
            }
        }
    }
    let conf = std::env::var("CLAUDE_CONFIG_DIR").unwrap_or_default();
    let now = crate::now();
    // (the mailbox as every other command has it: the usual place is not used where it is another user's, and
    // before a note is put into it, it is the person's alone)
    let home = crate::home();
    if !got.is_empty() {
        crate::own_home(&home, home == crate::usual_home())?;
    }
    if !got.is_empty() {
        let who = if conf.is_empty() {
            "default".to_string()
        } else {
            Sha1::digest(conf.as_bytes())
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()[..10]
                .to_string()
        };
        let f = home.join("limits").join(format!("claude-{who}.json"));
        let old = read_obj(&f).unwrap_or(json!({}));
        let Value::Object(old) = old else {
            anyhow::bail!("'{}' object has no attribute 'get'", crate::type_name(&old))
        };
        // (a window this session has not heard of yet stays, until it starts anew)
        let mut win = Obj::new();
        match old.get("windows") {
            Some(Value::Object(ws)) => {
                for (k, w) in ws {
                    if let Value::Object(wo) = w
                        && or0(wo.get("resets_at"))? > now
                    {
                        win.insert(k.clone(), w.clone());
                    }
                }
            }
            Some(x) if py::truthy(x) => {
                anyhow::bail!("'{}' object has no attribute 'items'", crate::type_name(x))
            }
            _ => {}
        }
        // (every session writes here what its own status line was last told, and goes on saying it for as long as it
        // hears nothing new: one idle since before a window was started anew ahead of its time still says the old
        // figure. So the word taken is the newest one, and how new a word is, is when its session's own figure last
        // changed: that is noted by session, in limits/said/. A session met for the first time is dated by when its
        // conversation was last written. The newest word is the window's whether its figure is higher or lower than
        // what was noted, and whether its window ends sooner or later; a window whose time has come is an idle
        // session's memory)
        let heard = match d.get("transcript_path") {
            Some(Value::String(t)) => std::fs::metadata(t)
                .map(|m| {
                    use std::os::unix::fs::MetadataExt;
                    m.mtime() as f64 + m.mtime_nsec() as f64 * 1e-9
                })
                .unwrap_or(0.0),
            _ => 0.0,
        };
        let said_f = said_key(d).map(|k| {
            home.join("limits")
                .join("said")
                .join(format!("claude-{k}.json"))
        });
        let said_old = match said_f.as_deref().and_then(read_obj) {
            Some(Value::Object(mut o)) => match o.remove("windows") {
                Some(Value::Object(w)) => w,
                _ => Obj::new(),
            },
            _ => Obj::new(),
        };
        let mut said = Obj::new();
        for (k, used, resets) in got {
            if resets != 0.0 && resets <= now {
                continue;
            }
            let since = match said_old.get(&k).and_then(Value::as_object) {
                Some(p)
                    if p.get("used_percentage").and_then(py::num) == Some(used)
                        && (p.get("resets_at").and_then(py::num).unwrap_or(0.0) - resets).abs()
                            <= 120.0 =>
                {
                    p.get("since").and_then(py::num).unwrap_or(0.0).min(now)
                }
                Some(_) => now,
                None => heard.min(now),
            };
            said.insert(
                k.clone(),
                json!({"used_percentage": used, "resets_at": resets, "since": since}),
            );
            let was = match win
                .get(&k)
                .and_then(Value::as_object)
                .filter(|o| !o.is_empty())
            {
                Some(o) => {
                    let h = match o.get("heard") {
                        Some(x) if py::truthy(x) => float(x)?,
                        _ => 0.0,
                    };
                    // (a time yet to come is no time a word was said at)
                    Some(if h > now + 60.0 { 0.0 } else { h })
                }
                None => None,
            };
            if was.is_some_and(|w| since < w) {
                continue;
            }
            win.insert(
                k,
                json!({"used_percentage": used, "resets_at": resets, "heard": since}),
            );
        }
        if let Some(sf) = &said_f
            && !said.is_empty()
            && said != said_old
        {
            write(sf, &json!({"at": now, "windows": said}))?;
            sweep_said(sf.parent().unwrap_or(Path::new(".")), now);
        }
        let changed = !py::eq(
            &Value::Object(win.clone()),
            old.get("windows").unwrap_or(&Value::Null),
        );
        if changed
            || now - or0(old.get("at"))? >= 20.0
            || !py::eq_opt(d.get("version"), old.get("version"))
        {
            let version = d
                .get("version")
                .filter(|v| v.is_string())
                .cloned()
                .unwrap_or(json!(""));
            write(
                &f,
                &json!({"at": now, "config": conf, "version": version, "windows": win}),
            )?;
        }
    }
    // (what this session has cost so far, as Claude Code itself counts it at list price: an estimate, and for a
    // subscription what the same work would cost by the API. Noted by session and by day, so that what a sign-in
    // spends in a day can be told: costs/claude-<session>.json. Written only when the figure has moved by a cent;
    // a figure that went down began anew (/clear, a conversation gone on with), and all of it is new. A session
    // heard of for the first time may have run for weeks: what it has cost up to now is where the counting starts,
    // and none of it is today's)
    let cost = d
        .get("cost")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let total = cost.get("total_cost_usd").and_then(py::plain_num);
    let sid = session_id(d);
    if let (Some(sid), Some(total)) = (sid, total.filter(|t| (0.0..1e6).contains(t))) {
        let total_v = cost["total_cost_usd"].clone();
        let f = home.join("costs").join(format!("claude-{sid}.json"));
        let old = match read_obj(&f) {
            Some(Value::Object(o)) => o,
            _ => Obj::new(),
        };
        let was = old.get("total").and_then(py::plain_num);
        if was.is_none_or(|w| (total - w).abs() >= 0.01) {
            let day = crate::strftime("%Y-%m-%d", now);
            let mut days: Vec<(String, f64)> = old
                .get("days")
                .and_then(Value::as_object)
                .map(|ds| {
                    ds.iter()
                        .filter_map(|(k, v)| py::plain_num(v).map(|v| (k.clone(), v)))
                        .collect()
                })
                .unwrap_or_default();
            let add = match was {
                None => 0.0,
                Some(w) if total >= w => total - w,
                Some(_) => total,
            };
            let had = days
                .iter()
                .find(|(k, _)| *k == day)
                .map(|x| x.1)
                .unwrap_or(0.0);
            let v = py::round(had + add, 4);
            match days.iter_mut().find(|(k, _)| *k == day) {
                Some(x) => x.1 = v,
                None => days.push((day, v)),
            }
            days.sort_by(|a, b| a.0.cmp(&b.0));
            let keep: Obj = days[days.len().saturating_sub(40)..]
                .iter()
                .map(|(k, v)| (k.clone(), json!(v)))
                .collect();
            let total_f = py::num(&total_v).unwrap_or(total);
            write(
                &f,
                &json!({"at": now, "config": conf, "total": total_f, "days": keep}),
            )?;
        }
    }
    Ok(())
}

/// The status line of its own, with no command to run: the model, and how much of each window is used.
fn own_line(d: &Value) -> Option<String> {
    let Value::Object(d) = d else { return None };
    let m = crate::obj_or_empty(d.get("model")).ok()?;
    let lim = crate::obj_or_empty(d.get("rate_limits")).ok()?;
    let name = m
        .get("display_name")
        .filter(|v| py::truthy(v))
        .or(m.get("id").filter(|v| py::truthy(v)))
        .map(py::py_str)
        .unwrap_or_default();
    let mut parts = vec![name];
    for (k, n) in [("five_hour", "5h"), ("seven_day", "7d")] {
        if let Some(Value::Object(w)) = lim.get(k)
            && let Some(u) = w.get("used_percentage").and_then(py::num)
        {
            parts.push(format!("{n} {}%", u.round_ties_even() as i64));
        }
    }
    Some(
        parts
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" · "),
    )
}

/// `amail statusline [COMMAND]`, with what Claude Code wrote on stdin: the exit code (when COMMAND runs, this process
/// becomes it and does not come back).
pub fn statusline(argv: &[String]) -> i32 {
    use std::io::Read;
    let mut raw = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut raw);
    let d = if raw.is_empty() {
        Some(json!({}))
    } else {
        serde_json::from_slice::<Value>(&raw).ok()
    };
    if let Some(d) = &d {
        let _ = note(d);
    }
    let d = d.unwrap_or(json!({}));
    let cmd = argv.first().cloned().unwrap_or_default();
    if py::strip(&cmd).is_empty() {
        // (a status line of its own: the model, and how much of each window is used)
        if let Some(line) = own_line(&d) {
            println!("{line}");
        }
        return 0;
    }
    run(&cmd, &raw)
}

fn run(cmd: &str, raw: &[u8]) -> i32 {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    if raw.len() < 60000 {
        // (what a pipe holds with nobody reading yet: becoming the command keeps Claude Code's cancelling, and its exit
        // code, the command's own)
        let mut fds = [0; 2];
        // SAFETY: pipe fills the two descriptors; the write end is closed once written, the read end becomes stdin.
        unsafe {
            if libc::pipe(fds.as_mut_ptr()) == 0 {
                let mut off = 0;
                while off < raw.len() {
                    let n = libc::write(
                        fds[1],
                        raw[off..].as_ptr() as *const libc::c_void,
                        raw.len() - off,
                    );
                    if n <= 0 {
                        break;
                    }
                    off += n as usize;
                }
                libc::close(fds[1]);
                libc::dup2(fds[0], 0);
                libc::close(fds[0]);
                let e = Command::new("/bin/sh").arg0("sh").args(["-c", cmd]).exec();
                eprintln!("amail: {e}");
                return 1;
            }
        }
    }
    let child = Command::new("/bin/sh")
        .args(["-c", cmd])
        .stdin(Stdio::piped())
        .spawn();
    let Ok(mut child) = child else { return 1 };
    if let Some(mut w) = child.stdin.take() {
        use std::io::Write;
        let raw = raw.to_vec();
        std::thread::spawn(move || {
            let _ = w.write_all(&raw);
        });
    }
    match child.wait() {
        Ok(s) => s.code().unwrap_or_else(|| {
            use std::os::unix::process::ExitStatusExt;
            -(s.signal().unwrap_or(0))
        }),
        Err(_) => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_own_line_is_the_model_and_the_windows() {
        let d = json!({"model": {"display_name": "Fable 5.2"}, "rate_limits": {"five_hour": {"used_percentage": 23.5}, "seven_day": {"used_percentage": 41.2}}});
        assert_eq!(own_line(&d).unwrap(), "Fable 5.2 · 5h 24% · 7d 41%");
        assert_eq!(own_line(&json!({"model": {"id": "x"}, "rate_limits": {"five_hour": {"used_percentage": 24.5}}})).unwrap(), "x · 5h 24%");
        assert_eq!(own_line(&json!({})).unwrap(), "");
        assert!(own_line(&json!([1])).is_none() && own_line(&json!({"model": "x"})).is_none());
    }
}
