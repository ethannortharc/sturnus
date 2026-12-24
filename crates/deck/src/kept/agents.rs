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
use crate::prefs::{self, KINDS, Pref};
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
        // (every project, one put away from the desk too: its line in the list leads here as any other's does. A
        // session's own matter is none. One made one with another is that one: `into`)
        let rows = self
            .matters
            .get()
            .and_then(|m| {
                let rec = m.record();
                Some((rec._titles_now().ok()?, rec.rows().ok()?))
            })
            .unwrap_or_default();
        let (mut projects, mut into) = (vec![], Obj::new());
        let mut paths: HashMap<String, Vec<String>> = HashMap::new();
        for m in &rows.0 {
            let id = py::text(py::get(m, "id"));
            if py::get(m, "kind") == "talk" {
                continue;
            }
            let repo = py::get(m, "kind") == "repo";
            let (key, title) = (py::text(py::get(m, "key")), py::text(py::get(m, "title")));
            let to = match self.matters.get() {
                Some(rec) if py::truthy(py::get(m, "into_")) => rec.record().real(&rows.1, &id),
                _ => id.clone(),
            };
            if repo && !key.is_empty() {
                paths.entry(to.clone()).or_default().push(key.clone());
            }
            if to != id {
                into.insert(id, to.into());
                continue;
            }
            let title = if title.is_empty() {
                py::basename(&key).to_string()
            } else {
                title
            };
            let path = if repo { key } else { String::new() };
            projects.push(
                json!({"id": id, "title": title, "path": path, "show": crate::util::tilde(&path)}),
            );
        }
        // (its folders, with those of the projects made one with it: a session started in any of them is given its choice)
        for p in &mut projects {
            p["paths"] = json!(
                paths
                    .remove(p["id"].as_str().unwrap_or(""))
                    .unwrap_or_default()
            );
        }
        // (what was set for one made one with another counts for that one)
        let set = py::get(py::get(&cfg, "prefs"), "projects");
        let set: Vec<Vec<String>> = projects
            .iter()
            .filter_map(|p| p["id"].as_str())
            .map(|id| {
                let merged = rows
                    .1
                    .keys()
                    .filter(|x| into.get(*x).is_some_and(|t| t == id));
                std::iter::once(id)
                    .chain(merged.map(String::as_str))
                    .filter(|x| *x == id || py::truthy(py::get(set, x)))
                    .map(String::from)
                    .collect()
            })
            .collect();
        json!({
            "ok": true,
            "agents": agents,
            "prefs": prefs::shown(&cfg, &set),
            "projects": projects,
            "into": into,
            "words_most": prefs::WORDS_MOST,
            "old": old,
            "cannot": self.cannot_all(),
            "starts": self.starts(&cfg),
        })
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

    /// The action `agents`: `do: set` (`kind`, `model`, `effort`, `project`: '' everywhere), `words` (`text`,
    /// `project`), `update` (`kind`, `anyway`), `starts` (`on`: whether sessions start sessions by themselves).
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
        let ids = project.map_or(vec![], |id| self.project_ids(id, ""));
        let kind = text_at(b, "kind");
        match text_at(b, "do") {
            "set" if KINDS.contains(&kind) => {
                for w in ["model", "effort"] {
                    if !prefs::word_ok(w, py::strip(text_at(b, w))) {
                        return say(
                            false,
                            tx(
                                "这不像一个模型或强度的名字",
                                "That is no name of a model or an effort",
                            )
                            .into(),
                        );
                    }
                }
                let p = Pref::of_json(&Value::Object(b.clone()));
                prefs::set(&self.cfg, &ids, kind, &p)?;
                if project.is_some() {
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
                // (a session's start knows its project by its folders: words for one without would never be told)
                let folders = self.folders_of(ids.first().map(String::as_str));
                if project.is_some() && folders.is_empty() && !text.is_empty() {
                    return say(
                        false,
                        tx(
                            "这个项目没有自己的文件夹，它的会话读不到这些话：写在全局里",
                            "This project has no folder of its own, so its sessions would not read them: write them for everywhere",
                        )
                        .into(),
                    );
                }
                prefs::set_words(&self.cfg, &ids, &text, &folders)?;
                Ok((true, Reply::Data(Obj::new())))
            }
            "starts" => {
                let Some(on) = at(b, "on").as_bool() else {
                    return say(false, tx("要说开还是关", "Say on or off").into());
                };
                self.cfg.set(obj(json!({"sessions_start": on})))?;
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

    /// `/api/agents?kind=KIND&cwd=CWD&matter=ID`: what a new session of KIND at the folder CWD (as the person wrote it),
    /// opened for the project MATTER where one is given, will run on when the form says nothing:
    /// `{model, effort, by: {model, effort}, project}`. By the very words it would be started with (`new_words`), and
    /// where they say nothing the agent's own settings. `by`: `set` (a preference), `launch` (the start command in the
    /// settings), `own` (the agent's), '' (its own default). `project`: the one whose preference it is, '' for none.
    /// (Asked for as it is read, and no action: the form asks it by itself, and what is used is counted by actions.)
    pub fn given_new(&self, kind: &str, cwd: &str, matter: &str) -> Value {
        let (cwd, cfg) = (new_folder(cwd), self.cfg.all());
        let ids = self.project_ids(matter, &cwd);
        let pref = prefs::holds(&cfg, ids.iter().map(String::as_str), kind);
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
        let set = ids
            .iter()
            .any(|id| !prefs::said(&cfg, Some(id), kind).is_empty());
        let project = ids.first().filter(|_| set).cloned().unwrap_or_default();
        json!({"ok": true, "model": model, "effort": effort, "by": {"model": by_model, "effort": by_effort}, "project": project})
    }

    /// The folders of a project: its own, and those of the projects merged into it.
    fn folders_of(&self, project: Option<&str>) -> Vec<String> {
        let (Some(id), Some(m)) = (project, self.matters.get()) else {
            return vec![];
        };
        let rec = m.record();
        let rows = rec.rows().unwrap_or_default();
        rows.iter()
            .filter(|(x, m)| rec.real(&rows, x) == id && py::get(m, "kind") == "repo")
            .map(|(_, m)| py::text(py::get(m, "key")))
            .filter(|k| !k.is_empty())
            .collect()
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
