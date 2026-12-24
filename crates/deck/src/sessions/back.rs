//! What goes on in the background of a session: the commands and watches it left running, the sub-agents it did not
//! wait for, the runs it started (2026-12-22, the person's word: a session whose own turn is over while these go on is
//! at work, not idle). No Python before it had this.
//!
//! `state` stays the word on its turn (idle: its line of input takes words), which waking it, changing its model and
//! typing to it go by. Beside it a row has:
//!
//! - `jobs`: its commands and watches now running, `[{id, kind: command | watch, what, cmd, start}]`;
//! - `busy_back`: true where its turn is over and something of the above goes on. The page, the phone, the desk, the
//!   panes' titles and `amail status` say of it that it is at work (`util::standing`). Where only commands go on, not
//!   of one that has not stirred for a day (`stale`): a server left running since then stands in its tab and is no work
//!   going on;
//! - `awaits` (new after 0.59), with `busy_back`: the ids in the record of the sessions it started to answer it
//!   (`amail session start`) and still waits for, while they are at work (`awaiting`). They are sessions of their own: they
//!   do not end with it, as the rest does.
//!
//! A command is one here because its process is there (`Terms::commands_of`); what it is for and when it began is
//! what the conversation says of it (`sturnus_transcripts::left_running`), found by its command. One the agent waits
//! for looks the same from outside, and is left out by what the conversation says, or by Claude Code's own word
//! (`shell`: its turn is over and a command of it runs on). Once a turn is over no command is waited for any more, so
//! one that is there then is one that goes on, whatever is known of it.

use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::OpenOptionsExt;

use serde_json::{Value, json};
use sturnus_base::{now, py, py_slice, tx};
use sturnus_terms::Command;
use sturnus_transcripts::{Kind, Left, Run, left_running};

use super::{at, has, over, text_at};
use crate::api::Obj;
use crate::kept::StartedBy;
use crate::util::{standing, subagents_all, transcript_of};

/// The conversation's times are read to the second.
const TICK: f64 = 1.5;
/// How far the end of a sub-agent and its last write may lie apart, in seconds.
const SLACK: f64 = 5.0;
/// A sub-agent that wrote so lately is at work (`subagents_of`'s own bound).
const FRESH: f64 = 120.0;
/// One that did not end by any word, and did not write for so long, is taken for over.
const LONGEST_QUIET: f64 = 86_400.0;
/// One whose last words ask for nothing more, and of which no end was said, for so long only: a pause, or the note of its
/// end is missing. (What it left running is a command of the session's then, and is said as that.)
const LONGEST_PAUSE: f64 = 1_800.0;
/// For so long after the turn of a session was over, its answer may still be on its way to the one that waits for it: the
/// watch on it lets its summary catch up first (`Minder::watch`: 90 seconds, looked at every four).
const ON_ITS_WAY: f64 = 120.0;
/// For so long after its start a Codex session is taken for at work though it is not registered yet (its window is up,
/// and its card says it is ready): it registers with its first words, seconds after. Past that it stands at something in
/// its terminal, a folder to be trusted, and only the person can go on with it.
const BEGINNING: f64 = 20.0;
/// Of a job's words in the state, which is asked for every two seconds.
const SHORT: usize = 200;
/// Of the command of a job the conversation says nothing of: the row is the only place that has it.
const WHOLE: usize = 2_000;
/// Of an output's end, given to the page.
const TAIL_BYTES: u64 = 16_000;
const TAIL_LINES: usize = 60;

fn squeezed(cmd: &str) -> String {
    py::split(cmd).join(" ")
}

/// A command as the conversation has it and as its process has it are the same: what a shell's quoting adds and takes
/// away, and white space, left out.
fn bare(cmd: &str) -> String {
    cmd.chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '\'' | '"' | '\\'))
        .collect()
}

/// The latest first, and always in one order: the list on the page stands still while nothing changes.
fn latest_first(mut jobs: Vec<Value>) -> Vec<Value> {
    let start = |j: &Value| j["start"].as_f64().unwrap_or(0.0);
    jobs.sort_by(|a, b| {
        start(b)
            .total_cmp(&start(a))
            .then_with(|| a["id"].as_str().cmp(&b["id"].as_str()))
    });
    jobs
}

/// The commands of a Claude Code session, squeezed and short, as `Terms::bg_shells` gives them (`bg`).
pub(crate) fn short_commands(cmds: &[&Command]) -> Vec<String> {
    cmds.iter()
        .map(|c| py_slice(&squeezed(&c.cmd), 0, SHORT).to_string())
        .collect()
}

fn job(id: String, kind: Kind, what: &str, cmd: &str, start: f64) -> Value {
    json!({
        "id": id, "kind": kind.word(), "what": py_slice(&squeezed(what), 0, SHORT),
        "cmd": py_slice(&squeezed(cmd), 0, SHORT), "start": start,
    })
}

/// A job known by its process (C) alone, or by what the conversation asked for in the same words (ASKED): its command
/// as it was given, the row being the only place that has it.
fn job_of(c: &Command, asked: Option<&Run>) -> Value {
    let mut j = job(
        format!("p{}", c.pid),
        asked.map_or(Kind::Command, |r| r.kind),
        asked.map_or("", |r| &r.what),
        "",
        c.start,
    );
    let cmd = py_slice(&c.cmd, 0, WHOLE);
    let more = if cmd.len() < c.cmd.len() { " …" } else { "" };
    j["cmd"] = format!("{cmd}{more}").into();
    j
}

/// The sub-agents of a Claude Code session (SUBS, `subagents_of`) set right by what its conversation says (LEFT) and
/// by when its process began (BORN, 0 unknown). OVER: its turn is. Since when the first of those that go on in the
/// background does; None: none does.
///
/// Every sub-agent ends with the process: one quiet since before it began is over, however its file ends. One that has
/// ended by the conversation's word is over, and one it says began and did not end goes on, whatever its file looks
/// like (a last word may be a pause, for half an hour; one written to again has written nothing yet), for a day without
/// a word at most. One the session waited for (its call answered with what it said) is not in the background: when the
/// turn is over, so is it, or it was cut off.
pub(crate) fn agents_on(
    subs: &mut [Obj],
    left: &Left,
    born: f64,
    now: f64,
    over: bool,
) -> Option<f64> {
    let of = |id: &str| {
        left.open
            .iter()
            .find(|r| r.kind == Kind::Agent && r.id == id)
    };
    let mut since: Option<f64> = None;
    let mut unsaid = vec![];
    for (i, a) in subs.iter_mut().enumerate() {
        let (id, last) = (py::py_str(at(a, "id")), py::num0(at(a, "at")));
        let done = at(a, "state") == "done";
        // (`stopped`: its last words ask for a tool, which may be a long command)
        let paused = done && !has(a, "stopped");
        let most = if paused { LONGEST_PAUSE } else { LONGEST_QUIET };
        let open = of(&id).filter(|r| now - last.max(r.said) < most);
        // (Claude Code's own mark that it finished stands, unless it was written to since)
        if done && open.is_none_or(|r| has(a, "finished") && r.said <= last) {
            continue;
        }
        let ended = left
            .ended
            .iter()
            .any(|r| r.kind == Kind::Agent && r.id == id && r.end >= last - SLACK);
        if (ended && open.is_none())
            || (born > 0.0 && last < born && open.is_none_or(|r| r.said < born))
        {
            a.insert("state".into(), "done".into());
            a.insert("stopped".into(), (!ended).into());
            continue;
        }
        if open.is_none() {
            unsaid.push(i);
            continue;
        }
        // (quiet or not: what the page lists as running)
        a.insert("back".into(), true.into());
        a.shift_remove("stopped");
        if done {
            let st = if now - last < FRESH {
                "working"
            } else {
                "quiet"
            };
            a.insert("state".into(), st.into());
        }
        // (one written to again is at work since then, not since it first began)
        let start = py::num0(at(a, "start")).max(open.map_or(0.0, |r| r.start - TICK));
        since = Some(since.map_or(start, |t| t.min(start)));
    }
    let by_another = since.is_some();
    for i in unsaid {
        let a = &mut subs[i];
        let (start, last) = (py::num0(at(a, "start")), py::num0(at(a, "at")));
        // (begun before what was read of the conversation: nothing is known but that it writes; and one started by
        // another sub-agent stands in no line of this conversation)
        let unknown = (left.from > 0.0 && start < left.from + TICK) || by_another;
        if unknown && now - last < FRESH {
            a.insert("back".into(), true.into());
            since = Some(since.map_or(start, |t| t.min(start)));
        } else if over && left.read && !unknown {
            // (begun, by all there is to read, as one that is waited for: cut off with the turn)
            a.insert("state".into(), "done".into());
            a.insert("stopped".into(), true.into());
        }
    }
    since
}

/// Whether a sub-agent of the Claude Code session S, whose process began at BORN and whose turn is over, goes on in the
/// background at this moment.
pub(crate) fn agent_goes_on(s: &Obj, born: f64) -> bool {
    let mut subs = subagents_all(s);
    if subs.is_empty() {
        return false;
    }
    let left = transcript_of(s).filter(|p| !p.is_empty());
    let left = left.map(|p| left_running(&p)).unwrap_or_default();
    agents_on(&mut subs, &left, born, now(), true).is_some()
}

/// The jobs of a Claude Code session S: CMDS, the commands under its process, by what its conversation says of them.
/// AGENTS: since when a sub-agent of it goes on (its commands run under the same process, and are its own).
pub(crate) fn claude_jobs(
    s: &Obj,
    cmds: &[&Command],
    left: &Left,
    born: f64,
    agents: Option<f64>,
) -> Vec<Value> {
    // (Claude Code's own word: the turn is over, and a command it started runs on)
    let shell = at(s, "cc_status") == "shell";
    let over = shell || text_at(s, "state") == "idle";
    // (what began under a process before this one ended with it)
    let mut open: Vec<&Run> = left
        .open
        .iter()
        .filter(|r| r.kind != Kind::Agent && r.said >= born - TICK)
        .collect();
    let mut of: Vec<Option<&Run>> = vec![None; cmds.len()];
    // (the same command may be asked for again, and waited for then: a run's process began while its call was out)
    let within = |r: &Run, c: &Command| r.start - TICK <= c.start && c.start <= r.said + TICK;
    // (the very words first, so that no command takes what is another's by all but its quotes)
    let very: fn(&str) -> String = |cmd| cmd.trim().to_string();
    for words in [very, squeezed, bare] {
        for (c, had) in cmds.iter().zip(of.iter_mut()).filter(|(_, h)| h.is_none()) {
            let cmd = words(&c.cmd);
            let near = |r: &&Run| (r.start - c.start).abs();
            *had = open
                .iter()
                .filter(|r| !r.cmd.is_empty() && within(r, c) && words(&r.cmd) == cmd)
                .min_by(|a, b| near(a).total_cmp(&near(b)))
                .copied();
            if let Some(r) = had {
                let id = r.id.clone();
                open.retain(|x| x.id != id);
            }
        }
    }
    // (one whose call was not read is known by its id and when it answered: it is the one command that began then)
    for r in open.clone().into_iter().filter(|r| r.cmd.is_empty()) {
        let near = |i: &usize| of[*i].is_none() && (cmds[*i].start - r.said).abs() <= TICK;
        let all: Vec<usize> = (0..cmds.len()).filter(near).collect();
        if let [one] = all[..] {
            of[one] = Some(r);
            open.retain(|x| x.id != r.id);
        }
    }
    let mut out = vec![];
    for (c, run) in cmds.iter().zip(of) {
        if let Some(r) = run {
            out.push(job(r.id.clone(), r.kind, &r.what, &c.cmd, c.start));
            continue;
        }
        // (one it waits for; or one of a sub-agent's, which began after that did)
        if !over || agents.is_some_and(|t| c.start >= t - TICK) {
            continue;
        }
        let cmd = squeezed(&c.cmd);
        let asked = left.asked.iter().rev();
        out.push(job_of(c, asked.clone().find(|r| squeezed(&r.cmd) == cmd)));
    }
    if out.is_empty() && shell && agents.is_none() {
        // (its process was not found under it: what the conversation says began and did not end, else that much)
        out.extend(
            open.iter()
                .map(|r| job(r.id.clone(), r.kind, &r.what, &r.cmd, r.start)),
        );
        if out.is_empty() {
            let what = tx("后台还有在跑的", "something still runs in the background");
            out.push(job(
                String::new(),
                Kind::Command,
                what,
                "",
                py::num0(at(s, "cc_since")),
            ));
        }
    }
    latest_first(out)
}

/// The jobs of a Codex session S: the commands of its thread (CMDS) that go on after its turn, or began before the
/// one it is in.
pub(crate) fn codex_jobs(s: &Obj, cmds: &[&Command]) -> Vec<Value> {
    let turn = match text_at(s, "state") {
        "idle" => f64::INFINITY,
        _ => py::num0(at(s, "since")) - 1.0,
    };
    let jobs = cmds.iter().filter(|c| c.start < turn);
    latest_first(jobs.map(|c| job_of(c, None)).collect())
}

/// The session S is at work by what it started: not put aside with those that did not stir for a day either.
fn goes_on(s: &mut Obj) {
    s.insert("busy_back".into(), true.into());
    if has(s, "stale") {
        s.insert("stale".into(), false.into());
    }
}

/// `busy_back` set on every row (it is not there where it is not so): its turn is over, and a job, a sub-agent of it
/// (AGENTS: the rows with one that goes on, by id) or a run it started, which has no window of its own, goes on.
pub(crate) fn busy_backs(sessions: &mut [Obj], agents: &std::collections::HashSet<String>) {
    let free = |s: &Obj| text_at(s, "state") == "idle" && !over(s);
    for s in sessions.iter_mut() {
        // (a sub-agent ends by itself, a server left on does not: that one is work for a day)
        let jobs = has(s, "jobs") && !has(s, "stale");
        let own = agents.contains(text_at(s, "id"));
        if free(s) && (jobs || own) {
            goes_on(s);
        }
    }
    // (a run started by a run: as far as four down)
    for _ in 0..4 {
        let at_work: std::collections::HashSet<String> = sessions
            .iter()
            .filter(|k| has(k, "sub") || has(k, "from"))
            .filter(|k| !over(k) && (text_at(k, "state") == "working" || has(k, "busy_back")))
            .map(|k| text_at(k, "parent_id").to_string())
            .filter(|p| !p.is_empty())
            .collect();
        let mut more = false;
        for s in sessions.iter_mut() {
            if free(s) && !has(s, "busy_back") && at_work.contains(text_at(s, "id")) {
                goes_on(s);
                more = true;
            }
        }
        if !more {
            break;
        }
    }
}

/// `awaits` and `busy_back` set on the row of every session whose turn is over and that waits for the answer of others it
/// started for that (WAITED: `kept::waited_for`): the ids of those of them that are at work, or were a moment ago (the
/// answer is on its way). Such a one works for the one that asked, as a sub-agent would; one that stands at a prompt of the
/// person's does not, nor one whose terminal opened and whose agent asks there whether to trust the folder (`BEGINNING`).
/// Rows are known by their ids in the record (`kept`), which stay when a session is renamed. `awaits_only`: nothing else goes on for it,
/// so nothing at all ends with it (`busy_backs` came first, and said what does).
pub(crate) fn awaiting(sessions: &mut [Obj], waited: &[StartedBy], now: f64) {
    let on_it = |s: &Obj| {
        !over(s)
            && match standing(s).0 {
                "working" => true,
                "idle" => {
                    let most = if has(s, "starting") {
                        BEGINNING
                    } else {
                        ON_ITS_WAY
                    };
                    now - py::num0(at(s, "since")) < most
                }
                _ => false,
            }
    };
    let own: std::collections::HashSet<String> = sessions
        .iter()
        .filter(|s| has(s, "busy_back"))
        .map(|s| text_at(s, "id").to_string())
        .collect();
    // (one that is waited for may wait for another itself: as far as four down, as `busy_backs`)
    for _ in 0..4 {
        let at_work: std::collections::HashSet<String> = sessions
            .iter()
            .filter(|s| has(s, "kept") && on_it(s))
            .map(|s| text_at(s, "kept").to_string())
            .collect();
        let mut more = false;
        for s in sessions.iter_mut() {
            // (a run of its own that has no window is listed under its id in the record too, and asked for nothing)
            if text_at(s, "state") != "idle" || over(s) || has(s, "parent_id") {
                continue;
            }
            // (one the record did not know when it asked is known by its name)
            let mine = |b: &&StartedBy| match b.by_kept.as_str() {
                "" => b.by == text_at(s, "name"),
                kid => kid == text_at(s, "kept"),
            };
            let on: Vec<&str> = waited
                .iter()
                .filter(mine)
                .map(|b| b.kept.as_str())
                .filter(|k| at_work.contains(*k))
                .collect();
            let on = json!(on);
            if on != json!([]) && at(s, "awaits") != &on {
                s.insert("awaits".into(), on);
                if !own.contains(text_at(s, "id")) {
                    s.insert("awaits_only".into(), true.into());
                }
                goes_on(s);
                more = true;
            }
        }
        if !more {
            break;
        }
    }
}

/// The file at PATH that Claude Code keeps the output of the run ID in (`…/tasks/ID.output`), opened, how long it is and
/// when it was last written. None: no such file, or another.
fn output_file(path: &str, id: &str) -> Option<(std::fs::File, u64, f64)> {
    let p = std::path::Path::new(path);
    let ours = p.is_absolute()
        && p.file_name()?.to_str()? == format!("{id}.output")
        && p.parent()?.file_name()? == "tasks"
        && !p.components().any(|c| c == std::path::Component::ParentDir);
    if !ours {
        return None;
    }
    // (opened without waiting: a pipe of that name would hold whoever asks)
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(p)
        .ok()?;
    let m = f.metadata().ok()?;
    if !m.is_file() {
        return None;
    }
    let t = m
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    Some((f, m.len(), t.as_secs_f64()))
}

/// The end of a job's output, as its file has it now: its last lines, what a terminal does with colours and with a line
/// written over taken out; how long it is, and when it was last written.
fn output(path: &str, id: &str) -> Option<Value> {
    let (mut f, size, at) = output_file(path, id)?;
    let from = size.saturating_sub(TAIL_BYTES);
    f.seek(SeekFrom::Start(from)).ok()?;
    let mut buf = vec![];
    f.take(TAIL_BYTES).read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf);
    // (what stands before the first line's end may be half a line, or half a character)
    let text = match from {
        0 => &text[..],
        // (one line longer than what is read: its end)
        _ => match text.split_once('\n') {
            Some((_, rest)) if !rest.trim().is_empty() => rest,
            _ => text.trim_start_matches(char::REPLACEMENT_CHARACTER),
        },
    };
    Some(json!({"text": plain(text), "size": size, "at": at}))
}

/// Text as a terminal would leave it standing: no escape sequences, of a line written over its last state, the last
/// `TAIL_LINES` lines.
fn plain(text: &str) -> String {
    use std::sync::LazyLock;
    static ESC: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"\x1b(?:\[[0-?]*[ -/]*[@-~]|\][^\x07\x1b]*(?:\x07|\x1b\\)?|[PX^_][^\x1b]*(?:\x1b\\)?|[ -/]*[0-~])",
        )
        .unwrap()
    });
    let text = ESC.replace_all(text, "");
    let lines: Vec<String> = text
        .split('\n')
        .map(|l| {
            let l = l.trim_end_matches('\r');
            let l = l.rsplit('\r').next().unwrap_or("");
            l.chars()
                .filter(|c| *c == '\t' || !c.is_control())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect();
    let end = lines
        .iter()
        .rposition(|l| !l.is_empty())
        .map_or(0, |i| i + 1);
    lines[end.saturating_sub(TAIL_LINES)..end].join("\n")
}

/// `GET /api/back?id=SESSION[&job=ID]`: what the tab 「后台」 of the session S shows beyond the state: when each job's
/// output was last written, what ended lately and how; JOB: that one's whole command and the end of its output.
pub(crate) fn answer(s: &Obj, left: &Left, job: &str) -> Value {
    let jobs: Vec<Value> = at(s, "jobs").as_array().cloned().unwrap_or_default();
    let run = |id: &str| {
        left.open
            .iter()
            .chain(&left.ended)
            .find(|r| r.kind != Kind::Agent && !id.is_empty() && r.id == id)
    };
    let written: Obj = jobs
        .iter()
        .filter_map(|j| {
            let id = j["id"].as_str()?;
            let r = run(id)?;
            let (_, _, at) = output_file(&r.out, id)?;
            Some((id.to_string(), at.into()))
        })
        .collect();
    let ended: Vec<Value> = left
        .ended
        .iter()
        .map(|r| {
            json!({
                "id": r.id, "kind": r.kind.word(), "what": py_slice(&squeezed(&r.what), 0, SHORT),
                "cmd": py_slice(&squeezed(&r.cmd), 0, SHORT), "start": r.start, "end": r.end,
                "how": r.how, "code": r.code,
            })
        })
        .collect();
    let mut v = json!({"ok": true, "now": now(), "written": written, "ended": ended});
    if !job.is_empty() {
        let r = run(job);
        let had = jobs.iter().find(|j| j["id"] == job);
        v["job"] = json!({
            "id": job,
            "cmd": r.map(|r| r.cmd.as_str()).filter(|c| !c.is_empty()).or(had.and_then(|j| j["cmd"].as_str())).unwrap_or(""),
            "out": r.and_then(|r| output(&r.out, &r.id)),
        });
    }
    v
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn cmd(pid: i64, start: f64, cmd: &str) -> Command {
        Command {
            pid,
            agent: 500,
            start,
            cmd: cmd.into(),
            thread: String::new(),
        }
    }
    fn run(id: &str, kind: Kind, what: &str, cmd: &str, start: f64) -> Run {
        Run {
            id: id.into(),
            kind,
            what: what.into(),
            cmd: cmd.into(),
            start,
            said: start + 2.0,
            ..Run::default()
        }
    }
    fn row(v: Value) -> Obj {
        v.as_object().unwrap().clone()
    }
    fn ids(v: &[Value]) -> Vec<&str> {
        v.iter().map(|j| j["id"].as_str().unwrap()).collect()
    }

    #[test]
    fn a_command_is_named_by_what_the_conversation_says_of_it() {
        let left = Left {
            open: vec![
                run("b1", Kind::Command, "Build it", "make  all\n -j4", 100.0),
                run("b2", Kind::Command, "Again", "make all -j4", 900.0),
                run("m1", Kind::Watch, "Errors", "tail -f log", 200.0),
                run("gone", Kind::Command, "Was", "sleep 9", 300.0),
                run("b3", Kind::Command, "", "", 400.0),
            ],
            asked: vec![run("toolu_1", Kind::Command, "Look", "ls -la", 990.0)],
            ..Left::default()
        };
        let all = [
            cmd(1, 901.0, "make all\n-j4"),
            cmd(2, 101.0, "make all -j4"),
            cmd(3, 201.0, "tail -f log"),
            cmd(4, 401.0, "odd one"),
            cmd(5, 991.0, "ls -la"),
            cmd(6, 992.0, "never asked"),
        ];
        let all: Vec<&Command> = all.iter().collect();
        // (its turn goes on: a command that is no background run is one it waits for)
        let busy = row(json!({"cc_status": "busy"}));
        let got = claude_jobs(&busy, &all, &left, 50.0, None);
        assert_eq!(ids(&got), ["b2", "b3", "m1", "b1"]);
        assert_eq!(
            got[3],
            json!({"id": "b1", "kind": "command", "what": "Build it", "cmd": "make all -j4", "start": 101.0})
        );
        assert_eq!(got[2]["kind"], "watch");
        // (its turn over, by Claude Code's word: all of them run in the background)
        let shell = row(json!({"cc_status": "shell", "cc_since": 995.0}));
        let got = claude_jobs(&shell, &all, &left, 50.0, None);
        assert_eq!(ids(&got), ["p6", "p5", "b2", "b3", "m1", "b1"]);
        assert_eq!(
            (&got[1]["what"], &got[0]["what"]),
            (&json!("Look"), &json!(""))
        );
        // (one that began after a sub-agent that goes on did may be its own; one before it is not)
        let got = claude_jobs(&shell, &all, &left, 50.0, Some(960.0));
        assert_eq!(ids(&got), ["b2", "b3", "m1", "b1"]);
        let got = claude_jobs(&shell, &all, &left, 50.0, Some(995.0));
        assert_eq!(ids(&got), ["p6", "p5", "b2", "b3", "m1", "b1"]);
        assert_eq!(short_commands(&all)[0], "make all -j4");
    }

    #[test]
    fn a_command_waited_for_is_not_taken_for_an_older_run_of_the_same_words() {
        let left = Left {
            open: vec![Run {
                said: 230.0, // (moved to the background when its time was up)
                ..run("b1", Kind::Command, "Build", "make 'all'  now", 100.0)
            }],
            ..Left::default()
        };
        let busy = row(json!({"state": "working"}));
        let of = |start: f64, born: f64| {
            let c = cmd(9, start, "make all now");
            claude_jobs(&busy, &[&c], &left, born, None)
        };
        // (its words are the same but for what a shell takes out of them)
        assert_eq!(ids(&of(130.0, 50.0)), ["b1"]);
        assert!(
            of(400.0, 50.0).is_empty(),
            "asked for again, and waited for"
        );
        assert!(
            of(130.0, 240.0).is_empty(),
            "the run ended with the process before"
        );
        // (once the turn is over none is waited for: one that is there goes on, whatever is known of it)
        let idle = row(json!({"state": "idle", "cc_status": "idle"}));
        let long = format!("sleep 9; echo {}", "z".repeat(600));
        let c = cmd(9, 400.0, &long);
        let got = claude_jobs(&idle, &[&c], &left, 50.0, None);
        assert_eq!(ids(&got), ["p9"]);
        assert_eq!(got[0]["cmd"], long, "whole: nothing else has it");
        assert!(
            claude_jobs(&idle, &[&c], &left, 50.0, Some(390.0)).is_empty(),
            "a sub-agent's"
        );
    }

    #[test]
    fn a_command_s_very_words_come_before_words_like_them() {
        let left = Left {
            open: vec![
                run("ab", Kind::Command, "Two", "make a b", 100.0),
                run("a_b", Kind::Command, "One", "make ab", 100.0),
            ],
            ..Left::default()
        };
        let busy = row(json!({"state": "working"}));
        let (one, two) = (cmd(1, 101.0, "make ab"), cmd(2, 101.0, "make a b"));
        for all in [[&one, &two], [&two, &one]] {
            let got = claude_jobs(&busy, &all, &left, 50.0, None);
            let of = |id: &str| got.iter().find(|j| j["id"] == id).unwrap()["what"].clone();
            assert_eq!((of("a_b"), of("ab")), (json!("One"), json!("Two")));
            for j in &got {
                let want = if j["id"] == "ab" {
                    "make a b"
                } else {
                    "make ab"
                };
                assert_eq!(j["cmd"], want);
            }
        }
        // (what stands in quotes is told apart by its blanks)
        let left = Left {
            open: vec![
                run("two", Kind::Command, "", "echo 'a  b'", 100.0),
                run("one", Kind::Command, "", "echo 'a b'", 100.0),
            ],
            ..Left::default()
        };
        let (one, two) = (cmd(1, 101.0, "echo 'a b'"), cmd(2, 101.0, "echo 'a  b'"));
        let got = claude_jobs(&busy, &[&one, &two], &left, 50.0, None);
        let of = |id: &str| got.iter().find(|j| j["id"] == id).unwrap()["start"].clone();
        assert_eq!((of("one"), of("two")), (json!(101.0), json!(101.0)));
        let got = claude_jobs(&busy, &[&one], &left, 50.0, None);
        assert_eq!(ids(&got), ["one"]);
        // (one whose call was not read is the one command that began as it was answered; of two, neither is said to be)
        let left = Left {
            open: vec![Run {
                said: 100.0,
                ..run("b9", Kind::Command, "", "", 100.0)
            }],
            ..Left::default()
        };
        assert_eq!(ids(&claude_jobs(&busy, &[&one], &left, 50.0, None)), ["b9"]);
        assert!(claude_jobs(&busy, &[&one, &two], &left, 50.0, None).is_empty());
        // (what the conversation says nothing of is shown as it was given)
        let idle = row(json!({"state": "idle"}));
        let c = cmd(7, 500.0, "echo 'a  b'\nmake");
        let got = claude_jobs(&idle, &[&c], &left, 50.0, None);
        assert_eq!(got[0]["cmd"], "echo 'a  b'\nmake");
        let c = cmd(7, 500.0, &"é".repeat(2_500));
        let got = claude_jobs(&idle, &[&c], &left, 50.0, None);
        let t = got[0]["cmd"].as_str().unwrap();
        assert!(t.ends_with("é …") && t.chars().count() == 2_002);
    }

    #[test]
    fn one_whose_process_is_not_found_is_still_said() {
        let left = Left {
            open: vec![
                run("old", Kind::Command, "Before", "x", 10.0),
                run("b1", Kind::Command, "Now", "y", 100.0),
                run("a1", Kind::Agent, "An agent", "", 100.0),
            ],
            ..Left::default()
        };
        let shell = row(json!({"cc_status": "shell", "cc_since": 120.0}));
        assert_eq!(ids(&claude_jobs(&shell, &[], &left, 50.0, None)), ["b1"]);
        let none = claude_jobs(&shell, &[], &Left::default(), 50.0, None);
        assert_eq!(
            (ids(&none), none[0]["start"].as_f64()),
            (vec![""], Some(120.0))
        );
        let idle = row(json!({"cc_status": "idle"}));
        assert!(claude_jobs(&idle, &[], &left, 50.0, None).is_empty());
    }

    #[test]
    fn a_sub_agent_goes_on_where_the_conversation_and_the_process_say_so() {
        let sub = |id: &str, state: &str, start: f64, at: f64| {
            row(json!({"id": id, "state": state, "start": start, "at": at}))
        };
        let mut left = Left {
            open: vec![run("aa01", Kind::Agent, "", "", 500.0)],
            ended: vec![Run {
                end: 700.0,
                ..run("aa02", Kind::Agent, "", "", 500.0)
            }],
            ..Left::default()
        };
        // (quiet for a quarter of an hour on a long command, and no end said: it goes on)
        let mut subs = [
            sub("aa01", "quiet", 500.0, 600.0),
            sub("aa02", "working", 500.0, 699.0),
        ];
        assert!(agents_on(&mut subs, &left, 400.0, 1500.0, true).is_some());
        assert_eq!(
            (at(&subs[0], "state"), at(&subs[1], "state")),
            (&json!("quiet"), &json!("done"))
        );
        assert!(has(&subs[0], "back") && !has(&subs[1], "back"));
        assert_eq!(at(&subs[1], "stopped"), &json!(false));
        // (nor does half an hour of it: a long build. One with nothing said of it is cut off)
        let cut = |id: &str| {
            let mut a = sub(id, "done", 500.0, 600.0);
            a.insert("stopped".into(), true.into());
            a
        };
        let mut subs = [cut("aa01"), cut("aa09")];
        assert!(agents_on(&mut subs, &left, 400.0, 9000.0, true).is_some());
        assert_eq!(
            subs.each_ref().map(|a| (at(a, "state"), has(a, "back"))),
            [(&json!("quiet"), true), (&json!("done"), false)]
        );
        // (the program began anew since: it ended with the one before)
        let mut subs = [sub("aa01", "quiet", 500.0, 600.0)];
        assert!(agents_on(&mut subs, &left, 650.0, 700.0, true).is_none());
        assert_eq!(
            (at(&subs[0], "state"), at(&subs[0], "stopped")),
            (&json!("done"), &json!(true))
        );
        // (one the session waited for, turned down in the middle: not in the background)
        left.open.clear();
        let mut subs = [sub("aa03", "working", 900.0, 950.0)];
        assert!(agents_on(&mut subs, &left, 400.0, 960.0, true).is_none());
        // (begun before what was read of a very long conversation: at work while it writes)
        left.from = 1000.0;
        assert!(agents_on(&mut subs, &left, 400.0, 960.0, true).is_some());
        assert!(agents_on(&mut subs, &left, 400.0, 1200.0, true).is_none());
        // (one written to again after it had ended has written nothing yet: it goes on)
        left.open = vec![run("aa03", Kind::Agent, "", "", 1300.0)];
        let ended = || [sub("aa03", "done", 900.0, 950.0)];
        let mut subs = ended();
        // (since then, not since it first began: a command from between the two is not its own)
        assert_eq!(
            agents_on(&mut subs, &left, 400.0, 1310.0, true),
            Some(1300.0 - TICK)
        );
        assert_eq!(at(&subs[0], "state"), &json!("quiet"));
        // (for half an hour: no end of it was said, and none may come)
        let mut subs = ended();
        assert!(agents_on(&mut subs, &left, 400.0, 3_200.0, true).is_none());
        assert_eq!(at(&subs[0], "state"), &json!("done"));
        // (its file's own mark that it finished, later than that: it did)
        let mut subs = ended();
        subs[0].insert("finished".into(), true.into());
        subs[0].insert("at".into(), 1320.0.into());
        assert!(agents_on(&mut subs, &left, 400.0, 1330.0, true).is_none());
        // (nothing said of one that was waited for: with the turn it is over, before that it goes on)
        let waited = || [sub("aa09", "working", 1200.0, 1290.0)];
        left = Left {
            read: true,
            from: 1000.0,
            ..Left::default()
        };
        let mut subs = waited();
        assert!(agents_on(&mut subs, &left, 400.0, 1300.0, false).is_none());
        assert_eq!(at(&subs[0], "state"), &json!("working"));
        assert!(agents_on(&mut subs, &left, 400.0, 1300.0, true).is_none());
        assert_eq!(
            (at(&subs[0], "state"), at(&subs[0], "stopped")),
            (&json!("done"), &json!(true))
        );
        // (begun in the very second from which on the conversation was read: its launch may stand before that)
        let mut subs = [sub("aa08", "working", 1000.4, 1290.0)];
        assert!(agents_on(&mut subs, &left, 400.0, 1300.0, true).is_some());
        // (one that another sub-agent in the background may have started stands in no line of this conversation)
        left.open = vec![run("aa01", Kind::Agent, "", "", 1100.0)];
        let [other] = waited();
        let mut subs = [other, sub("aa01", "working", 1100.0, 1299.0)];
        assert_eq!(
            agents_on(&mut subs, &left, 400.0, 1300.0, true),
            Some(1100.0)
        );
        assert!(has(&subs[0], "back"));
        // (an end that was never written: taken for over after a day without a word)
        left.open = vec![run("aa03", Kind::Agent, "", "", 900.0)];
        let mut subs = [sub("aa03", "quiet", 900.0, 950.0)];
        assert!(agents_on(&mut subs, &left, 400.0, 80_000.0, true).is_some());
        let mut subs = [sub("aa03", "quiet", 900.0, 950.0)];
        assert!(agents_on(&mut subs, &left, 400.0, 90_000.0, true).is_none());
    }

    #[test]
    fn busy_in_the_background_is_only_one_whose_turn_is_over() {
        let mut all = vec![
            row(json!({"id": "a", "state": "idle", "jobs": [{"id": "b1"}]})),
            row(json!({"id": "b", "state": "working", "jobs": [{"id": "b1"}]})),
            row(json!({"id": "c", "state": "idle", "jobs": [{"id": "b1"}], "stale": true})),
            row(json!({"id": "d", "state": "idle", "jobs": []})),
            row(json!({"id": "e", "state": "idle"})),
            row(json!({"id": "f", "state": "gone", "jobs": [{"id": "b1"}]})),
            row(json!({"id": "g", "state": "idle"})),
            row(json!({"id": "g1", "state": "idle", "sub": "reviewer", "parent_id": "g"})),
            row(json!({"id": "g2", "state": "working", "from": {"pane": "1"}, "parent_id": "g1"})),
            // (a session of the person's that another one opened is its own)
            row(json!({"id": "h", "state": "idle"})),
            row(json!({"id": "h1", "state": "working", "parent_id": "h"})),
            row(json!({"id": "i", "state": "waiting", "jobs": [{"id": "b1"}]})),
            // (a day without a stir of its own: a sub-agent and a run still end by themselves, a server does not)
            row(json!({"id": "j", "state": "idle", "stale": true})),
            row(json!({"id": "k", "state": "idle", "stale": true})),
            row(json!({"id": "k1", "state": "working", "sub": "reviewer", "parent_id": "k"})),
        ];
        busy_backs(&mut all, &HashSet::from(["e".to_string(), "j".to_string()]));
        let busy: Vec<&str> = all
            .iter()
            .filter(|s| has(s, "busy_back"))
            .map(|s| text_at(s, "id"))
            .collect();
        assert_eq!(busy, ["a", "e", "g", "g1", "j", "k"]);
    }

    /// One whose turn is over is at work while a session it started to answer it is: by the record's ids, a chain of them
    /// too; not one that is asked nothing of, whose turn goes on, that is over, or that waits for one at the person's
    /// prompt or at rest since its answer went.
    #[test]
    fn one_that_waits_for_the_answer_of_a_session_it_started_is_at_work() {
        let now = 10_000.0;
        let by = |kept: &str, by_kept: &str, by: &str| StartedBy {
            kept: kept.into(),
            by_kept: by_kept.into(),
            by: by.into(),
            ..StartedBy::default()
        };
        let of = |more: Value| {
            let mut s = row(json!({"state": "idle", "since": 100.0}));
            s.extend(row(more));
            s
        };
        let mut all = vec![
            of(json!({"id": "a", "kept": "ka"})),
            of(json!({"id": "a1", "kept": "ka1", "state": "working"})),
            of(json!({"id": "a2", "kept": "ka2", "state": "working"})),
            // (its answer is on its way; and one whose answer has long gone)
            of(json!({"id": "b", "kept": "kb"})),
            of(json!({"id": "b1", "kept": "kb1", "since": now - 100.0})),
            of(json!({"id": "c", "kept": "kc"})),
            of(json!({"id": "c1", "kept": "kc1", "since": now - 130.0})),
            // (at a prompt: the person's to answer, who sees that one's own row)
            of(json!({"id": "d", "kept": "kd"})),
            of(json!({"id": "d1", "kept": "kd1", "state": "waiting"})),
            // (so is one whose agent asks in its new terminal whether to trust the folder, and has not registered)
            of(json!({"id": "m", "kept": "km"})),
            of(
                json!({"id": "new:7", "kept": "km1", "state": "waiting", "starting": true, "unknown": true}),
            ),
            // (only its commands go on: at work by the deck's word)
            of(json!({"id": "e", "kept": "ke"})),
            of(json!({"id": "e1", "kept": "ke1", "busy_back": true, "jobs": [{"id": "b1"}]})),
            // (asked by its name, before the record knew it; and one of that name in the record is another)
            of(json!({"id": "f", "name": "eff"})),
            of(json!({"id": "f1", "kept": "kf1", "state": "working"})),
            // (one that waits for one that waits)
            of(json!({"id": "g", "kept": "kg"})),
            of(json!({"id": "g1", "kept": "kg1"})),
            of(json!({"id": "g2", "kept": "kg2", "state": "working"})),
            // (its own turn goes on; it is over; the one it waits for is over; its terminal is only just opening)
            of(json!({"id": "h", "kept": "kh", "state": "working"})),
            of(json!({"id": "i", "kept": "ki", "state": "gone"})),
            of(json!({"id": "j", "kept": "kj"})),
            of(json!({"id": "j1", "kept": "kj1", "state": "gone"})),
            of(json!({"id": "k", "kept": "kk"})),
            of(
                json!({"id": "new:8", "kept": "kk1", "state": "working", "starting": true, "unknown": true}),
            ),
            // (runs of its own without a window, listed under its id: one that rests asked for nothing; one that goes on
            // would end with it)
            of(json!({"id": "a3", "kept": "ka", "parent_id": "a", "from": "claude"})),
            of(json!({"id": "l", "kept": "kl", "busy_back": true})),
            of(
                json!({"id": "l1", "kept": "kl", "parent_id": "l", "from": "claude", "state": "working"}),
            ),
            of(json!({"id": "l2", "kept": "kl2", "state": "working"})),
            // (Codex's, its window up and not registered: with its first words in a moment, or it asks something there)
            of(json!({"id": "n", "kept": "kn"})),
            of(
                json!({"id": "new:9", "kept": "kn1", "starting": true, "unknown": true, "since": now - 12.0}),
            ),
            of(json!({"id": "o", "kept": "ko"})),
            of(
                json!({"id": "new:10", "kept": "ko1", "starting": true, "unknown": true, "since": now - 21.0}),
            ),
        ];
        let waited = [
            by("ka2", "ka", "a"),
            by("ka1", "ka", "a"),
            by("kb1", "kb", "b"),
            by("kc1", "kc", "c"),
            by("kd1", "kd", "d"),
            by("ke1", "ke", "e"),
            by("kf1", "", "eff"),
            by("kg1", "kg", "g"),
            by("kg2", "kg1", "g1"),
            by("ka1", "kh", "h"),
            by("ka1", "ki", "i"),
            by("kj1", "kj", "j"),
            by("kk1", "kk", "k"),
            by("km1", "km", "m"),
            by("kl2", "kl", "l"),
            by("kn1", "kn", "n"),
            by("ko1", "ko", "o"),
        ];
        awaiting(&mut all, &waited, now);
        let on: Vec<(&str, String)> = all
            .iter()
            .filter(|s| has(s, "awaits"))
            .map(|s| (text_at(s, "id"), at(s, "awaits").to_string()))
            .collect();
        let want = [
            ("a", r#"["ka2","ka1"]"#),
            ("b", r#"["kb1"]"#),
            ("e", r#"["ke1"]"#),
            ("f", r#"["kf1"]"#),
            ("g", r#"["kg1"]"#),
            ("g1", r#"["kg2"]"#),
            ("k", r#"["kk1"]"#),
            ("l", r#"["kl2"]"#),
            ("n", r#"["kn1"]"#),
        ];
        assert_eq!(on, want.map(|(a, b)| (a, b.to_string())));
        assert!(
            all.iter()
                .all(|s| has(s, "busy_back") == (has(s, "awaits") || text_at(s, "id") == "e1"))
        );
        // (what else goes on for one of them is told apart from the wait: it would end with it)
        assert!(
            all.iter()
                .all(|s| has(s, "awaits_only") == (has(s, "awaits") && text_at(s, "id") != "l"))
        );
        // (each of them is at work wherever it is shown)
        assert!(
            all.iter()
                .filter(|s| has(s, "awaits"))
                .all(|s| standing(s).0 == "working")
        );
        // (nobody waited for: nothing set)
        let mut none = vec![of(json!({"id": "a", "kept": "ka"}))];
        awaiting(&mut none, &[], now);
        assert!(!has(&none[0], "awaits") && !has(&none[0], "busy_back"));
    }

    #[test]
    fn codex_s_are_those_that_outlast_a_turn() {
        let all = [cmd(1, 100.0, "npm  run dev"), cmd(2, 300.0, "ls")];
        let all: Vec<&Command> = all.iter().collect();
        let idle = row(json!({"state": "idle", "since": 400.0}));
        assert_eq!(ids(&codex_jobs(&idle, &all)), ["p2", "p1"]);
        assert_eq!(codex_jobs(&idle, &all)[1]["cmd"], "npm  run dev");
        let busy = row(json!({"state": "working", "since": 200.0}));
        assert_eq!(ids(&codex_jobs(&busy, &all)), ["p1"]);
    }

    #[test]
    fn an_output_is_read_only_from_a_file_of_the_run_s_own() {
        let dir = tempfile::tempdir().unwrap();
        let tasks = dir.path().join("tasks");
        std::fs::create_dir(&tasks).unwrap();
        let file = tasks.join("bab12.output");
        let body =
            "\u{1b}[32mok\u{1b}[0m one\r\n 10%\r 90%\r100% done\n\u{1b}]0;title\u{7}two\u{0}\n\n\n";
        std::fs::write(&file, body).unwrap();
        let p = file.to_string_lossy().into_owned();
        let got = output(&p, "bab12").unwrap();
        assert_eq!(got["text"], "ok one\n100% done\ntwo");
        assert_eq!(got["size"], body.len());
        assert!(got["at"].as_f64().unwrap() > 0.0);
        assert!(output(&p, "other").is_none(), "another run's");
        assert!(output("tasks/bab12.output", "bab12").is_none());
        assert!(
            output(
                &format!("{}/../tasks/bab12.output", tasks.display()),
                "bab12"
            )
            .is_none()
        );
        assert!(output(&dir.path().join("bab12.output").to_string_lossy(), "bab12").is_none());
        std::fs::create_dir(tasks.join("dir1.output")).unwrap();
        assert!(output(&tasks.join("dir1.output").to_string_lossy(), "dir1").is_none());
        // (a long one: its last lines, whole ones)
        let long: String = (0..5000).map(|i| format!("line {i} é\n")).collect();
        std::fs::write(&file, long).unwrap();
        let t = output(&p, "bab12").unwrap()["text"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(
            (t.lines().count(), t.lines().last()),
            (60, Some("line 4999 é"))
        );
        assert!(t.starts_with("line 4940 é"));
        // (one line longer than what is read: its end, not nothing)
        std::fs::write(&file, format!("{}é end\n", "é".repeat(9_000))).unwrap();
        let t = output(&p, "bab12").unwrap()["text"].to_string();
        assert!(t.ends_with("é end\"") && t.starts_with("\"é"), "{t:.40}");
        // (a pipe of that name does not hold who asks, and a link leads nowhere)
        let pipe = tasks.join("pipe1.output");
        let c = std::ffi::CString::new(pipe.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        assert!(output(&pipe.to_string_lossy(), "pipe1").is_none());
        std::os::unix::fs::symlink(&file, tasks.join("link1.output")).unwrap();
        assert!(output(&tasks.join("link1.output").to_string_lossy(), "link1").is_none());
    }

    #[test]
    fn the_answer_holds_what_ended_and_one_job_whole() {
        let mut ended = run("b0", Kind::Command, "Before", "x  y", 10.0);
        (ended.end, ended.how, ended.code) = (20.0, "failed".into(), Some(2));
        let long = format!("echo {}", "z".repeat(500));
        let left = Left {
            open: vec![run("b1", Kind::Command, "Now", &long, 30.0)],
            ended: vec![ended],
            ..Left::default()
        };
        let s = row(json!({"jobs": [{"id": "b1", "cmd": "echo zz"}, {"id": "p7", "cmd": "own"}]}));
        let v = answer(&s, &left, "");
        assert_eq!(v["written"], json!({}));
        // (when a job last wrote is said of its own output, and of no other file that is there)
        let dir = tempfile::tempdir().unwrap();
        let tasks = dir.path().join("tasks");
        std::fs::create_dir(&tasks).unwrap();
        for (file, said) in [("b1.output", true), ("other.output", false)] {
            let at = tasks.join(file);
            std::fs::write(&at, "x").unwrap();
            let mut left = left.clone();
            left.open[0].out = at.to_string_lossy().into_owned();
            let v = answer(&s, &left, "b1");
            assert_eq!(v["written"].get("b1").is_some(), said, "{file}");
            assert_eq!(v["job"]["out"].is_null(), !said, "{file}");
        }
        assert_eq!(
            v["ended"],
            json!([{"id": "b0", "kind": "command", "what": "Before", "cmd": "x y", "start": 10.0, "end": 20.0, "how": "failed", "code": 2}])
        );
        assert!(v.get("job").is_none());
        assert_eq!(
            answer(&s, &left, "b1")["job"],
            json!({"id": "b1", "cmd": long, "out": null})
        );
        assert_eq!(
            answer(&s, &left, "p7")["job"],
            json!({"id": "p7", "cmd": "own", "out": null})
        );
        assert_eq!(answer(&s, &left, "nope")["job"]["cmd"], "");
    }
}
