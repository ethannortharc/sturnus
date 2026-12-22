//! Who asks the deck for one more session (`amail session …`) or for a team (`amail team start`): found out, not
//! taken on its word. (New after 0.49. Before, the deck believed the name a question gave, `--as NAME` or not, and the
//! folder it was written in: a session started by a session started another under its asker's name, asked for one in
//! another repository by changing its folder, and put its starts on another session's count.)
//!
//! - **`amail`'s side** (`asking_session`): the asker is the session `amail` finds for its own process, as `amail
//!   whoami` finds it without `--as`; `--as NAME` is taken only when it names that same session. Where `amail` cannot
//!   tell which session it runs in, it asks nothing. The question carries the asking process's own number (`pid` in
//!   its body: `with_pid`).
//! - **The deck's side** (`Desk::asker_of`), which holds against an older `amail` and a question written by hand: the
//!   asker is a session that runs here, and the process that asked is alive, is amail's own program (`amail_program`:
//!   by the file it runs, as the system gives it, not by the words it was started with), and runs under that
//!   session's agent as the deck knows it (its row's `window_pid` and `pid`). The nearest agent above the asking
//!   process, found as the hooks find the session that started a run (`procs::parent_of`), must be that one: not
//!   another session's, nor an agent no session is known by (a run another session started, a sub-agent). A process
//!   several sessions share (Codex's shared service, which runs every window's threads) tells none of them apart:
//!   refused. A question with no process, one whose process is gone, or one that names another program's (a
//!   long-lived child of a session, its MCP server) is refused.
//! - **Its repository** (`Desk::asker_matter`): the one of the folder the deck knows the session to be in (its
//!   record's, a worktree's being its repository's; else the one its program reports), never where its words went. A
//!   folder a question names serves only to say where in that repository the asker stands.
//! - **No chains** (`Desk::chain_of`): a session started at a session's word, an agent of a team (a piece's, a lead,
//!   one a team told) or a run another session's process started starts neither a session nor a team.
//!
//! What this holds against is a session that asks through `amail` alone. One with a shell can always start an agent
//! by itself, or write a question that names a process of its asker's.

use std::collections::HashMap;

use serde_json::{Value, json};
use sturnus_base::{procs, py};
use sturnus_teams::clip;

use super::{Desk, lock};
use crate::api::Obj;
use crate::kept::by_of;
use crate::know::index::plain_text;
use crate::sessions::{at, over, pid_at};

/// The key of a question's body that carries the number of the process that asked.
pub const PID: &str = "pid";

/// Who asks, as `amail` finds it: the session this process runs in (`whoami` without `--as`), and `--as NAME` only when
/// it names that same session. WHAT: what is asked for, in words ("a session", "a team"). Err: the line to print, to
/// end with 2.
pub fn asking_session(as_name: Option<&str>, what: &str) -> Result<String, String> {
    let me = sturnus_mail::whoami(None)
        .ok()
        .flatten()
        .filter(|n| !n.is_empty());
    let Some(me) = me else {
        return Err(format!(
            "amail: which session this runs in is not found (amail whoami): {what} is asked for by a session, from inside it"
        ));
    };
    match as_name.filter(|n| !n.is_empty()) {
        Some(n) if n != me => Err(format!(
            "amail: a session asks for {what} as itself: this runs in {me}, not {}",
            plain_text(n, 100)
        )),
        _ => Ok(me),
    }
}

/// The programs a question is taken from: amail, which is the program `sturnus` under the name `amail` (a link to it).
pub const AMAIL_PROGRAMS: [&str; 2] = ["amail", "sturnus"];

/// The name of the file the process PID runs, as the system gives it (its executable's path: on macOS the file a link
/// led to, on Linux `/proc/PID/exe`), not the words it was started with, which the process sets itself; '' when it
/// cannot be read (gone, another user's). A file replaced since it was started is still known by its name.
pub fn program_name(pid: i64) -> String {
    let exe = procs::proc_exe(pid);
    let exe = exe.strip_suffix(" (deleted)").unwrap_or(&exe);
    exe.rsplit('/').next().unwrap_or("").to_string()
}

/// Whether the process PID runs amail's own program (`AMAIL_PROGRAMS`, by `program_name`).
pub fn amail_program(pid: i64) -> bool {
    AMAIL_PROGRAMS.contains(&program_name(pid).as_str())
}

/// BODY with the number of this process, the one that asks.
pub fn with_pid(mut body: Value) -> Value {
    if let Value::Object(o) = &mut body {
        o.insert(PID.into(), json!(std::process::id()));
    }
    body
}

/// The session that asked, as the deck found it out.
#[derive(Debug, Clone)]
pub struct Asker {
    /// Its name, as it asked.
    pub name: String,
    /// Its row, as the sessions' part lists it.
    pub row: Obj,
    /// Its id in the record of sessions that last ('' when the record has none).
    pub kept: String,
}

impl Desk {
    /// The session WHO that asked with BODY, found out: it runs here, and the process the question names runs under its
    /// agent and no other's. WHAT: what it asks for, in words ("a session", "a team"). Err: why not, in one line.
    pub(super) fn asker_of(&self, who: &str, body: &Value, what: &str) -> Result<Asker, String> {
        let Some(row) = self.sessions.find_name(who).filter(|s| !over(s)) else {
            return Err(format!(
                "no session called {who} runs here (amail whoami): {what} is started at the word of a session that runs"
            ));
        };
        let Some(pid) = body.get(PID).and_then(Value::as_i64).filter(|p| *p > 1) else {
            return Err(format!(
                "the question names no process that asked it (an amail older than this deck, or a question amail did not write): {what} is asked for with this machine's amail, from inside the asking session"
            ));
        };
        if procs::proc(pid).is_none() {
            return Err(format!(
                "the process that asked ({pid}) is not running: a question is answered while the amail that asked it waits"
            ));
        }
        // (amail's own program, which waits for the answer, not another process under the same agent: a long-lived
        // child of the session, its MCP server, whose number another program could put in a question)
        if !amail_program(pid) {
            let prog = program_name(pid);
            return Err(format!(
                "the process that asked ({pid}) is not amail ({}): {what} is asked for with this machine's amail, from inside the asking session",
                if prog.is_empty() {
                    "its program cannot be read".to_string()
                } else {
                    format!("its program is {}", plain_text(&prog, 100))
                }
            ));
        }
        // (its agent's processes as the deck knows them: its window's, and the one its hooks run under)
        let mine: Vec<i64> = ["window_pid", "pid"]
            .iter()
            .filter_map(|k| pid_at(&row, k))
            .collect();
        if mine.is_empty() {
            return Err(format!(
                "the deck does not know the process of {who} yet (it has not seen its agent run): ask again in a moment"
            ));
        }
        // (every other session's processes by their numbers, as the hooks look for the session that started a run; the
        // asker's own last, so that a process it shares with another is found as its)
        let all = self.sessions.everyone();
        let others: Vec<&Obj> = all
            .iter()
            .filter(|s| !over(s) && at(s, "id") != at(&row, "id"))
            .collect();
        let mut by_pid: HashMap<String, String> = HashMap::new();
        for s in &others {
            for k in ["window_pid", "pid"] {
                if let Some(p) = pid_at(s, k) {
                    by_pid.insert(p.to_string(), py::text(at(s, "name")));
                }
            }
        }
        for p in &mine {
            by_pid.insert(p.to_string(), who.to_string());
        }
        let p = match procs::parent_of(Some(pid), &by_pid) {
            Some((p, _)) if mine.contains(&p) => p,
            Some((_, Some(n))) => {
                return Err(format!(
                    "the process that asked runs under the session {n}, not under {who}: a session asks as itself"
                ));
            }
            Some((p, None)) => {
                return Err(format!(
                    "the process that asked runs under an agent no session here is known by (process {p}: a run another session or a program started), not under {who} itself: such a run asks for nothing"
                ));
            }
            None => {
                return Err(format!(
                    "the process that asked ({pid}) does not run under the agent of {who}: a session asks as itself, from inside it"
                ));
            }
        };
        // (one process several sessions share tells none of them apart: Codex's shared service runs every window's
        // threads, and the commands of each)
        let shared = others.iter().any(|s| {
            ["window_pid", "pid"]
                .iter()
                .any(|k| pid_at(s, k) == Some(p))
        }) || procs::proc_args(p)
            .unwrap_or_default()
            .iter()
            .skip(1)
            .any(|a| a == "app-server");
        if shared {
            return Err(format!(
                "the process of {who} is one several sessions share (Codex's shared service runs the threads of every window): which of them asked cannot be told, so none of them asks for {what}. The person can start one"
            ));
        }
        // (the process the deck knew by that number, not another that has it now)
        if pid_at(&row, "proc") == Some(p)
            && let Some(was) = py::num(at(&row, "pid_at")).filter(|t| *t > 0.0)
            && procs::proc(p).is_some_and(|x| x.2 != 0.0 && (x.2 - was).abs() > 2.0)
        {
            return Err(format!(
                "the process the deck knew as {who}'s has ended (its number is another process's now): ask again in a moment"
            ));
        }
        let kept = py::text(at(&row, "kept"));
        Ok(Asker {
            name: who.to_string(),
            row,
            kept,
        })
    }

    /// The matter of the asker A's own repository: the one of the folder the deck itself knows its session to be in.
    /// That is its record's folder (a worktree's is its repository's); for a session the record does not keep, the
    /// folder its own program reports, as the sessions' part has it (`home`: the folder it was opened in; else `cwd`).
    /// Never where its words went (the record's `went` also counts what tools printed: a session in one repository that
    /// read files of another was taken for that one's, refused in its own folder and given a worktree of the other),
    /// nor anything else a tool's output can move. (Fixed after the first mending.) Err: why not, in one line: its
    /// folder is not known, or it lies in no repository with a matter on the person's desk.
    pub(super) fn asker_matter(&self, a: &Asker) -> anyhow::Result<Result<String, String>> {
        let kept_folder = if a.kept.is_empty() {
            String::new()
        } else {
            self.book
                .get(&a.kept)?
                .map(|k| py::text(py::at(&k, "folder")))
                .unwrap_or_default()
        };
        let folder = [
            kept_folder,
            py::text(at(&a.row, "home")),
            py::text(at(&a.row, "cwd")),
        ]
        .into_iter()
        .find(|f| !f.is_empty())
        .unwrap_or_default();
        if folder.is_empty() {
            return Ok(Err(format!(
                "the deck does not know which folder {} is in (its record names none, nor has its program said one)",
                a.name
            )));
        }
        Ok(self
            .matter_of_folder(&py::realpath(&folder))
            .ok_or_else(|| {
                format!(
                    "{} is in {}, which is in no repository that has a matter on the person's desk (one comes to be once the person has spoken to a session in it)",
                    a.name,
                    clip(&folder, 200)
                )
            }))
    }

    /// Whether the folder FOLDER (as the question gave it) lies in the matter MID: taken as it really is (a link inside
    /// the repository leads nowhere else).
    pub(super) fn folder_in(&self, folder: &str, mid: &str) -> bool {
        let real = py::realpath(folder);
        !folder.is_empty()
            && py::isdir(&real)
            && self.matter_of_folder(&real).as_deref() == Some(mid)
    }

    /// The job of the team the session KID is an agent of (one of its pieces', or its lead): `Some("")` when it is
    /// known to be a team's but not of which (what a team told it, written down; one this deck started for a team
    /// since it began). None when it is no team's.
    pub(super) fn team_of_kept(&self, kid: &str) -> anyhow::Result<Option<String>> {
        if lock(&self.team_began).contains_key(kid) {
            return Ok(Some(String::new()));
        }
        self.book.read(|c| {
            for sql in [
                "SELECT job FROM pieces WHERE by = ? LIMIT 1",
                "SELECT id AS job FROM jobs WHERE lead = ? LIMIT 1",
            ] {
                // (a record no team ever touched has no such table)
                if let Ok(Some(r)) = sturnus_store::one(c, sql, [kid]) {
                    return Ok(Some(py::text(py::at(&r, "job"))));
                }
            }
            if let Ok(Some(_)) = sturnus_store::one(
                c,
                "SELECT 1 AS team FROM deck_said WHERE kind = 'team' AND target = ? LIMIT 1",
                [kid],
            ) {
                return Ok(Some(String::new()));
            }
            Ok(None)
        })
    }

    /// Why the session S (as the sessions' part lists it) may not have a session or a team started at its word (TEAM:
    /// a team): it was started at a session's word itself, it is a team's agent, or another session's process started
    /// it (its row is under that one). None when it may. The one rule of both commands.
    pub(super) fn chain_of(&self, s: &Obj, team: bool) -> anyhow::Result<Option<String>> {
        let none = if team { "no team" } else { "none" };
        let more = if team {
            "the person can put a team on the matter"
        } else {
            "the person can start more"
        };
        if py::truthy(at(s, "parent_id")) {
            let parent = py::text(at(s, "parent"));
            return Ok(Some(format!(
                "you were started by the session {} (you run under its process): a session started by a session starts {none}. Answer it instead; {more}",
                if parent.is_empty() {
                    "above you"
                } else {
                    &parent
                }
            )));
        }
        let kid = py::text(at(s, "kept"));
        if kid.is_empty() {
            return Ok(None);
        }
        // (one started for work passed to its project, that the person has since taken up, is the person's session of
        // that project as any other: it is not held as the one that answers its asker)
        if let Some(b) =
            by_of(&self.book, &kid)?.filter(|b| !(b.place == "pass" && self.person_took_up(b)))
        {
            let more = if team {
                "it or the person can put a team on the matter"
            } else {
                "it or the person can start more"
            };
            let through = if b.place == "pass" {
                "amail pass"
            } else {
                "amail session start"
            };
            return Ok(Some(format!(
                "you were started by the session {0} ({through}): a session started by a session starts {none}. Give {0} your answer (amail send {0} \"...\"); {more}",
                b.by
            )));
        }
        if let Some(job) = self.team_of_kept(&kid)? {
            let which = if job.is_empty() {
                "a team".to_string()
            } else {
                format!("the team {job}")
            };
            return Ok(Some(format!(
                "you are an agent of {which}: an agent of a team starts {}. Do your part of the team's work; {more}",
                if team { "no team" } else { "no session" }
            )));
        }
        Ok(None)
    }
}
