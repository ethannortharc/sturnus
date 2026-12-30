//! The collect: every session there is, as the page shows it. (`Deck.collect`, 3435, and `began`, 3425.)
//!
//! It follows the Python statement by statement, comments and all: what the hooks said (amail's board), Claude Code's
//! own registry, the Codex windows found among the processes, what this page started and has not seen come
//! up yet, where each works (the projects), who started whom, what the summaries say, and at the end the state.

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock};

use regex::Regex;
use serde_json::{Value, json};
use sturnus_base::run::which;
use sturnus_base::{now, paths, py, tx};
use sturnus_terms::{Command, Loc};
use sturnus_transcripts::{
    began_in, codex_family, codex_fileless, codex_launch_thread, codex_meta, codex_run_elsewhere,
    first_time, left_running, subs_shown,
};

use super::world::{alike, begun, came_up, codex_window};
use super::{Hub, ME_NAME, Own, Shown, at, back, has, launched, over, pid_at, text_at, views};
use crate::api::{Born, Obj, Sessions};
use crate::config::model_label;
use crate::util::{codex_others_file, record_trouble, subagents_all, transcript_of};

/// (a summary that says nothing is wanted of the person: "none", "n/a", 无需…)
static NOTHING_WANTED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(无需|不需要|暂无|没有需要|无\n?\z|无。|none|n/?a)").unwrap()
});

/// What the end of its window may still write of a Codex thread, for so many seconds: what comes later is the thread
/// going on somewhere else.
const STIRS_AFTER: f64 = 10.0;

/// A Codex window: a TUI process, showing one thread (by its resume id, else by its folder).
struct Tui {
    pid: i64,
    loc: Option<Loc>,
    cwd: Option<String>,
    thread: Option<String>,
    resume: bool,
    marker: Option<String>,
    start: f64,
}

impl Tui {
    /// The thread it was opened to go on with, when it names one (`t['thread']` being true).
    fn thread(&self) -> Option<&str> {
        self.thread.as_deref().filter(|t| !t.is_empty())
    }

    fn to_obj(&self) -> Obj {
        obj(json!({
            "pid": self.pid, "loc": loc_value(self.loc.as_ref()), "cwd": self.cwd, "thread": self.thread,
            "resume": self.resume, "marker": self.marker, "start": self.start,
        }))
    }
}

pub(crate) fn obj(v: Value) -> Obj {
    match v {
        Value::Object(o) => o,
        _ => Obj::new(),
    }
}

pub(crate) fn loc_value(loc: Option<&Loc>) -> Value {
    loc.map_or(Value::Null, Loc::to_value)
}

/// `a or b`, of values.
fn or(a: &Value, b: &Value) -> Value {
    if py::truthy(a) { a.clone() } else { b.clone() }
}

fn set(s: &mut Obj, k: &str, v: impl Into<Value>) {
    s.insert(k.into(), v.into());
}

/// (renamed in its own CLI: its places on channels go with it, to the name it has now, once.) A Claude Code session
/// renamed leaves its old entry on the board beside the one its next hook makes, gone: two rows of one id. The name it
/// has now is the one of the row that has not ended, else of the one that stirred last; its other names, and the name
/// it had at the last collect, hand their places over to it when that name is new, and not again. (A window the hooks
/// have not named has no places.)
fn names_follow(own: &mut Own, sessions: &[Obj]) -> anyhow::Result<()> {
    let mut ids: Vec<(String, Vec<&Obj>)> = Vec::new();
    let mut place: HashMap<String, usize> = HashMap::new();
    for s in sessions.iter().filter(|s| !has(s, "unknown")) {
        let id = py::py_str(at(s, "id"));
        match place.get(&id) {
            Some(&i) => ids[i].1.push(s),
            None => {
                place.insert(id.clone(), ids.len());
                ids.push((id, vec![s]));
            }
        }
    }
    for (id, rows) in ids {
        let rank = |s: &Obj| (!over(s), py::num0(at(s, "at")));
        // (the first of those that tie)
        let now = rows
            .iter()
            .copied()
            .reduce(|a, b| if rank(b) > rank(a) { b } else { a })
            .expect("one row at least");
        let name = py::py_str(at(now, "name"));
        let was = own.names.get(&id).cloned();
        if name.is_empty() || was.as_deref() == Some(name.as_str()) {
            continue;
        }
        let mut olds: Vec<String> = Vec::new();
        for o in rows.iter().map(|s| py::py_str(at(s, "name"))).chain(was) {
            if !o.is_empty() && o != name && !olds.contains(&o) {
                olds.push(o);
            }
        }
        for o in &olds {
            sturnus_mail::move_member(o, &name)?;
        }
        own.names.insert(id, name);
    }
    Ok(())
}

/// One that was given its first words as it was started begins with them by itself, and is a session a few seconds after.
/// Where it is none after so long and its terminal is open, it stands at a question of its agent's own there (whether to
/// trust the folder, a sign-in), which only the person can answer.
const BEGUN: f64 = 60.0;

/// Whether what was started (L) is known to begin with its first words by itself, and to be a session once it has: its
/// card then stays for as long as its terminal is open, under the name it was given. (Fixed after 0.61.0: a Codex that a
/// session had started stood at such a question; its card said it was ready for the person's first message, and after an
/// hour it was gone, and the name with it.)
fn lasting(l: &Obj) -> bool {
    has(l, "given") && matches!(text_at(l, "kind"), "claude" | "codex")
}

/// The card of what was started under MARKER (L, as it was put), as long as it is no session. UP: a window of Codex's is
/// seen in its terminal; SETUP: what runs there is still the person's setup command.
fn starting_card(marker: &str, l: &Obj, now: f64, up: bool, setup: bool) -> Obj {
    // (what the setup command took is not the agent's: it is started once that has ended)
    let since = now - py::num0(at(l, "at")).max(py::num0(at(l, "set_up")));
    let (state, summary, needs_you): (&str, String, &str) = if setup {
        // (its terminal runs the person's setup command before the agent: at work, and nothing to look at yet)
        let cmd = py::text(at(l, "setup"));
        let said = tx(
            &format!("在跑这个仓库的准备命令，跑完 agent 才开始：{cmd}"),
            &format!(
                "Running the repository's setup command; the agent starts once it ends: {cmd}"
            ),
        )
        .to_string();
        ("working", said, "")
    } else if since <= 8.0 {
        ("working", tx("正在启动…", "Starting…").into(), "")
    } else if lasting(l) && since > BEGUN {
        (
            "waiting",
            tx(
                "还没开始：它停在自己窗口里的一个提问上，等你回答",
                "Not begun: it stands at a question in its own window, for you to answer",
            )
            .into(),
            tx(
                "去它的窗格回答它的提问（多半是：是否信任这个目录），答完它就开始做交给它的事",
                "Answer its question in its pane (most often: whether to trust this folder); it then begins with what it was given",
            ),
        )
    } else if up && has(l, "given") {
        // (its window is up: Codex registers a thread at its first message, which it was given)
        let said = tx(
            "开好了，正在开始做交给它的事",
            "Up, and beginning with what it was given",
        );
        ("working", said.into(), "")
    } else if up {
        (
            "idle",
            tx(
                "开好了，等你说第一句话（Codex 收到第一句话才登记成会话；窗格里若在问是否信任这个目录，先在那里回答）",
                "Ready for your first message (Codex registers a session at its first message; if its pane asks whether to trust this folder, answer there first)",
            )
            .into(),
            "",
        )
    } else {
        (
            "waiting",
            tx(
                "刚开起来，还没登记成会话",
                "Just started, not registered as a session yet",
            )
            .into(),
            tx(
                "去它的窗格看一眼：多半在等你确认（比如是否信任这个目录）",
                "Take a look at its pane: it is probably waiting for you to confirm (for example, whether to trust this folder)",
            ),
        )
    };
    let mut card = obj(json!({
        "id": format!("new:{marker}"), "name": at(l, "name"), "kind": at(l, "kind"), "state": state,
        "since": at(l, "at"), "at": now, "cwd": at(l, "cwd"), "loc": null, "unknown": true, "starting": true,
        "kept": at(l, "kept"), "summary": summary, "needs_you": needs_you,
    }));
    if !setup && lasting(l) && since > BEGUN {
        card.insert("stands".into(), true.into());
    }
    card
}

impl Hub {
    /// When a session began: its conversation's first timestamp, else its process's start, else when this deck first
    /// saw it.
    pub(crate) fn began(&self, own: &mut Own, s: &Obj, born: &Born) -> f64 {
        let id = py::py_str(at(s, "id"));
        if let Some(t) = own.born_at.get(&id) {
            return *t;
        }
        let t = transcript_of(s)
            .and_then(|p| first_time(&p))
            .filter(|t| *t != 0.0)
            .or_else(|| {
                pid_at(s, "pid")
                    .and_then(|p| born.get(&p).copied())
                    .filter(|t| *t != 0.0)
            })
            .unwrap_or_else(now);
        own.born_at.insert(id, t);
        t
    }

    /// What was started before this deck was begun again, and was no session yet: its cards again (`launched`), once.
    /// The time a setup command took was not kept with it: its agent has its time to begin from now on.
    fn launched_again(&self, own: &mut Own) {
        if own.again {
            return;
        }
        let Ok(kept) = launched::all(&self.book) else {
            return; // (looked at again at the next)
        };
        own.again = true;
        let mut cards = self.launched.lock().unwrap();
        for (mark, mut l) in kept {
            if has(&l, "setup") {
                l.insert("set_up".into(), now().into());
            }
            cards.entry(mark).or_insert(Value::Object(l));
        }
    }

    /// The setup commands that run in terminals this deck has no card for (it started anew since it opened them): their
    /// cards again, as they were put (`kept::setup::unshown`). What cannot be read now is looked at again at the next.
    fn setups_seen(&self) {
        let shown: HashSet<String> = self.launched.lock().unwrap().keys().cloned().collect();
        if let Ok(again) = crate::kept::setup::unshown(&self.book, &*self.terms.a, &shown) {
            let mut launched = self.launched.lock().unwrap();
            for (mark, card) in again {
                launched.insert(mark, Value::Object(card));
            }
        }
    }

    pub fn collect(&self) -> anyhow::Result<()> {
        let mut own = self.own.lock().unwrap();
        let own = &mut *own;
        let t = &self.terms;
        let cache = paths::cache().to_string_lossy().into_owned();
        let cache_was = paths::cache_was();
        let mut parts = sturnus_base::pace::Parts::of("collect");
        let ps = t.procs();
        let born: Born = ps.iter().map(|p| (p.pid, p.start)).collect();
        parts.done("processes");
        let raw = sturnus_mail::board()?;
        let rows = sturnus_mail::rows()?;
        let reg: HashMap<String, Obj> = sturnus_mail::claude_sessions()
            .into_iter()
            .map(|s| (py::py_str(at(&s, "name")), s))
            .collect();
        parts.done("board");
        let mut sessions: Vec<Obj> = Vec::new();
        for (name, e) in &rows {
            let Some(e) = e.as_object() else { continue };
            let cwd = py::text(at(e, "cwd"));
            if cwd.starts_with(&cache) || cache_was.as_deref().is_some_and(|c| cwd.starts_with(c)) {
                continue; // (the deck's own model runs: a summary, a check, a draft)
            }
            let kind = if has(e, "kind") {
                py::py_str(at(e, "kind"))
            } else {
                "?".into()
            };
            let parent = at(e, "parent").as_object().filter(|p| !p.is_empty());
            // (a run with no window names the pane it was started from, `from`. An entry whose own process is alive
            // and has a window is no such run: until 0.49.0 a run a session started went by the session's name and
            // wrote that into the session's entry (`sturnus_mail::name_ours`), which keeps it until the session's next
            // event; the session was then no session of the person's here, and shown as stopped while it worked)
            // (its own process: not one that began after the entry's last event, given its number since. A Codex
            // thread's is the shared service, where its hooks run: a run of Codex's own, `codex exec`, has a process
            // of its own, so an entry the service holds is a window's thread, and the word in it was left by a run
            // one of its commands started)
            let windowed = pid_at(e, "pid")
                .and_then(|p| ps.iter().find(|x| x.pid == p))
                .is_some_and(|x| {
                    let service =
                        kind == "codex" && sturnus_base::procs::codex_service(&x.comm, &x.args);
                    (service
                        || (sturnus_base::procs::agent_line(&x.comm, &x.args)
                            && !sturnus_base::procs::headless_line(&kind, &x.args)))
                        && !(x.start > 0.0
                            && py::num0(at(e, "at")) > 0.0
                            && x.start > py::num0(at(e, "at")) + sturnus_mail::HELD_SLACK)
                });
            let sid = if has(e, "session") {
                py::py_str(at(e, "session"))
            } else {
                name.clone()
            };
            let mut s = obj(json!({
                "id": format!("{kind}:{sid}"), "name": name, "kind": kind, "session": at(e, "session"),
                "state": or(at(e, "state"), &json!("idle")),
                "since": or(at(e, "since"), &or(at(e, "at"), &json!(0))), "at": or(at(e, "at"), &json!(0)),
                "cwd": at(e, "cwd"), "tool": at(e, "tool"), "tool_at": at(e, "tool_at"), "tool_end": at(e, "tool_end"),
                "said": at(e, "said"),
                "replied": at(e, "turn_end"),
                "unread": e.get("unread").cloned().unwrap_or(json!(0)), "pid": at(e, "pid"),
                "transcript": at(e, "transcript"), "loc": loc_value(t.place_from(&Value::Object(e.clone())).as_ref()),
                "parent": parent.map(|p| at(p, "name").clone()), "parent_pid": parent.map(|p| at(p, "pid").clone()),
                // (a headless run: the pane it was started from)
                "from": if at(e, "from").is_object() && !windowed { loc_value(t.place_from(at(e, "from")).as_ref()) } else { Value::Null },
            }));
            let empty = Obj::new();
            // (the entry as it is on the board, where it is this row's: one that tells of another live session's
            // conversation was not merged into the row (`rows`), and what it asks is not this session's question)
            let r = raw
                .get(name)
                .and_then(Value::as_object)
                .filter(|r| at(r, "session") == at(e, "session"))
                .unwrap_or(&empty);
            // (Claude Code's own registry says whether it waits: that is taken as it is)
            let listed = reg.get(name).filter(|_| kind == "claude");
            if at(r, "state") == "waiting"
                && py::num0(at(r, "at")) >= py::num0(at(&s, "at")) - 1.0
                && listed.is_none()
                && !over(&s)
            {
                set(&mut s, "state", "waiting");
            }
            if text_at(&s, "state") == "waiting" && at(r, "state") == "waiting" {
                set(&mut s, "waiting_for", at(r, "waiting_for").clone());
                set(&mut s, "asking", at(r, "asking").clone());
            }
            if let Some(c) = listed {
                set(&mut s, "cc_status", at(c, "status").clone());
                set(
                    &mut s,
                    "cc_since",
                    py::num0(at(c, "statusUpdatedAt")) / 1000.0,
                );
            }
            let waits = text_at(&s, "state") == "waiting";
            set(&mut s, "prompting", waits); // (at a permission or choice prompt: typed text would answer it)
            // (the folder it was opened in: Claude Code's own record while it runs, else where its conversation began,
            // else the one amail saw first; its hooks report the folder each command runs in)
            let mut home = listed.map_or(Value::Null, |c| at(c, "cwd").clone());
            if !py::truthy(&home) {
                home = began_in(&transcript_of(&s).unwrap_or_default())
                    .map_or(Value::Null, Value::from);
            }
            if !py::truthy(&home) {
                home = or(at(e, "home"), at(&s, "cwd"));
            }
            set(&mut s, "home", home);
            if let Some(c) = listed {
                // (the pane its process runs in now: its own process, not another given its number since)
                let live = py::int_of(at(c, "pid"))
                    .filter(|_| sturnus_mail::claude_own(c))
                    .and_then(|pid| t.place_of(pid));
                if let Some(live) = &live {
                    set(&mut s, "loc", live.to_value());
                }
                set(&mut s, "loc_live", live.is_some()); // (a phone types only into a pane found now)
            }
            if kind == "codex" {
                set(&mut s, "loc", Value::Null); // (set below, from the Codex window showing it)
                if codex_others_file(&s) {
                    set(&mut s, "transcript", Value::Null); // (a sub-agent's file, left in its entry: its own is found by its id)
                }
            }
            sessions.push(s);
        }
        parts.done("rows");
        // (the commands the agents have running; what each is, and whether its session waits for it, is told below:
        // `back`. `bg`: a Claude Code session whose turn is over and that left a command or a Monitor running, and what)
        let pids: Vec<i64> = sessions
            .iter()
            .filter(|s| at(s, "kind") == "claude" && !over(s))
            .filter_map(|s| pid_at(s, "pid"))
            .collect();
        let codexes: Vec<i64> = ps
            .iter()
            .filter(|p| p.comm == "codex")
            .map(|p| p.pid)
            .collect();
        let commands = t.commands_of(&pids, &codexes);
        let under = |pid: Option<i64>| -> Vec<&Command> {
            commands
                .iter()
                .filter(|c| Some(c.agent) == pid && c.thread.is_empty())
                .collect()
        };
        for s in sessions
            .iter_mut()
            .filter(|s| at(s, "cc_status") == "shell")
        {
            let mut bg = back::short_commands(&under(pid_at(s, "pid")));
            if bg.is_empty() {
                bg.push(tx("后台还有在跑的", "something still runs in the background").into());
            }
            set(s, "bg", bg);
        }
        parts.done("commands");
        // Codex windows: the TUI processes, each showing one thread (by its resume id, else by its folder)
        let mut tuis: Vec<Tui> = Vec::new();
        for p in &ps {
            let a = &p.args;
            if !codex_window(&p.comm, a) {
                continue;
            }
            if !self.here.reports_here(p.pid, p.start) {
                continue; // (a window of another instance's: that one's to show)
            }
            let (loc, mut cwd) = (t.place_of(p.pid), t.cwd_of(p.pid));
            let d = a[..a.len() - 1]
                .iter()
                .position(|x| x == "-C" || x == "--cd")
                .map(|i| a[i + 1].clone())
                .filter(|d| !d.is_empty())
                .or_else(|| {
                    a.iter()
                        .find(|x| x.starts_with("--cd="))
                        .map(|x| x[5..].to_string())
                })
                .filter(|d| !d.is_empty());
            if let (Some(d), Some(c)) = (&d, cwd.as_deref().filter(|c| !c.is_empty())) {
                // (codex -C <folder>: the thread's folder, not the shell's)
                cwd = Some(py::normpath(&py::pjoin(c, &py::expanduser(d))));
            }
            let at_resume = a.iter().position(|x| x == "resume");
            let tid = at_resume
                .and_then(|i| a.get(i + 1))
                .filter(|x| !x.starts_with('-'))
                .cloned();
            tuis.push(Tui {
                pid: p.pid,
                loc,
                cwd,
                thread: tid,
                resume: at_resume.is_some(),
                marker: t.env_of(p.pid, "STURNUS_NEW"),
                start: p.start,
            });
        }
        // (the live Codex threads, taken out of the list while they are worked on: the Python holds them in a list of
        // their own beside it, the same dicts)
        let cx: Vec<usize> = (0..sessions.len())
            .filter(|&i| at(&sessions[i], "kind") == "codex" && !over(&sessions[i]))
            .collect();
        let mut codex: Vec<Obj> = cx
            .iter()
            .map(|&i| std::mem::take(&mut sessions[i]))
            .collect();
        for s in codex.iter_mut() {
            if codex_fileless(s, &transcript_of) {
                // (the desktop app's own run: no session, and under no one's)
                set(s, "sub", tx("临时线程", "short-lived thread"));
            }
        }
        let meta = |s: &Obj| codex_meta(&transcript_of(s).unwrap_or_default());
        // (sub-agent threads: with the thread that started them, not sessions of their own)
        codex_family(&mut codex, &meta);
        // (a window shows a thread that has stirred since it opened; one opened with `codex resume` and no id, an older one
        // too: the person picks it there. A new window has none until its first message: Codex registers a thread then)
        // (a thread's folder: where it began, as its file's first line says; its hooks report each command's folder instead)
        let home = |s: &Obj| or(at(&meta(s), "cwd"), at(s, "cwd"));
        let may_show = |w: &Tui, s: &Obj| {
            py::eq(&home(s), &w.cwd.clone().map_or(Value::Null, Value::from))
                && ((w.resume && w.thread().is_none()) || py::num0(at(s, "at")) >= w.start - 5.0)
        };
        let ps_rows = OnceCell::new();
        let ps_as_rows = || -> &Vec<Obj> {
            ps_rows.get_or_init(|| {
                ps.iter()
                    .map(|p| {
                        obj(json!({"pid": p.pid, "comm": p.comm, "args": p.args, "start": p.start}))
                    })
                    .collect()
            })
        };
        let mut shown: HashSet<i64> = HashSet::new();
        let mut newest_first: Vec<usize> = (0..tuis.len()).collect();
        newest_first.sort_by(|&a, &b| tuis[b].start.total_cmp(&tuis[a].start));
        // (a thread a window may be given by folder and time: no window's yet, no one's sub-agent, and not a headless run,
        // which has the pane it was started from for its origin)
        let free = |w: &Tui, s: &Obj| {
            may_show(w, s)
                && !has(s, "loc")
                && !has(s, "parent")
                && !has(s, "sub")
                && !has(s, "from")
        };
        let give = |codex: &mut [Obj], shown: &mut HashSet<i64>, w: &Tui, h: usize| {
            set(&mut codex[h], "loc", loc_value(w.loc.as_ref()));
            set(&mut codex[h], "window_pid", w.pid);
            shown.insert(w.pid);
        };
        // (each window keeps the thread it has: first the threads the windows name by their resume id, then, the newest
        // window first, a thread begun since a window opened (it is that window's), then the thread a window showed at
        // the last collect, and only then are the rest given by folder and time to windows that have none, the newest
        // first. A new window so takes no thread another window holds. A window outside any multiplexer is known by its
        // resume id only)
        let mut hits: Vec<Option<usize>> = vec![None; tuis.len()];
        let mut elsewhere: Vec<bool> = vec![false; tuis.len()];
        for &k in &newest_first {
            let w = &tuis[k];
            let Some(h) = w.thread().and_then(|th| {
                codex
                    .iter()
                    .position(|s| at(s, "session").as_str() == Some(th))
            }) else {
                continue;
            };
            if codex_run_elsewhere(&codex[h], &w.to_obj(), ps_as_rows()) {
                // (a window opened on a thread that an app of its own is running: locked there, and no terminal of the
                // thread's. The thread stays where it runs; the window is told of beside it, to be looked at or closed)
                set(
                    &mut codex[h],
                    "looks",
                    json!({"pid": w.pid, "loc": loc_value(w.loc.as_ref())}),
                );
                shown.insert(w.pid);
                elsewhere[k] = true;
                continue;
            }
            give(&mut codex, &mut shown, w, h);
            hits[k] = Some(h);
        }
        let open = |k: usize, hits: &[Option<usize>]| {
            hits[k].is_none() && !elsewhere[k] && tuis[k].loc.is_some()
        };
        for &k in &newest_first {
            if !open(k, &hits) {
                continue;
            }
            let w = &tuis[k];
            let mut best: Option<(usize, f64)> = None;
            for (j, s) in codex.iter().enumerate() {
                if free(w, s) && self.began(own, s, &born) >= w.start - 5.0 {
                    let key = py::num0(at(s, "at"));
                    if best.is_none_or(|(_, b)| key > b) {
                        best = Some((j, key));
                    }
                }
            }
            if let Some((h, _)) = best {
                give(&mut codex, &mut shown, w, h);
                hits[k] = Some(h);
            }
        }
        let held = std::mem::take(&mut own.held);
        for &k in &newest_first {
            let w = &tuis[k];
            if !open(k, &hits) {
                continue;
            }
            let Some(h) = held
                .get(&(w.pid, w.start.to_bits()))
                .and_then(|id| codex.iter().position(|s| at(s, "id").as_str() == Some(id)))
                .filter(|&h| free(w, &codex[h]))
            else {
                continue;
            };
            give(&mut codex, &mut shown, w, h);
            hits[k] = Some(h);
        }
        for &k in &newest_first {
            if !open(k, &hits) {
                continue;
            }
            let w = &tuis[k];
            let mut best: Option<(usize, (bool, f64))> = None;
            for (j, s) in codex.iter().enumerate() {
                if !free(w, s) {
                    continue;
                }
                let key = (
                    self.began(own, s, &born) >= w.start - 5.0,
                    py::num0(at(s, "at")),
                );
                if best.is_none_or(|(_, b)| key > b) {
                    best = Some((j, key));
                }
            }
            if let Some((h, _)) = best {
                give(&mut codex, &mut shown, w, h);
                hits[k] = Some(h);
            }
        }
        // (a thread is in one window at a time: those the windows were given, and those they were opened to go on with)
        let named = tuis.iter().filter_map(|w| w.thread().map(String::from));
        let given = codex.iter().filter(|s| has(s, "window_pid"));
        let mut taken: HashSet<String> = given.map(|s| py::py_str(at(s, "session"))).collect();
        taken.extend(named);
        for &k in &newest_first {
            let w = &tuis[k];
            if elsewhere[k] {
                continue;
            }
            if let Some(h) = hits[k] {
                own.held
                    .insert((w.pid, w.start.to_bits()), py::py_str(at(&codex[h], "id")));
                let marker = w.marker.clone().unwrap_or_default();
                if let Some((want, since)) = self.name_due(&marker, &codex[h])
                    && text_at(&codex[h], "name") != want
                {
                    let (ok, _) = self.rename(&codex[h], &want, since)?;
                    if ok {
                        self.pending.lock().unwrap().shift_remove(&marker);
                    }
                }
            } else {
                // (a live window whose session the hooks have not named yet: it is there all the same)
                // (its thread: the one it was opened to go on with, else the one begun as it opened)
                let went_on = w
                    .thread()
                    .and_then(|th| transcript_of(&obj(json!({"kind": "codex", "session": th}))));
                let (file, thread) = match went_on.filter(|f| !f.is_empty()) {
                    Some(f) => (Some(f), w.thread.clone()),
                    None => match codex_launch_thread(w.start, w.cwd.as_deref(), &taken) {
                        Some((f, th)) => {
                            taken.insert(th.clone());
                            (Some(f), Some(th))
                        }
                        None => (None, None),
                    },
                };
                let mut row = views::window(
                    "codex",
                    w.pid,
                    w.loc.as_ref(),
                    w.start,
                    w.cwd.as_deref(),
                    file.as_deref(),
                    thread.as_deref(),
                );
                if has(&row, "session") && now() - w.start > 30.0 {
                    // (its hooks name a thread within seconds of its first words)
                    set(&mut row, "silent", self.here.codex_silent(&ps));
                }
                sessions.push(row);
            }
        }
        let mut ended = self.windows_ended.lock().unwrap();
        ended.retain(|id, when| {
            let mut its = codex.iter().filter(|s| at(s, "id").as_str() == Some(id));
            its.any(|s| py::num0(at(s, "at")) <= *when + STIRS_AFTER)
        });
        for s in codex.iter_mut() {
            // (a thread of a Codex window that no window shows now: quit, closed, or /new; Codex says nothing then)
            if has(s, "window_pid") || has(s, "parent") || has(s, "sub") || has(s, "from") {
                continue;
            }
            if ended.contains_key(text_at(s, "id")) {
                // (the deck ended its window: that is known, and not waited out)
                set(s, "state", "gone");
                continue;
            }
            if at(&meta(s), "originator") != "codex-tui" {
                continue;
            }
            if now() - py::num0(at(s, "at")) > 120.0
                && !tuis
                    .iter()
                    .any(|w| !shown.contains(&w.pid) && may_show(w, s))
            {
                // (not one that stirred in the last two minutes: a doubt costs a stray row for a while, not a page)
                set(s, "state", "gone");
            }
        }
        drop(ended);
        for (i, s) in cx.into_iter().zip(codex) {
            sessions[i] = s;
        }
        // (why a turn ended on an error: the board's word, or a Codex thread's file's: `go_on`)
        self.go_on_mark(own, &mut sessions, &raw);
        let now = now();
        parts.done("codex");
        // (what the deck opened before it started anew: its cards again, those of the setup commands that still run too)
        self.launched_again(own);
        self.setups_seen();
        // (what this page started and is not a session yet: a card that says so)
        let launched: Vec<(String, Obj)> = self
            .launched
            .lock()
            .unwrap()
            .iter()
            .map(|(k, l)| (k.clone(), l.as_object().cloned().unwrap_or_default()))
            .collect();
        // (those whose terminal runs the person's setup command before the agent: what the deck sees for sure is that
        // program's process there, with the mark the terminal was opened under; once it has become the agent, or what
        // it ended with is known, it is not setting up any more)
        let setting: Vec<&str> = launched
            .iter()
            .filter(|(m, l)| has(l, "setup") && !crate::kept::setup::done(&self.book, m))
            .map(|(m, _)| m.as_str())
            .collect();
        let setting = crate::kept::setup::wrappers(&*t.a, &setting);
        for (marker, l) in launched {
            let since = now - py::num0(at(&l, "at"));
            let forget = || {
                self.launched.lock().unwrap().shift_remove(&marker);
                // (one still kept is let go of again by a deck begun again)
                let _ = launched::gone(&self.book, &marker);
            };
            let (pid, loc) = (since <= 3600.0 || lasting(&l))
                .then(|| begun(t, &marker, text_at(&l, "kind")))
                .flatten()
                .unzip();
            if loc.is_none() && since > 20.0 {
                forget(); // (it ended, or never came up; or it is no session after an hour, whatever it is)
                continue;
            }
            if came_up(loc.as_ref(), &sessions) {
                forget();
                continue;
            }
            // (it stands for the window in its pane, which has no name yet. One whose place is not known yet stands
            // for none, also for none that is in no pane)
            let lv = loc_value(loc.as_ref());
            if loc.is_some() {
                sessions.retain(|x| !(has(x, "unknown") && py::eq(at(x, "loc"), &lv)));
            }
            let up = at(&l, "kind") == "codex"
                && tuis
                    .iter()
                    .any(|w| w.marker.as_deref() == Some(marker.as_str()));
            let setup = setting.contains_key(&marker);
            if setup && let Some(Value::Object(l)) = self.launched.lock().unwrap().get_mut(&marker)
            {
                l.insert("set_up".into(), now.into());
            }
            let mut card = starting_card(&marker, &l, now, up, setup);
            card.insert("loc".into(), lv);
            if let Some(p) = pid {
                // (its terminal's process, the agent's or what is to become it: what a stop ends)
                card.insert("pid".into(), p.into());
                card.insert("pid_at".into(), t.a.proc(p).map_or(0.0, |x| x.2).into());
            }
            sessions.push(card);
        }
        // (started to work on a task: once it is a session, that task's)
        let linking: Vec<(String, Obj)> = self
            .linking
            .lock()
            .unwrap()
            .iter()
            .map(|(k, l)| (k.clone(), l.as_object().cloned().unwrap_or_default()))
            .collect();
        for (marker, l) in linking {
            // (`l['loc'] or marked(marker)`: asked once, and only when a session in a pane is there to be held against it)
            let place = OnceCell::new();
            let place = || -> &Value {
                place.get_or_init(|| {
                    if has(&l, "loc") {
                        at(&l, "loc").clone()
                    } else {
                        loc_value(t.marked(&marker).as_ref())
                    }
                })
            };
            let x = sessions
                .iter()
                .find(|x| has(x, "loc") && py::eq(at(x, "loc"), place()) && !has(x, "unknown"));
            if let Some(x) = x {
                sturnus_mail::task_do(json!({
                    "do": "set", "who": sturnus_mail::task_who(at(x, "name").as_str()), "id": at(&l, "task"), "status": "doing",
                    "session": {"name": at(x, "name"), "sid": at(x, "id"), "kind": at(x, "kind")},
                }))?;
            }
            if x.is_some() || now - py::num0(at(&l, "at")) > 900.0 {
                self.linking.lock().unwrap().shift_remove(&marker);
            }
        }
        parts.done("started");
        let mut loose: Vec<usize> = Vec::new();
        // (the sessions of which a sub-agent goes on in the background)
        let mut agents: HashSet<String> = HashSet::new();
        for (i, s) in sessions.iter_mut().enumerate() {
            if !self.projects.attribute(s) {
                loose.push(i);
            }
            if at(s, "kind") == "claude" && !over(s) {
                let mut subs = subagents_all(s);
                let pid = pid_at(s, "pid");
                let cmds = under(pid);
                let from = pid.and_then(|p| born.get(&p).copied()).unwrap_or(0.0);
                // (what its conversation says of its background, read only where something may be going on there: whether
                // a sub-agent is over is the conversation's to say, not its file's)
                if !cmds.is_empty() || at(s, "cc_status") == "shell" || !subs.is_empty() {
                    let left = transcript_of(s)
                        .filter(|p| !p.is_empty())
                        .map(|p| left_running(&p))
                        .unwrap_or_default();
                    let over = text_at(s, "state") == "idle";
                    let on = back::agents_on(&mut subs, &left, from, now, over);
                    if on.is_some() {
                        agents.insert(text_at(s, "id").to_string());
                    }
                    let jobs = back::claude_jobs(s, &cmds, &left, from, on);
                    if !jobs.is_empty() {
                        set(s, "jobs", jobs);
                    }
                }
                subs_shown(&mut subs);
                set(
                    s,
                    "subs",
                    Value::Array(subs.into_iter().map(Value::Object).collect()),
                );
            } else if at(s, "kind") == "codex" && !over(s) && has(s, "session") {
                let cmds: Vec<&Command> = commands
                    .iter()
                    .filter(|c| c.thread == text_at(s, "session"))
                    .collect();
                let jobs = back::codex_jobs(s, &cmds);
                if !jobs.is_empty() {
                    set(s, "jobs", jobs);
                }
            }
        }
        parts.done("background");
        names_follow(own, &sessions)?;
        let by_name: HashMap<String, usize> = sessions
            .iter()
            .enumerate()
            .map(|(i, s)| (py::py_str(at(s, "name")), i))
            .collect();
        let mut by_pid: HashMap<i64, usize> = sessions
            .iter()
            .enumerate()
            .filter_map(|(i, s)| pid_at(s, "pid").map(|p| (p, i)))
            .collect();
        for (i, s) in sessions.iter().enumerate() {
            if let Some(w) = pid_at(s, "window_pid") {
                by_pid.entry(w).or_insert(i);
            }
        }
        // (who started a session, as its hooks or its process say: `by_name.get(s.get('parent')) or by_pid.get(s.get('parent_pid'))`)
        let started_by = |s: &Obj| -> Option<usize> {
            at(s, "parent")
                .as_str()
                .and_then(|n| by_name.get(n))
                .or_else(|| pid_at(s, "parent_pid").and_then(|p| by_pid.get(&p)))
                .copied()
        };
        // (one opened outside any workspace — in the home folder, a scratch folder: in the workspace of the session that
        // started it, else the one most sessions opened in its group are in, rather than wherever it works now)
        let apart: HashSet<usize> = loose.iter().copied().collect();
        let mut placed: HashMap<String, Vec<(String, usize)>> = HashMap::new();
        let group_of = |v: &Value| {
            v.as_object()
                .map(|l| py::text(at(l, "session")))
                .filter(|g| !g.is_empty())
        };
        for (i, x) in sessions.iter().enumerate() {
            if let Some(g) = group_of(at(x, "loc"))
                && !apart.contains(&i)
                && has(x, "workspace")
            {
                let counts = placed.entry(g).or_default();
                let w = py::py_str(at(x, "workspace"));
                match counts.iter_mut().find(|(k, _)| *k == w) {
                    Some((_, n)) => *n += 1,
                    None => counts.push((w, 1)),
                }
            }
        }
        for &i in &loose {
            let p = started_by(&sessions[i]).filter(|&p| p != i && has(&sessions[p], "workspace"));
            let s = &sessions[i];
            let g = group_of(if has(s, "loc") {
                at(s, "loc")
            } else {
                at(s, "from")
            })
            .and_then(|g| placed.get(&g));
            let (wkey, how) = match (p, g) {
                (Some(p), _) => (py::py_str(at(&sessions[p], "workspace")), "parent"),
                // (`most_common(1)`: the one most are in, the first of those that tie)
                (None, Some(g)) => {
                    let most = g.iter().map(|(_, n)| *n).max().unwrap_or(0);
                    (
                        g.iter()
                            .find(|(_, n)| *n == most)
                            .map(|(w, _)| w.clone())
                            .unwrap_or_default(),
                        "group",
                    )
                }
                (None, None) => continue,
            };
            if let Some(path) = Some(wkey)
                .filter(|w| !w.is_empty())
                .and_then(|w| self.projects.wpath(&w))
                .filter(|p| !p.is_empty())
            {
                self.projects.settle(&mut sessions[i], &path, how);
            }
        }
        for s in sessions.iter_mut() {
            let b = self.began(own, s, &born);
            set(s, "born", b);
        }
        // (who started a headless run: the live session in the pane it was started from, started before it)
        let starter = |sessions: &[Obj], i: usize| -> Option<usize> {
            let s = &sessions[i];
            if !has(s, "from") {
                return None;
            }
            // (one that has ended: before its last word)
            let reference = pid_at(s, "pid")
                .and_then(|p| born.get(&p).copied())
                .filter(|t| *t != 0.0)
                .unwrap_or_else(|| py::num0(at(s, "at")));
            sessions.iter().enumerate().position(|(j, x)| {
                j != i
                    && !has(x, "from")
                    && py::eq(at(x, "loc"), at(s, "from"))
                    && !over(x)
                    && pid_at(x, "pid")
                        .or_else(|| pid_at(x, "window_pid"))
                        .and_then(|p| born.get(&p).copied())
                        .unwrap_or(0.0)
                        <= reference
            })
        };
        let sums = self.summaries.get().map(|s| s.sums());
        for i in 0..sessions.len() {
            if has(&sessions[i], "starting") {
                set(&mut sessions[i], "stale", false);
                set(&mut sessions[i], "hidden", false);
                continue;
            }
            let p = started_by(&sessions[i])
                .or_else(|| starter(&sessions, i))
                .filter(|&p| p != i);
            let p = p.map(|p| {
                (
                    at(&sessions[p], "name").clone(),
                    at(&sessions[p], "id").clone(),
                )
            });
            let s = &mut sessions[i];
            let sid = py::py_str(at(s, "id"));
            let sm = sums.as_ref().and_then(|x| x.get(&sid)).unwrap_or_default();
            let mut need = py::text(at(&sm, "needs_you"));
            if NOTHING_WANTED.is_match(&need) {
                need = String::new();
            }
            set(s, "summary", at(&sm, "summary").clone());
            set(s, "status", at(&sm, "status").clone());
            set(s, "needs_you", need.clone());
            set(s, "summary_at", at(&sm, "at").clone());
            set(s, "title", or(at(&sm, "title"), &json!("")));
            let asks = sums.as_ref().map(|x| x.open_asks(&sid)).unwrap_or_default();
            let asks: Vec<Value> =
                asks.iter().map(|a| json!({"id": at(a, "id"), "what": at(a, "what"), "quote": at(a, "quote"), "at": at(a, "at")})).collect();
            let no_asks = asks.is_empty();
            set(s, "asks", asks);
            let ticked = if !need.is_empty() || at(s, "status") == "waiting_user" {
                sums.as_ref()
                    .map(|x| x.ticked(&sid, py::num0(at(&sm, "at"))))
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            if !ticked.is_empty() {
                // (ticked off since its last summary: that waits on the person no more for it, nor at all with none left open)
                if !need.is_empty()
                    && (no_asks
                        || ticked
                            .iter()
                            .any(|a| alike(&py::text(at(a, "what")), &need)))
                {
                    set(s, "needs_you", "");
                }
                if at(s, "status") == "waiting_user" && no_asks {
                    set(s, "status", "");
                }
            }
            if at(s, "status") == "waiting_user" && !has(s, "needs_you") && no_asks {
                // (waiting on the person, a summary says, for nothing it names: nothing for them to do)
                set(s, "status", "");
            }
            // (a summary's reading of its last words changes no state: a session waits on the person only when its own
            // program is stopped at a prompt, see at_menu(); what the summary says it would like of them is shown as words)
            // (a day without a stir: out of the way, still there to open)
            let stirred = if has(s, "at") {
                py::num0(at(s, "at"))
            } else {
                py::num0(at(s, "since"))
            };
            let stale = text_at(s, "state") != "working" && now - stirred > 24.0 * 3600.0;
            set(s, "stale", stale);
            let hidden = over(s); // (a session that has exited leaves the page)
            set(s, "hidden", hidden);
            if has(s, "sub") && !has(s, "title") {
                // (a sub-agent has no summary of its own to name it: what its starter called it)
                let sub = at(s, "sub").clone();
                set(s, "title", sub);
            }
            if let Some((p_name, p_id)) = p {
                // (started by another session: shown with it; when done, there for half an hour more)
                set(s, "parent", p_name);
                set(s, "parent_id", p_id);
                set(s, "stale", false);
                let hidden = hidden && now - py::num0(at(s, "at")) > 1800.0;
                set(s, "hidden", hidden);
            } else if has(s, "sub") {
                // (a sub-agent whose starter is not here: no session of the person's, so not on the page)
                set(s, "hidden", true);
            } else if !has(s, "loc") && !hidden && !has(s, "starting") {
                let pid = pid_at(s, "pid");
                let origin = own
                    .origins
                    .entry(pid)
                    .or_insert_with(|| t.origin_of(pid.unwrap_or(0)))
                    .clone();
                set(s, "origin", origin);
            }
            if at(s, "kind") == "claude"
                && !over(s)
                && let Some(p) = transcript_of(s).filter(|p| !p.is_empty())
            {
                self.talk
                    .lock()
                    .unwrap()
                    .scan_claude(text_at(s, "name"), &p)?;
            }
        }
        back::busy_backs(&mut sessions, &agents);
        parts.done("who and what");
        if let Some(spaces) = self.spaces.get() {
            let bound = spaces
                .first_spaces()
                .and_then(|()| spaces.new_spaces(&sessions, now))
                .and_then(|()| spaces.bind(&mut sessions, &born, now));
            match bound {
                Ok(()) => {}
                // (the page still shows what runs; the sessions that last, as last known)
                Err(e) if record_trouble(&e) => {
                    let e = py::str_of(&e);
                    self.note(
                        tx(
                            &format!("会话记录现在读写不了：{e}"),
                            &format!(
                                "The record of sessions cannot be read or written just now: {e}"
                            ),
                        ),
                        false,
                    );
                }
                Err(e) => return Err(e),
            }
        }
        // (one that waits for the answer of a session it started is at work while that one is. Known by the record's ids,
        // so after the rows are bound to them; a record that cannot be read was said above)
        match crate::kept::waited_for(&self.book) {
            Ok(waited) if !waited.is_empty() => back::awaiting(&mut sessions, &waited, now),
            Ok(_) => {}
            Err(e) if record_trouble(&e) => {}
            Err(e) => return Err(e),
        }
        parts.done("record");
        let (clients, tclients) = (t.zellij_clients(&ps), t.tmux().clients());
        let mut zs = Obj::new();
        // (from the processes just read: no Zellij server is connected to for it)
        for n in t.zellij_sessions(Some(&ps)) {
            let mine: Vec<Value> = clients
                .iter()
                .filter(|c| c.session == n)
                .map(
                    |c| json!({"pid": c.pid, "session": c.session, "via": c.via, "start": c.start}),
                )
                .collect();
            zs.insert(
                n.clone(),
                json!({"name": n, "mux": "zellij", "clients": mine}),
            );
        }
        for (n, sock) in t.tmux().sessions() {
            let mine: Vec<Value> = tclients
                .iter()
                .filter(|c| c.session == n)
                .map(|c| json!({"tty": c.tty, "session": c.session, "pid": c.pid, "sock": c.sock}))
                .collect();
            zs.insert(n.clone(), json!({"name": sturnus_base::py_slice(&n, 5, usize::MAX), "mux": "tmux", "sock": sock, "clients": mine}));
        }
        for (n, z) in zs.iter_mut() {
            let agents = sessions
                .iter()
                .filter(|s| {
                    at(s, "loc")
                        .as_object()
                        .is_some_and(|l| at(l, "session").as_str() == Some(n.as_str()))
                        && !over(s)
                })
                .count();
            if let Some(z) = z.as_object_mut() {
                set(z, "agents", agents);
            }
        }
        parts.done("terminals");
        if now - own.dirs_at > 60.0 {
            // (where sessions were opened)
            let mut newest: Vec<&Obj> = sessions.iter().collect();
            newest.sort_by(|a, b| py::num0(at(b, "at")).total_cmp(&py::num0(at(a, "at"))));
            let mut dirs: Vec<String> = newest
                .iter()
                .filter(|s| has(s, "home") || has(s, "cwd"))
                .map(|s| py::py_str(&or(at(s, "home"), at(s, "cwd"))))
                .collect();
            let mut more: Vec<String> = Some(py::expanduser("~/projects"))
                .filter(|all| !paths::is_shut_real(all))
                .map(|all| py::glob(&format!("{all}/*")))
                .unwrap_or_default()
                .into_iter()
                .filter(|d| !paths::is_shut_real(d) && py::isdir(d))
                .collect();
            more.sort();
            dirs.extend(more);
            let home = py::expanduser("~");
            let mut seen = HashSet::new();
            own.dirs = dirs
                .iter()
                .filter(|d| !paths::is_shut_real(d) && py::isdir(d))
                .map(|d| d.replacen(&home, "~", 1))
                .filter(|d| seen.insert(d.clone()))
                .take(60)
                .collect();
            own.dirs_at = now;
        }
        let mut locks: Vec<Value> = Vec::new();
        let d = sturnus_mail::home().join("locks");
        for f in py::glob(&format!("{}/*.json", d.to_string_lossy())) {
            if let Some(Value::Object(mut l)) = sturnus_base::get(&f).filter(py::truthy) {
                let name = py::basename(&f);
                set(
                    &mut l,
                    "key",
                    py::head(&name, sturnus_base::py_len(&name).saturating_sub(5)),
                );
                locks.push(Value::Object(l));
            }
        }
        parts.done("folders");
        *self.all.write().unwrap() = Arc::new(sessions.clone());
        self.publish(&sessions)?;
        let (workspaces, mut projects) = self.layout(&sessions);
        parts.done("layout");
        if let Some(k) = self.kept.get() {
            k.projects_view(&mut projects);
        }
        parts.done("projects");
        let boards = self.boards_view(own)?;
        parts.done("talks");
        let task_rows = self
            .tasks
            .get()
            .map(|x| x.tasks_tick(&sessions))
            .unwrap_or_default();
        let was = self.state();
        let mut kept_now = || -> anyhow::Result<(Vec<Obj>, Vec<Obj>, Vec<Obj>)> {
            let (kept, spaces) = match self.kept.get() {
                Some(k) => k.kept_view(&mut sessions)?,
                None => (Vec::new(), Vec::new()),
            };
            Ok((kept, spaces, self.book.plans()?))
        };
        let rows_of = |v: Vec<Obj>| Value::Array(v.into_iter().map(Value::Object).collect());
        let (kept_rows, kept, spaces, plans) = match kept_now() {
            Ok((kept, spaces, plans)) => {
                (kept.clone(), rows_of(kept), rows_of(spaces), rows_of(plans))
            }
            Err(e) if record_trouble(&e) => {
                let old = |k: &str| or(at(&was, k), &json!([]));
                let kept = old("kept");
                let rows = kept
                    .as_array()
                    .map(|a| a.iter().filter_map(|k| k.as_object().cloned()).collect())
                    .unwrap_or_default();
                (rows, kept, old("spaces"), old("plans"))
            }
            Err(e) => return Err(e),
        };
        parts.done("kept");
        // (and how it is shown, its sessions bound to their accounts and kept: `go_on`)
        self.go_on_view(&mut sessions, now);
        let cfg = self.cfg.all();
        let summaries = self.summaries.get();
        let (reports, stories, digests) = (
            summaries.as_ref().map(|x| x.reports()),
            summaries.as_ref().map(|x| x.stories()),
            summaries.as_ref().map(|x| x.digests()),
        );
        // (what was asked for and what is being written now, in order: `sorted(asked | ({busy} if busy else set()))`)
        let being_made = |asked: Vec<String>, busy: Option<String>| -> Vec<String> {
            let mut all: Vec<String> = asked
                .into_iter()
                .chain(busy.filter(|b| !b.is_empty()))
                .collect();
            all.sort();
            all.dedup();
            all
        };
        let reports_shown = {
            let data = reports.as_ref().map(|r| r.data()).unwrap_or_default();
            let mut have: Vec<(&String, &Value)> = data
                .iter()
                .filter(|(_, v)| v.as_object().is_some_and(|v| has(v, "r")))
                .collect();
            have.sort_by(|a, b| {
                py::num0(py::get(b.1, "at")).total_cmp(&py::num0(py::get(a.1, "at")))
            });
            have.into_iter()
                .take(80)
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect::<Obj>()
        };
        let stories_shown = {
            let data = stories.as_ref().map(|r| r.data()).unwrap_or_default();
            data.iter()
                .map(|(k, v)| {
                    let len = |key: &str| py::get(v, key).as_array().map_or(0, Vec::len);
                    let left = v
                        .as_object()
                        .and_then(|o| o.get("left"))
                        .cloned()
                        .unwrap_or(json!(0));
                    (
                        k.clone(),
                        json!([len("topics"), py::get(v, "at"), left, len("turns")]),
                    )
                })
                .collect::<Obj>()
        };
        let usable: Vec<&str> = sturnus_terms::WAYS
            .iter()
            .filter(|w| w.usable())
            .map(|w| w.key())
            .collect();
        let rest_days = py::get(&cfg, "rest_days");
        // (`float(self.cfg.get('rest_days', …) or 0)`)
        let rest_days = match rest_days {
            Value::String(s) => py::float_of(s).unwrap_or(0.0),
            v => py::num0(v),
        };
        let hidden = |s: &Obj| has(s, "hidden");
        let muxes: Vec<&str> = ["zellij", "tmux"]
            .into_iter()
            .filter(|m| which(m).is_some())
            .collect();
        let review = {
            let mut r = summaries
                .as_ref()
                .map(|x| x.reviews_brief())
                .and_then(|b| b.as_object().cloned())
                .unwrap_or_default();
            r.extend(
                summaries
                    .as_ref()
                    .map(|x| x.review_cfg())
                    .unwrap_or_default(),
            );
            r
        };
        let mut state = Obj::new();
        let mut put = |k: &str, v: Value| {
            state.insert(k.into(), v);
        };
        put(
            "sessions",
            json!(
                sessions
                    .iter()
                    .filter(|s| !hidden(s))
                    .cloned()
                    .map(Value::Object)
                    .collect::<Vec<_>>()
            ),
        );
        put("talk", json!(self.talk_all()));
        put("groups", json!(zs.clone()));
        put("locks", json!(locks.clone()));
        put("tasks", json!(task_rows));
        put("kept", json!(kept));
        put("spaces", json!(spaces));
        put(
            "recover",
            json!(
                self.kept
                    .get()
                    .map(|k| k.recover_view(&kept_rows))
                    .unwrap_or_default()
            ),
        );
        put("plans", json!(plans));
        put("accounts", json!(self.accounts.accounts_view(now)));
        put("agents", json!(self.accounts.agents_view()));
        let mut terminal = json!({"way": sturnus_terms::way(&cfg, "").key(), "usable": usable, "rest_days": rest_days});
        let setups = crate::kept::setup::view(&cfg);
        if !setups.is_empty() {
            // (the setup commands for new worktrees, by repository: there only when one is set)
            terminal["setups"] = json!(setups);
        }
        put("terminal", terminal);
        put("workspaces", json!(workspaces));
        put("projects", json!(projects));
        put("boards", json!(boards));
        put("muxes", json!(muxes));
        put(
            "voice",
            json!(
                summaries
                    .as_ref()
                    .map(|x| x.voice_view())
                    .unwrap_or_default()
            ),
        );
        put("at", json!(now));
        put("version", json!(crate::VERSION));
        put(
            "summarizer",
            json!({"busy": sums.as_ref().and_then(|x| x.busy()), "error": sums.as_ref().map(|x| x.error()).unwrap_or_default()}),
        );
        put(
            "decisions",
            json!(
                sums.as_ref()
                    .map(|x| {
                        let all = x.decisions();
                        all[all.len().saturating_sub(60)..]
                            .iter()
                            .rev()
                            .cloned()
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
            ),
        );
        put(
            "models",
            json!(
                summaries
                    .as_ref()
                    .map(|x| x.models_view())
                    .unwrap_or_default()
            ),
        );
        put("review", json!(review));
        put(
            "queue",
            json!(
                self.queue
                    .get()
                    .map(|q| {
                        let all = q.queue();
                        let recent = all.len().saturating_sub(120);
                        all.into_iter()
                            .enumerate()
                            .rev()
                            .filter(|(i, x)| *i >= recent || crate::queue::Queue::pending(x))
                            .map(|(_, x)| x)
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
            ),
        );
        put(
            "inbox",
            json!(sturnus_mail::take(
                ME_NAME,
                true,
                false,
                None,
                sturnus_mail::Held::Hand
            )?),
        );
        put("lock_issues", json!(views::lock_issues(&sessions, &locks)));
        put("reports", json!(reports_shown));
        put(
            "reporting",
            json!(being_made(
                reports.as_ref().map(|r| r.asked()).unwrap_or_default(),
                reports.as_ref().and_then(|r| r.busy())
            )),
        );
        put(
            "topics",
            json!(stories.as_ref().map(|x| x.latest(150)).unwrap_or_default()),
        );
        put("stories", json!(stories_shown));
        put(
            "storying",
            json!(being_made(
                stories.as_ref().map(|r| r.asked()).unwrap_or_default(),
                stories.as_ref().and_then(|r| r.busy())
            )),
        );
        put(
            "digests",
            json!(digests.as_ref().map(|x| x.view()).unwrap_or_default()),
        );
        put(
            "digest",
            json!({"busy": digests.as_ref().and_then(|x| x.busy()), "errors": digests.as_ref().map(|x| x.errors()).unwrap_or_default()}),
        );
        put(
            "addons",
            json!(
                self.plans
                    .get()
                    .map(|p| p.addons_view())
                    .unwrap_or_default()
            ),
        );
        put("events", json!(self.events()));
        put(
            "pane_titles",
            json!(
                cfg.as_object()
                    .and_then(|c| c.get("pane_titles"))
                    .cloned()
                    .unwrap_or(json!(true))
            ),
        );
        put("me", json!(ME_NAME));
        // (going on after a usage limit: the settings' switch and words, for the settings page)
        put(
            "go_on",
            json!({"on": crate::config::go_on(&cfg), "words": crate::config::go_on_words(&cfg)}),
        );
        put("dirs", json!(own.dirs));
        put("launch", json!(py::get(&cfg, "launch")));
        put(
            "work_lang",
            json!(or(py::get(&cfg, "work_lang"), &json!("zh"))),
        );
        put(
            "about",
            json!({
                "started": self.started, "app": crate::app_dir().to_string_lossy(), "config": paths::conf().to_string_lossy(),
                "source": py::get(&cfg, "source"),
                "listen": format!("{}:{}", py::py_str(py::get(&cfg, "host")), py::py_str(py::get(&cfg, "port"))),
                "model": model_label(&cfg, "summary"),
                "assist": model_label(&cfg, "assist"),
                "summaries": sums.as_ref().map_or(0, |x| x.data_len()),
            }),
        );
        parts.done("state");
        let off;
        {
            let mut shown = self.shown.lock().unwrap();
            *shown = Shown {
                state: Arc::new(state),
                encoded: Default::default(),
                everyone: Arc::new(sessions),
            };
            // (what was stopped before it came up while this look was made: `launched_over` found its card gone)
            off = self.cards_off(&mut shown);
            // (in the Python `all` and `everyone` are the same list: what `kept_view` wrote on its sessions is in both)
            *self.all.write().unwrap() = shown.everyone.clone();
        }
        if off && let Some(k) = self.kept.get() {
            // (its row in the list was made with that card)
            k.kept_refresh()?;
        }
        self.changed_notify();
        if py::truthy(
            &cfg.as_object()
                .and_then(|c| c.get("pane_titles"))
                .cloned()
                .unwrap_or(json!(true)),
        ) {
            let everyone = self.everyone();
            self.retitle(own, &everyone)?;
        }
        parts.done("shown");
        Ok(())
    }
}
