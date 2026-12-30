//! `amail` and usage: each command counted, and `amail usage`.
//!
//! **Counted.** While the plugin keeps its marker in the mail home (`usage/on`) fresh, each `amail` appends one line
//! to `usage/amail.log` there: the time, and the words it was run with as `names::amail_name` takes them (its first
//! word, and its second where that is one of a fixed list; never an argument). The marker is a heartbeat: each pass of
//! the plugin touches it, and one not touched within `MARKER_FRESH` seconds counts nothing (a deck that is gone, a
//! plugin that is off; `amail` takes away one stale by more than a day). The file is this user's alone (0600), never
//! written through a link, and never over `LINES_MOST` bytes (past them nothing is appended). An `amail` that cannot
//! write it goes on as if nothing were. The plugin folds the lines into its table at each pass and empties the file
//! (`fold`): what is in it is read again by the words it may hold, each line on its own, and the file goes only once
//! its lines are in the record.
//!
//! **`amail usage [--days N]`.** The same lists as 简报's section, as plain text, for a session asked to make Sturnus
//! better: asked of the deck through the mail home (`sturnus_mail::answered`), as `amail team list` is.
//!
//! **`amail usage spend [--days N] [--by project|session|model] [--here] [--json]`.** What the agents' work cost
//! (tokens, and an estimate at the API's list price) by project, session, model and sub-agent, as the block 「费用」
//! shows it: so that an agent can see what its own project and session cost. `--here`: the project of the folder it is
//! run in only. Its answer says in its first line that it is data.
//!
//! **`amail usage active [--by day|week] [--agent claude|codex] [--of DAY] [--json]`.** How much of each day or week
//! the agents were at work, as the panel 「活动」 on 总览 shows it, and where the hours of the last one (or of DAY's)
//! went. Data too, and says so.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};
use sturnus_mail::answered::{self, Failed};

use super::store::Count;
use super::{
    FOLDER, KEEP_DAYS, LINES, LINES_MOST, MARKER, MARKER_FRESH, OFF, USAGE, day_of, names,
};

/// The kind of question `amail usage` asks the deck.
pub const ASKED: &str = "usage";

/// How long `amail usage` waits for the deck's answer once it has the question.
const ANSWERED_WITHIN: Duration = Duration::from_secs(20);

pub const HELP: &str = "  amail usage [--days N]      which parts of Sturnus are used, how often and for how long (views of its pages,
                              the person's actions, the amail words sessions use; names and numbers only, kept on
                              this machine): for a session asked to make Sturnus better. N: 7, 30 (the default) or
                              any number of days up to 400; all: everything kept
  amail usage spend [--days N] [--by project|session|model] [--here] [--json]
                              what the agents' work cost: tokens, the cache's hit rate and an estimate at the API's
                              list price, by project, session, model and sub-agent, read from the agents' own files
                              on this machine. --here: this folder's project only; --json: as data
  amail usage active [--by day|week] [--agent claude|codex] [--of YYYY-MM-DD] [--json]
                              how much of each of the last days (or weeks) the agents were at work: the hours with
                              one at work and all their hours, the longest stretch, how many at once; the person's
                              time beside theirs, and the hours they worked by themselves; where the hours of the
                              last one (or of the one named) went, by project and session; which hours are usually
                              free, and what is left of the week's allowance at this pace";

const USE: &str = "usage: amail usage [--days N|all]
       amail usage spend [--days N|all] [--by project|session|model] [--here] [--json]
       amail usage active [--by day|week] [--agent claude|codex] [--of YYYY-MM-DD] [--json]
Which parts of Sturnus are used, how often and for how long: the views of its pages (times opened, time before the
person), the person's actions, the amail words sessions use, how what was said to the bot ended, and what is rarely
or never used. Names and numbers only; counted and kept on this machine, sent nowhere.
spend: what the agents' work cost, read from their own conversation files on this machine (tokens, models, sessions,
folders; nothing they said): the estimated cost at the API's list price, the tokens and the cache's hit rate, by
project, by session (the ten that cost most, or all with --by session), by model, and how much was sub-agents'.
--here: only the project of the folder it is run in. --json: the same as data. N: 30 by default.
active: when the agents were at work, read from the same files (times only): the last 14 days, or 8 weeks by their
Mondays, and where the hours of the last of them went (of another: --of, its day as listed). Beside them the
person's own time, told from when they said something and when a page of Sturnus was before them.";

fn me_uid() -> u32 {
    // SAFETY: geteuid cannot fail.
    unsafe { libc::geteuid() }
}

/// HOME's folder of the plugin, when it is a folder of this user's (not a link): None else.
fn own_folder(home: &Path) -> Option<PathBuf> {
    let d = home.join(FOLDER);
    let m = std::fs::symlink_metadata(&d).ok()?;
    (m.is_dir() && m.uid() == me_uid()).then_some(d)
}

/// The same, made for this user alone where there is none yet.
fn made_folder(home: &Path) -> std::io::Result<PathBuf> {
    let d = home.join(FOLDER);
    if std::fs::symlink_metadata(&d).is_err() {
        sturnus_mail::makedirs(&d, 0o700)?;
    }
    own_folder(home).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("{} is not a folder of this user's own", d.display()),
        )
    })
}

/// Whether the plugin counts `amail` now: its marker is in HOME, and was touched within `MARKER_FRESH` seconds (by
/// this machine's clock, either way).
pub fn counting(home: &Path) -> bool {
    own_folder(home).is_some_and(|d| {
        std::fs::symlink_metadata(d.join(MARKER))
            .is_ok_and(|m| m.is_file() && m.uid() == me_uid() && fresh(&m))
    })
}

/// How long ago what M is of was touched (either way of now, by this machine's clock); None where that is not known.
fn age(m: &std::fs::Metadata) -> Option<Duration> {
    let t = m.modified().ok()?;
    Some(match SystemTime::now().duration_since(t) {
        Ok(d) => d,
        Err(e) => e.duration(),
    })
}

/// Whether what M is of was touched within `MARKER_FRESH` seconds of now.
fn fresh(m: &std::fs::Metadata) -> bool {
    age(m).is_some_and(|a| a <= Duration::from_secs(MARKER_FRESH))
}

/// A marker that has not been touched for a day past `MARKER_FRESH`, taken away from HOME: it was left by a deck that
/// stopped, or that began with the plugin switched off and so never takes it away itself. One less stale is left as
/// it is (it counts nothing either way), and so is anything that is not a file of this user's own.
pub fn stale_away(home: &Path) {
    let Some(d) = own_folder(home) else {
        return;
    };
    let marker = d.join(MARKER);
    let stale = std::fs::symlink_metadata(&marker).is_ok_and(|m| {
        m.is_file()
            && m.uid() == me_uid()
            && age(&m).is_some_and(|a| a > Duration::from_secs(MARKER_FRESH + 86400))
    });
    if stale {
        let _ = std::fs::remove_file(&marker);
    }
}

/// The marker set (ON) or taken away. Set: the plugin's folder made for this user alone where it is not, the marker
/// a file of its own, touched now (each pass sets it: the heartbeat `counting` looks for).
pub fn mark(home: &Path, on: bool) -> std::io::Result<()> {
    if !on {
        return match own_folder(home) {
            Some(d) => match std::fs::remove_file(d.join(MARKER)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            },
            None => Ok(()),
        };
    }
    let marker = made_folder(home)?.join(MARKER);
    if std::fs::symlink_metadata(&marker).is_ok_and(|m| m.is_file()) {
        return std::fs::OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open(&marker)?
            .set_modified(SystemTime::now());
    }
    let _ = std::fs::remove_file(&marker);
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(&marker)?
        .write_all(b"amail counts itself here while this file is here (sturnus: usage)\n")
}

/// One command of `amail` (ARGS as it was given them) noted in HOME at NOW, while the plugin counts: nothing when it
/// does not, when the command is not counted, or when the line cannot be written.
pub fn note_at(home: &Path, args: &[String], now: f64) {
    let Some(name) = names::amail_name(args) else {
        return;
    };
    if !counting(home) {
        stale_away(home);
        return;
    }
    let Some(d) = own_folder(home) else {
        return;
    };
    let Ok(mut f) = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(d.join(LINES))
    else {
        return;
    };
    let fits = f
        .metadata()
        .is_ok_and(|m| m.is_file() && m.uid() == me_uid() && m.len() < LINES_MOST);
    if fits {
        let _ = f.write_all(format!("{} {name}\n", now.floor() as i64).as_bytes());
    }
}

/// `amail ARGS` begins: the command noted where the plugin counts, and `amail usage` run. Some(the code to end with)
/// when the command was `usage`; None for every other, which goes on as it would.
pub fn amail(args: &[String]) -> Option<i32> {
    // (what is never counted, as the hooks run at every turn, costs no look at the mail home)
    if names::amail_name(args).is_some() {
        note_at(&sturnus_base::paths::mail_home(), args, sturnus_base::now());
    }
    let rest = match args {
        [flag, _, rest @ ..] if flag == "--as" => rest,
        rest => rest,
    };
    if rest.first().map(String::as_str) != Some(USAGE) {
        return None;
    }
    let (said, code) = run(&rest[1..]);
    if !said.is_empty() {
        let _ = if code <= 1 {
            writeln!(std::io::stdout(), "{said}")
        } else {
            writeln!(std::io::stderr(), "{said}")
        };
    }
    Some(code)
}

/// The days `--days` says: 1 to `KEEP_DAYS`, or 0 for all.
fn days_of(args: &[String]) -> Result<i64, String> {
    match args {
        [] => Ok(30),
        [flag, n] if flag == "--days" => match n.as_str() {
            "all" | "0" => Ok(0),
            n => n
                .parse::<i64>()
                .ok()
                .filter(|n| (1..=KEEP_DAYS).contains(n))
                .ok_or_else(|| format!("--days is a number of days from 1 to {KEEP_DAYS}, or all")),
        },
        _ => Err(USE.to_string()),
    }
}

/// What `amail usage spend ARGS` asks: `{spend, days, by, here, json}`.
fn spend_of(args: &[String]) -> Result<Value, String> {
    let (mut days, mut by, mut here, mut as_json) = (30, "", false, false);
    let mut i = 0;
    while i < args.len() {
        match (args[i].as_str(), args.get(i + 1).map(String::as_str)) {
            ("--days", Some(n)) => {
                days = days_of(&["--days".to_string(), n.to_string()])?;
                i += 1;
            }
            ("--by", Some(b @ ("project" | "session" | "model"))) => {
                by = b;
                i += 1;
            }
            ("--by", _) => return Err("--by is project, session or model".into()),
            ("--here", _) => here = true,
            ("--json", _) => as_json = true,
            _ => return Err(USE.to_string()),
        }
        i += 1;
    }
    Ok(json!({"spend": true, "days": days, "by": by, "here": here, "json": as_json}))
}

/// What `amail usage active ARGS` asks, or why it cannot be asked so.
fn active_of(args: &[String]) -> Result<Value, String> {
    let (mut by, mut agent, mut of, mut as_json) = ("day", "", "", false);
    let mut i = 0;
    while i < args.len() {
        let next = args.get(i + 1).map(String::as_str);
        match (args[i].as_str(), next) {
            ("--by", Some(b @ ("day" | "week"))) => by = b,
            ("--by", _) => return Err("--by is day or week".into()),
            ("--agent", Some(a @ ("claude" | "codex"))) => agent = a,
            ("--agent", _) => return Err("--agent is claude or codex".into()),
            ("--of", Some(d)) if a_day(d) => of = d,
            ("--of", _) => return Err("--of is a day as listed, YYYY-MM-DD".into()),
            ("--json", _) => as_json = true,
            _ => return Err(USE.to_string()),
        }
        i += if args[i] == "--json" { 1 } else { 2 };
    }
    Ok(json!({"active": true, "by": by, "agent": agent, "of": of, "json": as_json}))
}

/// Whether S is written as a day is (`YYYY-MM-DD`).
fn a_day(s: &str) -> bool {
    s.len() == 10
        && s.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b'-',
            _ => b.is_ascii_digit(),
        })
}

/// `amail usage ARGS`: what to print, and the code to end with (0 the lists, 2 what cannot be asked so, 3 nobody
/// answered: no deck runs here, or the plugin is off).
pub fn run(args: &[String]) -> (String, i32) {
    if args
        .iter()
        .any(|a| matches!(a.as_str(), "-h" | "--help" | "help"))
    {
        return (USE.to_string(), 0);
    }
    let body = match args.first().map(String::as_str) {
        Some("spend") => spend_of(&args[1..]),
        Some("active") => active_of(&args[1..]),
        _ => days_of(args).map(|days| json!({"days": days})),
    };
    let body = match body {
        Ok(b) => b,
        Err(why) => return (format!("amail: usage: {why}"), 2),
    };
    if !super::builtin().on_in(&sturnus_deck::config::Config::load()) {
        return (
            "amail: usage is switched off (Sturnus's settings, \"The program and its plugins\"): nothing is counted"
                .into(),
            3,
        );
    }
    if sturnus_mail::deck().is_none() {
        return (format!("amail: {}", Failed::NoDeck), 3);
    }
    let cwd = std::env::current_dir()
        .map(|d| d.to_string_lossy().into_owned())
        .unwrap_or_default();
    match answered::ask(
        ASKED,
        "",
        &cwd,
        &body,
        answered::TAKEN_WITHIN,
        ANSWERED_WITHIN,
    ) {
        Ok(v) => said_of(&v),
        Err(f @ Failed::Large) => (format!("amail: {f}"), 2),
        Err(f) => (format!("amail: {f}"), 3),
    }
}

/// What the deck answered, as it is printed: plain whoever wrote it.
pub fn said_of(v: &Value) -> (String, i32) {
    let code = v.get("code").and_then(Value::as_i64).unwrap_or(3) as i32;
    let text: String = v
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .filter(|c| *c == '\n' || !(c.is_control() || unseen(*c)))
        .take(64 << 10)
        .collect();
    match code {
        0 => (text, 0),
        _ => (format!("amail: {text}"), if code == 2 { 2 } else { 3 }),
    }
}

/// Characters that show nothing or turn the reading order, which plain text has no use for: the same ones that are
/// taken out of every name read from an agent's file.
fn unseen(c: char) -> bool {
    crate::spend::read::unseen(c)
}

/// The file of lines being folded in, beside `LINES`.
const TAKING: &str = ".amail.log.taking";

/// What `amail` left in HOME since the last time, as rows (by day and words), given to KEEP, and taken away from there
/// once KEEP has them: the file is moved aside, read, given, and removed, so that what is appended meanwhile is in the
/// next one. When KEEP fails the file stays where it was moved to, and the next fold reads it again first (and alone:
/// what came since waits for the one after). A line is taken only as the words it may hold and at a time within the
/// days kept (NOW the deck's clock); anything else is passed over. How many rows were kept.
pub fn fold(
    home: &Path,
    now: f64,
    keep: impl FnOnce(&[Count]) -> anyhow::Result<()>,
) -> anyhow::Result<usize> {
    let Some(d) = own_folder(home) else {
        return Ok(0);
    };
    let (lines, taking) = (d.join(LINES), d.join(TAKING));
    if std::fs::symlink_metadata(&taking).is_err()
        && (std::fs::symlink_metadata(&lines).is_err() || std::fs::rename(&lines, &taking).is_err())
    {
        return Ok(0);
    }
    let bytes = read_plain(&taking, LINES_MOST + 4096).unwrap_or_default();
    let mut out: HashMap<(String, String), i64> = HashMap::new();
    for line in String::from_utf8_lossy(&bytes).lines() {
        let Some((at, name)) = line.split_once(' ') else {
            continue;
        };
        let Ok(at) = at.parse::<f64>() else {
            continue;
        };
        if !at.is_finite()
            || at < now - KEEP_DAYS as f64 * 86400.0
            || at > now + 86400.0
            || !names::an_amail_name(name)
        {
            continue;
        }
        *out.entry((day_of(at), name.to_string())).or_insert(0) += 1;
    }
    let rows: Vec<Count> = out
        .into_iter()
        .map(|((day, name), times)| Count {
            day,
            kind: "amail".into(),
            name,
            device: String::new(),
            times,
            secs: 0.0,
        })
        .collect();
    keep(&rows)?;
    let _ = std::fs::remove_file(&taking);
    Ok(rows.len())
}

/// When the person switched the plugin off (AT, seconds), kept in HOME until it is on again (None: taken away). The
/// record is told the same, but may be too busy to hold it before this process ends.
pub fn note_off(home: &Path, at: Option<f64>) -> std::io::Result<()> {
    let Some(at) = at else {
        return match own_folder(home).map(|d| std::fs::remove_file(d.join(OFF))) {
            Some(Err(e)) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    };
    let d = made_folder(home)?;
    let (to, new) = (d.join(OFF), d.join(format!("{OFF}.new")));
    let _ = std::fs::remove_file(&new);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(&new)?;
    f.write_all(format!("{at}\n").as_bytes())?;
    std::fs::rename(&new, to)
}

/// When that was, as HOME has it (seconds).
pub fn noted_off(home: &Path) -> Option<f64> {
    let b = read_plain(&own_folder(home)?.join(OFF), 64)?;
    std::str::from_utf8(&b).ok()?.trim().parse().ok()
}

/// What `amail` left in HOME thrown away unread (the counts were cleared).
pub fn throw_away(home: &Path) {
    if let Some(d) = own_folder(home) {
        for f in [LINES, TAKING] {
            let _ = std::fs::remove_file(d.join(f));
        }
    }
}

/// A plain file read whole when it is at most CAP bytes, opened without following a link and without waiting.
fn read_plain(path: &Path, cap: u64) -> Option<Vec<u8>> {
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)
        .ok()?;
    let m = f.metadata().ok()?;
    if !m.is_file() || m.uid() != me_uid() {
        return None;
    }
    let mut b = Vec::new();
    f.take(cap).read_to_end(&mut b).ok()?;
    Some(b)
}
