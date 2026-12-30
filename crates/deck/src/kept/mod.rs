//! `kept`: sessions that last. (`sturnus`: the class `Deck`'s `kept_view` to `kept_act`, `launch`, `subs_out`,
//! `index_loop`, `new_session`, `started`, `type_in`, `_jump_when_up`, with the functions they stand on: a session's
//! worktree and what it changed, `agent_argv`, `launch_session`; the actions and routes `api.rs` lists for this part.)
//!
//! The record (`sturnus_store::Book`) holds the sessions; this part shows them, copies their conversations into the
//! record, starts and stops their terminals. What it needs of the world comes in through `With`: the terminals (and
//! with them the processes and how a program is run), and how a process is told to end.

mod after;
mod agents;
mod by;
mod git;
mod launch;
mod material;
mod moves;
mod routes;
mod rules;
pub mod setup;
pub(crate) mod shown;
mod stop;
mod talk;
mod trust;
mod view;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};

use serde_json::Value;
use sturnus_store::Book;
use sturnus_terms::Terms;

use crate::api::{self, Done, Late, Obj};
use crate::config::Config;
use crate::sessions::{at, has, text_at};
use crate::util::transcript_of;

pub use after::{after_all, after_put};
pub use agents::update;
pub use by::{StartedBy, by_all, by_of, by_put, by_stopped, waited_for};
pub use git::{
    Merged, changes, git_status, in_repo, main_branch, repo_of, worktree_add, worktree_add_carried,
    worktree_done, worktree_gone, worktree_undone,
};
pub use launch::{
    How, Launched, Started, agent_argv, how_alone, how_kept, launch_session, with_more,
};
pub use routes::{ACTS, Parts, plugin};
pub use view::kept_words;

/// What the part is made with: the settings, the world, the parts below it.
pub struct With {
    pub cfg: Arc<Config>,
    pub terms: Arc<Terms>,
    pub book: Arc<Book>,
    pub sessions: Arc<dyn api::Sessions>,
    pub accounts: Arc<dyn api::Accounts>,
    pub summaries: Arc<dyn api::Summaries>,
    pub tasks: Arc<dyn api::Tasks>,
    /// A process told to end (`os.kill(pid, signal.SIGTERM)`).
    pub kill: Arc<dyn Fn(i64) + Send + Sync>,
}

/// `os.kill(pid, signal.SIGTERM)`, for one process by its own number: never a group, never every process.
pub fn sigterm(pid: i64) {
    if pid > 1 {
        // SAFETY: kill sends a signal to one process; a number that names none is an error it reports.
        unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) };
    }
}

/// What the Python keeps in `self.items`: a conversation file -> ((its size, when it changed), its items).
type Items = HashMap<String, ((u64, f64), Vec<Obj>)>;

/// The sessions that last.
pub struct Keep {
    pub(crate) cfg: Arc<Config>,
    pub(crate) terms: Arc<Terms>,
    pub(crate) book: Arc<Book>,
    pub(crate) sessions: Arc<dyn api::Sessions>,
    pub(crate) accounts: Arc<dyn api::Accounts>,
    pub(crate) summaries: Arc<dyn api::Summaries>,
    pub(crate) tasks: Arc<dyn api::Tasks>,
    kill: Arc<dyn Fn(i64) + Send + Sync>,
    /// The phone's side, taken late: which prompt a session is at, for the keys a phone sends.
    pub phone: Arc<Late<dyn api::Phone>>,
    /// The matters, taken late: which matter each session's work is on, for the list; and where a session is placed.
    pub matters: Arc<Late<dyn api::Matters>>,
    /// `self.kept`: the sessions as the page lists them, by id.
    kept: RwLock<Arc<Obj>>,
    /// `self.items`
    items: Mutex<Items>,
    /// A rebuild renumbers messages. Serialize copies and exports of the same session.
    copies: Mutex<HashMap<String, std::sync::Weak<Mutex<()>>>>,
    /// Only one large reread in memory at a time.
    rebuilding: Mutex<()>,
    /// The sessions being started or stopped now: one of both at a time.
    launching: crate::util::InFlight,
    /// The processes told to end, by session, until they are seen to have gone (`stop::has_gone`).
    ending: Mutex<HashMap<String, Vec<crate::sessions::world::One>>>,
    /// The agents' programs being updated from the page, or updated last: by kind.
    updates: Arc<Mutex<HashMap<String, agents::Update>>>,
    /// What is written in the agents' files, as the page of the rules last read it.
    written: Mutex<Option<Arc<rules::Written>>>,
    /// `self.recovered`: the restart whose sessions were offered and answered for (`book.meta('recover')`).
    recovered: Mutex<Option<String>>,
}

/// An agent an earlier version followed and started. The record still has its sessions, to be read and to be handed to
/// another agent; none is started, or gone on with, as it.
pub(crate) const CURSOR: &str = "cursor";

/// `seg['path'] if seg['path'] and os.path.exists(seg['path']) else transcript_of({'kind': …, 'session': seg['conv']})`:
/// the file of one of a session's conversations, where it is now. None for one of Cursor's, whose files are not read
/// any more: what the record copied of it while they were is what there is, and is neither read again nor replaced.
pub(crate) fn seg_file(seg: &Obj) -> Option<String> {
    // (since when nothing was heard of it: how often one that is not there is looked for)
    let heard = sturnus_base::py::or(at(seg, "ended"), at(seg, "began").clone());
    seg_found(seg, heard)
}

/// `seg_file`, where the session is about to be gone on with: looked for, whatever was found a moment ago.
pub(crate) fn seg_file_now(seg: &Obj) -> Option<String> {
    seg_found(seg, Value::Null)
}

fn seg_found(seg: &Obj, heard: Value) -> Option<String> {
    if text_at(seg, "kind") == CURSOR {
        return None;
    }
    let path = text_at(seg, "path");
    if has(seg, "path") && sturnus_base::py::exists(path) {
        return Some(path.to_string());
    }
    let mut s = Obj::new();
    s.insert("kind".into(), at(seg, "kind").clone());
    s.insert("session".into(), at(seg, "conv").clone());
    s.insert("at".into(), heard);
    transcript_of(&s).filter(|p| !p.is_empty())
}

/// Whether the place the file of one of a session's conversations is kept in cannot be looked into just now (it is not
/// there at all, or may not be read): that the file is not found says nothing of it then.
pub(crate) fn seg_away(seg: &Obj) -> bool {
    let shut = |d: &std::path::Path, gone: bool| {
        std::fs::read_dir(d).is_err_and(|e| gone || e.kind() != std::io::ErrorKind::NotFound)
    };
    let claude = text_at(seg, "kind") == "claude";
    // (Claude Code's are at PLACE/FOLDER/ID.jsonl; the folder is made with the first conversation written there)
    let folder = std::path::Path::new(text_at(seg, "path")).parent();
    match folder.and_then(|f| Some((f, f.parent()?))) {
        Some((folder, place)) if claude => shut(place, true) || shut(folder, false),
        _ => {
            let place = if claude {
                ".claude/projects"
            } else {
                ".codex/sessions"
            };
            shut(&sturnus_base::paths::user(place), true)
        }
    }
}

/// A list of dicts in a row of the record (`k['segs']`, `k['terms']`, `sp['places']`).
pub(crate) fn rows_at<'a>(o: &'a Obj, k: &str) -> impl Iterator<Item = &'a Obj> {
    at(o, k)
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
}

impl Keep {
    pub fn new(with: With) -> Keep {
        // (`self.recovered = self.book.meta('recover')`: a record that cannot be read just now offers again)
        let recovered = with.book.meta("recover", None).ok().flatten();
        Keep {
            cfg: with.cfg,
            terms: with.terms,
            book: with.book,
            sessions: with.sessions,
            accounts: with.accounts,
            summaries: with.summaries,
            tasks: with.tasks,
            kill: with.kill,
            phone: Late::new(),
            matters: Late::new(),
            kept: RwLock::new(Arc::new(Obj::new())),
            items: Mutex::new(HashMap::new()),
            copies: Mutex::new(HashMap::new()),
            rebuilding: Mutex::new(()),
            launching: Default::default(),
            ending: Default::default(),
            updates: Default::default(),
            written: Default::default(),
            recovered: Mutex::new(recovered),
        }
    }

    /// `self.kept`
    pub fn kept_now(&self) -> Arc<Obj> {
        self.kept.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// `self.kept.get(kid)`
    pub fn kept_row(&self, kid: &str) -> Option<Obj> {
        self.kept_now().get(kid).and_then(Value::as_object).cloned()
    }
}

impl api::Kept for Keep {
    fn kept_view(&self, sessions: &mut [Obj]) -> anyhow::Result<(Vec<Obj>, Vec<Obj>)> {
        Keep::kept_view(self, sessions)
    }

    fn projects_view(&self, projects: &mut Obj) {
        Keep::projects_view(self, projects)
    }

    fn recover_view(&self, kept: &[Obj]) -> Vec<String> {
        Keep::recover_view(self, kept)
    }

    fn kept_refresh(&self) -> anyhow::Result<()> {
        Keep::kept_refresh(self)
    }

    fn kept_words(&self, args: &[String]) -> String {
        view::kept_words(args)
    }

    fn launch(
        &self,
        kid: &str,
        prompt: &str,
        group: &str,
        kind: &str,
        force: bool,
    ) -> anyhow::Result<Done> {
        Keep::launch(self, kid, prompt, group, kind, force)
    }

    fn new_session(&self, b: &Obj) -> anyhow::Result<Done> {
        Keep::new_session(self, b)
    }

    fn new_session_how(&self, b: &Obj, more: &[String]) -> anyhow::Result<Done> {
        Keep::new_session_how(self, b, more)
    }

    fn rest_pass(&self, now: Option<f64>) -> anyhow::Result<Vec<String>> {
        Keep::rest_pass(self, now)
    }
    fn preparing(&self, kid: &str) -> bool {
        !Keep::preparing(self, kid).is_empty()
    }
    fn stop_setup(&self, kid: &str, why: &str) -> anyhow::Result<Option<bool>> {
        Keep::stop_setup(self, kid, why)
    }
    fn setups_pass(&self, now: f64) -> anyhow::Result<Vec<String>> {
        Keep::setups_pass(self, now)
    }

    fn runs_now(&self, s: &Obj) -> bool {
        Keep::runs_now(self, s)
    }

    fn stop(&self, s: &Obj, kid: Option<&str>, why: &str) -> anyhow::Result<bool> {
        Keep::stop(self, s, kid, why)
    }

    fn stop_kept(&self, kid: &str, s: Option<&Obj>, why: &str) -> anyhow::Result<bool> {
        Keep::stop_kept(self, kid, s, why)
    }

    fn agent_version(&self, kind: &str) -> String {
        let all = self.accounts.agents_view();
        all.iter()
            .find(|a| text_at(a, "kind") == kind)
            .map_or(String::new(), |a| text_at(a, "version").into())
    }

    fn given_new(&self, kind: &str, cwd: &str, matter: &str) -> Value {
        Keep::given_new(self, kind, cwd, matter, "")
    }

    fn type_in(&self, s: Option<&Obj>, text: &str, enter: bool) -> (bool, String) {
        Keep::type_in(self, s, text, enter)
    }

    fn type_seen(&self, s: &Obj, text: &str) -> sturnus_terms::Typed {
        Keep::type_seen(self, s, text)
    }

    fn kept_page(&self, kid: &str) -> anyhow::Result<Option<Obj>> {
        Keep::kept_page(self, kid)
    }

    fn kept(&self) -> Arc<Obj> {
        self.kept_now()
    }

    fn kept_of(&self, kid: &str) -> Option<Obj> {
        self.kept_row(kid)
    }
}
