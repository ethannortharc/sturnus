//! Why a turn ended, when it ended on an error of the agent's service rather than with an answer; and what the agents
//! and the deck do after a usage limit starts anew.
//!
//! Claude Code does not run `Stop` when a turn ends on an API error: it runs `StopFailure` in its place, with the
//! error's own word (`error`), more about it (`error_details`) and the text shown in the conversation
//! (`last_assistant_message`). Its hook keeps on the session's entry of the board why the turn ended (`stop`: our
//! kind of it, the agent's word, the text cut to a line, more about it, when), and the session stands as after a
//! `Stop`; nothing is handed over at it and no turn is started by it. A Codex thread writes the error into its
//! conversation file (an `event_msg` of type `error`, its kind in `codex_error_info`): the deck reads it there
//! (`sturnus_transcripts::codex_error`) and says it by the same kinds (`of_codex`); a `StopFailure` from any other
//! agent than Claude Code is no word of a stop.
//!
//! Claude Code (2.1.234 and later, `AUTO_FROM`) waits at a usage limit and goes on by itself once it starts anew, and
//! tells how its wait went by `Notification`s of three types (`QUOTA`): kept with the stop (`agent`, `agent_at`).
//! These events, and `StopFailure`, may have the deck type into a session: so they are taken only from the session's
//! own Claude Code, the hook's process being one it started (`from_its_session`); from any other process they change
//! nothing.
//! Where an agent has no such thing, the deck types words into its terminal to have it go on; the words are not the
//! person's, so the deck notes them just before it types them (`deck_typing`), and the session's prompt hook passes
//! over the person's turn when they are what comes (`deck_typed`).
//!
//! A new turn (a prompt, a tool call), a turn's end and a start take the stop away (`note`). How the deck shows it and
//! decides whether the session goes on: `docs/operations.md`, "When a turn ends on an error".

use crate::{Fields, Obj, py};
use regex::Regex;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::LazyLock;

/// Our kinds of why a turn ended on an error: a usage limit; the service overloaded or failing; sign-in or billing;
/// the request refused; the model not there; the answer cut at its length; another.
pub const KINDS: [&str; 7] = [
    "limit", "service", "login", "refused", "model", "cut", "unknown",
];

/// The most characters kept of the error's text and of what more the agent said of it (on one line).
pub const TEXT_MOST: usize = 300;

/// Claude Code's word for the error of a `StopFailure` (its `error`), as one of our kinds.
pub fn claude_kind(error: &str) -> &'static str {
    match error {
        "rate_limit" => "limit",
        "server_error" => "service",
        "authentication_failed"
        | "oauth_org_not_allowed"
        | "account_on_hold"
        | "billing_error"
        | "cloud_credential_error" => "login",
        "invalid_request" => "refused",
        "model_not_found" => "model",
        "max_output_tokens" => "cut",
        _ => "unknown",
    }
}

/// The kind's own word in a Codex error's `codex_error_info`: the text itself, or the one key of an object (a kind
/// that carries a value: `{"response_stream_disconnected": {"http_status_code": 500}}`); '' for any other shape.
pub fn codex_word(info: Option<&Value>) -> String {
    match info {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Object(o)) if o.len() == 1 => o.keys().next().cloned().unwrap_or_default(),
        _ => String::new(),
    }
}

/// A Codex error's kind (`codex_word`), as one of our kinds. (`rate_limit_exceeded` is taken for a usage limit, as
/// Claude Code's `rate_limit` is; the context window being full is the request refused.)
pub fn codex_kind(word: &str) -> &'static str {
    match word {
        "usage_limit_exceeded" | "rate_limit_exceeded" => "limit",
        "server_overloaded"
        | "internal_server_error"
        | "http_connection_failed"
        | "response_stream_connection_failed"
        | "response_stream_disconnected"
        | "response_too_many_failed_attempts" => "service",
        "unauthorized" => "login",
        "bad_request" | "context_window_exceeded" => "refused",
        "model_not_found" => "model",
        _ => "unknown",
    }
}

/// TEXT on one line: control characters and runs of white space made one space, `TEXT_MOST` characters at most.
pub fn one_line(text: &str) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    py::head(&py::squash(&flat), TEXT_MOST).to_string()
}

/// A value the agent handed over, as text on one line: itself when it is text, its JSON when it is something else,
/// '' when it is not there or null.
fn line_of(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => one_line(s),
        Some(v) => one_line(&v.to_string()),
    }
}

/// Why a Claude Code turn ended, from its `StopFailure` event P at NOW: what the board keeps (`stop`). A field
/// missing or of another type is taken for nothing; nothing here fails.
pub fn of_claude(p: &Obj, now: f64) -> Value {
    let word = p.s("error").map(str::to_string).unwrap_or_default();
    json!({"kind": claude_kind(&word), "word": py::head(&one_line(&word), 80), "text": line_of(p.get("last_assistant_message")),
           "details": line_of(p.get("error_details")), "at": now})
}

/// Why a Codex turn ended, from the payload of the error its conversation file says (`{"type": "error", "message",
/// "codex_error_info"}`) at AT. A shape not known is an error of no kind (`unknown`).
pub fn of_codex(payload: &Obj, at: f64) -> Value {
    let info = payload.get("codex_error_info");
    let word = codex_word(info);
    let details = match info {
        Some(Value::Object(o)) => o
            .values()
            .next()
            .map(|v| line_of(Some(v)))
            .unwrap_or_default(),
        _ => String::new(),
    };
    json!({"kind": codex_kind(&word), "word": py::head(&one_line(&word), 80), "text": line_of(payload.get("message")),
           "details": details, "at": at})
}

// ---------- when the limit starts anew, as the error's own words say it ----------

/// The longest window of an allowance is a week: a time to start anew more than this after the error said it is no
/// such time (eight days).
pub const RESET_AHEAD: f64 = 8.0 * 86400.0;
/// A time to start anew said for more than this before the error is no such time either (a day).
pub const RESET_BEHIND: f64 = 86400.0;

/// Whether T can be when a limit starts anew, as said at AT: not more than `RESET_BEHIND` before it, not more than
/// `RESET_AHEAD` after it.
pub fn believable(t: f64, at: f64) -> bool {
    t.is_finite() && t >= at - RESET_BEHIND && t <= at + RESET_AHEAD
}

static EPOCH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\|\s*(\d{10})(?:\D|$)").unwrap());
static IN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bin\s+\d").unwrap());
static PART: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\A(?:\s|,|and\b)*(\d{1,4})\s*(days?|d|hours?|hrs?|h|minutes?|mins?|m|seconds?|secs?|s)\b")
        .unwrap()
});
/// (the words after which a time to start anew is said: `resets 3pm`, `reset at 5pm`, `try again at 15:45`,
/// `available again on Dec 15`)
static AT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(?:resets?|again|available)\b(?:\s+(?:at|on))?").unwrap());
const MONTH: &str = "(jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\\.?";
/// (a day: `2026-12-15`, `Dec 15`, `December 15th, 2026`, `15 Dec`)
static ISO_DAY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(\d{4})-(\d{1,2})-(\d{1,2})\b").unwrap());
static MONTH_DAY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)\b{MONTH}\s+(\d{{1,2}})(?:st|nd|rd|th)?\b(?:,?\s+(\d{{4}})\b)?"
    ))
    .unwrap()
});
static DAY_MONTH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)\b(\d{{1,2}})(?:st|nd|rd|th)?\s+{MONTH}(?:,?\s+(\d{{4}})\b)?"
    ))
    .unwrap()
});
/// (a time of day: `3pm`, `3:45 PM`, `15:45`; a bare number is none)
static HOUR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:^|[^\d:])(\d{1,2})(?::(\d{2}))?(?:\s*([ap])\.?\s?m\b\.?)?").unwrap()
});
/// (a moment as ISO 8601 writes it, read whole: `2026-12-15T09:00:00Z`, `2026-12-15T17:00+08:00`, `2026-12-15 09:00`)
static ISO_STAMP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(\d{4})-(\d{2})-(\d{2})[T ](\d{2}):(\d{2})(?::(\d{2})(?:[.,]\d+)?)?(?:\s*([Zz])\b|([+-])(\d{2})(?::?(\d{2}))?\b)?",
    )
    .unwrap()
});
/// (a zone by its name: `(America/Los_Angeles)`; by letters, with an offset or none: `UTC`, `GMT+8`, `PST`)
static ZONE_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A([A-Z][A-Za-z_]+(?:/[A-Za-z0-9_+\-]+)+)").unwrap());
static ZONE_LETTERS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A([A-Z]{2,5})\b(?:\s*([+-])(\d{1,2})(?::?(\d{2}))?)?").unwrap());

/// When the limit starts anew, as TEXT (an error's words, said at AT) says it: a time in seconds after `|` (`usage
/// limit reached|1765432100`), a while (`try again in 2 hours 5 minutes`), or a day and a time of day (`resets 3pm`,
/// `try again at 15:45`, `resets Dec 15, 9am (Europe/Berlin)`, `resets 2026-12-15T09:00:00Z`): by the clock of the
/// zone it names (`Z` and an offset after an ISO time are UTC and that offset), else this machine's; with no day, the
/// first such time after AT. None where it says none, where it names a day and no time of it, a zone not known here,
/// or a time that cannot be one (`believable`); and for an AT that is no time (not finite, or past `zone::FAR`).
pub fn said_reset(text: &str, at: f64) -> Option<f64> {
    if !at.is_finite() || at.abs() > crate::zone::FAR as f64 {
        return None;
    }
    said_reset_any(text, at).filter(|t| believable(*t, at))
}

fn said_reset_any(text: &str, at: f64) -> Option<f64> {
    if let Some(m) = EPOCH.captures(text) {
        return m[1].parse::<f64>().ok();
    }
    if let Some(m) = IN.find(text) {
        // (the words after "in": so many days, hours, minutes and seconds, one after the other)
        let mut rest = &text[m.start() + 2..];
        let mut secs = 0.0;
        let mut any = false;
        while let Some(p) = PART.captures(rest) {
            let n: f64 = p[1].parse().unwrap_or(0.0);
            let unit = p[2].to_lowercase();
            secs += n * match unit.chars().next() {
                Some('d') => 86400.0,
                Some('h') => 3600.0,
                Some('m') => 60.0,
                _ => 1.0,
            };
            any = true;
            rest = &rest[p.get(0).map_or(rest.len(), |x| x.end())..];
        }
        if any {
            return Some(at + secs);
        }
    }
    // (after each word that says a time follows, the rest of its line: the first that says a day or a time decides)
    for m in AT.find_iter(text) {
        let rest = &text[m.end()..];
        let rest = &rest[..rest.find(['\n', ';', '|']).unwrap_or(rest.len())];
        let rest = py::head(rest, 80);
        if let Some(t) = day_and_time(rest, at) {
            return t;
        }
    }
    None
}

/// A day and a time of day in REST (what follows `resets`), and the zone it names: Some(the moment) where they are
/// read, Some(None) where it says a day or a time that cannot be read (a day with no time, a time that is none, a
/// zone not known here), None where it says neither.
fn day_and_time(rest: &str, at: f64) -> Option<Option<f64>> {
    use crate::zone::Zone;
    // (the day said: its year (None, not said), month and day; the time of day in seconds; the zone it names)
    let day: Option<(Option<i64>, i64, i64)>;
    let secs: i64;
    let zone: Result<Option<Zone>, ()>;
    if let Some(c) = ISO_STAMP.captures(rest) {
        // (a moment as ISO 8601 writes it: its day and its time to the second; `Z` is UTC, an offset is that one,
        // and with neither, a zone that follows it, else this machine's clock)
        let n = |i: usize| c.get(i).map_or(Some(0), |x| x.as_str().parse::<i64>().ok());
        let (h, m, sec) = (n(4)?, n(5)?, n(6)?);
        if h > 23 || m > 59 || sec > 59 {
            return Some(None);
        }
        day = Some((n(1), n(2)?, n(3)?));
        secs = h * 3600 + m * 60 + sec;
        zone = if c.get(7).is_some() {
            Ok(Some(Zone::Fixed(0)))
        } else if let Some(sign) = c.get(8) {
            let (oh, om) = (n(9)?, n(10)?);
            if oh > 14 || om > 59 {
                return Some(None);
            }
            let off = oh * 3600 + om * 60;
            Ok(Some(Zone::Fixed(if sign.as_str() == "-" {
                -off
            } else {
                off
            })))
        } else {
            zone_of(&rest[c.get(0).map_or(rest.len(), |x| x.end())..])
        };
    } else {
        // (the day first, and taken out: its numbers are no time)
        let mut said: Option<(Option<i64>, i64, i64)> = None;
        let mut left = rest.to_string();
        if let Some(c) = ISO_DAY.captures(rest) {
            let n = |i: usize| c[i].parse::<i64>().ok();
            said = Some((n(1), n(2)?, n(3)?));
            left.replace_range(c.get(0)?.range(), " ");
        } else if let Some(c) = MONTH_DAY
            .captures(rest)
            .map(|c| (c, 1, 2, 3))
            .or_else(|| DAY_MONTH.captures(rest).map(|c| (c, 2, 1, 3)))
            .map(|(c, mi, di, yi)| {
                let mon = month_of(&c[mi]);
                let d = c[di].parse::<i64>().ok();
                let y = c.get(yi).and_then(|y| y.as_str().parse::<i64>().ok());
                (c.get(0).map(|x| x.range()), mon, d, y)
            })
        {
            let (range, mon, d, y) = c;
            said = Some((y, mon?, d?));
            left.replace_range(range?, " ");
        }
        let hm = HOUR.captures_iter(&left).find_map(|c| {
            let has_min = c.get(2).is_some();
            let half = c.get(3).map(|h| h.as_str().to_lowercase());
            let end = c.get(0).map_or(0, |x| x.end());
            (has_min || half.is_some()).then(|| {
                let hour: i64 = c[1].parse().ok()?;
                let min: i64 = c.get(2).map_or(Some(0), |x| x.as_str().parse().ok())?;
                let hour = match half.as_deref() {
                    Some(h) => {
                        if !(1..=12).contains(&hour) {
                            return None;
                        }
                        hour % 12 + if h == "p" { 12 } else { 0 }
                    }
                    None => hour,
                };
                ((0..=23).contains(&hour) && (0..=59).contains(&min)).then_some((hour, min, end))
            })
        });
        if said.is_none() && hm.is_none() {
            return None;
        }
        let Some(Some((hour, min, end))) = hm else {
            // (a day and no time of it, or a time that is none)
            return Some(None);
        };
        day = said;
        secs = hour * 3600 + min * 60;
        // (a zone is what is written right after the time, in brackets or not: `3pm (Europe/Berlin)`, `15:45 UTC`)
        zone = zone_of(&left[end..]);
    }
    let zone = match zone {
        Ok(z) => z,
        Err(()) => return Some(None),
    };
    let at_s = at.floor() as i64;
    // (the day by the zone's clock at AT, and the moment of that day and time there)
    let (today, moment): (i64, Box<dyn Fn(i64) -> Option<i64>>) = match &zone {
        None => {
            let tm = py::localtime(at);
            let today = crate::zone::days_from_civil(tm.year.into(), tm.mon.into(), tm.mday.into());
            let moment = move |d: i64| {
                let (y, m, dd) = crate::zone::civil_from_days(d);
                py::mktime(
                    i32::try_from(y).ok()?,
                    m as i32,
                    dd as i32,
                    (secs / 3600) as i32,
                    (secs / 60 % 60) as i32,
                    (secs % 60) as i32,
                )
                .map(|t| t as i64)
            };
            (today, Box::new(moment))
        }
        Some(z) => {
            let z = z.clone();
            let Some(today) = z.day_of(at_s) else {
                return Some(None);
            };
            (today, Box::new(move |d: i64| z.moment(d, secs)))
        }
    };
    let t = match day {
        Some((year, mon, mday)) => {
            if !(1..=12).contains(&mon) || !(1..=31).contains(&mday) {
                return Some(None);
            }
            let (this, _, _) = crate::zone::civil_from_days(today);
            let on = |y: i64| moment(crate::zone::days_from_civil(y, mon, mday));
            match year {
                Some(y) => on(y),
                // (no year said: this one, else the next)
                None => on(this)
                    .filter(|t| *t as f64 >= at - RESET_BEHIND)
                    .or_else(|| on(this + 1)),
            }
        }
        // (no day said: the first such time after AT)
        None => moment(today)
            .filter(|t| *t as f64 > at - 60.0)
            .or_else(|| moment(today + 1)),
    };
    Some(t.map(|t| t as f64))
}

/// The month a word names (`Dec`, `december`, `Sept.`), 1-12.
fn month_of(word: &str) -> Option<i64> {
    let w = word.to_ascii_lowercase();
    [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ]
    .iter()
    .position(|m| w.starts_with(m))
    .map(|i| i as i64 + 1)
}

/// The zone TEXT (what follows a time) begins with, in brackets or not: Ok(None) where it names none (this machine's
/// clock is meant), Err where it names one not known here (an `Area/Place` with no file, letters not known).
fn zone_of(text: &str) -> Result<Option<crate::zone::Zone>, ()> {
    use crate::zone::{Zone, abbreviation, named};
    let text = text.trim_start();
    let text = text.strip_prefix('(').unwrap_or(text).trim_start();
    if let Some(c) = ZONE_NAME.captures(text) {
        return named(&c[1]).map(Some).ok_or(());
    }
    if let Some(c) = ZONE_LETTERS.captures(text) {
        let word = &c[1];
        // (the American zones by their general names: summer time or not, by their own rules)
        let general = match word {
            "ET" => Some("America/New_York"),
            "CT" => Some("America/Chicago"),
            "MT" => Some("America/Denver"),
            "PT" => Some("America/Los_Angeles"),
            _ => None,
        };
        if let Some(name) = general {
            return named(name).map(Some).ok_or(());
        }
        let Some(base) = abbreviation(word) else {
            return Err(());
        };
        let more = match (c.get(2), c.get(3)) {
            (Some(sign), Some(h)) if matches!(word, "UTC" | "GMT" | "UT") => {
                let h: i64 = h.as_str().parse().map_err(|_| ())?;
                let m: i64 = c
                    .get(4)
                    .map_or(Ok(0), |m| m.as_str().parse())
                    .map_err(|_| ())?;
                if h > 14 || m > 59 {
                    return Err(());
                }
                (h * 3600 + m * 60) * if sign.as_str() == "-" { -1 } else { 1 }
            }
            _ => 0,
        };
        return Ok(Some(Zone::Fixed(base + more)));
    }
    Ok(None)
}

/// When a stop's own words say the limit starts anew (`said_reset` of its text, then of what more it said).
pub fn stop_reset(stop: &Obj) -> Option<f64> {
    let at = stop.f("at").unwrap_or(0.0);
    ["text", "details"]
        .iter()
        .find_map(|k| stop.s(k).and_then(|t| said_reset(t, at)))
}

// ---------- Claude Code's own going on after a usage limit ----------

/// The types of Claude Code's `Notification` that say how its own wait at a usage limit went, and our word for each:
/// it went on (`fired`); the limit started anew while the computer slept and it waits for Enter (`stale`); it ended
/// its wait without going on (`disabled`).
pub const QUOTA: [(&str, &str); 3] = [
    ("quota_auto_resume_fired", "fired"),
    ("quota_auto_resume_stale", "stale"),
    ("quota_auto_resume_disabled", "disabled"),
];

/// Our word for a notification's type, when it is one of `QUOTA`.
pub fn quota_word(kind: &str) -> Option<&'static str> {
    QUOTA.iter().find(|(k, _)| *k == kind).map(|(_, w)| *w)
}

/// The first Claude Code that waits at a usage limit and goes on by itself (`autoContinueAtUsageLimit`), as its
/// documentation says it.
pub const AUTO_FROM: [u64; 3] = [2, 1, 234];

/// The first Claude Code that runs a `StopFailure` hook, as its changelog says it ("Added `StopFailure` hook event
/// that fires when the turn ends due to an API error", 2.1.78). The hook is installed only from this version on
/// (`claude_knows_stop_failure`), and never where the version is not known: a Claude Code before 2.1.101 ignores the
/// whole of a settings file that names a hook event it does not know (its changelog again), and with it every hook.
pub const STOP_FAILURE_FROM: [u64; 3] = [2, 1, 78];

/// The first version number (`N.N.N`) in TEXT.
pub fn version_of(text: &str) -> Option<[u64; 3]> {
    static V: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d+)\.(\d+)\.(\d+)").unwrap());
    let m = V.captures(text)?;
    Some([m[1].parse().ok()?, m[2].parse().ok()?, m[3].parse().ok()?])
}

/// Whether the version said in TEXT is MIN or later; None when TEXT says none.
pub fn at_least(text: &str, min: [u64; 3]) -> Option<bool> {
    version_of(text).map(|v| v >= min)
}

/// The version of Claude Code its status line noted last here (`version` of the `limits/claude-*.json` written latest,
/// by its `at`; `amail statusline` writes them), when one did. The one noted last, not the highest ever noted: a
/// Claude Code taken back to an older version is the one that runs now.
pub fn claude_noted_version() -> Option<String> {
    let dir = crate::at(&["limits"]);
    let mut last: Option<(f64, String)> = None;
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !(name.starts_with("claude-") && name.ends_with(".json")) {
            continue;
        }
        let Some(o) = crate::get_obj(&e.path()) else {
            continue;
        };
        let Some(said) = o.s("version").filter(|v| version_of(v).is_some()) else {
            continue;
        };
        let at = o.f("at").filter(|t| t.is_finite()).unwrap_or(0.0);
        if last.as_ref().is_none_or(|(t, _)| at > *t) {
            last = Some((at, said.to_string()));
        }
    }
    last.map(|(_, s)| s)
}

/// What `claude --version` says here: the program found on the PATH, told it is amail's own asking (`AMAIL_SKIP`).
/// Not asked in a trial (`STURNUS_DRY`).
pub fn claude_says_version() -> Option<String> {
    if sturnus_base::paths::dry() {
        return None;
    }
    let exe = sturnus_base::run::which("claude")?;
    let mut env: sturnus_base::run::Env = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .collect();
    env.insert("AMAIL_SKIP".into(), "1".into());
    let r = sturnus_base::run::Run::new([exe.as_str(), "--version"])
        .timeout(15.0)
        .no_stdin()
        .env(env)
        .try_go()
        .ok()?;
    (r.returncode == 0)
        .then(|| version_of(&r.stdout).map(|_| py::strip(&r.stdout).to_string()))
        .flatten()
}

/// The older of two versions said (either where only one says one).
pub fn older_of(a: Option<String>, b: Option<String>) -> Option<String> {
    match (a, b) {
        (Some(a), Some(b)) => Some(if version_of(&b) < version_of(&a) {
            b
        } else {
            a
        }),
        (a, b) => a.or(b),
    }
}

/// The version of Claude Code to go by here: the older of what its status line noted last and what the program on
/// the PATH says, each where it is known. (An older Claude Code ignores the whole settings file for a hook event it
/// does not know: where two are about, the older decides.)
pub fn claude_version_here() -> Option<String> {
    older_of(claude_noted_version(), claude_says_version())
}

/// Whether the Claude Code here is known to run a `StopFailure` hook: its version is `STOP_FAILURE_FROM` or later.
/// One older, or whose version cannot be told, is not given the hook (see `STOP_FAILURE_FROM` for what an older one
/// does with a hook event it does not know).
pub fn claude_knows_stop_failure() -> bool {
    knows_stop_failure(claude_version_here().as_deref())
}

/// Whether a Claude Code of VERSION runs a `StopFailure` hook (none known: not).
pub fn knows_stop_failure(version: Option<&str>) -> bool {
    version.is_some_and(|v| at_least(v, STOP_FAILURE_FROM) == Some(true))
}

// ---------- the board ----------

/// Whether the event P (EV what it means at the hook) says a session's turn stopped (`StopFailure`) or how Claude
/// Code's own wait at a usage limit went (`QUOTA`): what only that session's own agent may say (`from_its_session`).
pub fn is_stop_event(ev: &str, p: &Obj) -> bool {
    ev == "failed"
        || (p.s("hook_event_name") == Some("Notification")
            && p.s("notification_type").and_then(quota_word).is_some())
}

/// Whether this process (a hook) runs under the Claude Code of the session SESSION: the process Claude Code's own
/// list of its sessions holds for it (`who::claude_sessions`) is one of this process's ancestors
/// (`procs::ancestors`). Where the list holds no process for it, not. Asked only for a stop's events
/// (`is_stop_event`), which are rare: every other event costs nothing more.
pub fn from_its_session(session: &str) -> bool {
    let pid = crate::claude_sessions()
        .iter()
        .find(|s| s.s("sessionId") == Some(session))
        .and_then(|s| s.get("pid").and_then(py::num))
        .map(|p| p as i64)
        .filter(|p| *p > 1);
    let Some(pid) = pid else {
        return false;
    };
    sturnus_base::procs::ancestors(None)
        .iter()
        .any(|(p, _)| *p == pid)
}

/// What an event does to the stop kept in a session's entry E, before the hook sets its state (`hooks::on_event`; EV
/// what the event means there; the hook has seen that a stop's event comes from the session's own agent,
/// `from_its_session`). Whether the event is told here alone, the entry to be written and nothing handed over:
/// `StopFailure` (the turn ended on an error: the session stands as after a `Stop`, and why is kept) and Claude
/// Code's notices of its own wait at a usage limit (`QUOTA`: kept with the stop, one made where there was none). An
/// error answers no question: a prompt the session stands at, and what it asks, stay as they are. A start, a prompt,
/// a tool call and a turn's end take the stop away, and go on as they did.
pub fn note(e: &mut Obj, ev: &str, p: &Obj, now: f64) -> bool {
    if p.s("hook_event_name") == Some("Notification") {
        let Some(word) = p.s("notification_type").and_then(quota_word) else {
            return false;
        };
        let mut stop = match e.get("stop") {
            Some(Value::Object(s)) => s.clone(),
            // (a notice with no stop known: a usage limit paused it, so says the notice)
            _ => json!({"kind": "limit", "word": "", "text": "", "details": "", "at": now})
                .as_object()
                .cloned()
                .unwrap_or_default(),
        };
        stop.insert("agent".into(), json!(word));
        stop.insert("agent_at".into(), json!(now));
        e.insert("stop".into(), Value::Object(stop));
        return true;
    }
    match ev {
        "failed" => {
            e.insert("stop".into(), of_claude(p, now));
            // (its turn has ended; a prompt it still stands at is still there)
            if !matches!(e.s("state"), Some("idle" | "waiting")) {
                e.insert("state".into(), json!("idle"));
                e.insert("since".into(), json!(now));
            }
            e.insert("turn_end".into(), json!(now));
            true
        }
        "start" | "prompt" | "pre" | "post" | "stop" => {
            e.shift_remove("stop");
            false
        }
        _ => false,
    }
}

// ---------- the deck's words, typed in to have a session go on ----------

/// How long words the deck typed are taken for its own at the session's prompt hook.
pub const TYPED_FOR: f64 = 90.0;

/// The note of what the deck is about to type into NAME's terminal: `stops/typed/<key>` (`guard::key`).
fn typed_file(name: &str) -> PathBuf {
    crate::at(&["stops", "typed", &crate::guard::key(name)])
}

/// The words TEXT the deck is about to type into NAME's terminal at NOW to have it go on, noted, so that its prompt
/// hook does not take them for the person's word (`deck_typed`). Written beside its place and renamed into it, its
/// time NOW. No words (nothing to note) is an error: the deck types nothing it did not note.
pub fn deck_typing(name: &str, text: &str, now: f64) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let words = py::squash(text);
    if words.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "no words to note",
        ));
    }
    let d = crate::dir(&["stops", "typed"])?;
    let f = typed_file(name);
    let part = d.join(format!(".{}.{}.part", std::process::id(), crate::uid(8)));
    let wrote = (|| {
        let mut o = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(&part)?;
        std::io::Write::write_all(&mut o, words.as_bytes())?;
        o.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs_f64(now.max(0.0)))?;
        drop(o);
        std::fs::rename(&part, &f)
    })();
    if wrote.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    wrote
}

/// The note of `deck_typing` for NAME taken away (the words did not go in after all).
pub fn deck_untyping(name: &str) {
    let _ = std::fs::remove_file(typed_file(name));
}

/// Whether PROMPT, at NAME's prompt hook at NOW, is what the deck noted it would type there within `TYPED_FOR`
/// seconds (the same words, white space aside): taken away once told. One `lstat` where the deck noted nothing.
pub fn deck_typed(name: &str, prompt: &str, now: f64) -> bool {
    let f = typed_file(name);
    let Ok(m) = std::fs::symlink_metadata(&f) else {
        return false;
    };
    let when = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0.0, |d| d.as_secs_f64());
    let said = if m.is_file() && m.len() <= 4096 {
        std::fs::read_to_string(&f).ok()
    } else {
        None
    };
    let _ = std::fs::remove_file(&f);
    let Some(said) = said.filter(|_| (now - when).abs() <= TYPED_FOR) else {
        return false;
    };
    !said.is_empty() && said == py::squash(prompt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_each_agent_is_one_of_ours() {
        for w in [
            "rate_limit",
            "authentication_failed",
            "oauth_org_not_allowed",
            "account_on_hold",
            "billing_error",
            "invalid_request",
            "model_not_found",
            "server_error",
            "max_output_tokens",
            "cloud_credential_error",
            "unknown",
            "something new",
        ] {
            assert!(KINDS.contains(&claude_kind(w)), "{w}");
        }
        assert_eq!(
            codex_word(Some(&json!("usage_limit_exceeded"))),
            "usage_limit_exceeded"
        );
        assert_eq!(
            codex_word(Some(
                &json!({"response_stream_disconnected": {"http_status_code": 500}})
            )),
            "response_stream_disconnected"
        );
        assert_eq!(codex_word(Some(&json!({"a": 1, "b": 2}))), "");
        assert_eq!(codex_word(Some(&json!([1]))), "");
        assert_eq!(codex_word(None), "");
        assert_eq!(
            one_line(&format!("a\n\tb\u{7}c {}", "x".repeat(400)))
                .chars()
                .count(),
            TEXT_MOST
        );
    }

    #[test]
    fn a_version_is_told_and_compared() {
        assert_eq!(version_of("2.1.234 (Claude Code)"), Some([2, 1, 234]));
        assert_eq!(at_least("2.1.234 (Claude Code)", AUTO_FROM), Some(true));
        assert_eq!(at_least("2.1.233", AUTO_FROM), Some(false));
        assert_eq!(at_least("2.10.0", AUTO_FROM), Some(true));
        assert_eq!(at_least("v2", AUTO_FROM), None);
    }
}
