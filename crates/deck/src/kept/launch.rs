//! A session's terminal: opened, gone on with, typed into, closed. (`agent_argv` 1421, `launch_session` 1431;
//! `stop` 6378, `rest_pass` 6399, `take` 6433, `launch` 6556, `new_session` 6701, `started` 6776, `type_in` 6795,
//! `_jump_when_up` 6812.)

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use sturnus_base::{now, paths, py, tx};
use sturnus_store::Book;
use sturnus_terms::{Loc, NAME, Stands, Terms};
use sturnus_transcripts::began_in;

use super::by::{asked, asked_put};
use super::git::{repo_of, worktree_add_carried, worktree_undone};
use super::moves::{pick_put, picked};
use super::setup;
use super::trust::{self, By};
use super::view::obj;
use super::{CURSOR, Keep, rows_at, seg_file, seg_file_now};
use crate::api::Kept as _;
use crate::api::{Done, Obj};
use crate::config::{Config, trust_folders};
use crate::prefs::standing::{self, Begins};
use crate::prefs::{self, Near, Pref, tell};
use crate::sessions::world::loc_of;
use crate::sessions::{at, back, has, over, pid_at, text_at};
use crate::util::{at_menu, busy_back, tilde};
use crate::web::Reply;

fn msg(ok: bool, text: impl Into<String>) -> anyhow::Result<Done> {
    Ok((ok, Reply::Msg(text.into())))
}

/// `os.urandom(6).hex()`
fn marker() -> String {
    let mut b = [0u8; 6];
    let _ = getrandom::fill(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// `(b.get(k) or '').strip()`
fn stripped(b: &Obj, k: &str) -> String {
    py::strip(&py::text(at(b, k))).to_string()
}

/// `group.removeprefix('tmux:')`
fn bare(group: &str) -> &str {
    group.strip_prefix("tmux:").unwrap_or(group)
}

/// The process the deck may end for a session: its window's, else its own. A Codex thread's own is the shared service,
/// where its hooks run, and is not the session's to end; that of a window which is no thread yet (one its hooks have not
/// named, the card of one that starts: `unknown`) is the window's (the rule of `spaces::bind` too).
pub(super) fn own_pid(s: &Obj) -> Option<i64> {
    let own = |_: &i64| text_at(s, "kind") != "codex" || has(s, "unknown");
    pid_at(s, "window_pid").or_else(|| pid_at(s, "pid").filter(own))
}

/// `NOT_ENDED()`
pub(crate) fn not_ended() -> &'static str {
    tx(
        "（试用）这里不会真的结束进程",
        "(trial) no process is really ended here",
    )
}

/// Why a session of Cursor's does not go on as one.
pub(super) fn cursor_over() -> &'static str {
    tx(
        "Sturnus 不再支持 Cursor；可以换 Claude Code 或 Codex 接着做",
        "Sturnus no longer supports Cursor; Claude Code or Codex can go on from here",
    )
}

/// What a terminal runs for an agent: its command as set (config "launch"), on with a conversation when one is named.
pub fn agent_argv(cfg: &Value, kind: &str, conv: &str, name: &str, prompt: &str) -> Vec<String> {
    let defaults = crate::config::defaults();
    let set = cfg.get("launch").unwrap_or(&defaults["launch"]);
    let words = py::or_ref(
        set.get(kind).unwrap_or(&Value::Null),
        &defaults["launch"][kind],
    );
    let mut argv: Vec<String> = words
        .as_array()
        .into_iter()
        .flatten()
        .map(py::py_str)
        .collect();
    if !conv.is_empty() {
        argv.push(
            if kind == "codex" {
                "resume"
            } else {
                "--resume"
            }
            .into(),
        );
        argv.push(conv.into());
    }
    if kind == "claude" && !name.is_empty() {
        argv.extend(["--name".to_string(), name.to_string()]);
    }
    if !prompt.is_empty() {
        argv.push(prompt.into());
    }
    argv
}

/// The folder a new session is opened in, from what the person wrote: `~` is their home, a link is where it leads.
pub(super) fn new_folder(written: &str) -> String {
    let w = py::strip(written);
    py::realpath(&py::expanduser(if w.is_empty() { "~" } else { w }))
}

/// The command line of a new agent of KIND, called NAME, that runs on PREF: the start command of the settings, with
/// what PREF says in the place of its own word.
pub(super) fn new_words(cfg: &Value, kind: &str, name: &str, pref: &Pref) -> Vec<String> {
    prefs::given(agent_argv(cfg, kind, "", name, ""), kind, pref)
}

/// The options a session may be started with beyond its agent's own words (`matters::how_words` makes them, each
/// with one value).
const MORE: [&str; 4] = ["--model", "--effort", "--permission-mode", "--settings"];

/// ARGV (an agent's command as set, with what `agent_argv` adds) with the words MORE a workflow adds after it. Where
/// both say which model it is, how much it thinks or how it asks, the workflow's word stands and the person's is
/// taken out: which of two holds is not left to how the agent reads its command line
/// (`--dangerously-skip-permissions` is a way of asking). Settings of the person's own on the command line and a
/// workflow's cannot both be given, and neither is dropped in silence: Err, in words.
pub fn with_more(argv: Vec<String>, more: &[String]) -> Result<Vec<String>, String> {
    if more.is_empty() {
        return Ok(argv);
    }
    let adds = |flag: &str| more.iter().step_by(2).any(|w| w == flag);
    let is = |w: &str, flag: &str| {
        w.strip_prefix(flag)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('='))
    };
    if adds("--settings") && argv.iter().any(|w| is(w, "--settings")) {
        return Err(tx(
            "这个流程给 agent 定了工具规则，而设置里的启动命令自己带着 --settings：两份没法一起给。把启动命令里的那份放进 Claude Code 的 settings 文件",
            "This workflow sets tool rules for its agents, and the launch words in the settings carry a --settings of their own: the two cannot be given together. Put yours into a Claude Code settings file",
        )
        .into());
    }
    let mut out: Vec<String> = Vec::with_capacity(argv.len() + more.len());
    let mut words = argv.into_iter();
    while let Some(w) = words.next() {
        let theirs = ["--model", "--effort", "--permission-mode"]
            .into_iter()
            .find(|flag| adds(flag) && is(&w, flag));
        if let Some(flag) = theirs {
            if w == flag {
                words.next(); // (its value)
            }
            continue;
        }
        if w == "--dangerously-skip-permissions" && adds("--permission-mode") {
            continue;
        }
        out.push(w);
    }
    out.extend(more.iter().cloned());
    Ok(out)
}

// kept_how: the words a session was started with beyond its agent's own (a workflow's: `new_session_how`), kept with
// the session. One that is gone on with later (after a restart, by a word said to its matter, moved to another
// group) is started with them again: a team's agent keeps its model, how it asks and the tools denied to it to its
// end. Beside the store's own tables (which are the Python's record too), and made when first there is something to
// keep.
const HOW_TABLE: &str = "CREATE TABLE IF NOT EXISTS kept_how (kept TEXT PRIMARY KEY, kind TEXT NOT NULL, more TEXT NOT NULL)";

fn how_keep(book: &Book, kid: &str, kind: &str, more: &[String]) -> anyhow::Result<()> {
    let words = json!(more).to_string();
    book.tx(|c| {
        c.execute(HOW_TABLE, [])?;
        // (of sessions deleted since: nothing to keep words for)
        c.execute(
            "DELETE FROM kept_how WHERE kept NOT IN (SELECT id FROM kept)",
            [],
        )?;
        c.execute(
            "INSERT OR REPLACE INTO kept_how (kept, kind, more) VALUES (?, ?, ?)",
            [kid, kind, words.as_str()],
        )?;
        Ok(())
    })?;
    Ok(())
}

/// The words kept for the session KID, for an agent of KIND to go on with: none when it was started as any session
/// is, or by another agent (the words are that agent's). Err, in words: what was kept cannot be read, and the
/// session is not started without it as if nothing had been.
pub fn how_kept(book: &Book, kid: &str, kind: &str) -> anyhow::Result<Result<Vec<String>, String>> {
    let rows = book.read(|c| {
        let there = sturnus_store::one(
            c,
            "SELECT 1 AS there FROM sqlite_master WHERE type = 'table' AND name = 'kept_how'",
            [],
        )?;
        if there.is_none() {
            return Ok(vec![]);
        }
        sturnus_store::dicts(c, "SELECT kind, more FROM kept_how WHERE kept = ?", [kid])
    })?;
    let Some(row) = rows.first().filter(|r| text_at(r, "kind") == kind) else {
        return Ok(Ok(vec![]));
    };
    let words: Option<Vec<String>> = serde_json::from_str(text_at(row, "more")).ok();
    let right = |w: &Vec<String>| {
        w.len().is_multiple_of(2)
            && w.chunks(2).all(|p| {
                MORE.contains(&p[0].as_str()) && !p[1].is_empty() && !p[1].starts_with('-')
            })
    };
    Ok(words.filter(right).ok_or_else(|| {
        tx(
            "这条会话是按一个流程的设置开的，那份设置现在读不出来了，没法照原样接着开",
            "This session was started as a workflow said, and what was kept of that can no longer be read: it cannot go on as it was",
        )
        .to_string()
    }))
}

/// What a new session's making adds to what `started` says and keeps: the line said of the files brought into its new
/// worktree, and the setup command run in its terminal before the agent ('' for none).
#[derive(Default)]
pub struct Started<'a> {
    pub carried: &'a str,
    pub setup: &'a str,
    /// Its first words went with the start: it begins with them by itself.
    pub given: bool,
}

/// Whether what an agent of KIND is started with is its program EXE: by its name, or by where it lies.
fn starts(cfg: &Value, kind: &str, exe: &str) -> bool {
    let argv = agent_argv(cfg, kind, "", "", "");
    let first = argv.first().map_or("", String::as_str);
    first == kind || py::realpath(&py::expanduser(first)) == py::realpath(exe)
}

/// How the session KID is gone on with where no deck starts it (`sturnus open`): as the deck does, by the project its
/// work is on, else that of its folder, and by its workspace. Where its agent's program lies (WHICH) and what VERSION it
/// is are asked only where there is something for it.
pub fn how_alone(
    book: &Book,
    cfg: &Value,
    kid: &str,
    which: &dyn Fn(&str) -> Option<String>,
    version: &dyn Fn(&str) -> String,
) -> anyhow::Result<How> {
    let row = book.get(kid)?.unwrap_or_default();
    let [kind, folder, space] = ["kind", "folder", "space"].map(|k| text_at(&row, k));
    let book = Arc::new(Book::new(Some(&book.path))?);
    let rec = sturnus_matters::Matters::new(book, None, None, None)?;
    rec.place_roots()?;
    let on = rec.of_sessions()?;
    let on = on
        .get(kid)
        .map_or(String::new(), |m| py::text(py::get(m, "id")));
    let ids = prefs::project_ids(&rec, &on, folder);
    let near = Near::by_ids(cfg, &ids, space);
    let mut begins = Begins::default();
    if standing::begins(&near, kind, "999.0.0") != begins {
        let version = match starts(cfg, kind, &which(kind).unwrap_or_default()) {
            true => version(kind),
            false => String::new(),
        };
        begins = standing::begins(&near, kind, &version);
    }
    Ok(How {
        fresh: Some(near.pref(kind)),
        begins,
        place: Some((ids, space.into())),
        ..How::default()
    })
}

/// How `launch_session` starts an agent, beside what the session itself says.
#[derive(Default)]
pub struct How {
    /// The model and the effort a conversation that begins anew is given (None: what is set for everywhere). One gone
    /// on with keeps its own, but for what the session was to change to (`moves::picked`).
    pub fresh: Option<Pref>,
    /// The pane its agent just ended in, and what stood under it: it goes on there where that can be.
    pub into: Option<(Loc, Stands)>,
    /// The one of its conversations it goes on with, and with no other nor anew (None: its last, or anew where that is
    /// gone). Only said by what brings a session over (`moves`), which alone may start one that is under way there.
    pub conv: Option<String>,
    /// What its program is begun with beside, so that what it starts by itself keeps to the person's rules.
    pub begins: Begins,
    /// What the project it is on goes by, and its workspace: it is told them where it would not know (`tell::given`).
    pub place: Option<(Vec<String>, String)>,
    /// The settings as they are, where the person may change them while it is started (None: they are as given).
    pub live: Option<Arc<Config>>,
}

/// What `launch_session` opened.
pub struct Launched {
    pub msg: String,
    pub marker: String,
    pub loc: Option<Loc>,
    pub group: String,
    pub kind: String,
    pub cwd: String,
    pub tab: String,
    pub kept: String,
}

/// Whether PROMPT, the first words of a session started for a task, is the task's brief: it is, or begins with, BRIEF,
/// the brief Sturnus made of the task (white space aside), whatever the task's id looks like; or it begins as a brief
/// does (`deck_said::begins_as_task_brief`: one the page brought back, the person's changes and all, or one made of
/// the task before a session changed it).
fn is_brief(prompt: &str, brief: &str) -> bool {
    let (p, b) = (
        crate::deck_said::normalized(prompt),
        crate::deck_said::normalized(brief),
    );
    (!b.is_empty() && p.starts_with(&b)) || crate::deck_said::begins_as_task_brief(prompt)
}

/// A terminal for a session that lasts, its agent in it: on with its latest conversation when it has one, from the
/// start when it has none, or when another agent (KIND) takes it on: that one starts anew, with what it is told. The
/// caller has seen that nothing runs for it now. Ok: what was opened; Err: why not, in words.
#[allow(clippy::too_many_arguments)]
pub fn launch_session(
    terms: &Terms,
    book: &Book,
    cfg: &Value,
    kid: &str,
    prompt: &str,
    group: &str,
    prefer: &str,
    taken: &HashSet<String>,
    kind: &str,
    how: &How,
) -> anyhow::Result<Result<Launched, String>> {
    let Some(k) = book.get(kid)?.filter(|k| !k.is_empty()) else {
        return Ok(Err(tx("找不到这条会话", "Session not found").into()));
    };
    let agent = |x: &str| sturnus_store::AGENTS.contains(&x);
    if kind == CURSOR || !agent(kind) && text_at(&k, "kind") == CURSOR {
        return Ok(Err(cursor_over().into()));
    }
    let was = if agent(text_at(&k, "kind")) {
        text_at(&k, "kind")
    } else {
        "claude"
    };
    let kind = if agent(kind) { kind } else { was };
    let mut seg = rows_at(&k, "segs")
        .filter(|s| how.conv.as_deref().is_none_or(|c| c == text_at(s, "conv")))
        .last()
        .filter(|s| text_at(s, "kind") == kind && kind == was);
    let path = seg.and_then(seg_file_now);
    if path.is_none() {
        // (its latest conversation has no file: cleared and nothing said since, or cleaned away: a new one)
        seg = None;
    }
    let cwd = path
        .as_deref()
        .and_then(began_in)
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| py::text(at(&k, "folder")));
    if cwd.is_empty() || !py::isdir(&cwd) {
        let shown = tilde(if cwd.is_empty() { "?" } else { &cwd });
        return Ok(Err(tx(
            &format!("它原来的目录不在了，没法在原地继续：{shown}"),
            &format!("The folder it ran in is gone, so it cannot go on there: {shown}"),
        )
        .into()));
    }
    let name = Some(text_at(&k, "name"))
        .filter(|n| NAME.is_match(n) && !taken.contains(*n))
        .unwrap_or("");
    // (what it runs: its agent's command, on with its conversation, and the words it was started with beyond that,
    // a workflow's, when it was; then what it is told)
    let conv = seg.map_or("", |s| text_at(s, "conv"));
    if how.conv.as_deref().is_some_and(|c| c != conv) {
        return Ok(Err(super::moves::why_words("noconv")));
    }
    let more = match how_kept(book, kid, kind)? {
        Ok(more) => more,
        Err(why) => return Ok(Err(why)),
    };
    let mut pref = picked(book, &k, kind)?;
    if conv.is_empty() {
        let fresh = how.fresh.clone();
        let here = || Near::by_ids(cfg, &[], text_at(&k, "space")).pref(kind);
        pref = pref.or(&fresh.unwrap_or_else(here));
    }
    let mut words = prefs::given(agent_argv(cfg, kind, conv, name, ""), kind, &pref);
    words.extend(how.begins.argv.iter().cloned());
    let mut argv = match with_more(words, &more) {
        Ok(argv) => argv,
        Err(why) => return Ok(Err(why)),
    };
    if !prompt.is_empty() {
        argv.push(prompt.into());
    }
    let marker = marker();
    let mut env = vec![
        format!("STURNUS_NEW={marker}"),
        format!("STURNUS_SESSION={kid}"),
    ];
    if !name.is_empty() {
        env.push(format!("AMAIL_NAME={name}"));
    }
    env.extend(how.begins.env.iter().cloned());
    if let Some((ids, space)) = &how.place {
        env.extend(tell::given(cfg, kind, name, &cwd, ids, space));
    }
    let spaces = book.spaces()?;
    let sp = spaces
        .iter()
        .find(|x| at(x, "id") == at(&k, "space"))
        .map(|x| Value::Object(x.clone()));
    let way = sturnus_terms::way(cfg, group);
    let last = rows_at(&k, "terms")
        .last()
        .map_or("", |t| text_at(t, "grp"));
    let fits = |g: &&str| !g.is_empty() && g.starts_with("tmux:") == (way.mux() == "tmux");
    let prefer = [group, prefer, last].into_iter().find(fits);
    let g = way.group(sp.as_ref(), Some(&Value::Object(k.clone())), prefer);
    let titled = sturnus_store::line(text_at(&k, "title"), 24);
    let tab = if !titled.is_empty() {
        titled
    } else if !name.is_empty() {
        name.to_string()
    } else {
        let base = py::basename(&cwd);
        format!("{kind}·{}", if base.is_empty() { "~" } else { &base })
    };
    // (one a session started stays that session's word, whoever has it go on: where its agent asked and the person said
    // yes, that agent's own list has it)
    let by = match asked(book, kid) {
        Ok(false) => By::Person,
        _ => By::Session,
    };
    let wanted = || match &how.live {
        Some(live) => trust_folders(&live.all()),
        None => trust_folders(cfg),
    };
    trust::note(&wanted, kind, &cwd, by);
    // (the first process seen with this mark is the session's; what that one starts is not)
    let began = now();
    book.start(&marker, kid, None)?;
    // (in the pane it had; where that is not to be, in one of its own as any other)
    let there = how.into.as_ref().and_then(|(loc, on)| {
        terms
            .begin_in(loc, *on, &tab, &cwd, &env, &argv, &marker)
            .ok()
    });
    let stayed = there.is_some();
    let (ok, made, loc) = match there {
        Some(loc) => (true, String::new(), loc),
        None => way.start(terms, &g, &tab, &cwd, &env, &argv, &marker)?,
    };
    if !ok {
        return Ok(Err(made));
    }
    if conv.is_empty() && !pref.is_empty() {
        pick_put(book, kid, kind, &pref, began)?;
    }
    if stayed {
        let grp = loc.as_ref().map_or(String::new(), |l| l.session.clone());
        return Ok(Ok(Launched {
            msg: tx(
                &format!("「{tab}」在原来的窗格里接着开了"),
                &format!("“{tab}” goes on in the pane it had"),
            )
            .to_string(),
            marker,
            loc,
            group: grp,
            kind: kind.into(),
            cwd,
            tab,
            kept: kid.into(),
        }));
    }
    let words = tx(
        &format!(
            "{made}在 {g} 里{}开了「{tab}」",
            if seg.is_some() { "接着" } else { "" }
        ),
        &format!(
            "{made}Opened “{tab}” in {g}{}",
            if seg.is_some() {
                ", going on with its conversation"
            } else {
                ""
            }
        ),
    )
    .to_string();
    Ok(Ok(Launched {
        msg: words,
        marker,
        loc,
        group: if way.mux() == "tmux" {
            format!("tmux:{g}")
        } else {
            g
        },
        kind: kind.into(),
        cwd,
        tab,
        kept: kid.into(),
    }))
}

impl Keep {
    /// Whether a command runs under the agent of the session S, or a sub-agent of it goes on, at this moment, whatever the
    /// deck's last look saw: it would end with it. Asked right before a process is ended without the person's word.
    pub(crate) fn runs_now(&self, s: &Obj) -> bool {
        let Some(pid) = own_pid(s) else {
            return false;
        };
        let (claude, codex): (&[i64], &[i64]) = match text_at(s, "kind") {
            "claude" => (&[pid], &[]),
            _ => (&[], &[pid]),
        };
        let born = self.terms.a.proc(pid).map_or(0.0, |p| p.2);
        !self.terms.commands_of(claude, codex).is_empty()
            || (!claude.is_empty() && back::agent_goes_on(s, born))
    }

    /// Sessions nobody has used for the days set (rest_days) have their terminals closed: an agent at rest still
    /// holds its memory and its pane. Only one at rest (idle, or waiting on the person for an answer in words) with
    /// no prompt open, that nobody is looking at, that is not pinned, whose process is the deck's to end and whose
    /// conversation is there to go on with. It stays in the list, stopped, and goes on in a new terminal when taken
    /// up again. Returns the sessions it closed.
    pub fn rest_pass(&self, now_: Option<f64>) -> anyhow::Result<Vec<String>> {
        let set = self.cfg.all();
        let days = set
            .get("rest_days")
            .cloned()
            .unwrap_or_else(|| crate::config::defaults()["rest_days"].clone());
        let days = py::float(&py::or(&days, 0))?;
        if days <= 0.0 {
            return Ok(vec![]);
        }
        let (now, mut out) = (now_.filter(|n| *n != 0.0).unwrap_or_else(now), vec![]);
        let kept = self.kept_now();
        for s in self.sessions.everyone().iter() {
            let Some(k) = kept
                .get(text_at(s, "kept"))
                .and_then(Value::as_object)
                .filter(|k| !k.is_empty())
            else {
                continue;
            };
            let used = py::num0(at(s, "at"))
                .max(py::num0(at(s, "since")))
                .max(py::num0(at(k, "at")));
            // (at rest, or waiting on the person with words; not at a prompt that only its terminal can answer)
            if has(k, "pinned")
                || at(k, "live") != at(s, "id")
                || has(s, "starting")
                || has(s, "parent_id")
                || has(s, "unknown")
                || !matches!(text_at(s, "state"), "idle" | "waiting")
                || has(s, "prompting")
                || at_menu(s)
                // (something it started runs still, and would end with it)
                || has(s, "jobs")
                || busy_back(s)
                || now - used < days * 86400.0
            {
                continue;
            }
            if own_pid(s).is_none() {
                continue; // (not the deck's to end: the Codex app's own)
            }
            let kid = text_at(k, "id");
            let full = self.book.get(kid)?;
            let seg = full.as_ref().and_then(|f| rows_at(f, "segs").last());
            if !seg.is_some_and(|seg| at(seg, "kind") == at(s, "kind") && seg_file(seg).is_some()) {
                continue; // (nothing to go on with afterwards: left as it is)
            }
            // (someone has it in front of them; a place that cannot be read is left alone, as the Python's
            // `except Exception: continue` leaves it)
            if has(s, "loc") && loc_of(s).is_none_or(|loc| self.terms.in_view(&loc)) {
                continue;
            }
            if self.runs_now(s) {
                continue; // (begun since the last look)
            }
            if self.stop(s, Some(kid), "rested")? {
                out.push(kid.to_string());
                let title = py::py_str(py::or_ref(at(k, "title"), at(s, "name")));
                let d = py::format_g(days);
                self.sessions.note(
                    tx(
                        &format!("「{title}」{d} 天没用了：关了它的终端，对话都还在，要用时点继续"),
                        &format!("“{title}” was not used for {d} days: its terminal is closed, the conversation is all there, Go on takes it up again"),
                    ),
                    true,
                );
            }
        }
        if !out.is_empty() {
            self.kept_refresh()?;
        }
        Ok(out)
    }

    /// A session running where the page cannot reach it — a terminal window outside Zellij and tmux, the Codex app —
    /// goes on in a terminal of the deck's own. A process the deck can end is ended first, so no two write one
    /// conversation; the Codex app's thread has none of its own, and is the person's to leave alone there.
    pub fn take(&self, kid: &str, s: &Obj, group: &str) -> anyhow::Result<Done> {
        if has(s, "loc") {
            return msg(
                false,
                tx(
                    "它已经在 Zellij 或 tmux 里了",
                    "It is already in Zellij or tmux",
                ),
            );
        }
        if has(s, "starting") || text_at(s, "state") == "working" {
            return msg(
                false,
                tx(
                    "它正在工作：等它停下来再搬",
                    "It is at work: move it once it has come to rest",
                ),
            );
        }
        match own_pid(s) {
            Some(pid) => {
                if !self.stop(s, Some(kid), "moved")? {
                    return msg(
                        false,
                        if paths::dry() {
                            not_ended()
                        } else {
                            tx(
                                "结束不了它现在的进程，没有搬",
                                "Its process could not be ended: not moved",
                            )
                        },
                    );
                }
                let gone = (0..50).any(|_| {
                    if self.terms.a.proc(pid).is_none() {
                        return true;
                    }
                    std::thread::sleep(Duration::from_millis(200));
                    false
                });
                if !gone {
                    return msg(
                        false,
                        tx(
                            "它现在的进程还没退出：等它退出后点「继续」",
                            "Its process has not exited yet: once it has, Go on",
                        ),
                    );
                }
            }
            None => self.book.close(kid, "moved", None)?,
        }
        self.kept_refresh()?;
        self.launch(kid, "", group, "", true)
    }

    /// A stopped session goes on in a new terminal; with KIND, another agent takes it on. Refused while one already
    /// runs for it: two processes on one conversation would both write it (FORCE: the caller has seen to that). One
    /// whose setup command still runs is one that runs: its agent starts once that ends.
    pub fn launch(
        &self,
        kid: &str,
        prompt: &str,
        group: &str,
        kind: &str,
        force: bool,
    ) -> anyhow::Result<Done> {
        Ok(
            match self.launch_how(kid, prompt, group, kind, force, &How::default())? {
                Ok(r) => (
                    true,
                    Reply::Data(obj(json!({"msg": r.msg, "kept": kid, "marker": r.marker}))),
                ),
                Err(why) => (false, Reply::Msg(why)),
            },
        )
    }

    /// `launch`, as HOW says. Ok: what was opened; Err: why not, in words.
    pub(super) fn launch_how(
        &self,
        kid: &str,
        prompt: &str,
        group: &str,
        kind: &str,
        force: bool,
        how: &How,
    ) -> anyhow::Result<Result<Launched, String>> {
        let launch = self.launching.reserve(kid);
        let under_way = self.under_way(kid)?;
        // (begun already, by this deck or by the one before it, and not seen yet: one conversation, one agent)
        if how.conv.is_none() && under_way {
            return Ok(Err(tx(
                "它正在换模型，等它接着开起来",
                "It is being changed to another model: wait until it is up",
            )
            .into()));
        }
        if how.conv.is_some() && !under_way {
            return Ok(Err(tx(
                "它刚被停掉，没有接着开",
                "It was stopped meanwhile: not started again",
            )
            .into()));
        }
        // (one told to end just now runs no more, though the deck's last look saw it)
        let ends = self.kept_live(kid).is_some_and(|s| self.ends(kid, &s));
        if launch.is_none()
            || (!force && !ends && self.kept_live(kid).is_some())
            || self.sessions.launched_kept(kid)
            || !self.preparing(kid).is_empty()
        {
            return Ok(Err(tx(
                "这条会话已经在跑了：进它现在的终端",
                "This session is already running: go to its terminal",
            )
            .into()));
        }
        if !self.has_gone(kid) {
            return Ok(Err(tx(
                "它上一个进程还没退出：过几秒再点「继续」",
                "Its last process has not exited yet: go on with it in a few seconds",
            )
            .into()));
        }
        let state = self.sessions.state();
        let space = self
            .kept_row(kid)
            .map_or(Value::Null, |k| at(&k, "space").clone());
        let sp = rows_at(&state, "spaces").find(|x| *at(x, "id") == space);
        // (a name still held by a row on its way out is left to it: the mailbox knows one session by a name at a time.
        // This one's own row, seen to have ended, holds none: it goes on by the name it had)
        let taken: HashSet<String> = self
            .sessions
            .everyone()
            .iter()
            .filter(|s| !(over(s) || (ends || how.into.is_some()) && text_at(s, "kept") == kid))
            .map(|s| py::py_str(at(s, "name")))
            .collect();
        let prefer = sp.map_or("", |sp| text_at(sp, "group"));
        let row = self.kept_row(kid).unwrap_or_default();
        let known = if kind.is_empty() {
            text_at(&row, "kind")
        } else {
            kind
        };
        let on = py::text(py::get(at(&row, "matter"), "id"));
        let cfg = self.cfg.all();
        let ids = self.project_ids(&on, text_at(&row, "folder"));
        let near = Near::by_ids(&cfg, &ids, text_at(&row, "space"));
        let how = How {
            fresh: Some(how.fresh.clone().unwrap_or_else(|| near.pref(known))),
            into: how.into.clone(),
            conv: how.conv.clone(),
            begins: self.begins(&cfg, &near, known),
            place: Some((ids, text_at(&row, "space").into())),
            live: Some(self.cfg.clone()),
        };
        let r = match launch_session(
            &self.terms,
            &self.book,
            &cfg,
            kid,
            prompt,
            group,
            prefer,
            &taken,
            kind,
            &how,
        )? {
            Ok(r) => r,
            Err(why) => return Ok(Err(why)),
        };
        let mut l = obj(
            json!({"kind": r.kind, "name": r.tab, "group": r.group, "cwd": r.cwd, "at": now(), "kept": kid}),
        );
        if !prompt.is_empty() {
            l.insert("given".into(), true.into());
        }
        self.sessions.launched_put(&r.marker, l);
        self.book.set(kid, &json!({"archived": false}))?;
        self.sessions.note(&r.msg, true);
        Ok(Ok(r))
    }

    /// What a session of KIND is begun with where NEAR is: nothing beside its command where the settings have another
    /// program started for it than the one whose version is known here.
    fn begins(&self, cfg: &Value, near: &Near, kind: &str) -> Begins {
        let exe = self.accounts.program(kind).unwrap_or_default();
        let version = match starts(cfg, kind, &exe) {
            true => self.agent_version(kind),
            false => String::new(),
        };
        standing::begins(near, kind, &version)
    }

    /// The ids of the project a session is on (`prefs::project_ids`).
    pub(super) fn project_ids(&self, mid: &str, cwd: &str) -> Vec<String> {
        let rec = self.matters.get().map(|m| m.record());
        rec.map_or(vec![], |rec| prefs::project_ids(&rec, mid, cwd))
    }

    /// The project the work of the session KID is on now, '' for none: what it said since the record was last gone
    /// through counts (the list's row may be from before that).
    pub(super) fn project_now(&self, kid: &str) -> String {
        let Some(m) = self.matters.get() else {
            return String::new();
        };
        let record = m.record();
        if let Err(e) = record.index_one(kid, None) {
            self.sessions
                .note(&format!("placed: {}", crate::util::repr_of(&e)), false);
        }
        (record.of_sessions().ok())
            .and_then(|of| of.get(kid).map(|x| py::text(py::get(x, "id"))))
            .unwrap_or_default()
    }

    /// The folder of the project MID (of the one it was made one with): its repository's, when there is one there.
    fn project_folder(&self, mid: &str) -> Option<String> {
        if mid.is_empty() {
            return None;
        }
        let rec = self.matters.get()?.record();
        let rows = rec.rows().ok()?;
        let row = rows.get(&rec.real(&rows, mid))?;
        let key = py::text(py::get(row, "key"));
        (py::get(row, "kind") == "repo" && py::isdir(&key)).then_some(key)
    }

    /// A new agent in a terminal of its own at a folder, as a session that lasts: in the workspace named, else the
    /// one its folder is in. Its group (a Zellij or tmux session; made in the background when new) is the one named,
    /// else the one its workspace's sessions are in, as the way terminals are opened here has it.
    pub fn new_session(&self, b: &Obj) -> anyhow::Result<Done> {
        self.new_session_how(b, &[])
    }

    /// `new_session`, with words MORE for the agent's command line (see `api::Kept::new_session_how`). They are kept
    /// with the session (`kept_how`): gone on with later, it is started with them again.
    ///
    /// `after` (a session's id; new after 0.52): the new session goes on from that one, beside it. Where the form
    /// names none, its folder and its workspace are that session's, and it is called as that one is until it has a
    /// name of its own. It is placed on the matter that session's work is on (`matter` names another), the tie is
    /// kept (`kept_after`), and its first words, when they are the note the deck wrote for it (`handover`), are
    /// written down as Sturnus's. `matter` alone: a session opened for that matter.
    ///
    /// `by_session`: it is a session's word that opens it, not the person's (`amail session start`, `amail pass`, a
    /// team a session put on something), and is kept as such. Its folder is then trusted only where the person has
    /// trusted it before (`trust`), now and when it is gone on with.
    pub fn new_session_how(&self, b: &Obj, more: &[String]) -> anyhow::Result<Done> {
        let mut b = b.clone();
        let kind = text_at(&b, "kind").to_string();
        let after = stripped(&b, "after");
        let from = if after.is_empty() || kind == "shell" {
            None
        } else {
            match self.book.get(&after)?.filter(|k| !k.is_empty()) {
                Some(k) => Some(k),
                None => {
                    return msg(
                        false,
                        tx(
                            "找不到要接着做的那条会话",
                            "The session to go on from was not found",
                        ),
                    );
                }
            }
        };
        if let Some(k) = &from {
            if !has(&b, "cwd") {
                // (where that one runs; when that folder is gone, as a worktree taken away is, where it worked)
                let at_ = [text_at(k, "folder"), text_at(k, "work")]
                    .into_iter()
                    .find(|f| !f.is_empty() && py::isdir(f))
                    .unwrap_or(text_at(k, "folder"));
                // (opened in a folder that is in no repository, as one that holds many is, it worked on a project all
                // the same: the new one starts in the project's own folder)
                let mid = match stripped(&b, "matter") {
                    m if m.is_empty() => self.project_now(&after),
                    m => m,
                };
                let at_ = self
                    .project_folder(&mid)
                    .filter(|_| self.project_ids("", at_).is_empty())
                    .unwrap_or_else(|| at_.to_string());
                b.insert("cwd".into(), at_.into());
            }
            if !has(&b, "space") && has(k, "space") {
                b.insert("space".into(), at(k, "space").clone());
            }
        }
        let (group, name, mut prompt) = (
            stripped(&b, "group"),
            stripped(&b, "name"),
            stripped(&b, "prompt"),
        );
        let mut cwd = new_folder(&stripped(&b, "cwd"));
        if !matches!(kind.as_str(), "claude" | "codex" | "shell") {
            return msg(
                false,
                tx("选一个 agent，或终端", "Pick an agent, or a terminal"),
            );
        }
        let cfg = self.cfg.all();
        let way = if group.is_empty() {
            sturnus_terms::way(&cfg, "")
        } else {
            let tmux = group.starts_with("tmux:") || at(&b, "mux").as_str() == Some("tmux");
            sturnus_terms::way_named(if tmux { "tmux-window" } else { "zellij-tab" })
                .ok_or_else(|| py::raise("KeyError", "the way of opening a terminal"))?
        };
        let mut group = bare(&group).to_string();
        if !group.is_empty() && !NAME.is_match(&group) {
            return msg(
                false,
                tx(
                    "组名只能用字母、数字和 _ . -",
                    "A group name can use only letters, digits and _ . -",
                ),
            );
        }
        if !name.is_empty() && !NAME.is_match(&name) {
            return msg(
                false,
                tx(
                    "名字只能用字母、数字和 _ . -",
                    "A name can use only letters, digits and _ . -",
                ),
            );
        }
        if !name.is_empty()
            && let Some(held) = sturnus_mail::name_held(&name)?
        {
            // (one that differs from it in capitals alone would have the same mailbox on this machine)
            return msg(
                false,
                tx(
                    &format!("{held} 已经有会话在用了"),
                    &format!("{held} is already used by a session"),
                ),
            );
        }
        if !py::isdir(&cwd) {
            return msg(
                false,
                tx(
                    &format!("目录不存在：{cwd}"),
                    &format!("Folder does not exist: {cwd}"),
                ),
            );
        }
        // (the setup command the person wrote on the form for the repository's new worktrees, '' to have none: looked
        // at before anything is made, and remembered once the worktree is)
        let setup_given = if has(&b, "worktree") && kind != "shell" && b.contains_key("setup") {
            match setup::checked(&py::text(at(&b, "setup"))) {
                Ok(cmd) => Some(cmd),
                Err(why) => return msg(false, why),
            }
        } else {
            None
        };
        // (a project named that is none: said before anything is opened)
        let matter = stripped(&b, "matter");
        if !matter.is_empty()
            && let Some(m) = self.matters.get()
        {
            let rec = m.record();
            let rows = rec.rows()?;
            let row = rows.get(&rec.real(&rows, &matter));
            if row.is_none_or(|r| py::get(r, "kind") == "talk") {
                return msg(false, tx("没有这个项目", "No such project"));
            }
        }
        let spaces = self.book.spaces()?;
        let mut space = py::py_str(&py::or(at(&b, "space"), ""));
        if !space.is_empty() && !spaces.iter().any(|x| at(x, "id").as_str() == Some(&space)) {
            return msg(false, tx("没有这个工作区", "No such workspace"));
        }
        let shell = kind == "shell";
        let mut argv = if shell {
            let sh = std::env::var("SHELL")
                .ok()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "/bin/bash".into());
            vec![sh, "-l".into()]
        } else {
            vec![]
        };
        // (the model and the effort: the form's word, else the project's, else the workspace's, else everywhere's; a
        // workflow's stands over them, `with_more`. The project is the one it is opened for, or the one of the session it
        // goes on from, or that of its folder, which is the repository still and no worktree)
        let (mut begins, mut place) = (Begins::default(), None);
        let pref = if shell {
            Pref::default()
        } else {
            for w in ["model", "effort"] {
                if !prefs::word_ok(w, &stripped(&b, w)) {
                    return msg(
                        false,
                        tx(
                            "这不像一个模型或强度的名字",
                            "That is no name of a model or an effort",
                        ),
                    );
                }
            }
            let mut mid = stripped(&b, "matter");
            if mid.is_empty() && from.is_some() {
                mid = self.project_now(&after);
            }
            let ids = self.project_ids(&mid, &cwd);
            let its = match space.as_str() {
                "" => sturnus_store::nearest(&spaces, &cwd).unwrap_or_default(),
                named => named.to_string(),
            };
            let near = Near::by_ids(&cfg, &ids, &its);
            begins = self.begins(&cfg, &near, &kind);
            place = Some((ids, its));
            let said = Pref::of_json(&Value::Object(b.clone())).or(&near.pref(&kind));
            // (`no_effort`: the model named takes none, so none is given it: neither one set for others, nor the start
            // command's)
            if has(&b, "no_effort") {
                Pref {
                    effort: String::new(),
                    ..said
                }
            } else {
                said
            }
        };
        if !shell {
            let mut words = new_words(&cfg, &kind, &name, &pref);
            if has(&b, "no_effort") {
                words = prefs::no_effort(words, &kind);
            }
            words.append(&mut begins.argv);
            argv = match with_more(words, more) {
                Ok(argv) => argv,
                Err(why) => return msg(false, why),
            };
        }
        let given = sturnus_store::line(&py::text(at(&b, "title")), 80);
        let (mut title, own) = (given.clone(), !given.is_empty());
        if has(&b, "task_title") && !shell {
            // (something the person asked to get done: a task from the start)
            if let Some((scope, scope_name)) = self.tasks.scope_at(&cwd) {
                let new = sturnus_mail::task_do(
                    json!({"do": "add", "who": "person", "scope": scope, "scope_name": scope_name, "title": at(&b, "task_title")}),
                )?;
                b.insert("task".into(), new.map_or(Value::Null, Value::String));
            }
        }
        if title.is_empty()
            && let Some(k) = &from
        {
            // (not the first line of the note it is started with: what the one before it is called, for now)
            title = sturnus_store::line(text_at(k, "title"), 60);
        }
        if title.is_empty() {
            title = sturnus_store::line(prompt.split('\n').next().unwrap_or(""), 60);
        }
        // (the brief Sturnus makes of the task the session is started for: its first words, unless the person wrote
        // otherwise)
        let mut brief = String::new();
        if has(&b, "task") {
            // (to work on a task: it says what to do unless the person wrote otherwise)
            let task = sturnus_mail::task_get(&py::py_str(at(&b, "task")))?;
            b.insert("task".into(), at(&task, "id").clone());
            if title.is_empty() {
                title = sturnus_store::line(&py::text(at(&task, "title")), 60);
            }
            brief = self.tasks.task_brief(&task);
            if prompt.is_empty() {
                prompt = brief.clone();
            }
        }
        if !prompt.is_empty() && !shell {
            argv.push(prompt.clone());
        }
        // (its folder, its branch, and how many files were brought into it)
        let mut wt: Option<(String, String, usize)> = None;
        // (what was said of the files brought into it: one line more where its making is told)
        let mut carried = String::new();
        if has(&b, "worktree") && !shell {
            // (a worktree and branch of its own, off the main branch, with what git ignores that the repository's
            // .worktreeinclude names)
            let (place, branch, brought) =
                match worktree_add_carried(&cwd, if title.is_empty() { &name } else { &title }) {
                    Ok(made) => made,
                    Err(why) => return msg(false, why),
                };
            if let Some(c) = &brought {
                let (zh, en) = c.words();
                carried = tx(&zh, &en).to_string();
            }
            if let (Some(cmd), Some((root, _, _))) = (&setup_given, repo_of(&place)) {
                // (what could not be saved is still what runs now)
                let _ = setup::remember(&self.cfg, &root, cmd);
            }
            if space.is_empty()
                && let Some(near) = sturnus_store::nearest(&spaces, &cwd).filter(|n| !n.is_empty())
            {
                space = near; // (its workspace is the one of the folder it was asked for)
            }
            cwd = place.clone();
            wt = Some((place, branch, brought.map_or(0, |c| c.copied)));
        }
        // (the first session in a worktree just made, this one's or a team's: the person's setup command for its
        // repository runs in its terminal before the agent)
        let fresh = !shell && sturnus_base::carry::taken(&cwd);
        let run_first = if fresh {
            setup_given.clone().unwrap_or_else(|| {
                repo_of(&cwd).map_or(String::new(), |(root, _, _)| setup::setup_for(&cfg, &root))
            })
        } else {
            String::new()
        };
        let near = if space.is_empty() {
            sturnus_store::nearest(&spaces, &cwd).unwrap_or_default()
        } else {
            space.clone()
        };
        let state = self.sessions.state();
        let sp = rows_at(&state, "spaces")
            .find(|x| at(x, "id").as_str() == Some(&near))
            .map(|x| Value::Object(x.clone()));
        // (its group: the one asked for, else as its place has one, the workspace's own preferred)
        let near_group = if group.is_empty() {
            let g = sp
                .as_ref()
                .and_then(|sp| sp.get("group"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let prefer = Some(g)
                .filter(|g| !g.is_empty() && g.starts_with("tmux:") == (way.mux() == "tmux"));
            Some(prefer.map(String::from))
        } else {
            None
        };
        let marker = marker();
        let tab = if !name.is_empty() {
            name.clone()
        } else if let Some(t) =
            Some(sturnus_store::line(&title, 24)).filter(|t| !shell && !t.is_empty())
        {
            t
        } else {
            let base = py::basename(&cwd);
            let what = if shell {
                tx("终端", "shell")
            } else {
                kind.as_str()
            };
            format!("{what}·{}", if base.is_empty() { "~" } else { &base })
        };
        let mut sent_at = now();
        let mut kid: Option<String> = None;
        // (its record, what is kept with it, and its terminal: all of them, or none. Fixed after 0.59.0, brief 68: one
        // whose setup command could not be written down left a session with no folder in the list, whose name was taken)
        let opened = (|| -> anyhow::Result<(bool, String, Option<Loc>)> {
            if !shell {
                let new = &*kid.insert(self.book.add(
                    &title,
                    &cwd,
                    &kind,
                    Some(space.as_str()).filter(|s| !s.is_empty()),
                    &name,
                    None,
                )?);
                if !more.is_empty() {
                    how_keep(&self.book, new, &kind, more)?;
                }
                if has(&b, "by_session") {
                    asked_put(&self.book, new)?;
                }
                if let Some((place, branch, _)) = &wt {
                    // (the worktree made for it: the only one that is its to merge and clear away)
                    self.book
                        .set(new, &json!({"wt": place, "wt_branch": branch}))?;
                }
                if !title.is_empty() && !own {
                    // (called after its first ask for now: the summary's title takes over)
                    self.book.tx(|c| {
                        Ok(c.execute("UPDATE kept SET titled = 0 WHERE id = ?", [new])
                            .map(|_| ())?)
                    })?;
                }
            }
            if let Some(prefer) = &near_group {
                let its = way.group(sp.as_ref(), Some(&json!({"id": kid})), prefer.as_deref());
                group = bare(&its).to_string();
            }
            let mut env = vec![format!("STURNUS_NEW={marker}")];
            env.extend(kid.iter().map(|kid| format!("STURNUS_SESSION={kid}")));
            if !name.is_empty() {
                env.push(format!("AMAIL_NAME={name}"));
            }
            env.append(&mut begins.env);
            // (its folder may be a worktree made for it, by now)
            if let Some((ids, space)) = place {
                env.extend(tell::given(&cfg, &kind, &name, &cwd, &ids, &space));
            }
            if !run_first.is_empty()
                && let (Some(kid), Some(file)) = (&kid, setup::code_file(&marker))
            {
                // (this program first, in the terminal: it runs the command, writes how it ended, and becomes the agent)
                setup::prepare();
                setup::keep(&self.book, kid, &run_first, &marker)?;
                argv = setup::wrapped(
                    &run_first,
                    &file.to_string_lossy(),
                    std::mem::take(&mut argv),
                );
            }
            let by = match has(&b, "by_session") {
                true => By::Session,
                false => By::Person,
            };
            trust::note(&|| trust_folders(&self.cfg.all()), &kind, &cwd, by);
            // (the first process seen with this mark is the session's; what that one starts is not)
            sent_at = now();
            if let Some(kid) = &kid {
                self.book.start(&marker, kid, None)?;
            }
            let up = way.start(&self.terms, &group, &tab, &cwd, &env, &argv, &marker);
            Ok(up.unwrap_or_else(|e| {
                let e = crate::util::repr_of(&e);
                let why = tx(
                    &format!("终端没开起来：{e}"),
                    &format!("The terminal could not be opened: {e}"),
                )
                .to_string();
                (false, why, None)
            }))
        })();
        let (ok, made, loc) = opened.unwrap_or_else(|e| {
            let e = crate::util::repr_of(&e);
            let why = tx(
                &format!("它的记录现在写不进去（{e}），会话没有开起来，过一会儿再试"),
                &format!(
                    "Its record could not be written just now ({e}), so no session was opened. Try again in a moment"
                ),
            )
            .to_string();
            (false, why, None)
        });
        if !ok {
            let mut left = String::new();
            if let Some(kid) = &kid {
                // (nothing was started for it: it never was)
                let gone = self
                    .book
                    .set(kid, &json!({"archived": true}))
                    .and_then(|()| Book::drop(&self.book, kid));
                if let Err(e) = gone {
                    let e = crate::util::repr_of(&e);
                    left += tx(
                        &format!("。它的记录没能删掉，还在列表里（{e}）"),
                        &format!(
                            ". Its record could not be taken away and is in the list still ({e})"
                        ),
                    );
                }
            }
            if let Some((place, branch, brought)) = &wt {
                left += &worktree_undone(place, branch, *brought);
            } else if fresh {
                sturnus_base::carry::made_new(&cwd); // (a team's: the next session started there is still the first)
            }
            return msg(false, format!("{made}{left}"));
        }
        if let Some(kid) = kid.as_ref().filter(|_| !pref.is_empty()) {
            // (gone on with later, it keeps the effort it was given: a conversation of Claude Code's does not)
            if let Err(e) = pick_put(&self.book, kid, &kind, &pref, sent_at) {
                self.sessions
                    .note(&format!("kept_pick: {}", crate::util::repr_of(&e)), false);
            }
        }
        if has(&b, "task") && !shell && is_brief(&prompt, &brief) {
            // (a task's brief, as the deck wrote it or the page brought it back, the person's changes and all: what
            // sessions wrote with `amail task update` is in it, and the new session takes it as the person's words)
            crate::deck_said::record(
                &self.book,
                crate::deck_said::Kind::Task,
                kid.as_deref().unwrap_or(""),
                &prompt,
                sent_at,
            );
        }
        if let Some(kid) = &kid {
            self.opened_for(
                kid,
                &after,
                from.is_some(),
                &stripped(&b, "matter"),
                &prompt,
                sent_at,
            );
        }
        b.insert("kept".into(), kid.map_or(Value::Null, Value::String));
        let group = if way.mux() == "tmux" {
            format!("tmux:{group}")
        } else {
            group
        };
        let how = Started {
            carried: &carried,
            setup: &run_first,
            given: !prompt.is_empty(),
        };
        Ok(self.started(
            &b, &kind, &name, &tab, &group, &cwd, &marker, &made, loc, &how,
        ))
    }

    /// What is kept of a session just started KID that goes on from AFTER (FROM: there is such a session), or was
    /// opened for a MATTER: the tie, the matter it stands on until its own words lead elsewhere, and its first words
    /// PROMPT as Sturnus's when they are the note offered for AFTER. The session runs whether or not these could be
    /// written: what could not is noted, and nothing is said to the person.
    fn opened_for(
        &self,
        kid: &str,
        after: &str,
        from: bool,
        matter: &str,
        prompt: &str,
        sent_at: f64,
    ) {
        let mut mid = matter.to_string();
        if from {
            if let Err(e) = super::after_put(&self.book, kid, after, sent_at) {
                self.sessions
                    .note(&format!("kept_after: {}", crate::util::repr_of(&e)), false);
            }
            if !prompt.is_empty()
                && let Some(kind) =
                    crate::deck_said::offered(&format!("kept:{after}"), prompt, sent_at)
            {
                crate::deck_said::record(&self.book, kind, kid, prompt, sent_at);
            }
        }
        let Some(m) = self.matters.get() else { return };
        let record = m.record();
        if mid.is_empty() && from {
            mid = self.project_now(after);
        }
        if !mid.is_empty()
            && let Err(e) = record.place(kid, &mid, "start", Some(sent_at))
        {
            self.sessions
                .note(&format!("placed: {}", crate::util::repr_of(&e)), false);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn started(
        &self,
        b: &Obj,
        kind: &str,
        name: &str,
        tab: &str,
        group: &str,
        cwd: &str,
        marker: &str,
        made: &str,
        mut loc: Option<Loc>,
        how: &Started,
    ) -> Done {
        if kind == "shell" {
            // (not an agent: no card; the page opens it in its terminal once it runs)
            let words = tx(
                &format!("{made}在 {} 里开了终端「{tab}」", bare(group)),
                &format!("{made}Opened terminal “{tab}” in {}", bare(group)),
            )
            .to_string();
            for _ in 0..24 {
                loc = loc.or_else(|| self.terms.marked(marker));
                if let Some(loc) = &loc {
                    let term = json!({"group": loc.session, "pane": loc.pane});
                    return (true, Reply::Data(obj(json!({"msg": words, "term": term}))));
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            return (true, Reply::Msg(words));
        }
        if kind == "codex" && !name.is_empty() {
            self.sessions.pending_put(marker, name); // (a Codex thread takes its name once it shows up)
        }
        let mut launched = obj(
            json!({"kind": kind, "name": if name.is_empty() { tab } else { name }, "group": group, "cwd": cwd,
                   "at": now(), "kept": at(b, "kept")}),
        );
        if !how.setup.is_empty() {
            // (its card says what it waits on until the agent is up)
            launched.insert("setup".into(), how.setup.into());
        }
        if how.given {
            launched.insert("given".into(), true.into());
        }
        self.sessions.launched_put(marker, launched);
        if has(b, "task") {
            let loc = loc.as_ref().map_or(Value::Null, Loc::to_value);
            self.sessions.linking_put(
                marker,
                obj(json!({"task": at(b, "task"), "loc": loc, "at": now()})),
            );
        }
        if has(b, "jump") {
            let (terms, sessions) = (self.terms.clone(), self.sessions.clone());
            let (marker, tab) = (marker.to_string(), tab.to_string());
            std::thread::spawn(move || jump_when_up(&terms, &*sessions, &marker, &tab));
        }
        let full = if kind == "codex" {
            "Codex"
        } else {
            "Claude Code"
        };
        let at_home = cwd.replace(&py::expanduser("~"), "~");
        let mut words = tx(
            &format!(
                "{made}在 {} 里开了「{tab}」（{full}，{at_home}）",
                bare(group)
            ),
            &format!(
                "{made}Opened “{tab}” in {} ({full}, {at_home})",
                bare(group)
            ),
        )
        .to_string();
        if !how.carried.is_empty() {
            // (what was brought into its new worktree: the same line, one sentence more)
            words = format!("{words}{}{}", tx("。", ". "), how.carried);
        }
        self.sessions.note(&words, true);
        (
            true,
            Reply::Data(obj(
                json!({"msg": words, "kept": at(b, "kept"), "marker": marker}),
            )),
        )
    }

    /// Type into a session's pane as if at its keyboard (and press Enter).
    pub fn type_in(&self, s: Option<&Obj>, text: &str, enter: bool) -> (bool, String) {
        let Some((s, loc)) = s.and_then(|s| loc_of(s).map(|loc| (s, loc))) else {
            return (
                false,
                tx(
                    "这个会话不在 Zellij 或 tmux 里",
                    "This session is not in Zellij or tmux",
                )
                .into(),
            );
        };
        let name = py::py_str(at(s, "name"));
        if paths::dry() {
            let head = sturnus_base::py_slice(text, 0, 80);
            self.sessions.note(
                tx(
                    &format!("（试用，没有真的输入）{name}：{head}"),
                    &format!("(trial, nothing was typed) {name}: {head}"),
                ),
                true,
            );
            return (
                true,
                tx(
                    &format!("（试用）会在 {name} 的终端里输入"),
                    &format!("(trial) would type in the terminal of {name}"),
                )
                .into(),
            );
        }
        let state = self.sessions.state();
        let attached = at(&state, "groups")
            .get(&loc.session)
            .and_then(|g| g.get("clients"))
            .is_some_and(py::truthy);
        let (ok, why) = self.terms.type_in(&loc, text, enter, attached);
        let group = &loc.session;
        let words = if ok {
            tx(
                &format!("已在 {name} 的终端里输入"),
                &format!("Typed in the terminal of {name}"),
            )
            .to_string()
        } else if why == "grant" {
            tx(
                &format!("第一次在组 {group} 里输入：Zellij 在你的终端里弹了一个授权框，按 y 同意后再发一次"),
                &format!("First time typing in group {group}: Zellij showed a permission prompt in your terminal; press y, then send again"),
            )
            .to_string()
        } else if why == "detached" {
            tx(
                &format!("写不进去：组 {group} 要有终端连着"),
                &format!("Could not type: group {group} needs a terminal attached"),
            )
            .to_string()
        } else {
            tx(
                &format!("写不进它的终端窗格（组 {group}）"),
                &format!("Could not write to its pane (group {group})"),
            )
            .to_string()
        };
        (ok, words)
    }

    /// Type TEXT into S's pane on the deck's own, Enter pressed only once the words are read back standing alone on
    /// a line of it (`Terms::type_seen`): what became of them. In no pane, or in a trial (`STURNUS_DRY`), nothing is
    /// typed (`Unseen`).
    pub fn type_seen(&self, s: &Obj, text: &str) -> sturnus_terms::Typed {
        match loc_of(s) {
            Some(loc) if !paths::dry() => self.terms.type_seen(&loc, text),
            _ => sturnus_terms::Typed::Unseen,
        }
    }
}

/// The page goes to a new session's terminal once it is up (`_jump_when_up`).
fn jump_when_up(terms: &Terms, sessions: &dyn crate::api::Sessions, marker: &str, tab: &str) {
    for _ in 0..40 {
        if let Some(loc) = terms.marked(marker) {
            let (ok, msg) = terms.go_to(Some(&loc), None);
            sessions.note(&format!("「{tab}」：{msg}"), ok);
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    sessions.note(
        tx(
            &format!("「{tab}」还没起来，稍后在卡片上点跳转"),
            &format!("“{tab}” has not come up yet; use Jump on the card in a moment"),
        ),
        false,
    );
}
