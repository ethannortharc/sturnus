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
//!   another session's, nor an agent no session is known by (a run another session started, a sub-agent). Codex's
//!   shared service runs the threads of every window: there the thread the asking command is one of, which Codex says
//!   in the environment of each command it runs (`CODEX_THREAD_ID`, read from the system as `Terms::commands_of` reads
//!   it), must be the session's (new after 0.59; before, none of them could ask). Any other process several sessions
//!   share tells none of them apart: refused. A question with no process, one whose process is gone, or one that names
//!   another program's (a long-lived child of a session, its MCP server) is refused.
//! - **Its name** (`name_why`): one word, or several (as `/rename` takes them; new after 0.59), as long as it can stand
//!   in double quotes, in a line of the deck's and in a command it tells (`called`).
//! - **Its own projects** (`Desk::asker_projects`): the one the deck lists the session under (`Matters::of_sessions`:
//!   where its work is, or where the person put it) and the one of the folder it was opened in. The folder the asking
//!   command stands in says which of them a start is for, and never makes another project its own
//!   (`Desk::asker_stands`). (Until 0.59 only the repository of its folder: a session opened in the folder that holds
//!   all projects had none, and most are.)
//! - **No chains** (`Desk::chain_of`): a session started to answer another, an agent of a team (a piece's, a lead,
//!   one a team told) or a run another session's process started starts neither a session nor a team. One that goes on
//!   by itself (the work was handed over to it, or passed on) may start one that answers it, and no more. One the person
//!   has taken up is the person's, and none of this holds it.
//!
//! What this holds against is a session that asks through `amail` alone. One with a shell can always start an agent
//! by itself, or write a question that names a process of its asker's.

use std::collections::HashMap;

use serde_json::{Value, json};
use sturnus_base::{procs, py};
use sturnus_matters::Matters;
use sturnus_teams::clip;

use super::{Desk, lock};
use crate::api::Obj;
use crate::kept::by_of;
use crate::know::index::plain_text;
use crate::know::learn::{NAME_MOST, a_name};
use crate::sessions::{at, over, pid_at, text_at};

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

/// Whether NAME is a session's name the deck can write, in a line of its own and in a command it tells a session to run
/// (`amail send NAME "..."`, in double quotes when it is more than a word: `called`): nothing in it ends the quotes or
/// looks as if it did, is read by a shell inside them, leads to another folder (each name is a folder of the mail
/// home), reads as an option, or is not to be seen. Several words have one space between two. One word of letters,
/// digits, `_`, `.` and `-` (`learn::a_name`) that begins with none of the last two is one always.
pub fn a_session_name(name: &str) -> bool {
    (1..=NAME_MOST).contains(&name.chars().count())
        && !name.starts_with(['-', '.', ' '])
        && !name.ends_with(' ')
        && !name.contains("  ")
        && !name.chars().any(|c| {
            c.is_control()
                || sturnus_base::text::unseen(c)
                || (c.is_whitespace() && c != ' ')
                || matches!(
                    c,
                    '"' | '“' | '”' | '„' | '‟' | '″' | '＂' | '`' | '$' | '\\' | '!' | '/'
                )
        })
}

/// NAME as a line of the deck's and a command it tells have it: as it is when it is one word, else in double quotes.
pub fn called(name: &str) -> String {
    if a_name(name) {
        name.to_string()
    } else {
        format!("\"{name}\"")
    }
}

/// What a session's name must be (`a_session_name`), as a refusal says it: (in Chinese, in English).
pub fn name_rule() -> (String, String) {
    (
        format!(
            "最多 {NAME_MOST} 个字，不带引号、`、$、\\、!、/ 和看不见的字符，词与词之间一个空格，不以 - 或 . 开头"
        ),
        format!(
            "{NAME_MOST} characters at most, without \" ` $ \\ ! / or signs that cannot be seen, one space between two words, and not beginning with - or ."
        ),
    )
}

/// Why no session asks for WHAT ("a session", "a team") under the name NAME, nor is sent work by it, in words; None: one
/// may. It is a session's name the deck can write (`a_session_name`), and no word for the person, the deck, the mailbox
/// or everyone.
pub fn name_why(name: &str, what: &str) -> Option<String> {
    if name.is_empty() || name.chars().all(|c| c == '.') {
        return Some(format!(
            "{what} is asked for by a session that gives its name (amail whoami)"
        ));
    }
    if matches!(
        name.trim().to_lowercase().as_str(),
        "you" | "the person" | "你" | "person" | "user"
    ) || sturnus_mail::guard::exempt(name)
        || name == "all"
    {
        return Some(format!(
            "\"{}\" is not a session's name (it stands for the person, the deck, the mailbox or everyone): ask with the session's own name (amail whoami)",
            plain_text(name, 40)
        ));
    }
    if !a_session_name(name) {
        return Some(format!(
            "{what} is asked for by a session whose name the deck can write into a command: {} (\"{}\" is not one). {RENAMED}",
            name_rule().1,
            plain_text(name, 80)
        ));
    }
    None
}

/// How a session whose name is none the deck can write (`a_session_name`) comes to one.
pub const RENAMED: &str = "The session is renamed first (amail rename NEW; one of Claude Code's by /rename, which the person types)";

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

/// The thread of Codex's that the command PID was run for, as Codex says it in its environment; None: it says none, or
/// it cannot be read.
fn codex_thread(pid: i64) -> Option<String> {
    procs::proc_env(pid)
        .remove("CODEX_THREAD_ID")
        .filter(|t| !t.is_empty())
}

/// What a session asks to have started, as the rule against chains tells it apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Wants {
    /// One that answers it.
    Answer,
    /// One its work is handed over to.
    HandOver,
    /// Work passed on to another project.
    Pass,
    Team,
}

/// Where an asker stands: the project of its own a start is for, and whether the folder it stands in is in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Stand {
    pub mid: String,
    pub inside: bool,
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
        let named = called(who);
        let Some(row) = self.sessions.find_name(who).filter(|s| !over(s)) else {
            return Err(format!(
                "no session called {named} runs here (amail whoami): {what} is started at the word of a session that runs"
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
                "the deck does not know the process of {named} yet (it has not seen its agent run): ask again in a moment"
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
                    "the process that asked runs under the session {}, not under {named}: a session asks as itself",
                    called(&n)
                ));
            }
            Some((p, None)) => {
                return Err(format!(
                    "the process that asked runs under an agent no session here is known by (process {p}: a run another session or a program started), not under {named} itself: such a run asks for nothing"
                ));
            }
            None => {
                return Err(format!(
                    "the process that asked ({pid}) does not run under the agent of {named}: a session asks as itself, from inside it"
                ));
            }
        };
        // (one process several sessions share tells none of them apart by itself. Codex's shared service runs every
        // window's threads and the commands of each, and gives each command the thread it is one of)
        let service = procs::proc_args(p)
            .unwrap_or_default()
            .iter()
            .skip(1)
            .any(|a| a == "app-server");
        let shared = service
            || others.iter().any(|s| {
                ["window_pid", "pid"]
                    .iter()
                    .any(|k| pid_at(s, k) == Some(p))
            });
        if shared {
            let thread = codex_thread(pid).filter(|_| text_at(&row, "kind") == "codex");
            match thread {
                Some(t) if t == text_at(&row, "session") => {}
                Some(_) => {
                    return Err(format!(
                        "the command that asked is one of another thread of Codex's shared service, not of {named}: a session asks as itself"
                    ));
                }
                None => {
                    return Err(format!(
                        "the process of {named} is one several sessions share (Codex's shared service runs the threads of every window), and which of them asked cannot be told: none of them asks for {what} so. The person can start one"
                    ));
                }
            }
        }
        // (the process the deck knew by that number, not another that has it now)
        if pid_at(&row, "proc") == Some(p)
            && let Some(was) = py::num(at(&row, "pid_at")).filter(|t| *t > 0.0)
            && procs::proc(p).is_some_and(|x| x.2 != 0.0 && (x.2 - was).abs() > 2.0)
        {
            return Err(format!(
                "the process the deck knew as {named}'s has ended (its number is another process's now): ask again in a moment"
            ));
        }
        let kept = py::text(at(&row, "kept"));
        Ok(Asker {
            name: who.to_string(),
            row,
            kept,
        })
    }

    /// The project the folder FOLDER is in, as the desk has it (the one it was made one with, in the end): its
    /// repository's, or that of a folder kept without git (`Roots::project`). FOLDER is taken as it really is: a link
    /// leads where it leads. None: in none, or in one the desk does not have.
    fn project_of_folder(&self, folder: &str) -> anyhow::Result<Option<String>> {
        let rec = &self.matters;
        let Some(root) = Some(py::realpath(folder))
            .filter(|p| !folder.is_empty() && py::isdir(p))
            .and_then(|p| rec.roots.project(&p))
            .filter(|r| !r.is_empty())
        else {
            return Ok(None);
        };
        let rows = rec.rows()?;
        let mid = rec.real(&rows, &Matters::mid("repo", &root));
        Ok(rows.contains_key(&mid).then_some(mid))
    }

    /// The project the deck lists the session KID under now (`Matters::of_sessions`), when it is one with a folder of its
    /// own.
    pub(super) fn listed_under(&self, kid: &str) -> anyhow::Result<Option<String>> {
        if kid.is_empty() {
            return Ok(None);
        }
        let rows = self.matters.rows()?;
        let of = self.matters.of_sessions()?;
        let mid = of
            .get(kid)
            .map(|m| self.matters.real(&rows, &py::text(py::get(m, "id"))));
        Ok(mid.filter(|m| rows.get(m).is_some_and(|r| py::get(r, "kind") == "repo")))
    }

    /// The projects the asker A works for, those with a folder of their own: the one the deck lists its session under
    /// (`Matters::of_sessions`, what it said up to now gone through first), then the one of the folder it was opened in
    /// (its record's; for a session the record does not keep, the one its own program reports: `home`, else `cwd`).
    /// Mostly one and the same. Err: it has none, in one line.
    pub(super) fn asker_projects(&self, a: &Asker) -> anyhow::Result<Result<Vec<String>, String>> {
        let (mut mine, mut folder) = (vec![], String::new());
        if !a.kept.is_empty() {
            self.matters.index_one(&a.kept, None)?;
            mine.extend(self.listed_under(&a.kept)?);
            folder = self
                .book
                .get(&a.kept)?
                .map(|k| py::text(py::at(&k, "folder")))
                .unwrap_or_default();
        }
        if let Some(f) = [
            folder,
            py::text(at(&a.row, "home")),
            py::text(at(&a.row, "cwd")),
        ]
        .into_iter()
        .find(|f| !f.is_empty())
        {
            if let Some(mid) = self.project_of_folder(&f)?.filter(|m| !mine.contains(m)) {
                mine.push(mid);
            }
            folder = f;
        } else {
            folder = String::new();
        }
        if !mine.is_empty() {
            return Ok(Ok(mine));
        }
        let who = called(&a.name);
        // (one the person named, which has none: its title)
        let of = self.matters.of_sessions()?;
        let no_folder = of.get(&a.kept).map(|m| py::text(py::get(m, "title")));
        Ok(Err(if let Some(t) = no_folder.filter(|t| !t.is_empty()) {
            format!(
                "{who} works on {}, a project the person named that has no folder of its own",
                clip(&t, 80)
            )
        } else if folder.is_empty() {
            format!(
                "the deck does not know which folder {who} is in (its record names none, nor has its program said one)"
            )
        } else {
            format!(
                "{who} is in {}, which is in no project on the person's desk, and its work is on none yet (one comes to be once the person has spoken to a session that works in its folder)",
                clip(&folder, 200)
            )
        }))
    }

    /// Which of the asker A's own projects a start is for, by the folder CWD the asking command stands in: the one that
    /// folder is in (a worktree is its repository's); where it is in no project, as the folder that holds them all, the
    /// one the deck lists the session under, else the one of its own folder. Err: it has no project, or it stands in one
    /// that is not its own, in one line.
    pub(super) fn asker_stands(
        &self,
        a: &Asker,
        cwd: &str,
    ) -> anyhow::Result<Result<Stand, String>> {
        let mine = match self.asker_projects(a)? {
            Ok(mine) => mine,
            Err(why) => return Ok(Err(why)),
        };
        let root = Some(py::realpath(cwd))
            .filter(|p| !cwd.is_empty() && py::isdir(p))
            .and_then(|p| self.matters.roots.project(&p))
            .filter(|r| !r.is_empty());
        let Some(root) = root else {
            return Ok(Ok(Stand {
                mid: mine[0].clone(),
                inside: false,
            }));
        };
        let rows = self.matters.rows()?;
        let mid = self.matters.real(&rows, &Matters::mid("repo", &root));
        if mine.contains(&mid) {
            return Ok(Ok(Stand { mid, inside: true }));
        }
        let own: Vec<String> = mine.iter().map(|m| clip(&self.title_of(m), 80)).collect();
        Ok(Err(format!(
            "{} is in another project ({}), and {} works for {}. That project's work is passed on to it (amail pass); for your own, ask from a folder of it",
            clip(cwd, 200),
            clip(
                &if rows.contains_key(&mid) {
                    self.title_of(&mid)
                } else {
                    crate::util::tilde(&root)
                },
                80
            ),
            called(&a.name),
            own.join(" and ")
        )))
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

    /// Why the session S (as the sessions' part lists it) may not have started at its word what it asks for (WANTS). None
    /// when it may. The one rule of `session`, `pass` and `team`:
    ///
    /// - a run another session's process started (its row is under that one), and an agent of a team, start nothing;
    /// - one a session started to answer it starts nothing;
    /// - one that goes on by itself (the work was handed over to it, or passed on to its project) may start one that
    ///   answers it, as any work needs another's look before it is done, and hands over, passes on and puts teams on
    ///   nothing;
    /// - one a session started that the person has since taken up (`person_took_up`) is the person's session as any
    ///   other: what a session started holds it no more;
    /// - one whose start could not be written down, which the deck is to stop again (`session_unwanted`), starts nothing
    ///   until then, or until it is let go as the person's. (After the third review of brief 68: with no word of who
    ///   started it, it was taken for the person's own.)
    pub(super) fn chain_of(&self, s: &Obj, wants: Wants) -> anyhow::Result<Option<String>> {
        let none = match wants {
            Wants::Team => "starts no team",
            Wants::Pass => "passes nothing on",
            Wants::Answer | Wants::HandOver => "starts none",
        };
        let more = match wants {
            Wants::Team => "put a team on the matter",
            Wants::Pass => "pass it on",
            Wants::Answer | Wants::HandOver => "start more",
        };
        if py::truthy(at(s, "parent_id")) {
            let parent = py::text(at(s, "parent"));
            return Ok(Some(format!(
                "you were started by the session {} (you run under its process): a session started by a session {none}. Answer it instead; the person can {more}",
                if parent.is_empty() {
                    "above you".to_string()
                } else {
                    called(&parent)
                }
            )));
        }
        let kid = py::text(at(s, "kept"));
        if kid.is_empty() {
            return Ok(None);
        }
        if let Some(b) = by_of(&self.book, &kid)?.filter(|b| !self.person_took_up(b)) {
            let by = called(&b.by);
            if b.answers() {
                return Ok(Some(format!(
                    "you were started by the session {by} to answer it (amail session start): one started so {none}. Give {by} your answer (amail send {by} \"...\"); it or the person can {more}"
                )));
            }
            if wants != Wants::Answer {
                let through = if b.how() == "pass" {
                    "amail pass"
                } else {
                    "amail session start --hand-over"
                };
                let nothing = match wants {
                    Wants::Team => "start no team",
                    Wants::Pass => "pass nothing on",
                    _ => "hand nothing over",
                };
                return Ok(Some(format!(
                    "you were started by the session {by} ({through}) and the person has not spoken to you yet: until they have, you {nothing} (you may start a session that answers you: amail session start \"...\"). Say here what else is to be done, and the person decides"
                )));
            }
        }
        if self.to_be_stopped(&kid) {
            return Ok(Some(format!(
                "a session started you and the deck could not write down which, so it is stopping you again: one started so {none}. The person can {more}"
            )));
        }
        if let Some(job) = self.team_of_kept(&kid)? {
            let which = if job.is_empty() {
                "a team".to_string()
            } else {
                format!("the team {job}")
            };
            return Ok(Some(format!(
                "you are an agent of {which}: an agent of a team {}. Do your part of the team's work; the person can {more}",
                match wants {
                    Wants::Answer | Wants::HandOver => "starts no session",
                    _ => none,
                }
            )));
        }
        Ok(None)
    }
}
