//! Claude Code's status line command, in front of the person's own. Claude Code hands its account's limits (how
//! much of the 5-hour and the 7-day window is used, and when each starts anew) to its status line and writes them
//! nowhere: they are noted here, in limits/claude-<which sign-in>.json, for sturnus to show. Then this process becomes
//! the command it was put in front of, with the same input, and its exit code is the command's own. One thing in that
//! input is not the session's but the account's: how much of its limits is used. A session goes on saying what it was
//! told with its own last answer, days ago perhaps, so the command is given what the account's sessions heard last
//! (`fresh`); where that is what the session says itself, the input is the same to the byte. The limits are one
//! account's: what was heard while another was signed in is not given (`account`), and a session that runs by a key
//! or by another service neither tells of them nor is told. It runs at every redraw: nothing else of amail is done for
//! it, and whatever goes wrong with the noting, the status line still runs.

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

/// How much of the window W is used, and when it starts anew (0: it does not say). None where W is none that can be read
/// (a file that was damaged): it is as if it were not there, and nothing beside it is lost.
fn figures(w: &Value) -> Option<(f64, f64)> {
    let used = w.get("used_percentage").and_then(py::plain_num)?;
    let resets = match w.get("resets_at") {
        None | Some(Value::Null) => 0.0,
        Some(r) => py::plain_num(r)?,
    };
    Some((used, resets))
}

/// The time K of W (0: it says none).
fn time(w: &Value, k: &str) -> f64 {
    w.get(k).and_then(py::plain_num).unwrap_or(0.0)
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

/// Where the limits of the sign-in in the folder CONF ('' the usual one) are noted.
fn limits_file(home: &Path, conf: &str) -> PathBuf {
    let who = if conf.is_empty() {
        "default".to_string()
    } else {
        Sha1::digest(conf.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()[..10]
            .to_string()
    };
    home.join("limits").join(format!("claude-{who}.json"))
}

/// Which account the sign-in in the folder CONF ('' the usual one) is, as Claude Code's own file says: a word that
/// tells one from another and names nobody; None where the file says none.
pub fn account(conf: &str) -> Option<String> {
    let file = if conf.is_empty() {
        sturnus_base::paths::home().join(".claude.json")
    } else {
        Path::new(conf).join(".claude.json")
    };
    // (the file holds much else, and this is asked at every redraw: only the account's own part of it is read as JSON.
    // Within a text its name would stand between escaped quotes)
    let text = std::fs::read_to_string(file).ok()?;
    const NAME: &str = "\"oauthAccount\"";
    let who = text.match_indices(NAME).find_map(|(i, _)| {
        let rest = text[i + NAME.len()..].trim_start().strip_prefix(':')?;
        serde_json::Deserializer::from_str(rest)
            .into_iter::<Value>()
            .next()?
            .ok()
    })?;
    let who = who.as_object()?;
    let said = |k: &str| who.get(k).and_then(Value::as_str).unwrap_or("");
    // (a person's limits are a plan's: the same person in two organizations has two)
    let id = [said("accountUuid"), said("organizationUuid")].join("/");
    let id = if id == "/" {
        said("emailAddress").to_string()
    } else {
        id
    };
    (!id.is_empty()).then(|| {
        Sha1::digest(id.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()[..12]
            .to_string()
    })
}

/// What says that a session runs by an API key or by another service.
pub(crate) const BY_ANOTHER: [&str; 6] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_BASE_URL",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CODE_USE_FOUNDRY",
];

/// Whether this process was started for a session that runs by an API key or by another service: its limits, if it
/// tells of any, are not the account's.
fn elsewhere() -> bool {
    BY_ANOTHER
        .iter()
        .any(|k| std::env::var(k).is_ok_and(|v| !v.is_empty()))
}

/// The folder of the limits held for this process alone while they are read, joined and written: two sessions drawn at
/// once would each write back what the other had not heard. A redraw waits a fifth of a second at most, and then goes
/// on without writing.
fn held(dir: &Path) -> Option<std::fs::File> {
    use std::os::fd::AsRawFd;
    let f = std::fs::File::open(dir).ok()?;
    for _ in 0..40 {
        // SAFETY: flock on a folder this holds open; it is let go when the file is closed.
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            return Some(f);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    None
}

/// Whether a window that starts anew at RESETS has come to its end.
fn over(resets: f64, now: f64) -> bool {
    resets != 0.0 && resets <= now
}

/// Whether the window W says USED and RESETS. A window's end is given a little differently from answer to answer; yet
/// one that is over and one that goes on are two, however near their ends are.
fn says(w: &Value, used: f64, resets: f64, now: f64) -> bool {
    figures(w).is_some_and(|(u, r)| {
        u == used && (r - resets).abs() <= 120.0 && over(r, now) == over(resets, now)
    })
}

/// Whose account's word W is, as it was noted.
fn of(w: &Value) -> Option<&str> {
    w.get("who").and_then(Value::as_str)
}

/// A number as Claude Code writes it: a whole one without a point (a status line in a shell compares it as it is).
fn plain(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 9e15 {
        json!(n as i64)
    } else {
        json!(n)
    }
}

/// What Claude Code handed over (D) with the account's limits as they were heard last (WINDOWS: what this session says
/// is among what was heard) in place of what this session was told with its own last answer; None where there is
/// nothing to change. A window that has ended and of which nothing newer was heard is left out, as on the page; one the
/// session says nothing of is put in (one that has had no answer yet knows none).
fn fresh(d: &Value, windows: &Obj, now: f64) -> Option<Value> {
    let mut out = d.as_object()?.clone();
    let mut lim = match out.get("rate_limits") {
        Some(Value::Object(l)) => l.clone(),
        None | Some(Value::Null) => Obj::new(),
        Some(_) => return None,
    };
    let mut changed = false;
    for k in ["five_hour", "seven_day"] {
        let own = lim.get(k).filter(|w| w.is_object()).cloned();
        let ended = own
            .as_ref()
            .is_some_and(|o| over(time(o, "resets_at"), now));
        match windows.get(k).and_then(figures) {
            Some((used, resets)) if !over(resets, now) => {
                if own.as_ref().is_some_and(|o| says(o, used, resets, now)) {
                    continue;
                }
                let own = own.as_ref().and_then(Value::as_object);
                let mut w = own.cloned().unwrap_or_default();
                w.insert("used_percentage".into(), plain(used));
                // (its end goes with the figure: the end this session was told of is another figure's)
                if resets != 0.0 {
                    w.insert("resets_at".into(), plain(resets));
                } else {
                    w.shift_remove("resets_at");
                }
                lim.insert(k.into(), Value::Object(w));
                changed = true;
            }
            // (the newest word on it is of a window that is over: an older word is no better)
            noted => {
                if own.is_some() && (ended || noted.is_some()) {
                    lim.shift_remove(k);
                    changed = true;
                }
            }
        }
    }
    if !changed {
        return None;
    }
    if lim.is_empty() {
        out.shift_remove("rate_limits");
    } else {
        out.insert("rate_limits".into(), Value::Object(lim));
    }
    Some(Value::Object(out))
}

/// What a session says of its windows (GOT, none of them over) set into what was noted of it before (WAS): each window
/// with since when it says so, and whose account's word that is (none: nobody knows).
///
/// A session goes on saying what its last answer told it, for days, and whoever signs in meanwhile: what it says is
/// neither new nor WHO's, who is signed in now, by itself. It is once the session was answered after it was last seen
/// with WHO signed in (`by`): how long its answers took in all (ANSWERED) has grown. Until then, met for the first
/// time, its note lost, or another signed in since, it is nobody's word and stays with the session; and one that is
/// WHO's stays so. A window it leaves out this time stays as it was: it may say the same again.
fn words(was: &Obj, got: &[(String, f64, f64)], who: &str, answered: Option<f64>, now: f64) -> Obj {
    let same = was.get("by").and_then(Value::as_str) == Some(who);
    let then = was.get("answered").and_then(py::plain_num);
    // (whether it was answered since; whether an answer may just be given to it: what that says is heard as it
    // begins, and it is counted when it has ended; and whether this is a Claude Code that does not count)
    let again = same && answered.zip(then).is_some_and(|(n, t)| n > t);
    let still = same && answered.is_some() && answered == then;
    let blind = same && answered.is_none() && then.is_none();
    let none = Obj::new();
    let before = was.get("windows").and_then(Value::as_object);
    let mut win: Obj = before
        .unwrap_or(&none)
        .iter()
        .filter(|(_, w)| figures(w).is_some_and(|(_, resets)| !over(resets, now)))
        .map(|(k, w)| (k.clone(), w.clone()))
        .collect();
    for (k, used, resets) in got {
        // (said again, though its end may be left out this time)
        let old = win.get(k).filter(|w| {
            says(w, *used, *resets, now)
                || (*resets == 0.0 && figures(w).is_some_and(|(u, _)| u == *used))
        });
        let (since, by) = match old {
            Some(w) if of(w) == Some(who) => continue,
            Some(w) if again => {
                let since = time(w, "since");
                (
                    if of(w).is_none() && since > 0.0 {
                        since
                    } else {
                        now
                    },
                    Some(who),
                )
            }
            Some(w) if of(w).is_some() || still || blind => continue,
            None if again || blind => (now, Some(who)),
            None if still => (now, None),
            _ => (0.0, None),
        };
        let resets = match old {
            Some(w) if *resets == 0.0 => time(w, "resets_at"),
            _ => *resets,
        };
        let mut w = json!({"used_percentage": used, "resets_at": resets, "since": since});
        if let Some(by) = by {
            w["who"] = json!(by);
        }
        win.insert(k.clone(), w);
    }
    // (while every word is WHO's the count is left as it was: it is no reason to write at each answer)
    let kept = (again || still || blind) && win.values().all(|w| of(w) == Some(who));
    let mut out = Obj::new();
    out.insert("windows".into(), Value::Object(win));
    out.insert("by".into(), json!(who));
    if let Some(n) = if kept { then } else { answered } {
        out.insert("answered".into(), json!(n));
    }
    out
}

/// The limits noted, from what Claude Code handed over (D), and the account's windows as they were heard last, this
/// session's word among them; None where they are not this session's to tell or to be told, or where nobody can say
/// whose they are.
fn limits(d: &Obj) -> anyhow::Result<Option<Obj>> {
    if elsewhere() {
        return Ok(None);
    }
    let handed = d.get("rate_limits").and_then(Value::as_object);
    let mut got: Vec<(String, f64, f64)> = handed
        .into_iter()
        .flatten()
        .filter(|(k, _)| *k == "five_hour" || *k == "seven_day")
        .filter_map(|(k, w)| figures(w).map(|(used, resets)| (k.clone(), used, resets)))
        .collect();
    let conf = std::env::var("CLAUDE_CONFIG_DIR").unwrap_or_default();
    let now = crate::now();
    // (the mailbox as every other command has it: the usual place is not used where it is another user's, and
    // before a note is put into it, it is the person's alone)
    let home = crate::home();
    let ours = || crate::own_home(&home, home == crate::usual_home());
    let f = limits_file(&home, &conf);
    // (without the hold nothing is written that others write too: what is told is told all the same)
    let hold = if got.is_empty() {
        None
    } else {
        ours()?;
        let dir = home.join("limits");
        let _ = crate::makedirs(&dir, 0o777);
        held(&dir)
    };
    // (asked now, and not before the hold was waited for: another may have signed in meanwhile)
    let Some(who) = account(&conf) else {
        return Ok(None);
    };
    let who = who.as_str();
    // (every session writes here what its own status line was last told, and goes on saying it for as long as it
    // hears nothing new: one idle since before a window was started anew ahead of its time still says the old
    // figure. So the word taken is the newest one, and how new a word is, is when its session's own figure last
    // changed: that is noted by session, in limits/said/. The newest word is the window's whether its figure is
    // higher or lower than what was noted, and whether its window ends sooner or later; a window whose time has come
    // is an idle session's memory)
    let said_f = said_key(d).map(|k| {
        home.join("limits")
            .join("said")
            .join(format!("claude-{k}.json"))
    });
    let mut said_old = match said_f.as_deref().and_then(read_obj) {
        Some(Value::Object(o)) => o,
        _ => Obj::new(),
    };
    said_old.shift_remove("at");
    let answered = d
        .get("cost")
        .and_then(|c| c.get("total_api_duration_ms"))
        .and_then(py::plain_num);
    let quiet = got.is_empty();
    got.retain(|(_, _, resets)| !over(*resets, now));
    let said = words(&said_old, &got, who, answered, now);
    if let Some(sf) = &said_f
        && said != said_old
        && (quiet || hold.is_some())
    {
        ours()?;
        let mut whole = Obj::new();
        whole.insert("at".into(), json!(now));
        whole.extend(said.clone());
        // (where it cannot be noted, nothing is known of how new the account's figures are beside its own)
        if write(sf, &Value::Object(whole)).is_err() {
            return Ok(None);
        }
        sweep_said(sf.parent().unwrap_or(Path::new(".")), now);
    }
    let old = match read_obj(&f) {
        Some(Value::Object(o)) => o,
        _ => Obj::new(),
    };
    // (another account signed in since: what was heard of the one before is not this one's. A file from before
    // accounts were told apart does not say whose it is, and is not taken for anybody's)
    let same = old.get("who").and_then(Value::as_str) == Some(who);
    // (a window this session has not heard of yet stays; one that is over too, so that no older word comes in its
    // place: it is shown nowhere)
    let noted = old.get("windows").and_then(Value::as_object);
    let mut win: Obj = noted
        .filter(|_| same)
        .into_iter()
        .flatten()
        .filter(|(_, w)| figures(w).is_some())
        .map(|(k, w)| (k.clone(), w.clone()))
        .collect();
    if quiet {
        return Ok(Some(win));
    }
    // (when the conversation was last written: when it was last answered, or later)
    let talked = match d.get("transcript_path") {
        Some(Value::String(t)) => std::fs::metadata(t)
            .map(|m| {
                use std::os::unix::fs::MetadataExt;
                m.mtime() as f64 + m.mtime_nsec() as f64 * 1e-9
            })
            .unwrap_or(0.0),
        _ => 0.0,
    };
    let mut others = Vec::new();
    for (k, ..) in got {
        let w = &said["windows"][&k];
        let Some((used, resets)) = figures(w).filter(|_| of(w) == Some(who)) else {
            // (one of which nobody knows whose it is stays what the session says, and goes no further)
            if of(w).is_some() {
                others.push(k);
            }
            continue;
        };
        let since = time(w, "since");
        // (a time yet to come is no time a word was said at)
        let heard = win.get(&k).map(|w| time(w, "heard"));
        let heard = heard.map(|h| if h > now + 60.0 { 0.0 } else { h });
        let is = win.get(&k).is_some_and(|w| says(w, used, resets, now));
        if heard.is_none_or(|h| since > h || (since == h && is)) {
            let seen = win.get(&k).filter(|_| is).map(|w| time(w, "seen"));
            let mut w = json!({"used_percentage": used, "resets_at": resets, "heard": since});
            if let Some(seen) = seen {
                w["seen"] = json!(seen);
            }
            win.insert(k.clone(), w);
        } else if !is {
            continue;
        }
        // (when the account's figure was heard last, for the page to say: it is told again and again unchanged, so
        // not when it changed but when a session that says the same was last answered. A redraw alone is no news: an
        // idle session's status line is drawn every few seconds)
        let w = &mut win[&k];
        let seen = time(w, "seen").max(time(w, "heard")).max(talked).min(now);
        w["seen"] = json!(seen);
    }
    // (what this session says of another account is not to stand either, where nothing is known of this one yet: as if
    // that window were over)
    let mut tell = win.clone();
    for k in others {
        tell.entry(k)
            .or_insert(json!({"used_percentage": 0, "resets_at": 1}));
    }
    if hold.is_none() {
        return Ok(Some(tell));
    }
    // (when it was heard last goes with the next writing: it is no reason for one)
    let bare = |ws: &Obj| -> Obj {
        ws.iter()
            .map(|(k, w)| {
                let mut w = w.clone();
                if let Value::Object(o) = &mut w {
                    o.shift_remove("seen");
                }
                (k.clone(), w)
            })
            .collect()
    };
    let changed = noted.is_none_or(|n| bare(n) != bare(&win));
    if changed
        || !same
        || (now - old.get("at").and_then(py::plain_num).unwrap_or(0.0)).abs() >= 20.0
        || !py::eq_opt(d.get("version"), old.get("version"))
    {
        let version = d
            .get("version")
            .filter(|v| v.is_string())
            .cloned()
            .unwrap_or(json!(""));
        let whole =
            json!({"at": now, "config": conf, "version": version, "windows": win, "who": who});
        // (where it cannot be written, what was heard is told all the same)
        let _ = write(&f, &whole);
    }
    Ok(Some(tell))
}

/// What the session has cost noted, from what Claude Code handed over (D).
fn costs(d: &Obj) -> anyhow::Result<()> {
    let conf = std::env::var("CLAUDE_CONFIG_DIR").unwrap_or_default();
    let (now, home) = (crate::now(), crate::home());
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
            && let Some(u) = w.get("used_percentage").and_then(py::plain_num)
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
    // (what is not as Claude Code writes it, and nothing at all, are passed on as they came)
    let said = serde_json::from_slice::<Value>(&raw).ok();
    let known = said.is_some();
    let mut d = said.unwrap_or(json!({}));
    if known && let Value::Object(o) = &d {
        // (whatever goes wrong with one of them, the other is noted)
        let windows = limits(o).ok().flatten();
        let _ = costs(o);
        if let Some(f) = windows.and_then(|w| fresh(&d, &w, crate::now())) {
            if let Ok(b) = serde_json::to_vec(&f) {
                raw = b;
            }
            d = f;
        }
    }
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

    #[test]
    fn whose_a_session_s_word_is_and_since_when() {
        let now = 1_000_000.0;
        let (week, five) = (now + 90000.0, now + 9000.0);
        let got = |k: &str, used: f64, resets: f64| vec![(k.to_string(), used, resets)];
        let said = |w: &Obj, k: &str| {
            let w = &w["windows"][k];
            (
                w["used_percentage"].as_f64().unwrap(),
                time(w, "since"),
                of(w).unwrap_or("nobody").to_string(),
            )
        };
        let is = |used: f64, since: f64, who: &str| (used, since, who.to_string());
        let (week80, week81) = (got("seven_day", 80.0, week), got("seven_day", 81.0, week));
        // (begun with nothing to say, and answered: that is the account's)
        let begun = words(&Obj::new(), &[], "a", Some(0.0), now - 90.0);
        assert_eq!(
            Value::Object(begun.clone()),
            json!({"windows": {}, "by": "a", "answered": 0.0})
        );
        let one = words(&begun, &week80, "a", Some(500.0), now - 60.0);
        assert_eq!(said(&one, "seven_day"), is(80.0, now - 60.0, "a"));
        // (said again: as old as it was, and nothing to write, answered or not)
        assert_eq!(words(&one, &week80, "a", Some(900.0), now + 5.0), one);
        // (a window left out, or its end, is what it was)
        let two = words(
            &one,
            &got("five_hour", 3.0, five),
            "a",
            Some(950.0),
            now + 9.0,
        );
        assert_eq!(said(&two, "seven_day"), is(80.0, now - 60.0, "a"));
        assert_eq!(said(&two, "five_hour"), is(3.0, now + 9.0, "a"));
        assert_eq!(
            words(&one, &got("seven_day", 80.0, 0.0), "a", Some(900.0), now),
            one
        );
        // (another account signed in: what is said again stays the first one's, a figure that is another is nobody's,
        // and either is the second one's once the session was answered with that one signed in)
        for (says, whose) in [
            (&week80, is(80.0, now - 60.0, "a")),
            (&got("seven_day", 80.0, 0.0), is(80.0, now - 60.0, "a")),
            (&week81, is(81.0, 0.0, "nobody")),
        ] {
            let three = words(&two, says, "b", Some(950.0), now + 20.0);
            assert_eq!(said(&three, "seven_day"), whose);
            assert_eq!(words(&three, says, "b", Some(950.0), now + 30.0), three);
            let four = words(&three, says, "b", Some(951.0), now + 40.0);
            assert_eq!(said(&four, "seven_day"), is(whose.0, now + 40.0, "b"));
            assert_eq!(four["windows"]["seven_day"]["resets_at"], json!(week));
        }
        // (its note lost, cut short or from a version that did not say whose a word is; an answer under a name of its
        // own not given yet, as after /clear: nobody's, until it is answered)
        let older = json!({"windows": {"seven_day": {"used_percentage": 80.0, "resets_at": week, "since": now - 900.0}}});
        let mut short = one.clone();
        short["windows"] = json!({});
        for (was, who, whose) in [
            (Obj::new(), "a", "a"),
            (older.as_object().unwrap().clone(), "a", "a"),
            (short.clone(), "b", "b"),
        ] {
            let first = words(&was, &week80, who, Some(500.0), now);
            assert_eq!(said(&first, "seven_day"), is(80.0, 0.0, "nobody"));
            assert_eq!(words(&first, &week80, who, Some(500.0), now + 1.0), first);
            // (begun again, its count from nothing)
            let less = words(&first, &week80, who, Some(20.0), now + 1.0);
            assert_eq!(said(&less, "seven_day"), is(80.0, 0.0, "nobody"));
            let next = words(&first, &week80, who, Some(501.0), now + 2.0);
            assert_eq!(said(&next, "seven_day"), is(80.0, now + 2.0, whose));
        }
        // (heard while the answer is still being given: from then on, once that has ended)
        let first = words(&Obj::new(), &week80, "a", Some(500.0), now);
        let begins = words(&first, &week81, "a", Some(500.0), now + 3.0);
        assert_eq!(said(&begins, "seven_day"), is(81.0, now + 3.0, "nobody"));
        let ends = words(&begins, &week81, "a", Some(700.0), now + 60.0);
        assert_eq!(said(&ends, "seven_day"), is(81.0, now + 3.0, "a"));
        // (… not where another signed in before it had)
        let other = words(&begins, &week81, "b", Some(700.0), now + 60.0);
        assert_eq!(said(&other, "seven_day"), is(81.0, 0.0, "nobody"));
        // (a Claude Code that does not count its answers: a figure that is another is an answer)
        let first = words(&Obj::new(), &week80, "a", None, now);
        assert_eq!(said(&first, "seven_day"), is(80.0, 0.0, "nobody"));
        assert_eq!(words(&first, &week80, "a", None, now + 1.0), first);
        let next = words(&first, &week81, "a", None, now + 2.0);
        assert_eq!(said(&next, "seven_day"), is(81.0, now + 2.0, "a"));
        // (a window that is over is kept no longer, and is not the one that goes on, however near its end)
        let ended = words(&one, &[], "a", Some(500.0), week + 1.0);
        assert_eq!(ended["windows"], json!({}));
        let near = got("seven_day", 80.0, week + 60.0);
        let near = words(&one, &near, "a", Some(501.0), week + 10.0);
        assert_eq!(said(&near, "seven_day"), is(80.0, week + 10.0, "a"));
        // (what cannot be read as a window is none)
        for odd in [json!(true), json!("8"), Value::Null] {
            let w = json!({"used_percentage": odd, "resets_at": week});
            assert_eq!(figures(&w), None);
        }
        assert_eq!(
            figures(&json!({"used_percentage": 8, "resets_at": "?"})),
            None
        );
        assert_eq!(figures(&json!({"used_percentage": 8})), Some((8.0, 0.0)));
    }

    #[test]
    fn the_limits_shown_are_the_account_s_newest_and_not_the_session_s_own() {
        let now = 1_000_000.0;
        let ws = json!({"five_hour": {"used_percentage": 12.0, "resets_at": now + 9000.0, "heard": now - 60.0},
                        "seven_day": {"used_percentage": 44.5, "resets_at": now + 90000.0, "heard": now - 60.0}});
        let ws = ws.as_object().unwrap();
        // (idle for a day: its own five hours are long over, and the week went on without it)
        let idle = json!({"model": {"id": "x"}, "rate_limits": {"five_hour": {"used_percentage": 91, "resets_at": now - 80000.0},
                          "seven_day": {"used_percentage": 30, "resets_at": now + 90000.0, "more": 1}}, "cost": {"total_cost_usd": 1.5}});
        let got = fresh(&idle, ws, now).unwrap();
        assert_eq!(
            serde_json::to_string(&got).unwrap(),
            r#"{"model":{"id":"x"},"rate_limits":{"five_hour":{"used_percentage":12,"resets_at":1009000},"seven_day":{"used_percentage":44.5,"resets_at":1090000,"more":1}},"cost":{"total_cost_usd":1.5}}"#
        );
        // (what it says itself is the newest: nothing is changed)
        let same = json!({"rate_limits": {"five_hour": {"used_percentage": 12, "resets_at": now + 9030.0}, "seven_day": {"used_percentage": 44.5, "resets_at": now + 90000.0}}});
        assert_eq!(fresh(&same, ws, now), None);
        // (its window is over and nobody has heard of a new one: left out, and with none left, all of it)
        let over =
            json!({"rate_limits": {"five_hour": {"used_percentage": 91, "resets_at": now - 5.0}}});
        assert_eq!(fresh(&over, &Obj::new(), now), Some(json!({})));
        let ended = json!({"five_hour": {"used_percentage": 50.0, "resets_at": now - 1.0}});
        let ended = ended.as_object().unwrap();
        assert_eq!(fresh(&over, ended, now), Some(json!({})));
        // (the newest word is of a window that is over: an older one that says it is not yet over is no better)
        let older = json!({"rate_limits": {"five_hour": {"used_percentage": 90, "resets_at": now + 800.0}}});
        assert_eq!(fresh(&older, ended, now), Some(json!({})));
        // (over by its own word, though it says the same figure, and nearly the same end)
        let just =
            json!({"rate_limits": {"five_hour": {"used_percentage": 12, "resets_at": now - 30.0}}});
        let soon = json!({"five_hour": {"used_percentage": 12.0, "resets_at": now + 30.0}});
        assert_eq!(
            fresh(&just, soon.as_object().unwrap(), now).unwrap()["rate_limits"]["five_hour"]["resets_at"],
            json!(1_000_030)
        );
        // (a figure with no end to it is not given the end of another)
        let open = json!({"seven_day": {"used_percentage": 35.0, "resets_at": 0.0}});
        let old = json!({"rate_limits": {"seven_day": {"used_percentage": 12, "resets_at": now - 5.0, "more": 1}}});
        assert_eq!(
            fresh(&old, open.as_object().unwrap(), now),
            Some(json!({"rate_limits": {"seven_day": {"used_percentage": 35, "more": 1}}}))
        );
        // (no answer yet: the account's are put in)
        assert_eq!(
            fresh(&json!({"model": {}}), ws, now).unwrap()["rate_limits"]["seven_day"]["used_percentage"],
            json!(44.5)
        );
        // (what is not as Claude Code writes it is passed on as it came)
        assert_eq!(fresh(&json!([1]), ws, now), None);
        assert_eq!(fresh(&json!({"rate_limits": "none"}), ws, now), None);
    }
}
