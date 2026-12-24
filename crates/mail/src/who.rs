//! Who is who: the live Claude Code sessions (from Claude Code's own registry), the board (one JSON file per session),
//! a session's name, and who this program is running for.

use crate::{Fields, Obj, get, listdir, path, py};
use serde_json::Value;

/// NAME as names are told apart: a session's mailbox is a folder of its name and its entry on the board a file of it,
/// and a volume may take a capital for the small letter (the Mac's own does), so `Docs` and `docs` are one there.
pub fn folded(name: &str) -> String {
    name.to_lowercase()
}

/// Whether A and B are one file: two names of it, or one name in two spellings.
pub(crate) fn one_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let which = |p| {
        std::fs::symlink_metadata(p)
            .ok()
            .map(|m| (m.dev(), m.ino()))
    };
    which(a).is_some_and(|x| which(b) == Some(x))
}

/// The name on the board whose place NAME would take: NAME itself, or one that differs from it in capitals alone.
pub fn name_held(name: &str) -> std::io::Result<Option<String>> {
    let (all, its) = (crate::rows()?, folded(name));
    Ok(if all.contains_key(name) {
        Some(name.to_string())
    } else {
        all.keys().find(|n| folded(n) == its).cloned()
    })
}

/// Whether a Claude Code conversation entered this way is a person's own: at a terminal ('cli'), in the desktop app
/// or an editor; not a run a program made ('sdk-cli' is `claude -p`, the others of that family the SDKs'). One that
/// does not say how it was entered is taken as a person's.
pub fn own_entry(entry: Option<&Value>) -> bool {
    !py::text_opt(entry).starts_with("sdk")
}

/// The Python's `alive(pid)`: `os.kill(int(pid), 0)` succeeds (whatever `int()` makes of what was written).
pub fn alive_of(pid: Option<&Value>) -> bool {
    let n = match pid {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f.trunc() as i64)),
        Some(Value::Bool(b)) => Some(*b as i64),
        Some(Value::String(s)) => py::py_int(s),
        _ => None,
    };
    match n.and_then(|n| libc::pid_t::try_from(n).ok()) {
        // SAFETY: signal 0 sends nothing; it only asks whether the process could be signalled.
        Some(p) => unsafe { libc::kill(p, 0) == 0 },
        None => false,
    }
}

/// The live Claude Code sessions, from Claude Code's own registry, each under a name of its own (`name`).
///
/// What Claude Code calls a session is not one session's alone. One nobody named is `<folder>-xx`, two hex digits:
/// 256 names for every folder of that name, and a person's folders are often named alike. The board, the mailboxes,
/// the channels and the deck's rows all go by a session's name, so two live sessions of one name were one session
/// to all of them (found on a machine running 0.49.0: a session started in a folder `workspace` was called what a
/// session in another project's `workspace` was called; its first event went into that one's entry, the deck took
/// its conversation for that session's next one, and the session the person had started stayed empty and was
/// started a second time). Here the later of such sessions goes by `NAME-xxxx` (`apart`); what Claude Code calls it
/// is kept beside, as `listed`.
pub fn claude_sessions() -> Vec<Obj> {
    let mut out = claude_listed();
    apart(&mut out, &|name| {
        let f = board_file(name).ok()?;
        match get(&f) {
            Some(Value::Object(e)) => Some(e),
            _ => None,
        }
    });
    out
}

/// A few hex digits that are one process's own for as long as it lives: of its number and of when its line says it
/// began (a number is given again in time; the two together are not).
fn tag_of(line: &Obj) -> String {
    let pid = line.get("pid").map(py::py_str).unwrap_or_default();
    let began = line.get("startedAt").map(py::py_str).unwrap_or_default();
    // (FNV-1a, 32 bits: the same on every machine and in every version, which a tag kept in a file's name must be)
    let mut h: u32 = 0x811c_9dc5;
    for b in pid.bytes().chain([b':']).chain(began.bytes()) {
        h = (h ^ u32::from(b)).wrapping_mul(0x0100_0193);
    }
    format!("{:04x}", h & 0xffff)
}

/// Each session among LINES is given a name no other live session has. Lines that Claude Code calls alike and that
/// show one conversation are one session, open in two places (taken up a second time in another terminal): they go
/// by one name, as before. Of sessions that Claude Code calls alike:
///
/// - one that has gone by its own form of the name already (`NAME-xxxx`, the tag of its first process: the board
///   holds an entry of that name) keeps that, so that it is not called otherwise the day its namesake ends;
/// - of the others, the one the board's entry of the plain name is of (its process, else its conversation) keeps
///   the plain name: it has gone by it, its mail waits under it; where the entry is of none of them, the one that
///   began first;
/// - each other takes its own form.
///
/// Everyone who reads the list works out the same names from it and from the board (ENTRY gives the board's entry
/// of a name): the hooks of either session, their commands, the deck. A line whose name was changed says what
/// Claude Code calls it (`listed`).
pub fn apart(lines: &mut [Obj], entry: &dyn Fn(&str) -> Option<Obj>) {
    use std::collections::HashMap;
    let mut by: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, l) in lines.iter().enumerate() {
        by.entry(name_str(l.get("name"))).or_default().push(i);
    }
    let began = |l: &Obj| {
        (
            l.f("startedAt").filter(|t| t.is_finite()).unwrap_or(0.0),
            l.get("pid").and_then(py::num).unwrap_or(0.0),
        )
    };
    let mut renamed: Vec<(usize, String)> = Vec::new();
    {
        let lines: &[Obj] = lines;
        for (name, mut idx) in by {
            let long = |i: usize| {
                format!(
                    "{name}-{}-{}",
                    tag_of(&lines[i]),
                    name_str(lines[i].get("pid"))
                )
            };
            if idx.len() < 2
                && entry(&format!("{name}-{}", tag_of(&lines[idx[0]]))).is_none()
                && entry(&long(idx[0])).is_none()
            {
                continue; // (the only one of its name, and it never went by another: nearly every line)
            }
            idx.sort_by(|a, b| {
                began(&lines[*a])
                    .partial_cmp(&began(&lines[*b]))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            // (the sessions of that name: the lines of one conversation together, the one that began first leading)
            let mut units: Vec<Vec<usize>> = Vec::new();
            for i in idx {
                let conv = lines[i].s("sessionId").filter(|c| !c.is_empty());
                match units
                    .iter_mut()
                    .find(|u| conv.is_some() && lines[u[0]].s("sessionId") == conv)
                {
                    Some(u) => u.push(i),
                    None => units.push(vec![i]),
                }
            }
            // (its own form of the name, one live session's alone: two tags alike take the process's number too,
            // and one that has gone by that form keeps it when the other of its tag has ended)
            let own = |u: &[usize]| {
                let tag = tag_of(&lines[u[0]]);
                if units
                    .iter()
                    .any(|o| o[0] != u[0] && tag_of(&lines[o[0]]) == tag)
                    || entry(&long(u[0])).is_some()
                {
                    long(u[0])
                } else {
                    format!("{name}-{tag}")
                }
            };
            let stays: Vec<bool> = units.iter().map(|u| entry(&own(u)).is_some()).collect();
            let rest: Vec<usize> = (0..units.len()).filter(|n| !stays[*n]).collect();
            let plain = match rest.len() {
                0 => None,
                1 => Some(rest[0]),
                _ => {
                    let e = entry(&name).unwrap_or_default();
                    let pid = e.get("pid").and_then(py::num);
                    let conv = e.s("session").filter(|c| !c.is_empty());
                    let by_pid = |n: &&usize| {
                        pid.is_some()
                            && units[**n]
                                .iter()
                                .any(|i| lines[*i].get("pid").and_then(py::num) == pid)
                    };
                    let by_conv =
                        |n: &&usize| conv.is_some() && lines[units[**n][0]].s("sessionId") == conv;
                    Some(
                        rest.iter()
                            .find(by_pid)
                            .or_else(|| rest.iter().find(by_conv))
                            .copied()
                            .unwrap_or(rest[0]),
                    )
                }
            };
            for (n, u) in units.iter().enumerate() {
                if Some(n) != plain {
                    let name = own(u);
                    renamed.extend(u.iter().map(|i| (*i, name.clone())));
                }
            }
        }
    }
    for (i, name) in renamed {
        let listed = lines[i].get("name").cloned().unwrap_or(Value::Null);
        lines[i].insert("listed".into(), listed);
        lines[i].insert("name".into(), name.into());
    }
}

/// Whether the board's entry E tells of a conversation that another live Claude Code session shows now: one of
/// LINES (Claude Code's own list) has that conversation and is not the process PID. Such an entry is that session's
/// word, whatever name it is filed under (two sessions of one name wrote into one entry until 0.49.0, and one that
/// Claude Code has renamed since leaves its last word under the old name): nothing of it is another's.
pub fn of_another(e: &Obj, pid: Option<i64>, lines: &[Obj]) -> bool {
    let Some(conv) = e.s("session").filter(|c| !c.is_empty()) else {
        return false;
    };
    lines.iter().any(|l| {
        l.s("sessionId") == Some(conv) && l.get("pid").and_then(py::num).map(|p| p as i64) != pid
    })
}

/// Claude Code's own list as it stands: the lines of its live sessions, named as Claude Code names them.
fn claude_listed() -> Vec<Obj> {
    let dir = sturnus_base::paths::claude_sessions();
    let Ok(names) = listdir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for n in names {
        let Some(stem) = n.strip_suffix(".json") else {
            continue;
        };
        if stem.is_empty() || !stem.bytes().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let Some(Value::Object(s)) = get(&dir.join(&n)) else {
            continue;
        };
        // (a person's own only: a `claude -p` run — a summary, a script, another program's call — is not a session
        // anyone talks to. Claude Code writes such a run down as 'interactive' too: how it was entered tells them apart)
        let kind_ok = s
            .get("kind")
            .is_none_or(|k| k.as_str() == Some("interactive"));
        if s.t("name") && alive_of(s.get("pid")) && kind_ok && own_entry(s.get("entrypoint")) {
            out.push(s);
        }
    }
    out
}

/// How much later than its line's `startedAt` a Claude Code process may have begun, by this machine's reading of
/// both, and still be the one that wrote the line (seconds: the clock set meanwhile, a start time known to the second).
pub const OWN_SLACK: f64 = 60.0;

/// Whether the process a line C of Claude Code's own list names is the one that wrote it. A session that ended
/// without taking its line out (a crash, the machine switched off) leaves its number behind, and another process is
/// given that number in time: a shell, an editor, another agent, in a pane of its own. Such a one began after the
/// session did (`startedAt`, milliseconds); the session's own process began before it. A line that says no time, or a
/// process whose start cannot be told (another account's), has nothing to go by and is taken as the line says.
pub fn claude_own(c: &Obj) -> bool {
    let Some(pid) = c.get("pid").and_then(py::int_of).filter(|p| *p > 1) else {
        return false;
    };
    let started = c.f("startedAt").unwrap_or(0.0) / 1000.0;
    match sturnus_base::procs::proc(pid) {
        None => false,
        Some((_, _, start)) if start > 0.0 && started > 0.0 => start <= started + OWN_SLACK,
        Some(_) => true,
    }
}

/// A session's name as the board keys it.
pub fn name_str(v: Option<&Value>) -> String {
    v.map(py::py_str).unwrap_or_default()
}

/// The board: each session's entry, by its name.
pub fn board() -> std::io::Result<Obj> {
    let d = crate::dir(&["board"])?;
    let mut out = Obj::new();
    for n in listdir(&d)? {
        if n.ends_with(".json")
            && let Some(Value::Object(e)) = get(&d.join(&n))
            && e.t("name")
        {
            out.insert(name_str(e.get("name")), Value::Object(e));
        }
    }
    Ok(out)
}

/// The entries of a board, as objects.
pub fn entries(b: &Obj) -> impl Iterator<Item = &Obj> {
    b.values().filter_map(Value::as_object)
}

pub fn name_of_session(kind: &str, session: &str) -> std::io::Result<Option<String>> {
    if session.is_empty() {
        return Ok(None);
    }
    if kind == "claude" {
        for s in claude_sessions() {
            if s.s("sessionId") == Some(session) {
                return Ok(Some(name_str(s.get("name"))));
            }
        }
    }
    for e in entries(&board()?) {
        if e.s("session") == Some(session) {
            return Ok(Some(name_str(e.get("name"))));
        }
    }
    Ok(None)
}

pub fn default_name(kind: &str, session: &str) -> String {
    // (a Codex id starts with its time)
    format!(
        "{kind}-{}",
        if kind == "codex" {
            py::tail(session, 6)
        } else {
            py::head(session, 6)
        }
    )
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

/// How much later than an entry's last event the process it names may have begun, by this machine's reading of both,
/// and still be the one that wrote it (seconds: start times known to the second, the clock set meanwhile).
pub const HELD_SLACK: f64 = 60.0;

/// Whether the board's entry E is held by a process that is alive, is one an agent starts things from (an agent's,
/// or Codex's shared service, whose number its threads' entries bear) and is not AGENT (None: this one's process is
/// not known, and nothing is said): the session of that name runs, and it is another. A process that began after the
/// entry's last event did not write it (another given the same number since): it holds nothing.
pub fn held_by_another(e: &Obj, agent: Option<i64>) -> bool {
    let (Some(agent), Some(p)) = (
        agent,
        e.get("pid")
            .and_then(py::num)
            .map(|p| p as i64)
            .filter(|p| *p > 1),
    ) else {
        return false;
    };
    if p == agent {
        return false;
    }
    let Some((comm, _, start)) = sturnus_base::procs::proc(p) else {
        return false;
    };
    let last = e.f("at").unwrap_or(0.0);
    sturnus_base::procs::starts_things(&comm)
        && !(start > 0.0 && last > 0.0 && start > last + HELD_SLACK)
}

/// Whether NAME, which this process's environment gives it (`AMAIL_NAME`), is the name of the agent whose process is
/// AGENT. The deck names the terminal it opens, and everything started there inherits the name: the agent, and
/// every run that agent starts in its turn (`claude -p` from its shell, `codex exec` for a review, a script that
/// calls one). Such a run is not the session. So the name is not taken by an agent that runs under another agent,
/// nor where the board's entry of that name is held by another process that is alive (the starter, where the chain
/// of processes does not lead to it: a run put in the background, which the init process takes over; an agent the
/// session opened in a pane of its own, which the terminal's server starts). What a run's own `amail` commands go
/// by is not changed: the name in their environment, their starter's (`whoami`), as before.
///
/// New after 0.49.0. Until then a run with no window that a session started wrote its events into the session's own
/// entry: its conversation and process in place of the session's for a moment, and, for good, the mark of a run
/// with no window (`from`), by which the deck no longer took the session for one of the person's: it was shown as
/// stopped while it worked.
pub fn name_ours(agent: Option<i64>, name: &str) -> std::io::Result<bool> {
    let Some(pid) = agent else {
        return Ok(true);
    };
    if sturnus_base::procs::under_agent(pid) {
        return Ok(false);
    }
    let e = get(&board_file(name)?)
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    Ok(!held_by_another(&e, agent))
}

/// Who I am: --as NAME, else $AMAIL_NAME, else the session this runs in (a Claude session's own name, codex-...).
pub fn whoami(argv_as: Option<&str>) -> std::io::Result<Option<String>> {
    if let Some(a) = argv_as.filter(|a| !a.is_empty()) {
        return Ok(Some(a.to_string()));
    }
    let t = env("CODEX_THREAD_ID");
    if let Some(n) = env("AMAIL_NAME")
        && !(t.is_some() && sturnus_base::procs::codex_shared())
    {
        // (a name Codex's shared service inherited is not this thread's)
        return Ok(Some(n));
    }
    if let Some(t) = t {
        return Ok(Some(
            name_of_session("codex", &t)?.unwrap_or_else(|| default_name("codex", &t)),
        ));
    }
    let mut by_pid = std::collections::HashMap::new();
    for s in claude_sessions() {
        by_pid.insert(
            py::py_str(s.get("pid").unwrap_or(&Value::Null)),
            name_str(s.get("name")),
        );
    }
    for (pid, _) in &sturnus_base::procs::ancestors(None) {
        if let Some(n) = by_pid.get(&pid.to_string()) {
            return Ok(Some(n.clone()));
        }
    }
    Ok(None)
}

/// A file's records under HOME/p…: path() of it, for writing.
pub fn board_file(name: &str) -> std::io::Result<std::path::PathBuf> {
    path(&["board", &format!("{name}.json")])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn names_and_entries() {
        assert_eq!(default_name("codex", "019a-abcdef123456"), "codex-123456");
        assert_eq!(default_name("claude", "abcdef12-0000"), "claude-abcdef");
        assert_eq!(default_name("codex", "abc"), "codex-abc");
        assert!(
            own_entry(None)
                && own_entry(Some(&json!("cli")))
                && !own_entry(Some(&json!("sdk-cli")))
        );
        let me = std::process::id();
        assert!(
            alive_of(Some(&json!(me)))
                && alive_of(Some(&json!(me.to_string())))
                && alive_of(Some(&json!(me as f64 + 0.5)))
        );
        assert!(!alive_of(None) && !alive_of(Some(&json!("x"))) && !alive_of(Some(&json!([1]))));
    }

    fn line(name: &str, pid: i64, conv: &str, began: i64) -> Obj {
        match json!({"name": name, "pid": pid, "sessionId": conv, "startedAt": began}) {
            Value::Object(o) => o,
            _ => unreachable!(),
        }
    }

    /// The names LINES go by, in their order, with the board holding ENTRIES (name, pid, conversation).
    fn names(given: &[Obj], entries: &[(&str, i64, &str)]) -> Vec<String> {
        let mut lines = given.to_vec();
        apart(&mut lines, &|n| {
            entries.iter().find(|e| e.0 == n).map(|e| {
                match json!({"name": e.0, "pid": e.1, "session": e.2}) {
                    Value::Object(o) => o,
                    _ => unreachable!(),
                }
            })
        });
        for (l, was) in lines.iter().zip(given) {
            // (what Claude Code calls it is kept, where it goes by another name here; nothing else is changed)
            let listed =
                (l.get("name") != was.get("name")).then(|| was.get("name").cloned().unwrap());
            assert_eq!(l.get("listed"), listed.as_ref(), "{l:?}");
            for k in ["pid", "sessionId", "startedAt"] {
                assert_eq!(l.get(k), was.get(k));
            }
        }
        lines.iter().map(|l| name_str(l.get("name"))).collect()
    }

    /// New after 0.49.0. Claude Code calls a session nobody named `<folder>-xx`: two live sessions of one name
    /// were one session to the board, the mailboxes and the deck.
    #[test]
    fn two_live_sessions_of_one_name_go_by_two_names() {
        let old = line("project-3c", 7011, "c-old", 1_000);
        let new = line("project-3c", 7022, "c-new", 9_000);
        let other = line("project-d0", 400, "c-x", 5_000);
        let (t_old, t_new) = (tag_of(&old), tag_of(&new));
        assert!(t_old.len() == 4 && t_old != t_new, "{t_old} {t_new}");
        let own_old = format!("project-3c-{t_old}");
        let own_new = format!("project-3c-{t_new}");

        // Nothing on the board yet: the one that began first keeps the name, in whatever order the list is read.
        let all = [new.clone(), other.clone(), old.clone()];
        assert_eq!(
            names(&all, &[]),
            [own_new.as_str(), "project-d0", "project-3c"]
        );
        assert_eq!(
            names(&[old.clone(), new.clone()], &[]),
            ["project-3c", own_new.as_str()]
        );
        // The one that has gone by the name keeps it: the board's entry of that name is its process's,
        assert_eq!(
            names(&all, &[("project-3c", 7022, "c-gone")]),
            ["project-3c", "project-d0", own_old.as_str()]
        );
        // or of its conversation, where it names no process of theirs;
        assert_eq!(
            names(&all, &[("project-3c", 1, "c-new")]),
            ["project-3c", "project-d0", own_old.as_str()]
        );
        // the process before the conversation (an entry two sessions wrote into, as 0.49.0 left them).
        assert_eq!(
            names(&all, &[("project-3c", 7011, "c-new")]),
            [own_new.as_str(), "project-d0", "project-3c"]
        );
        // An entry of neither: the one that began first.
        assert_eq!(
            names(&all, &[("project-3c", 2, "c-gone")]),
            [own_new.as_str(), "project-d0", "project-3c"]
        );

        // One that went by its own form of the name keeps it when its namesake has ended,
        assert_eq!(
            names(
                &[new.clone(), other.clone()],
                &[(own_new.as_str(), 7022, "c-new")]
            ),
            [own_new.as_str(), "project-d0"]
        );
        // and when another of the name begins: that one is the plain name's then.
        let third = line("project-3c", 50_000, "c-third", 20_000);
        assert_eq!(
            names(
                &[new.clone(), third.clone()],
                &[(own_new.as_str(), 7022, "c-new")]
            ),
            [own_new.as_str(), "project-3c"]
        );
        // Both with a form of their own: neither is the plain name's.
        assert_eq!(
            names(
                &[old.clone(), new.clone()],
                &[
                    (own_new.as_str(), 7022, "c-new"),
                    (own_old.as_str(), 7011, "c-old")
                ]
            ),
            [own_old.as_str(), own_new.as_str()]
        );

        // One conversation open in two places is one session, as before: one name for both,
        let again = line("project-3c", 8000, "c-old", 5_000);
        assert_eq!(
            names(&[old.clone(), again.clone()], &[]),
            ["project-3c", "project-3c"]
        );
        // beside another session of that name too (the tag is its first process's).
        assert_eq!(
            names(
                &[again.clone(), new.clone(), old.clone()],
                &[("project-3c", 7022, "c-new")]
            ),
            [own_old.as_str(), "project-3c", own_old.as_str()]
        );
        // Lines that name no conversation are each a session.
        let (a, b) = (line("project-3c", 10, "", 1), line("project-3c", 11, "", 2));
        let got = names(&[a.clone(), b.clone()], &[]);
        assert_eq!(got[0], "project-3c");
        assert_eq!(got[1], format!("project-3c-{}", tag_of(&b)));

        // Names nobody shares are as Claude Code gives them, whatever they are.
        let lone = [other.clone(), line("notes-map", 7022, "c-new", 9_000)];
        assert_eq!(names(&lone, &[]), ["project-d0", "notes-map"]);

        // Two tags alike (16 bits): each takes its process's number too.
        let first = line("project-3c", 1, "c-1", 1);
        let twin = (2..200_000)
            .map(|pid| line("project-3c", pid, "c-2", 2))
            .find(|l| tag_of(l) == tag_of(&first))
            .expect("no second line of that tag among 200,000");
        let pid = name_str(twin.get("pid"));
        let third = line("project-3c", 300_000, "c-3", 0);
        let got = names(&[first.clone(), twin.clone(), third], &[]);
        let tag = tag_of(&first);
        let (long_first, long_twin) = (
            format!("project-3c-{tag}-1"),
            format!("project-3c-{tag}-{pid}"),
        );
        assert_eq!(
            got,
            [
                long_first.clone(),
                long_twin.clone(),
                "project-3c".to_string()
            ]
        );
        // (and one that has gone by that form keeps it once it is the last of its name, and beside a new one)
        assert_eq!(
            names(
                std::slice::from_ref(&twin),
                &[(long_twin.as_str(), 2, "c-2")]
            ),
            std::slice::from_ref(&long_twin)
        );
        assert_eq!(
            names(
                &[twin.clone(), line("project-3c", 400_000, "c-4", 9)],
                &[(long_twin.as_str(), 2, "c-2")]
            ),
            [long_twin, "project-3c".to_string()]
        );
    }

    #[test]
    fn an_entry_that_tells_of_another_live_session_s_conversation_is_that_session_s() {
        let lines = [
            line("project-3c", 7011, "c-old", 1_000),
            line("notes-map", 7022, "c-new", 9_000),
        ];
        let e = |pid: i64, conv: &str| match json!({"pid": pid, "session": conv}) {
            Value::Object(o) => o,
            _ => unreachable!(),
        };
        // (what 0.49.0 left under the older session's name: the newer one's first event)
        assert!(of_another(&e(7022, "c-new"), Some(7011), &lines));
        // (its own: the conversation its own process shows, or one no live session shows — it has gone on to another)
        assert!(!of_another(&e(7022, "c-new"), Some(7022), &lines));
        assert!(!of_another(&e(7011, "c-before"), Some(7011), &lines));
        assert!(!of_another(&Obj::new(), Some(7011), &lines));
        // (a process not known: any live session's conversation is another's)
        assert!(of_another(&e(7022, "c-new"), None, &lines));
    }
}
