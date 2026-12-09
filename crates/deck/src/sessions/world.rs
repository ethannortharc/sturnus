//! What the collect asks of the world beside the processes and the terminals: whether a pane the page started is a
//! session by now, whether a process is of this deck's world, where a Codex shared service reports to.
//! (`sturnus`: `ask_key`, `alike`, `came_up`, `reports_here`, `codex_elsewhere`, `codex_silent`, `post_at`.)

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use regex::Regex;
use serde_json::{Value, json};
use sturnus_base::py;
use sturnus_terms::{Loc, Proc, Terms};
use sturnus_transcripts::codex_asked;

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
