//! The person's setup command for a repository's new worktrees: run in a new session's own terminal before its agent
//! starts, its end known to the deck.
//!
//! **The person's, never the repository's.** One command line per repository (by its main checkout's real path), set
//! on the deck and kept in the settings (`worktree_setup`: `{"<main checkout>": "<command>"}`), never read from a file
//! of the repository: a repository's file is the repository's word, and a session that can write the repository could
//! change what runs. It is set on the form that starts a new session (shown only when a worktree is asked for) and
//! under Settings → Terminals, where it can be read and cleared.
//!
//! **Where it runs.** In the new session's own terminal, in the worktree's folder, before the agent: the terminal has
//! the person's environment (the service has neither their PATH nor their language), and what it prints is where they
//! would look. The terminal runs this program (`sturnus worktree-setup`, `setup_main`), which runs the command with the
//! shell `SHELL` names (else `/bin/sh`), writes how it ended, then becomes the agent (`exec`: the same process, so the
//! deck knows the agent by the mark its terminal was opened with, as it knows any other). The agent starts whether the
//! command succeeded or not; Ctrl-C at the terminal ends the command, not the start (this program takes it so from its
//! first moment on, before anything else it does).
//!
//! **While it runs, the session runs.** No agent is in the terminal yet, so no session is seen there; what the deck
//! sees for sure is this program's own process, by its word and the mark the terminal was opened with (`wrappers`).
//! For as long as that is there, the session is at work: for a team (`Keep::preparing`, read by `team_standing`, so
//! that a piece is not taken for lost and given to a second session in the same worktree), on the page (its card, made
//! again from the record after the deck starts anew), and it is not gone on with a second time. Stopping it (the
//! person's stop or archive, a team's rest or stop) ends this process first and then what it started, so that no agent
//! starts after it (`Keep::stop_setup`). It may run `MOST_SECONDS` (30 minutes) at most: past them the deck ends it the
//! same way, the agent is not started, and the failure is said (`Keep::setups_pass`, at each pass of the deck's clock).
//!
//! **Never beside its agent.** This program becomes the agent when the command ends (`exec`), so the two are never
//! there together: where the deck sees the session's agent running (`Keep::kept_live`, the word the page's row and Stop
//! go by), a process that looks like this one is not the session's setup, whoever started it (a session can start
//! `sturnus worktree-setup` itself, with its own mark or one read from another agent's environment). Its setup is then
//! taken to have ended (`Keep::agent_runs`): with the code its terminal wrote, else with none known, once, and nothing
//! said. So a stop always stops the agent, Merge and Continue wait on the agent alone, and the bound of 30 minutes ends
//! nothing and says nothing while the agent runs. What is left to such a process is the time after the session's own
//! agent ended, should the deck not have seen that agent with its setup still open: a card that says "setting up", and
//! Merge and Continue refused until the 30 minutes are over.
//!
//! **Its end, known to the deck.** The code is written to a file of the deck's cache named by the terminal's mark
//! (`code_file`), outside the worktree; the deck reads it when the session's page is asked for (`said`) or at its
//! clock's next pass, keeps it in the record (`kept_setup`, beside the store's own tables, made when first there is
//! something to keep) and says a failure in one line on that page. Success is not announced. What the record keeps is
//! what the deck knows from then on (`done`): the file is taken away once read. What a session could forge: any
//! program of the person's, the agent of that session among them, can write that file (the cache is the person's) or
//! the record, and so make a failure read as success or the other way round. Nothing trusts the code beyond showing it.
//!
//! It runs only for a session the deck starts in a worktree just made (`sturnus_base::carry::taken`: the person's own,
//! a team's pieces and the ones that plan and accept, a session started by a session through the same function), never
//! for the tree a team's check runs on (the check is a command of the person's already, and does its own preparing),
//! and never when a session goes on. With no command set, the terminal is given what it was always given.

use std::collections::HashMap;
use std::io::Read;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;

use serde_json::{Map, Value, json};
use sturnus_base::{Lang, now, paths, py, py_len, py_slice, tx};
use sturnus_store::Book;
use sturnus_terms::Procs;

use super::Keep;
use crate::config::Config;
use crate::sessions::world::{One, end_all};
use crate::sessions::{has, text_at};
use crate::util::tilde;

/// The settings' key: the main checkout's real path -> its command line.
pub const KEY: &str = "worktree_setup";
/// The longest command line that is kept, in characters.
pub const MOST: usize = 1000;
/// The word this program is started with in the terminal.
pub const WORD: &str = "worktree-setup";
/// The longest a setup command may run, in seconds (30 minutes): past it the deck ends it and what it started, and the
/// agent is not started (`Keep::setups_pass`).
pub const MOST_SECONDS: f64 = 1800.0;

// (how the record keeps an end the deck saw itself, no code having come from the terminal: below 0, where no program's
// exit code is)
/// Ended by the deck past `MOST_SECONDS`: said as a failure.
const LATE: i64 = -1;
/// Ended with its session, stopped by the person or a team: nothing more to say than that stop.
const STOPPED: i64 = -2;
/// Gone without writing how it ended (its terminal closed, the machine started anew), or its agent seen running with
/// no code written: nothing to say.
const LOST: i64 = -3;
/// Seconds a setup kept in the record may go without its process before it is taken for gone (its terminal is opened
/// just after it is kept).
const UNSEEN_FOR: f64 = 120.0;

// kept_setup: the setup command run before a session's agent (the command as it ran, the terminal's mark, when), and
// how it ended once the deck has read it (null before). One row a session: the last.
const TABLE: &str = "CREATE TABLE IF NOT EXISTS kept_setup (kept TEXT PRIMARY KEY, cmd TEXT NOT NULL, mark TEXT NOT NULL, at REAL NOT NULL, code INTEGER)";

/// A command line as the person wrote it, looked at: '' to have none; Err, in words, for what cannot be one.
pub fn checked(text: &str) -> Result<String, String> {
    let cmd = py::strip(text).to_string();
    if cmd.chars().any(|c| c.is_control() && c != '\t') {
        return Err(tx(
            "准备命令只能是一行：换行和控制字符都不行",
            "The setup command is one line: no line breaks or control characters",
        )
        .into());
    }
    if py_len(&cmd) > MOST {
        return Err(tx(
            &format!("准备命令太长了：最多 {MOST} 个字"),
            &format!("The setup command is too long: {MOST} characters at most"),
        )
        .into());
    }
    Ok(cmd.replace('\t', " "))
}

/// The setups set, by main checkout.
fn all(cfg: &Value) -> Map<String, Value> {
    cfg.get(KEY)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// The command set for the repository whose main checkout is ROOT; '' for none.
pub fn setup_for(cfg: &Value, root: &str) -> String {
    all(cfg)
        .get(root)
        .and_then(Value::as_str)
        .map(|s| s.to_string())
        .unwrap_or_default()
}

/// The command for ROOT set to CMD, or taken away ('').
pub fn remember(cfg: &Config, root: &str, cmd: &str) -> std::io::Result<()> {
    // (one change at a time: each reads the whole and writes it back)
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut map = all(&cfg.all());
    if cmd.is_empty() {
        if map.shift_remove(root).is_none() {
            return Ok(());
        }
    } else {
        map.insert(root.to_string(), cmd.into());
    }
    let mut patch = Map::new();
    patch.insert(KEY.into(), Value::Object(map));
    cfg.set_saved(patch)
}

/// The setups as the page lists them, by main checkout: [{repo, show, setup}].
pub fn view(cfg: &Value) -> Vec<Value> {
    let mut rows: Vec<(String, String)> = all(cfg)
        .into_iter()
        .filter_map(|(k, v)| {
            v.as_str()
                .filter(|v| !v.is_empty())
                .map(|v| (k, v.to_string()))
        })
        .collect();
    rows.sort();
    rows.into_iter()
        .map(|(repo, setup)| json!({"repo": repo, "show": tilde(&repo), "setup": setup}))
        .collect()
}

// ---------- in the terminal ----------

/// Where the terminal opened with MARK writes how its setup ended: the deck's cache, never the worktree. None for a
/// mark that is not one the deck makes.
pub fn code_file(mark: &str) -> Option<PathBuf> {
    (!mark.is_empty() && mark.len() <= 64 && mark.bytes().all(|c| c.is_ascii_hexdigit()))
        .then(|| paths::cache().join("setups").join(mark))
}

/// Whether the setup of the terminal opened with MARK has ended, as far as the deck knows: how it ended is kept in the
/// record (and the terminal's file taken away then), or the terminal has written it.
pub fn done(book: &Book, mark: &str) -> bool {
    code_file(mark).is_some_and(|f| f.exists())
        || book
            .read(|c| {
                Ok(there(c)?
                    && sturnus_store::one(
                        c,
                        "SELECT 1 AS done FROM kept_setup WHERE mark = ? AND code IS NOT NULL",
                        [mark],
                    )?
                    .is_some())
            })
            .unwrap_or(false)
}

/// Whether the process P is this program running a terminal's setup command, by its word: it becomes the agent once that
/// has ended.
pub fn is_wrapper(a: &dyn Procs, p: i64) -> bool {
    let args = a.proc_args(p);
    args.is_some_and(|args| args.get(1).map(String::as_str) == Some(WORD))
}

/// The processes still running the setup command of the terminals opened with MARKS, by mark: this program by its word,
/// with the mark the terminal was opened under in its environment. Once it has become the agent it is that no longer.
pub fn wrappers(a: &dyn Procs, marks: &[&str]) -> HashMap<String, Vec<i64>> {
    let mut out: HashMap<String, Vec<i64>> = HashMap::new();
    if marks.is_empty() {
        return out;
    }
    for p in a.pids().into_iter().filter(|p| is_wrapper(a, *p)) {
        if let Some(m) = a
            .proc_env(p)
            .get("STURNUS_NEW")
            .filter(|m| marks.contains(&m.as_str()))
        {
            out.entry(m.clone()).or_default().push(p);
        }
    }
    out
}

/// The folder for the codes made (only the person's to read), and what an earlier one left there a week ago taken away.
pub fn prepare() {
    let dir = paths::cache().join("setups");
    if py::makedirs(&dir, 0o700).is_err() {
        return;
    }
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(7 * 86400);
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        if e.metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|at| at < old)
        {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// What a terminal runs for an agent whose words are ARGV, with the setup command CMD before it, its end written to
/// FILE: this program, by its word, then the agent's own words unchanged.
pub fn wrapped(cmd: &str, file: &str, argv: Vec<String>) -> Vec<String> {
    let me = std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "sturnus".into());
    let lang = match sturnus_base::lang::lang_now() {
        Lang::En => "en",
        Lang::Zh => "zh",
    };
    let mut out = vec![me, WORD.into(), lang.into(), file.into(), cmd.into()];
    out.extend(argv);
    out
}

/// `sturnus worktree-setup LANG FILE COMMAND AGENT…`, as a new session's terminal runs it (never a person): COMMAND
/// run by the shell, how it ended written to FILE, then this process becomes AGENT. Returns only when the agent could
/// not be started.
pub fn setup_main(args: &[String]) -> i32 {
    // (Ctrl-C at the terminal ends the command, never this: taken so before anything else is done, so that no moment is
    // left in which it would end this and no agent start. The command and the agent get the terminal's own way back)
    // SAFETY: signal only sets how this process takes two signals.
    let was = unsafe {
        (
            libc::signal(libc::SIGINT, libc::SIG_IGN),
            libc::signal(libc::SIGQUIT, libc::SIG_IGN),
        )
    };
    let [lang, file, cmd, argv @ ..] = args else {
        eprintln!("sturnus {WORD}: started by the deck in a new session's terminal, not by hand");
        return 2;
    };
    if argv.is_empty() {
        eprintln!("sturnus {WORD}: no agent to start");
        return 2;
    }
    sturnus_base::lang::set_work_lang(if lang == "en" { Lang::En } else { Lang::Zh });
    println!(
        "{}",
        tx(
            &format!("Sturnus：agent 开始前，先跑这个仓库的准备命令：{cmd}"),
            &format!("Sturnus: before the agent starts, this repository's setup command: {cmd}"),
        )
    );
    let code = run(cmd, was);
    write_code(file, code);
    if code != 0 {
        println!(
            "{}",
            tx(
                &format!("Sturnus：准备命令以 {code} 结束。agent 照样开始。"),
                &format!(
                    "Sturnus: the setup command ended with {code}. The agent starts all the same."
                ),
            )
        );
    }
    // (the agent takes Ctrl-C as the terminal gave it to this)
    // SAFETY: putting back how this process took the two signals when it started.
    unsafe {
        libc::signal(libc::SIGINT, was.0);
        libc::signal(libc::SIGQUIT, was.1);
    }
    let e = Command::new(&argv[0]).args(&argv[1..]).exec();
    eprintln!("sturnus: {}: {e}", argv[0]);
    127
}

/// How the terminal had this process take Ctrl-C and Ctrl-\ before it took them otherwise.
type Was = (libc::sighandler_t, libc::sighandler_t);

/// The command run by the person's shell, in this terminal, which takes Ctrl-C as the terminal gave it (WAS): how it
/// ended (128 and the signal's number for one a signal ended, 127 for one that could not be started).
fn run(cmd: &str, was: Was) -> i32 {
    let sh = std::env::var("SHELL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/bin/sh".into());
    let mut c = Command::new(&sh);
    c.arg("-c").arg(cmd);
    // SAFETY: between fork and exec only signal is called, which may be: it sets how the child takes two signals.
    unsafe {
        c.pre_exec(move || {
            libc::signal(libc::SIGINT, was.0);
            libc::signal(libc::SIGQUIT, was.1);
            Ok(())
        });
    }
    let mut child = match c.spawn() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("sturnus: {sh}: {e}");
            return 127;
        }
    };
    match child.wait() {
        Ok(st) => st.code().unwrap_or_else(|| 128 + st.signal().unwrap_or(0)),
        Err(_) => 127,
    }
}

/// CODE written to FILE whole or not at all (a file of this process's own beside it, renamed over it).
fn write_code(file: &str, code: i32) {
    let f = std::path::Path::new(file);
    if let Some(dir) = f.parent() {
        let _ = py::makedirs(dir, 0o700);
    }
    let tmp = format!("{file}.{}.tmp", std::process::id());
    if std::fs::write(&tmp, format!("{code}\n")).is_ok() && std::fs::rename(&tmp, f).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

// ---------- in the record ----------

/// The setup command CMD run before the agent of the session KID, in the terminal opened with MARK.
pub fn keep(book: &Book, kid: &str, cmd: &str, mark: &str) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute(TABLE, [])?;
        // (of sessions deleted since: nothing to keep for them)
        c.execute(
            "DELETE FROM kept_setup WHERE kept NOT IN (SELECT id FROM kept)",
            [],
        )?;
        c.execute(
            "INSERT OR REPLACE INTO kept_setup (kept, cmd, mark, at, code) VALUES (?, ?, ?, ?, NULL)",
            rusqlite::params![kid, cmd, mark, now()],
        )?;
        Ok(())
    })?;
    Ok(())
}

/// Whether the record has the table of setups yet (made when first there is something to keep).
fn there(c: &rusqlite::Connection) -> anyhow::Result<bool> {
    Ok(sturnus_store::one(
        c,
        "SELECT 1 AS there FROM sqlite_master WHERE type = 'table' AND name = 'kept_setup'",
        [],
    )?
    .is_some())
}

/// A setup as the record keeps it: the session, the command, the terminal's mark, when it was started, how it ended
/// (None: not known to have ended).
pub struct Setup {
    pub kid: String,
    pub cmd: String,
    pub mark: String,
    pub at: f64,
    pub code: Option<i64>,
}

fn setup_of(r: &Map<String, Value>) -> Setup {
    Setup {
        kid: text_at(r, "kept").to_string(),
        cmd: text_at(r, "cmd").to_string(),
        mark: text_at(r, "mark").to_string(),
        at: r.get("at").and_then(Value::as_f64).unwrap_or(0.0),
        code: r.get("code").and_then(Value::as_i64),
    }
}

/// The setup run before the agent of the session KID, as kept; None when none ran.
fn kept_for(book: &Book, kid: &str) -> anyhow::Result<Option<Setup>> {
    book.read(|c| {
        if !there(c)? {
            return Ok(None);
        }
        Ok(sturnus_store::one(
            c,
            "SELECT kept, cmd, mark, at, code FROM kept_setup WHERE kept = ?",
            [kid],
        )?
        .map(|r| setup_of(&r)))
    })
}

/// The setups not known to have ended.
pub fn open(book: &Book) -> anyhow::Result<Vec<Setup>> {
    book.read(|c| {
        if !there(c)? {
            return Ok(vec![]);
        }
        Ok(sturnus_store::dicts(
            c,
            "SELECT kept, cmd, mark, at, code FROM kept_setup WHERE code IS NULL ORDER BY at",
            [],
        )?
        .iter()
        .map(setup_of)
        .collect())
    })
}

/// The setups that run now in terminals the deck has no card for among SHOWN (the terminals' marks: it started anew
/// since it opened them): (the terminal's mark, its card's makings, as `Keep::started` puts them). What one that ended
/// meanwhile wrote is read and kept instead.
pub fn unshown(
    book: &Book,
    a: &dyn Procs,
    shown: &std::collections::HashSet<String>,
) -> anyhow::Result<Vec<(String, Map<String, Value>)>> {
    let mut look = vec![];
    for k in open(book)?.into_iter().filter(|k| !shown.contains(&k.mark)) {
        match code_file(&k.mark).and_then(|f| read_code(&f)) {
            Some(n) => {
                end_kept(book, &k.kid, &k.mark, n)?;
            }
            None => look.push(k),
        }
    }
    if look.is_empty() {
        return Ok(vec![]);
    }
    let marks: Vec<&str> = look.iter().map(|k| k.mark.as_str()).collect();
    let running = wrappers(a, &marks);
    let mut out = vec![];
    for k in look.iter().filter(|k| running.contains_key(&k.mark)) {
        let Some(r) = book.get(&k.kid)? else {
            continue;
        };
        let (name, title, folder) = (
            text_at(&r, "name"),
            text_at(&r, "title"),
            text_at(&r, "folder"),
        );
        let name = if !name.is_empty() {
            name.to_string()
        } else if !title.is_empty() {
            sturnus_store::line(title, 24)
        } else {
            py::basename(folder)
        };
        let card = json!({"kind": text_at(&r, "kind"), "name": name, "cwd": folder, "at": k.at, "kept": k.kid,
                          "setup": k.cmd});
        if let Value::Object(card) = card {
            out.push((k.mark.clone(), card));
        }
    }
    Ok(out)
}

/// How the setup of the session KID, in the terminal opened with MARK, ended: kept, when nothing was kept of it yet
/// (what the terminal wrote is taken away: the record is what is known from now on). Whether it was kept now.
fn end_kept(book: &Book, kid: &str, mark: &str, code: i64) -> anyhow::Result<bool> {
    let n = book.tx(|c| {
        Ok(c.execute(
            "UPDATE kept_setup SET code = ? WHERE kept = ? AND mark = ? AND code IS NULL",
            rusqlite::params![code, kid, mark],
        )?)
    })?;
    if let Some(f) = code_file(mark) {
        let _ = std::fs::remove_file(f);
    }
    Ok(n > 0)
}

/// How the setup command of the session KID ended, when it failed: {cmd, code}, and `late` (the bound, in minutes) for
/// one the deck ended past `MOST_SECONDS`; None when none ran, it succeeded, it was stopped with its session, or it has
/// not ended yet. What the terminal wrote is read here the first time, and kept.
pub fn said(book: &Book, kid: &str) -> anyhow::Result<Option<Value>> {
    let Some(k) = kept_for(book, kid)? else {
        return Ok(None);
    };
    let mut code = k.code;
    if code.is_none()
        && let Some(n) = code_file(&k.mark).and_then(|f| read_code(&f))
    {
        end_kept(book, kid, &k.mark, n)?;
        code = Some(n);
    }
    Ok(match code {
        Some(LATE) => {
            Some(json!({"cmd": k.cmd, "code": LATE, "late": (MOST_SECONDS / 60.0) as i64}))
        }
        Some(c) if c > 0 => Some(json!({"cmd": k.cmd, "code": c})),
        _ => None,
    })
}

/// The code a terminal wrote, when it is one (an exit code: never below 0, where the deck keeps its own).
fn read_code(f: &std::path::Path) -> Option<i64> {
    let mut text = String::new();
    std::fs::File::open(f)
        .ok()?
        .take(32)
        .read_to_string(&mut text)
        .ok()?;
    text.trim().parse().ok().filter(|n: &i64| *n >= 0)
}

/// A command as it is said in a line: cut to 120 characters.
fn short(cmd: &str) -> String {
    if py_len(cmd) > 120 {
        format!("{}…", py_slice(cmd, 0, 120))
    } else {
        cmd.to_string()
    }
}

// ---------- running, stopped, ended at the bound ----------

impl Keep {
    /// The processes that run the setup command of the session KID now, before its agent (`wrappers`); none when no
    /// setup of it runs, or when its agent runs (`agent_runs`). A session whose setup command runs is a session that
    /// runs.
    pub fn preparing(&self, kid: &str) -> Vec<i64> {
        let Ok(Some(k)) = kept_for(&self.book, kid) else {
            return vec![];
        };
        // (one whose setup could not be marked ended is still one whose agent runs)
        if k.code.is_some() || self.agent_runs(&k).unwrap_or(true) {
            return vec![];
        }
        wrappers(&*self.terms.a, &[&k.mark])
            .remove(&k.mark)
            .unwrap_or_default()
    }

    /// Whether the agent of the session whose setup K the record still has open runs, as the page's row and Stop see
    /// it (`kept_live`). Where it does, its setup has ended (this program became the agent) and a process that looks
    /// like it is not that setup: K is closed, with the code its terminal wrote, else with none known (`LOST`: not
    /// late, not stopped, and nothing said), once. The card of a session that starts is no agent: it is there because
    /// this program is. (Fixed after 0.62.0: it was taken for one, so a setup counted as ended at the clock's first
    /// pass, its bound held for nothing, and a stop found nothing to end.)
    fn agent_runs(&self, k: &Setup) -> anyhow::Result<bool> {
        if self.kept_live(&k.kid).is_none_or(|s| has(&s, "starting")) {
            return Ok(false);
        }
        let code = code_file(&k.mark)
            .and_then(|f| read_code(&f))
            .unwrap_or(LOST);
        end_kept(&self.book, &k.kid, &k.mark, code)?;
        Ok(true)
    }

    /// The setup command of the session KID ended while it runs, with what it started: the agent after it does not
    /// start, and the session is closed for WHY, as `stop` closes one (stopped in the record). None when no setup of it
    /// runs, or its agent does (`agent_runs`: that is for `stop` to end); Some(false) in a deck to try things on, which
    /// ends nothing (as `stop`); Some(true) when it was ended.
    pub fn stop_setup(&self, kid: &str, why: &str) -> anyhow::Result<Option<bool>> {
        let Some(k) = kept_for(&self.book, kid)?.filter(|k| k.code.is_none()) else {
            return Ok(None);
        };
        if self.agent_runs(&k)? {
            return Ok(None);
        }
        let tops = wrappers(&*self.terms.a, &[&k.mark])
            .remove(&k.mark)
            .unwrap_or_default();
        if tops.is_empty() {
            return Ok(None);
        }
        if paths::dry() {
            let title = self.title_of(kid);
            self.sessions.note(
                tx(
                    &format!("（试用，没有真的结束）{title}"),
                    &format!("(trial, nothing was really ended) {title}"),
                ),
                true,
            );
            return Ok(Some(false));
        }
        if !self.end_setup(kid, &k.mark, &tops) {
            return Ok(None); // (it has ended just now: what became of it is an agent to stop)
        }
        end_kept(&self.book, kid, &k.mark, STOPPED)?;
        self.book.close(kid, why, None)?;
        self.sessions.launched_over(&k.mark);
        Ok(Some(true))
    }

    /// The session KID's title, as the record keeps it ('' for none).
    fn title_of(&self, kid: &str) -> String {
        self.book
            .get(kid)
            .ok()
            .flatten()
            .map(|r| text_at(&r, "title").to_string())
            .unwrap_or_default()
    }

    /// The processes TOPS, which run the setup command of the session KID in the terminal opened under MARK, ended with
    /// what they started; whether any was. One that has ended its command meanwhile is an agent by now, or about to be:
    /// it is left alone.
    fn end_setup(&self, kid: &str, mark: &str, tops: &[i64]) -> bool {
        let a = &*self.terms.a;
        let born = |p: &i64| Some((*p, a.proc(*p)?.2));
        let tops: Vec<One> = tops.iter().filter_map(born).collect();
        let its = |p| a.proc_env(p).get("STURNUS_NEW").is_some_and(|m| m == mark);
        let ended = || code_file(mark).and_then(|f| read_code(&f)).is_some();
        let runs = |p| is_wrapper(a, p) && its(p) && !ended();
        let told = end_all(a, &*self.kill, &tops, &runs);
        self.goes(kid, &told);
        !told.is_empty()
    }

    /// One pass of the deck's clock at NOW over the setups not known to have ended: one that runs past `MOST_SECONDS`
    /// is ended with what it started, its agent does not start, the session is closed and the failure is said (on the
    /// deck's line now, and on the session's page); the end of one that ended by itself is read and kept, as the
    /// session's page reads it; one whose agent runs has ended (`agent_runs`), and nothing is ended, closed or said for
    /// that session; one whose process has not been there for a while (its terminal closed, the machine started anew)
    /// is taken for gone, and looked for no more. A deck to try things on ends nothing. Returns the sessions whose setup
    /// it ended.
    pub fn setups_pass(&self, now: f64) -> anyhow::Result<Vec<String>> {
        let rows = open(&self.book)?;
        if rows.is_empty() {
            return Ok(vec![]);
        }
        let marks: Vec<&str> = rows.iter().map(|k| k.mark.as_str()).collect();
        let running = wrappers(&*self.terms.a, &marks);
        let mut out = vec![];
        for k in &rows {
            if let Some(n) = code_file(&k.mark).and_then(|f| read_code(&f)) {
                end_kept(&self.book, &k.kid, &k.mark, n)?;
                continue;
            }
            if self.agent_runs(k)? {
                continue;
            }
            match running.get(&k.mark) {
                Some(tops) if now - k.at > MOST_SECONDS && !paths::dry() => {
                    if !self.end_setup(&k.kid, &k.mark, tops)
                        || !end_kept(&self.book, &k.kid, &k.mark, LATE)?
                    {
                        continue;
                    }
                    self.book.close(&k.kid, "ended", None)?;
                    self.sessions.launched_over(&k.mark);
                    let title = self.title_of(&k.kid);
                    let (m, cmd) = ((MOST_SECONDS / 60.0) as i64, short(&k.cmd));
                    self.sessions.note(
                        tx(
                            &format!("「{title}」的准备命令跑了超过 {m} 分钟，结束了它，agent 没有开始：{cmd}"),
                            &format!("“{title}”: the setup command ran more than {m} minutes and was ended; its agent did not start: {cmd}"),
                        ),
                        false,
                    );
                    out.push(k.kid.clone());
                }
                Some(_) => {}
                None if now - k.at > UNSEEN_FOR => {
                    end_kept(&self.book, &k.kid, &k.mark, LOST)?;
                }
                None => {}
            }
        }
        if !out.is_empty() {
            self.kept_refresh()?; // (their rows in the list were made with the cards that have gone)
        }
        Ok(out)
    }
}
