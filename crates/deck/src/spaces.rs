//! `spaces`: workspaces. (`sturnus`: the class `Deck`'s `first_spaces` 5005, `new_spaces` 5020, `space_off` 5046,
//! `bind` 5051 and `space_act` 6514, with `lasting` 2971; in `Deck.act`: `space` 4683.)
//!
//! The record (`sturnus_store::Book`) holds the workspaces and the sessions that last; this part makes workspaces of
//! the folders sessions begin work in, binds each live row to the session that lasts it is, and takes the person's
//! word on a workspace. What it needs of the world comes in through `With`: the processes (their start, their
//! environment) and the panes, when this machine started, which folders may be a workspace by themselves, and where
//! Claude Code keeps its sign-in when not in the usual place.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use sturnus_base::{now, py, tx};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_store::{Book, No, Row};
use sturnus_terms::Terms;

use crate::api::{self, Born, Done, Obj};
use crate::part;
use crate::projects::WS_FOLDER;
use crate::sessions::{at, has, text_at};
use crate::util::{tilde, ws_name};
use crate::web::{Asked, Reply, Web};

/// Whether a folder may be a workspace without the person's word (`lasting`).
pub type Lasting = Arc<dyn Fn(&str) -> bool + Send + Sync>;
/// When this machine started (`boot_time()`).
pub type Boot = Arc<dyn Fn() -> f64 + Send + Sync>;

/// What the part is made with: the record, the parts below it, the world.
pub struct With {
    pub book: Arc<Book>,
    pub sessions: Arc<dyn api::Sessions>,
    pub accounts: Arc<dyn api::Accounts>,
    pub kept: Arc<dyn api::Kept>,
    /// The processes (`A.proc`, `env_of`) and the panes (`T.there`).
    pub terms: Arc<Terms>,
    pub boot: Boot,
    pub lasting: Lasting,
    /// `CLAUDE_CONF`: where Claude Code keeps its sign-in, when not in the usual place ('' the usual one).
    pub claude_conf: String,
}

/// A process as the Python keys what it read of one: (its number, when it started). (`(pid, s['pid_at'])`)
type ProcKey = (i64, u64);

/// The workspaces.
pub struct Spaces {
    book: Arc<Book>,
    sessions: Arc<dyn api::Sessions>,
    accounts: Arc<dyn api::Accounts>,
    kept: Arc<dyn api::Kept>,
    terms: Arc<Terms>,
    boot: Boot,
    lasting: Lasting,
    claude_conf: String,
    /// (a folder sessions run in -> when it was last looked at for a workspace of its own)
    unplaced: Mutex<HashMap<String, f64>>,
    /// ((pid, when it started) -> the session it was started for, and the mark it was started with)
    wants: Mutex<HashMap<ProcKey, (String, String)>>,
    /// (a Claude Code process -> its sign-in's folder)
    confs: Mutex<HashMap<ProcKey, String>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// `str(b.get(k) or '')`
fn word(b: &Obj, k: &str) -> String {
    py::py_str(&py::or(at(b, k), ""))
}

/// `os.path.realpath(os.path.expanduser(str(p or '').strip()))`: a folder as the person gave it, made whole.
fn folder(p: &Value) -> String {
    py::realpath(&py::expanduser(py::strip(&py::py_str(&py::or(p, "")))))
}

/// A folder the person gave, made whole; none when nothing was given. (Fixed in 0.45.1: `realpath('')` is the deck's
/// own working folder, `/` for the service; a path not given names no folder.)
fn given(p: &Value) -> Option<String> {
    let p = py::py_str(&py::or(p, ""));
    (!py::strip(&p).is_empty()).then(|| folder(&Value::String(p)))
}

/// `K.norm(v)` of a session's folder: '' for none; Python's TypeError for what is no text.
fn norm_of(v: &Value) -> anyhow::Result<String> {
    match v {
        Value::String(s) => Ok(sturnus_store::norm(s)),
        v if !py::truthy(v) => Ok(String::new()),
        v => Err(py::raise(
            "TypeError",
            format!(
                "expected str, bytes or os.PathLike object, not {}",
                py::py_type(v)
            ),
        )),
    }
}

/// `K.bindable(s)` of a row the part holds as a dict: taken out of its place for the look and put back.
fn bindable(s: &mut Obj) -> bool {
    let row = Value::Object(std::mem::take(s));
    let yes = sturnus_store::bindable(&row);
    if let Value::Object(o) = row {
        *s = o;
    }
    yes
}

/// `contextlib.suppress(ValueError)`: the record's refusal (`K.No`, a ValueError) or a ValueError of its own.
fn value_error(e: &anyhow::Error) -> bool {
    e.downcast_ref::<No>().is_some() || sturnus_store::py::name_of(e) == "ValueError"
}

/// `str(time.time())`
fn time_text() -> String {
    py::float_repr(now())
}

fn msg(ok: bool, text: impl Into<String>) -> anyhow::Result<Done> {
    Ok((ok, Reply::Msg(text.into())))
}

impl Spaces {
    pub fn new(with: With) -> Spaces {
        Spaces {
            book: with.book,
            sessions: with.sessions,
            accounts: with.accounts,
            kept: with.kept,
            terms: with.terms,
            boot: with.boot,
            lasting: with.lasting,
            claude_conf: with.claude_conf,
            unplaced: Mutex::new(HashMap::new()),
            wants: Mutex::new(HashMap::new()),
            confs: Mutex::new(HashMap::new()),
        }
    }

    /// Once: the workspaces this deck used to find by itself (a folder of projects that sessions worked in) become the
    /// person's own, each with that one folder, under the key it had: its channel and its tasks stay its.
    pub fn first_spaces(&self) -> anyhow::Result<()> {
        if self
            .book
            .meta("spaces", None)?
            .is_some_and(|v| !v.is_empty())
        {
            return Ok(());
        }
        // (only folders still there, and none under a temporary folder; of two with one inside the other, the inner
        // one: the outer got to be a workspace only as "the folder above")
        let ws: Vec<String> = self
            .sessions
            .projects()
            .workspace_paths()
            .into_iter()
            .filter(|w| (self.lasting)(w))
            .collect();
        for w in &ws {
            if ws.iter().any(|x| x != w && x.starts_with(&format!("{w}/"))) {
                continue;
            }
            let sid = sturnus_mail::key_of("w", w);
            match self.book.space_add(&ws_name(w), &[w], Some(&sid), "", None) {
                Ok(_) => {}
                Err(e) if value_error(&e) => {}
                Err(e) => return Err(e),
            }
        }
        self.book.meta("spaces", Some(&time_text()))?;
        Ok(())
    }

    /// A workspace for a folder of projects the person has begun to work in: a session of theirs runs there now, no
    /// workspace covers it, and it is plainly such a folder — one called "workspace", or one holding two git
    /// repositories or more. It gets that one folder, under the key the deck knows the folder by (its channel and its
    /// tasks are its). Not one a workspace's folder lies in or around, and not one the person has taken out since:
    /// that word stands.
    pub fn new_spaces(&self, sessions: &[Obj], now: f64) -> anyhow::Result<()> {
        // (a set in the Python, gone through in the order of its strings' hashes, which each process draws anew: here
        // in the order the sessions first name them)
        let mut folders: Vec<String> = Vec::new();
        for s in sessions {
            if !sturnus_store::bindable(&Value::Object(s.clone())) || has(s, "hidden") {
                continue;
            }
            let f = norm_of(py::or_ref(at(s, "home"), at(s, "cwd")))?;
            if !f.is_empty() && !folders.contains(&f) {
                folders.push(f);
            }
        }
        {
            // (each looked at now and then, not every pass)
            let unplaced = lock(&self.unplaced);
            folders.retain(|f| now - unplaced.get(f).copied().unwrap_or(0.0) > 600.0);
        }
        if folders.is_empty() {
            return Ok(());
        }
        let projects = self.sessions.projects();
        let mut spaces = self.book.spaces()?;
        let mut places: Vec<String> = spaces
            .iter()
            .flat_map(|sp| crate::kept::rows_at(sp, "places"))
            .map(|pl| py::text(at(pl, "path")))
            .collect();
        for f in &folders {
            lock(&self.unplaced).insert(f.clone(), now);
            if sturnus_store::nearest(&spaces, f).is_some() {
                continue;
            }
            let found = projects.r#where(f);
            let Some(w) = at(&found, "workspace")
                .as_str()
                .filter(|w| !w.is_empty())
                .map(String::from)
            else {
                continue;
            };
            if !(self.lasting)(&w)
                || !(py::basename(&w) == WS_FOLDER || projects.holds_projects(&w))
            {
                continue;
            }
            let sid = sturnus_mail::key_of("w", &w);
            let near = places.iter().any(|x| {
                *x == w
                    || x.starts_with(&format!("{w}/"))
                    || w.starts_with(&format!("{}/", x.trim_end_matches('/')))
            });
            if near
                || self
                    .book
                    .meta(&format!("space-off:{sid}"), None)?
                    .is_some_and(|v| !v.is_empty())
            {
                continue;
            }
            match self
                .book
                .space_add(&ws_name(&w), &[&w], Some(&sid), "", None)
            {
                Ok(_) => {
                    spaces = self.book.spaces()?;
                    places.push(w.clone());
                    let (name, shown) = (ws_name(&w), tilde(&w));
                    self.sessions.note(
                        tx(
                            &format!(
                                "新工作区「{name}」（{shown}）：有会话在这个目录里开工了。名字和目录在它的设置里改；删掉它，就不会再自动建。"
                            ),
                            &format!(
                                "New workspace \"{name}\" ({shown}): a session has begun work in that folder. Its name and folders are in its settings; delete it and it is not made again."
                            ),
                        ),
                        true,
                    );
                }
                Err(e) if e.downcast_ref::<No>().is_some() => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Folders the person took out of the workspaces: no workspace is made for one by itself again.
    pub fn space_off(&self, paths: &[String]) -> anyhow::Result<()> {
        for p in paths {
            self.book.meta(
                &format!("space-off:{}", sturnus_mail::key_of("w", p)),
                Some(&time_text()),
            )?;
        }
        Ok(())
    }

    /// What was read of a process's environment once, by (its number, when it started).
    fn env_once(
        &self,
        table: &Mutex<HashMap<ProcKey, String>>,
        key: ProcKey,
        name: &str,
    ) -> String {
        if let Some(v) = lock(table).get(&key) {
            return v.clone();
        }
        let v = self.terms.env_of(key.0, name).unwrap_or_default();
        lock(table).insert(key, v.clone());
        v
    }

    /// Each row is told the session it is ('kept'); a run another session started is its starter's. A process is one
    /// session's while it shows one conversation at a time: Claude Code's and Cursor's own, a Codex window (the Codex
    /// daemon its hooks run in is every thread's, so it names none; a window those hooks have not named is known by
    /// its own process, so one this page started is its session's whatever the hooks say).
    pub fn bind(&self, sessions: &mut [Obj], born: &Born, now: f64) -> anyhow::Result<()> {
        for s in sessions.iter_mut() {
            if !bindable(s) {
                continue;
            }
            let kind = text_at(s, "kind").to_string();
            let pid = if has(s, "window_pid") {
                at(s, "window_pid").clone()
            } else if kind != "codex" || has(s, "unknown") {
                at(s, "pid").clone()
            } else {
                Value::Null
            };
            // (the process's number, when it is one)
            let n = pid.as_i64().filter(|_| py::truthy(&pid));
            let pid_at = match n {
                Some(p) => {
                    let b = born.get(&p).copied().unwrap_or(0.0);
                    if b != 0.0 {
                        b
                    } else {
                        self.terms.a.proc(p).map_or(0.0, |x| x.2)
                    }
                }
                None => 0.0,
            };
            s.insert("proc".into(), pid);
            s.insert(
                "pid_at".into(),
                if pid_at != 0.0 {
                    json!(pid_at)
                } else {
                    json!(0)
                },
            );
            let key = n.map(|p| (p, pid_at.to_bits()));
            // (the account it runs on: Claude Code's sign-in is in the folder its process names, the usual one when it
            // names none)
            if kind == "claude" || kind == "codex" {
                let mut acct = kind.clone();
                if kind == "claude" && py::truthy(at(s, "proc")) {
                    // (what is no process's number names no environment: the usual folder)
                    let conf = match key {
                        Some(key) => self.env_once(&self.confs, key, "CLAUDE_CONFIG_DIR"),
                        None => String::new(),
                    };
                    if conf != self.claude_conf {
                        acct = format!(
                            "claude:{}",
                            if conf.is_empty() {
                                "home".to_string()
                            } else {
                                Sha1::digest(conf.as_bytes())
                                    .iter()
                                    .take(4)
                                    .map(|b| format!("{b:02x}"))
                                    .collect()
                            }
                        );
                        self.accounts.acct_confs_put(&acct, &conf);
                    }
                }
                s.insert("acct".into(), acct.into());
            }
            let (want, mark) = match key {
                Some(key) => {
                    let had = lock(&self.wants).get(&key).cloned();
                    match had {
                        Some(w) => w,
                        None => {
                            // (the marks of the process the deck started. A run that agent starts in its turn
                            // inherits them with its environment and is not what was started: it names none)
                            let w = if self.terms.under_agent(key.0) {
                                Default::default()
                            } else {
                                (
                                    self.terms
                                        .env_of(key.0, "STURNUS_SESSION")
                                        .unwrap_or_default(),
                                    self.terms.env_of(key.0, "STURNUS_NEW").unwrap_or_default(),
                                )
                            };
                            lock(&self.wants).insert(key, w.clone());
                            w
                        }
                    }
                }
                None => Default::default(),
            };
            let or_none = |x: String| if x.is_empty() { Value::Null } else { x.into() };
            s.insert("want".into(), or_none(want));
            s.insert("mark".into(), or_none(mark));
        }
        {
            let mut wants = lock(&self.wants);
            if wants.len() > 3000 {
                wants.clear();
            }
        }
        {
            let mut confs = lock(&self.confs);
            if confs.len() > 3000 {
                confs.clear();
            }
        }
        let (boot, terms) = ((self.boot)(), self.terms.clone());
        let there =
            move |t: &Row| terms.there(sturnus_terms::loc_of(&Value::Object(t.clone())).as_ref());
        // (the record reads the rows as they are: taken out of their places for it, and put back whatever it says)
        let live: Vec<Value> = sessions
            .iter_mut()
            .map(|s| Value::Object(std::mem::take(s)))
            .collect();
        let got = self.book.bind(&live, Some(now), boot, Some(&there));
        for (s, row) in sessions.iter_mut().zip(live) {
            if let Value::Object(o) = row {
                *s = o;
            }
        }
        let got = got?;
        let mut by_id: HashMap<String, usize> = HashMap::new();
        for (i, s) in sessions.iter().enumerate() {
            if let Some(id) = at(s, "id").as_str() {
                by_id.insert(id.to_string(), i);
            }
        }
        for s in sessions.iter_mut() {
            let kept = match at(s, "id").as_str().and_then(|id| got.get(id)) {
                Some(kid) => Value::String(kid.clone()),
                None if has(s, "starting") => at(s, "kept").clone(),
                None => Value::Null,
            };
            s.insert("kept".into(), kept.clone());
            // (until a summary says what it works on: what its session is called)
            if py::truthy(&kept) && !has(s, "title") {
                let k = kept.as_str().and_then(|kid| self.kept.kept_of(kid));
                let title = k.map_or(json!(""), |k| py::or(at(&k, "title"), ""));
                s.insert("title".into(), title);
            }
        }
        for i in 0..sessions.len() {
            if has(&sessions[i], "kept") {
                continue;
            }
            let parent = at(&sessions[i], "parent_id")
                .as_str()
                .and_then(|p| by_id.get(p))
                .copied();
            if let Some(j) = parent {
                let kept = at(&sessions[j], "kept").clone();
                sessions[i].insert("kept".into(), kept);
            }
        }
        Ok(())
    }

    /// The person's word on a workspace: a new one, its name, its folders (one added, taken out, made the default for
    /// new sessions), its group for new terminals, archived, deleted.
    pub fn space_act(&self, b: &Obj) -> anyhow::Result<Done> {
        let what = at(b, "do");
        let mut sid = word(b, "id");
        let mut did = || -> anyhow::Result<Option<Done>> {
            match what.as_str().unwrap_or("") {
                "add" => {
                    let given = py::iterate(&py::or(at(b, "paths"), json!([])))?;
                    let paths: Vec<String> = given
                        .iter()
                        .filter(|p| !py::strip(&py::py_str(&py::or(p, ""))).is_empty())
                        .map(folder)
                        .collect();
                    if let Some(gone) = paths.iter().find(|p| !py::isdir(p)) {
                        let gone = tilde(gone);
                        return Ok(Some((
                            false,
                            Reply::Msg(
                                tx(
                                    &format!("没有这个目录：{gone}"),
                                    &format!("No such folder: {gone}"),
                                )
                                .into(),
                            ),
                        )));
                    }
                    sid = self
                        .book
                        .space_add(&word(b, "name"), &paths, None, "", None)?;
                }
                "rename" => self
                    .book
                    .space_set(&sid, Some(&word(b, "name")), None, None)?,
                "group" => {
                    let g = py::strip(&word(b, "group")).to_string();
                    let bare = g.strip_prefix("tmux:").unwrap_or(&g);
                    if !g.is_empty() && !sturnus_terms::NAME.is_match(bare) {
                        return Ok(Some((
                            false,
                            Reply::Msg(
                                tx(
                                    "组名只能用字母、数字和 _ . -",
                                    "A group name can use only letters, digits and _ . -",
                                )
                                .into(),
                            ),
                        )));
                    }
                    self.book.space_set(&sid, None, Some(&g), None)?;
                }
                "place_add" => {
                    let p = given(at(b, "path")).unwrap_or_default();
                    if p.is_empty() || !py::isdir(&p) {
                        let gone = tilde(&p);
                        return Ok(Some((
                            false,
                            Reply::Msg(
                                tx(
                                    &format!("没有这个目录：{gone}"),
                                    &format!("No such folder: {gone}"),
                                )
                                .into(),
                            ),
                        )));
                    }
                    self.book.place_add(&sid, &p)?;
                }
                "place_drop" | "place_main" => {
                    // (no path given: no folder of this workspace, in the record's words for one it does not have)
                    let Some(p) = given(at(b, "path")) else {
                        return Ok(Some((
                            false,
                            Reply::Msg(self.kept.kept_words(&["place".into()])),
                        )));
                    };
                    if what == "place_drop" {
                        self.book.place_drop(&sid, &p)?;
                        self.space_off(std::slice::from_ref(&p))?;
                    } else {
                        self.book.place_main(&sid, &p)?;
                    }
                }
                "archive" => {
                    let on = b.get("on").is_none_or(py::truthy);
                    self.book.space_set(&sid, None, None, Some(on))?;
                }
                "delete" => {
                    let gone: Vec<String> = self
                        .book
                        .spaces()?
                        .iter()
                        .filter(|sp| at(sp, "id").as_str() == Some(sid.as_str()))
                        .flat_map(|sp| crate::kept::rows_at(sp, "places"))
                        .map(|pl| py::text(at(pl, "path")))
                        .collect();
                    self.book.space_drop(&sid)?;
                    self.space_off(&gone)?;
                }
                _ => {
                    let what = py::py_str(what);
                    return Ok(Some((
                        false,
                        Reply::Msg(
                            tx(
                                &format!("不认识的操作 {what}"),
                                &format!("Unknown action {what}"),
                            )
                            .into(),
                        ),
                    )));
                }
            }
            Ok(None)
        };
        match did() {
            Ok(Some(done)) => return Ok(done),
            Ok(None) => {}
            Err(e) => match e.downcast_ref::<No>() {
                Some(no) => return msg(false, self.kept.kept_words(&no.args)),
                None => return Err(e),
            },
        }
        self.kept.kept_refresh()?;
        let mut out = Obj::new();
        out.insert("id".into(), sid.into());
        Ok((true, Reply::Data(out)))
    }
}

impl api::Spaces for Spaces {
    fn first_spaces(&self) -> anyhow::Result<()> {
        Spaces::first_spaces(self)
    }

    fn new_spaces(&self, sessions: &[Obj], now: f64) -> anyhow::Result<()> {
        Spaces::new_spaces(self, sessions, now)
    }

    fn bind(&self, sessions: &mut [Obj], born: &Born, now: f64) -> anyhow::Result<()> {
        Spaces::bind(self, sessions, born, now)
    }
}

/// What the part is made with, beside what the kernel gives it.
pub struct Parts {
    pub terms: Arc<Terms>,
    pub boot: Boot,
    pub lasting: Lasting,
    pub claude_conf: String,
}

impl Parts {
    /// On this machine: the terminals the sessions' part has too, this machine's start, the folders as they are, and
    /// Claude Code's sign-in where `CLAUDE_CONFIG_DIR` says now.
    pub fn real(terms: Arc<Terms>) -> Parts {
        Parts {
            terms,
            boot: Arc::new(crate::util::boot_time),
            lasting: Arc::new(crate::projects::lasting),
            claude_conf: std::env::var("CLAUDE_CONFIG_DIR").unwrap_or_default(),
        }
    }
}

/// The workspaces, provided as `spaces` (`Arc<dyn api::Spaces>`), with the action `space`.
pub fn plugin(parts: Parts) -> Rc<dyn Plugin> {
    plugin_fn(
        api::SPACES,
        Inject::new(api::needs(api::SPACES).iter().copied()),
        move |ctx, _| {
            let book = ctx.get::<Book>(api::STORE)?;
            let web = ctx.get::<Web>(api::WEB)?;
            let sessions = ctx.get::<Arc<dyn api::Sessions>>(api::SESSIONS)?;
            let accounts = ctx.get::<Arc<dyn api::Accounts>>(api::ACCOUNTS)?;
            let kept = ctx.get::<Arc<dyn api::Kept>>(api::KEPT)?;
            let spaces = Arc::new(Spaces::new(With {
                book,
                sessions: (*sessions).clone(),
                accounts: (*accounts).clone(),
                kept: (*kept).clone(),
                terms: parts.terms.clone(),
                boot: parts.boot.clone(),
                lasting: parts.lasting.clone(),
                claude_conf: parts.claude_conf.clone(),
            }));
            ctx.provide(
                api::SPACES,
                Arc::new(spaces.clone() as Arc<dyn api::Spaces>),
            )?;
            // (the person's word on a workspace and its folders)
            let sp = spaces.clone();
            let act =
                move |a: &Asked| sp.space_act(&a.body.as_object().cloned().unwrap_or_default());
            part::action(ctx, &web, "space", Arc::new(act))?;
            Ok(())
        },
    )
}
