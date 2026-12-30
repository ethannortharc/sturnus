//! What the page of the agents sets and shows beside their accounts (brief 61): the model and the effort each kind of
//! agent is given for new work, everywhere and in one project; a few words for all of them; and the agents' own
//! programs, their versions, and bringing one up to date.

use std::collections::HashMap;

use serde_json::{Value, json};
use sturnus_base::run::{Env, Run};
use sturnus_base::{now, paths, py, tx};

use super::Keep;
use super::launch::{new_folder, new_words, own_pid};
use super::view::obj;
use crate::api::{Done, Obj};
use crate::catalog::{self, codex_file, own_files};
use crate::prefs::standing::{Review, Subs};
use crate::prefs::{self, KINDS, Near, Pref, Scope};
use crate::sessions::{at, has, over, text_at};
use crate::web::Reply;

/// Seconds an update may take.
const UPDATE_IN: f64 = 600.0;
/// Characters of what an update printed that are kept, from its end.
const PRINTED: usize = 4_000;

/// An agent's program being updated, or updated last.
#[derive(Clone, Default)]
pub(crate) struct Update {
    pub at: f64,
    pub running: bool,
    pub ok: bool,
    pub from: String,
    pub to: String,
    pub out: String,
}

/// The projects as the pages list them: `{id, title, path, show, paths}`, and the ids each goes by, its own first; and
/// which of the others is which of them.
#[derive(Default)]
pub(super) struct ProjectsAll {
    pub projects: Vec<Value>,
    pub ids: Vec<Vec<String>>,
    pub into: Obj,
}

/// EXE told to bring itself up to date: whether it did, and what it printed (its end). It writes into a file: what it
/// starts and leaves running (Codex's shared program) holds a pipe open, whose end would never come.
pub fn update(exe: &str) -> (bool, String) {
    use std::os::unix::fs::OpenOptionsExt;
    let name = format!("sturnus-update-{}-{:.6}", std::process::id(), now());
    let into = std::env::temp_dir().join(name);
    let mut new = std::fs::OpenOptions::new();
    if let Err(e) = new.write(true).create_new(true).mode(0o600).open(&into) {
        return (false, e.to_string());
    }
    let mut env: Env = std::env::vars().collect();
    env.insert("AMAIL_SKIP".into(), "1".into());
    // (a service has no terminal: nothing is asked, and no colours are drawn)
    env.insert("NO_COLOR".into(), "1".into());
    env.insert("TERM".into(), "dumb".into());
    let done = Run::new([
        "/bin/sh",
        "-c",
        "exec \"$1\" update >\"$2\" 2>&1",
        "sh",
        exe,
        &into.to_string_lossy(),
    ])
    .timeout(UPDATE_IN)
    .no_stdin()
    .env(env)
    .try_go();
    let text = String::from_utf8_lossy(&std::fs::read(&into).unwrap_or_default()).into_owned();
    let _ = std::fs::remove_file(&into);
    let said = sturnus_terms::echo::lines(&text).join("\n");
    let said = py::strip(&said);
    let from = sturnus_base::py_len(said).saturating_sub(PRINTED);
    let said: String = said.chars().skip(from).collect();
    match done {
        Ok(r) => (r.returncode == 0, said),
        Err(e) => (false, format!("{said}\n{}", e.text()).trim().to_string()),
    }
}

/// When the program at EXE was put where it is, in seconds: the newest of its own times and of the links that lead to
/// it. (An installer switches a link to what it fetched before, or keeps the times a package gives its files.)
fn put_at(exe: &str) -> Option<f64> {
    use std::os::unix::fs::MetadataExt;
    let file = std::fs::metadata(exe).ok()?;
    let link = std::fs::symlink_metadata(exe).ok()?;
    Some(
        [file.mtime(), file.ctime(), link.mtime()]
            .into_iter()
            .max()? as f64,
    )
}

/// Whether an agent runs an older program than the one installed: by the versions of the two where both are known, else
/// by whether it began (BORN) before the program was put there (PUT).
fn older(own: &str, installed: &str, born: Option<f64>, put: Option<f64>) -> bool {
    if !own.is_empty() && !installed.is_empty() {
        return own != installed;
    }
    matches!((born, put), (Some(b), Some(p)) if b < p)
}

impl Keep {
    /// `/api/agents`: all the page of the agents needs that the state does not say.
    pub fn agents_page(&self) -> Value {
        let cfg = self.cfg.all();
        let (claude, codex) = own_files();
        let newest = codex_file("version.json")
            .map_or(String::new(), |v| py::text(py::get(&v, "latest_version")));
        let updates = self
            .updates
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        // (which sessions run an older program than the one installed now: by the version Claude Code's own list of
        // what runs says; else one whose agent began before the program was put there)
        let view = self.accounts.agents_view();
        let runs = sturnus_mail::claude_sessions();
        let put: Vec<(&str, f64)> = ["claude", "codex"]
            .into_iter()
            .filter_map(|k| Some((k, put_at(&self.accounts.program(k)?)?)))
            .collect();
        let version = |o: Option<&Obj>| o.map_or(String::new(), |o| text_at(o, "version").into());
        let is_old = |s: &Obj| {
            let (kind, pid) = (text_at(s, "kind"), own_pid(s));
            let own = runs
                .iter()
                .find(|c| kind == "claude" && pid.is_some() && py::int_of(at(c, "pid")) == pid);
            older(
                &version(own),
                &version(view.iter().find(|a| text_at(a, "kind") == kind)),
                pid.and_then(|p| self.terms.a.proc(p)).map(|p| p.2),
                put.iter().find(|(k, _)| *k == kind).map(|(_, t)| *t),
            )
        };
        let old: Vec<String> = self
            .sessions
            .everyone()
            .iter()
            .filter(|s| !over(s) && has(s, "kept") && is_old(s))
            .map(|s| text_at(s, "kept").to_string())
            .collect();
        let agents: Vec<Value> = view
            .into_iter()
            .filter(|a| KINDS.contains(&text_at(a, "kind")))
            .map(|mut a| {
                let kind = text_at(&a, "kind").to_string();
                let (own, models) = match kind.as_str() {
                    "claude" => (prefs::claude_own(&claude), catalog::claude()),
                    "codex" => (prefs::codex_own(&codex), catalog::codex()),
                    _ => (Pref::default(), vec![]),
                };
                a.insert("own".into(), own.to_json());
                a.insert("models".into(), models.into());
                if kind == "codex" {
                    a.insert("newest".into(), newest.clone().into());
                }
                if let Some(u) = updates.get(&kind) {
                    a.insert(
                        "update".into(),
                        json!({"at": u.at, "running": u.running, "ok": u.ok, "from": u.from, "to": u.to, "out": u.out}),
                    );
                }
                Value::Object(a)
            })
            .collect();
        let all = self.projects_all();
        let spaces = self.book.spaces().unwrap_or_default();
        let spaces: Vec<String> = spaces.iter().map(|s| text_at(s, "id").into()).collect();
        json!({
            "ok": true,
            "agents": agents,
            "prefs": prefs::shown(&cfg, &all.ids, &spaces),
            "projects": all.projects,
            "into": all.into,
            "words_most": prefs::WORDS_MOST,
            "old": old,
            "cannot": self.cannot_all(),
            "starts": self.starts(&cfg),
            "trust": crate::config::trust_folders(&cfg),
        })
    }

    /// Every project, one put away from the desk too: its line in the list leads to these pages as any other's does. A
    /// session's own matter is none. One made one with another is that one.
    pub(super) fn projects_all(&self) -> ProjectsAll {
        let mut out = ProjectsAll::default();
        let Some(rec) = self.matters.get().map(|m| m.record()) else {
            return out;
        };
        let (Ok(all), Ok(now)) = (rec._titles_now(), prefs::Projects::of(&rec)) else {
            return out;
        };
        let joined = now.joined();
        let into: HashMap<&String, &String> = (joined.iter())
            .flat_map(|(first, ids)| ids[1..].iter().map(move |id| (id, first)))
            .collect();
        for m in &all {
            let id = py::text(py::get(m, "id"));
            if py::get(m, "kind") == "talk" {
                continue;
            }
            if let Some(first) = into.get(&id) {
                out.into.insert(id, json!(first));
                continue;
            }
            let (key, title) = (py::text(py::get(m, "key")), py::text(py::get(m, "title")));
            let title = if title.is_empty() {
                py::basename(&key).to_string()
            } else {
                title
            };
            let path = Some(key).filter(|_| py::get(m, "kind") == "repo");
            let path = path.unwrap_or_default();
            // (its folders, with those of the projects made one with it: a session started in any of them is given its
            // choice; and what was set for one of those counts for it)
            let ids = joined.get(&id).cloned().unwrap_or_else(|| vec![id.clone()]);
            out.projects.push(json!({
                "id": id, "title": title, "path": path, "show": crate::util::tilde(&path),
                "paths": now.folders(&ids),
            }));
            out.ids.push(ids);
        }
        out
    }

    /// What the page says of the sessions that sessions start by themselves (`matters::session_cli`): the person's switch
    /// (`on`; `held`: the overview's switch of packages holds them), those started in the last day (`day`, the newest first: `{kept, name, by, by_kept, how, at}`), and the most
    /// there may be (`one` session's a day, `all` in a day, at once on a `project`, `once` in all).
    fn starts(&self, cfg: &Value) -> Value {
        use crate::matters::session_cli as most;
        let since = now() - 86_400.0;
        let day: Vec<Value> = super::by_all(&self.book)
            .unwrap_or_default()
            .iter()
            .filter(|b| b.at >= since)
            .map(|b| {
                json!({"kept": b.kept, "name": b.name, "by": b.by, "by_kept": b.by_kept, "how": b.how(), "at": b.at})
            })
            .collect();
        json!({
            "on": crate::config::sessions_start(cfg),
            // (what the deck spends by itself, switched off whole on the overview, holds these too)
            "held": !crate::config::pack_on(cfg),
            "day": day,
            "one": most::SESSIONS_A_DAY,
            "all": most::SESSIONS_A_DAY_ALL,
            "project": most::ALIVE_ON_REPO,
            "once": most::ALIVE_ALL,
        })
    }

    /// The action `agents`: `do: set` (`kind`, `model`, `effort`), `words` (`text`), `review` and `subs` (`rule`: all of
    /// it, as the settings keep it: `prefs::standing`), each for a `project`, a `space` or everywhere; `update` (`kind`,
    /// `anyway`), `starts` (`on`: whether sessions start sessions by themselves), `trust` (`on`: whether a folder is
    /// noted as trusted where a session is opened: `kept::trust`).
    pub(crate) fn agents_act(&self, b: &Obj) -> anyhow::Result<Done> {
        let say = |ok, t: String| Ok((ok, Reply::Msg(t)));
        let project = Some(text_at(b, "project")).filter(|p| !p.is_empty());
        if let Some(id) = project
            && self
                .matters
                .get()
                .and_then(|m| m.record().rows().ok())
                .is_none_or(|rows| !rows.contains_key(id))
        {
            return say(false, tx("没有这个项目", "No such project").into());
        }
        let space = Some(text_at(b, "space")).filter(|s| !s.is_empty());
        if let Some(id) = space
            && !self.book.spaces()?.iter().any(|s| text_at(s, "id") == id)
        {
            return say(false, tx("没有这个工作区", "No such workspace").into());
        }
        let ids = project.map_or(vec![], |id| self.project_ids(id, ""));
        let scope = match (project, space) {
            (Some(_), _) => Scope::Project(&ids),
            (None, Some(id)) => Scope::Space(id),
            (None, None) => Scope::All,
        };
        // (a name no model and no effort has: said, and nothing is set)
        let odd = |v: &Value| {
            let of = |w: &str| py::text(py::get(v, w));
            ["model", "effort"]
                .iter()
                .any(|w| !prefs::word_ok(w, py::strip(&of(w))))
        };
        let is_none = || {
            say(
                false,
                tx(
                    "这不像一个模型或强度的名字",
                    "That is no name of a model or an effort",
                )
                .into(),
            )
        };
        let kind = text_at(b, "kind");
        match text_at(b, "do") {
            "set" if KINDS.contains(&kind) => {
                let b = Value::Object(b.clone());
                if odd(&b) {
                    return is_none();
                }
                let p = Pref::of_json(&b);
                prefs::set(&self.cfg, scope, kind, &p)?;
                if !matches!(scope, Scope::All) {
                    return Ok((true, Reply::Data(Obj::new())));
                }
                // (everywhere's also stands in the agent's own settings: a session opened by hand in a terminal takes
                // it from there. A trial's deck writes into no settings of the person's)
                let (claude, codex) = own_files();
                let wrote = match kind {
                    _ if paths::dry() => Ok(()),
                    "claude" if !p.model.is_empty() => prefs::claude_put(&claude, &p.model),
                    "codex" if !p.is_empty() => prefs::codex_put(&codex, &p),
                    _ => Ok(()),
                };
                match wrote {
                    Ok(()) => Ok((true, Reply::Data(Obj::new()))),
                    Err(e) => say(
                        true,
                        tx(
                            &format!("从这里开的会话会按它来；没能写进它自己的设置：{e}"),
                            &format!("Sessions opened from here follow it; its own settings could not be written: {e}"),
                        )
                        .into(),
                    ),
                }
            }
            what @ ("review" | "subs") => {
                let rule = at(b, "rule");
                if ["by", "other", "claude", "codex"]
                    .iter()
                    .any(|k| odd(py::get(rule, k)))
                {
                    return is_none();
                }
                let rule = match what {
                    "review" => Review::of_json(rule).to_json(),
                    _ => Subs::of_json(rule).to_json(),
                };
                let rec = self.matters.get().map(|m| m.record());
                prefs::set_rule(&self.cfg, rec.as_deref(), scope, what, rule)?;
                Ok((true, Reply::Data(Obj::new())))
            }
            "words" => {
                let text = match prefs::clean_words(&py::text(at(b, "text"))) {
                    Ok(t) => t,
                    Err(n) => {
                        let most = prefs::WORDS_MOST;
                        return say(
                            false,
                            tx(
                                &format!("太长了：{n} 字，最多 {most} 字"),
                                &format!("Too long: {n} characters, {most} at most"),
                            )
                            .into(),
                        );
                    }
                };
                let set = match (project, self.matters.get()) {
                    (Some(id), Some(m)) => prefs::set_words_of(&self.cfg, &m.record(), id, &text)?,
                    _ => prefs::set_words(&self.cfg, scope, &text).map(|()| true)?,
                };
                if !set {
                    return say(
                        false,
                        tx(
                            "这个项目没有自己的文件夹，它的会话读不到这些话：写在全局里",
                            "This project has no folder of its own, so its sessions would not read them: write them for everywhere",
                        )
                        .into(),
                    );
                }
                Ok((true, Reply::Data(Obj::new())))
            }
            what @ ("starts" | "trust") => {
                let Some(on) = at(b, "on").as_bool() else {
                    return say(false, tx("要说开还是关", "Say on or off").into());
                };
                let key = match what {
                    "starts" => "sessions_start",
                    _ => "trust_folders",
                };
                self.cfg.switch(obj(json!({key: on})), on)?;
                Ok((true, Reply::Data(Obj::new())))
            }
            "update" if matches!(kind, "claude" | "codex") => {
                self.agent_update(kind, has(b, "anyway"))
            }
            other => say(
                false,
                tx(
                    &format!("不认识的操作 {other}"),
                    &format!("Unknown action {other}"),
                )
                .into(),
            ),
        }
    }

    /// `/api/agents?kind=KIND&cwd=CWD&matter=ID&space=ID`: what a new session of KIND at the folder CWD (as the person
    /// wrote it), opened for the project MATTER and in the workspace SPACE where these are given, will run on when the
    /// form says nothing: `{model, effort, by: {model, effort}, of}`. By the very words it would be started with
    /// (`new_words`), and where they say nothing the agent's own settings. `by`: `set` (a preference), `launch` (the start
    /// command in the settings), `own` (the agent's), '' (its own default). `of`: whose preference it is, as the page of
    /// the rules names it (`p:ID`, `w:ID`, '' for everywhere's and for none). (Asked for as it is read, and no action: the
    /// form asks it by itself, and what is used is counted by actions.)
    pub fn given_new(&self, kind: &str, cwd: &str, matter: &str, space: &str) -> Value {
        let (cwd, cfg) = (new_folder(cwd), self.cfg.all());
        let ids = self.project_ids(matter, &cwd);
        let space = match space {
            "" => {
                let all = self.book.spaces().unwrap_or_default();
                sturnus_store::nearest(&all, &cwd).unwrap_or_default()
            }
            named => named.to_string(),
        };
        let pref = Near::by_ids(&cfg, &ids, &space).pref(kind);
        let words = prefs::read(&new_words(&cfg, kind, "", &pref), kind);
        let (claude, codex) = own_files();
        let own = match kind {
            "claude" => prefs::claude_own(&claude),
            "codex" => prefs::codex_own(&codex),
            _ => Pref::default(),
        };
        let one = |pref: &str, words: &str, own: &str| match (pref, words, own) {
            ("", "", "") => (String::new(), ""),
            ("", "", own) => (own.to_string(), "own"),
            ("", words, _) => (words.to_string(), "launch"),
            (_, words, _) => (words.to_string(), "set"),
        };
        let (model, by_model) = one(&pref.model, &words.model, &own.model);
        let (effort, by_effort) = one(&pref.effort, &words.effort, &own.effort);
        let says = |scope: Scope| prefs::own(&cfg, scope).contains_key(kind);
        let of = if says(Scope::Project(&ids)) {
            format!("p:{}", ids[0])
        } else if says(Scope::Space(&space)) {
            format!("w:{space}")
        } else {
            String::new()
        };
        json!({"ok": true, "model": model, "effort": effort, "by": {"model": by_model, "effort": by_effort}, "of": of})
    }

    fn agent_update(&self, kind: &str, anyway: bool) -> anyhow::Result<Done> {
        let say = |ok, t: String| Ok((ok, Reply::Msg(t)));
        if paths::dry() {
            return say(
                false,
                tx(
                    "（试用）这里不会真的更新",
                    "(trial) nothing is really updated here",
                )
                .into(),
            );
        }
        let Some(exe) = self.accounts.program(kind) else {
            return say(
                false,
                tx("这台机器上没有找到它", "It was not found on this machine").into(),
            );
        };
        // (Codex's windows share one program in the background, which its update starts anew too)
        let busy = self
            .sessions
            .everyone()
            .iter()
            .filter(|s| {
                text_at(s, "kind") == kind
                    && !over(s)
                    && (text_at(s, "state") == "working" || has(s, "jobs"))
            })
            .count();
        if kind == "codex" && busy > 0 && !anyway {
            return Ok((
                false,
                Reply::Data(obj(json!({
                    "ask": true,
                    "msg": tx(
                        &format!("有 {busy} 条 Codex 会话正在工作：更新会重启它们共用的后台程序，可能打断它们"),
                        &format!("{busy} Codex sessions are at work: the update restarts the background program they share, and may interrupt them"),
                    ),
                }))),
            ));
        }
        let from = self
            .accounts
            .agents_view()
            .iter()
            .find(|a| text_at(a, "kind") == kind)
            .map_or(String::new(), |a| text_at(a, "version").to_string());
        {
            let mut all = self.updates.lock().unwrap_or_else(|e| e.into_inner());
            if all.values().any(|u| u.running) {
                return say(
                    false,
                    tx("已经在更新了", "An update is under way already").into(),
                );
            }
            all.insert(
                kind.into(),
                Update {
                    at: now(),
                    running: true,
                    from: from.clone(),
                    ..Update::default()
                },
            );
        }
        let (kind, all, accounts) = (
            kind.to_string(),
            self.updates.clone(),
            self.accounts.clone(),
        );
        std::thread::spawn(move || {
            let (ok, out) = update(&exe);
            let to = accounts.installed_now(&kind);
            let done = Update {
                at: now(),
                running: false,
                ok,
                from,
                to,
                out,
            };
            all.lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(kind, done);
        });
        Ok((true, Reply::Data(Obj::new())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_is_on_an_older_program_by_its_version_else_by_when_it_began() {
        for (own, installed, born, put, want) in [
            ("2.1.336", "2.1.354", Some(9.0), Some(5.0), true),
            ("2.1.354", "2.1.354", Some(1.0), Some(5.0), false),
            ("", "0.173.0", Some(1.0), Some(5.0), true),
            ("", "0.173.0", Some(9.0), Some(5.0), false),
            ("", "", None, Some(5.0), false),
            ("", "", Some(1.0), None, false),
        ] {
            assert_eq!(
                older(own, installed, born, put),
                want,
                "{own} {installed} {born:?} {put:?}"
            );
        }
    }

    #[test]
    fn a_program_is_there_since_its_link_was_made_or_its_file_was_put() {
        let dir = std::env::temp_dir().join(format!("sturnus-put-at-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (exe, link) = (dir.join("exe"), dir.join("link"));
        std::fs::write(&exe, "x").unwrap();
        // (a package keeps the times its files were made with: the file is here since now all the same)
        let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        let file = std::fs::File::options().write(true).open(&exe).unwrap();
        file.set_modified(long_ago).unwrap();
        std::os::unix::fs::symlink(&exe, &link).unwrap();
        let from = now() - 60.0;
        assert!(put_at(&exe.to_string_lossy()).unwrap() > from);
        assert!(put_at(&link.to_string_lossy()).unwrap() > from);
        assert_eq!(put_at(&dir.join("none").to_string_lossy()), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
