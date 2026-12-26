//! What the collect asks of the world beside the processes and the terminals: whether a pane the page started is a
//! session by now, whether a process is of this deck's world, where a Codex shared service reports to.
//! (`sturnus`: `ask_key`, `alike`, `came_up`, `reports_here`, `codex_elsewhere`, `codex_silent`, `post_at`.)

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex};

use regex::Regex;
use serde_json::{Value, json};
use sturnus_base::{procs, py};
use sturnus_terms::{Loc, Proc, Procs, Terms};
use sturnus_transcripts::{CODEX_NOT_TUI, codex_asked};

use crate::util::{Obj, tilde};

static NOT_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("[^{}]+", py::W)).unwrap());

/// `re.sub(r'\W+', '', t or '').lower()`
pub fn ask_key(t: &str) -> String {
    py::lower(&NOT_WORD.replace_all(t, ""))
}

/// Two wordings of the same thing asked of the person.
pub fn alike(a: &str, b: &str) -> bool {
    sturnus_base::difflib::ratio(&ask_key(a), &ask_key(b)) > 0.75
}

/// A session's place, when it has one: `s.get('loc')` as a `Loc`.
pub fn loc_of(s: &Obj) -> Option<Loc> {
    s.get("loc")
        .filter(|v| py::truthy(v))
        .and_then(Loc::from_value)
}

/// Whether what the page started in a pane is a session by now: its hooks have named it, or — they have said
/// nothing — its window shows a conversation all the same.
pub fn came_up(loc: Option<&Loc>, sessions: &[Obj]) -> bool {
    let Some(loc) = loc else { return false };
    let loc = loc.to_value();
    sessions.iter().any(|x| {
        let at = |k: &str| x.get(k).unwrap_or(&Value::Null);
        // (`(x.get('loc') or {}) == loc`: a session in no pane is at no place)
        py::truthy(at("loc"))
            && py::eq(at("loc"), &loc)
            && !py::truthy(at("starting"))
            && (!py::truthy(at("unknown")) || py::truthy(at("session")))
    })
}

/// Whether the process PID, of the program COMM, is the shared service in which every Codex window of the machine has
/// its threads; one of Codex's whose words cannot be read may be it.
pub(crate) fn shared_service(a: &dyn Procs, pid: i64, comm: &str) -> bool {
    let line = |args: Vec<String>| procs::codex_service(comm, &args);
    comm == "codex" && a.proc_args(pid).is_none_or(line)
}

/// A process: its number, and when it began. The number alone is soon another's.
pub type One = (i64, f64);

/// Whether the process P is there still: not another one that has its number by now.
pub(crate) fn there(a: &dyn Procs, p: One) -> bool {
    a.proc(p.0).is_some_and(|x| (x.2 - p.1).abs() <= 2.0)
}

/// What the process TOP has started, and that in its turn, which is ended with it. Not Codex's shared service, nor what
/// runs under it, whoever brought it up: it stays when that window goes. (Fixed after 0.62.0: stopping the session whose
/// window had brought it up ended it for every other.)
fn started_by(a: &dyn Procs, top: i64) -> Vec<One> {
    let service = |(p, comm): &(i64, String)| shared_service(a, *p, comm);
    let under = |p: i64| {
        let chain = a.ancestors(Some(p));
        // (itself first, then what is above it)
        let n = chain.iter().position(|(up, _)| *up == top)?;
        (n > 0 && !chain[..n].iter().any(service)).then_some((p, a.proc(p)?.2))
    };
    a.pids().into_iter().filter_map(under).collect()
}

/// The processes TOPS told to end by KILL, each with what it has started: itself first, so that it does not go on to
/// become an agent once the command it waits on is gone. All of that is found before (one that ends at once leaves what
/// it started with no process above it to be known by), so whether it is still that process is asked again right before
/// each is told; and of the tops, whether each is still what was to be ended (STILL). Returns the tops that were told.
pub fn end_all(
    a: &dyn Procs,
    kill: &dyn Fn(i64),
    tops: &[One],
    still: &dyn Fn(i64) -> bool,
) -> Vec<One> {
    let (mut out, mut told) = (vec![], HashSet::new());
    for top in tops {
        let under = started_by(a, top.0);
        if !there(a, *top) || !still(top.0) {
            continue;
        }
        out.push(*top);
        for p in std::iter::once(*top).chain(under) {
            if (p.0 == top.0 || there(a, p)) && told.insert(p.0) {
                kill(p.0);
            }
        }
    }
    out
}

/// Whether what the program COMM was run with, ARGS, is a window of Codex's: none of its commands that open none.
pub(crate) fn codex_window(comm: &str, args: &[String]) -> bool {
    comm == "codex"
        && !args.is_empty()
        && !codex_asked(args).is_some_and(|w| CODEX_NOT_TUI.contains(&w.as_str()))
        && !procs::codex_service(comm, args)
}

/// What runs in the terminal opened under MARK for an agent of KIND, and its place: the agent itself, or the program
/// that is to become it. What an agent has started has the mark too and may go on once it has ended, as Codex's shared
/// service does, and what that runs: that is no window in which somebody could answer, and not this session's to end.
/// How the process of an agent of another kind looks is not known.
pub(crate) fn begun(t: &Terms, mark: &str, kind: &str) -> Option<(i64, Loc)> {
    t.marked_as(mark, |p| {
        if crate::kept::setup::is_wrapper(&*t.a, p) {
            return true;
        }
        let Some((comm, ..)) = t.a.proc(p) else {
            return false;
        };
        let args = t.a.proc_args(p);
        let its = match kind {
            "codex" => args.is_some_and(|a| codex_window(&comm, &a)),
            "claude" => {
                comm == "claude" && !args.is_some_and(|a| procs::headless_line("claude", &a))
            }
            _ => true,
        };
        its && !t.under_agent(p)
    })
}

/// When a channel's post was written, by its file's name (<at>-<id>.json); 0 for another file.
pub fn post_at(f: &str) -> f64 {
    py::float_of(f.split('-').next().unwrap_or("")).unwrap_or(0.0)
}

/// What is kept of the processes looked at, as the Python keeps it in two dicts of its module (`_reports`,
/// `_elsewhere`): a process does not change the mailbox its environment names.
pub struct Here {
    terms: Arc<Terms>,
    /// The usual mailbox and the one apart from it: where a program that names none comes to (`paths::place`).
    usual: std::path::PathBuf,
    apart: std::path::PathBuf,
    /// ((pid, when it started) -> whether that process's environment names this deck's mailbox)
    reports: Mutex<HashMap<(i64, u64), bool>>,
    /// ((pid, when it started) of a Codex shared service -> the other mailbox its hooks write to, or '')
    elsewhere: Mutex<HashMap<(i64, u64), String>>,
}

impl Here {
    pub fn new(terms: Arc<Terms>) -> Here {
        Here::placed(
            terms,
            sturnus_base::paths::usual_mail_home(),
            sturnus_base::paths::mail_home_apart(),
        )
    }

    /// `new`, the usual mailbox and the one apart from it given (a test's own).
    pub fn placed(terms: Arc<Terms>, usual: std::path::PathBuf, apart: std::path::PathBuf) -> Here {
        Here {
            terms,
            usual,
            apart,
            reports: Mutex::default(),
            elsewhere: Mutex::default(),
        }
    }

    /// The mailbox a program comes to whose environment names NAMED (None, or nothing: it names none): by the
    /// rule every program of this user goes by, the deck too.
    fn comes_to(&self, named: Option<&str>) -> String {
        sturnus_base::paths::place(
            named.filter(|n| !n.is_empty()).map(std::path::Path::new),
            &self.usual,
            &self.apart,
        )
        .to_string_lossy()
        .into_owned()
    }

    /// The mailbox a process comes to by what its environment names (none named: the usual one, or the one apart
    /// from it where the usual one is another user's: the rule every program of this user goes by), and this deck's.
    fn homes(&self, pid: i64) -> (String, String) {
        let named = self.comes_to(self.terms.env_of(pid, "AMAIL_HOME").as_deref());
        // (as its world names it: a check keeps its mailbox in a copy, and is still of the world of the one copied)
        let mine = sturnus_base::paths::mail_named()
            .to_string_lossy()
            .into_owned();
        (named, mine)
    }

    /// Whether a process is of this deck's world: its environment names this deck's mailbox (none named: the usual
    /// one). An instance tried out beside the installed one has a mailbox of its own, and so do the agents started for
    /// it: each deck shows the windows of its own, and types into none of the other's.
    pub fn reports_here(&self, pid: i64, start: f64) -> bool {
        let key = (pid, start.to_bits());
        if let Some(v) = self.reports.lock().unwrap().get(&key) {
            return *v;
        }
        let (named, mine) = self.homes(pid);
        let here = py::realpath(&named) == py::realpath(&mine);
        let mut seen = self.reports.lock().unwrap();
        if seen.len() > 3000 {
            seen.clear();
        }
        seen.insert(key, here);
        here
    }

    /// The mailbox a Codex shared service here reports to, when it is neither this deck's nor the usual one; else ''.
    /// That service (its app-server) runs every thread of every window, hooks too, in the environment of whoever
    /// started it first: started where AMAIL_HOME named another mailbox (a trial deck, a test), it sends all of them
    /// there, and this deck hears of none.
    pub fn codex_elsewhere(&self, ps: &[Proc]) -> String {
        for p in ps {
            if p.comm != "codex"
                || codex_asked(&p.args).as_deref() != Some("app-server")
                || !p.args.iter().any(|a| a == "--listen")
            {
                continue; // (not the service the windows share: the desktop app's own, say)
            }
            let key = (p.pid, p.start.to_bits());
            let known = self.elsewhere.lock().unwrap().get(&key).cloned();
            let home = match known {
                Some(home) => home,
                None => {
                    let (named, mine) = self.homes(p.pid);
                    // (the usual mailbox is the installed deck's: a deck tried out on another does not tell of the
                    // person's own service, and for a deck on it such a service is its own)
                    let usual = self.comes_to(None);
                    let home = if py::realpath(&named) != py::realpath(&mine)
                        && py::realpath(&named) != py::realpath(&usual)
                    {
                        named
                    } else {
                        String::new()
                    };
                    let mut seen = self.elsewhere.lock().unwrap();
                    if seen.len() > 200 {
                        seen.clear();
                    }
                    seen.insert(key, home.clone());
                    home
                }
            };
            if !home.is_empty() {
                return home;
            }
        }
        String::new()
    }

    /// What the page is told of a Codex window that shows a conversation while its hooks have said nothing here: why,
    /// as far as the deck can tell ('elsewhere': its shared service reports to another mailbox, 'home'; else 'hooks').
    pub fn codex_silent(&self, ps: &[Proc]) -> Value {
        let home = self.codex_elsewhere(ps);
        if home.is_empty() {
            json!({"why": "hooks"})
        } else {
            json!({"why": "elsewhere", "home": tilde(&home)})
        }
    }

    /// What was kept is forgotten (the Python's tests empty the two dicts so).
    pub fn forget(&self) {
        self.reports.lock().unwrap().clear();
        self.elsewhere.lock().unwrap().clear();
    }
}
