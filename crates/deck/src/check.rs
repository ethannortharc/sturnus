//! `sturnus check` (9333): the deck made and looked at, not run. "The new version proves it can read this machine
//! before it becomes the current one" (`install`, 8970): every part is loaded quietly (`part::quietly`: no listener,
//! no loop), then this plugin looks at the machine twice, with something just started from the page between the
//! looks, and says what it saw in one line.
//!
//! Before it looks, it sees that the deck is whole (`whole`): every route and every action the Python's handler
//! answers (`api::GET`, `api::POST`, `api::ACTIONS`) is on the web's tables, put there by a part, and nothing is
//! there that the lists do not name. The Python's deck is one class and cannot be short of a branch; a deck of
//! parts can be short of a part, and a version that is does not become the current one.

use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Value, json};
use sturnus_base::now;
use sturnus_kernel::{Context, Inject, LocalBoxFuture, Plugin};

use crate::api::{self, Obj, Sessions};
use crate::config::Config;
use crate::web::Web;

/// What the deck is short of, or holds beyond the lists: nothing, for a deck that is whole. A route is held to its
/// method, its path, whether it is the path exactly, and its place in the chain (the Python's order of branches).
///
/// What a built-in plugin that is loaded answers is on no list of the deck's and is not held to one: it is held to
/// what the plugin said of itself (`Web::beside`), each route and action of which must be answered.
pub fn whole(web: &Web) -> Vec<String> {
    let (routes, actions) = web.answered();
    let besides = web.besides();
    let mut out = vec![];
    for b in &besides {
        for (method, path) in &b.routes {
            if !routes
                .iter()
                .any(|(m, p, exact, _)| m == method && p == path && *exact)
            {
                out.push(format!(
                    "nothing answers {method} {path} (the built-in plugin `{}`)",
                    b.id
                ));
            }
        }
        for name in &b.actions {
            if !actions.iter().any(|a| a == name) {
                out.push(format!(
                    "nothing answers the action {name} (the built-in plugin `{}`)",
                    b.id
                ));
            }
        }
    }
    let plugin_route = |method: &str, path: &str, exact: bool| {
        exact
            && besides
                .iter()
                .any(|b| b.routes.iter().any(|(m, p)| *m == method && *p == path))
    };
    let plugin_action = |name: &str| besides.iter().any(|b| b.actions.contains(&name));
    for (method, places) in [("GET", api::GET), ("POST", api::POST)] {
        for p in places {
            let there = routes.iter().any(|(m, path, exact, order)| {
                *m == method && path == p.path && *exact == p.exact && *order == p.order
            });
            if !there {
                out.push(format!(
                    "nothing answers {method} {} (the part `{}`)",
                    p.path, p.part
                ));
            }
        }
        for (m, path, exact, order) in &routes {
            let listed = places
                .iter()
                .any(|p| p.path == path && p.exact == *exact && p.order == *order);
            if *m == method && !listed && !plugin_route(method, path, *exact) {
                out.push(format!("{method} {path} is answered and is on no list"));
            }
        }
    }
    for (name, part, _) in api::ACTIONS {
        if !actions.iter().any(|a| a == name) {
            out.push(format!(
                "nothing answers the action {name} (the part `{part}`)"
            ));
        }
    }
    for a in &actions {
        if !api::ACTIONS.iter().any(|(name, _, _)| name == a) && !plugin_action(a) {
            out.push(format!("the action {a} is answered and is on no list"));
        }
    }
    out
}

/// `len(d.state[key])`: how many a list or a dict of the state holds; what is neither, or is not there, fails the
/// check as it does in the Python.
fn len(state: &Obj, key: &str) -> anyhow::Result<usize> {
    match state.get(key) {
        Some(Value::Array(a)) => Ok(a.len()),
        Some(Value::Object(o)) => Ok(o.len()),
        Some(Value::String(s)) => Ok(s.chars().count()),
        Some(other) => anyhow::bail!("the state's {key} is {other}: nothing to count"),
        None => anyhow::bail!("the state has no {key}"),
    }
}

/// What a check works on in place of what the deck keeps: a copy of the record, of the tasks, of the cache and of
/// the mailbox, in a folder of its own that goes when the check is over (`aside`).
pub struct Aside(std::path::PathBuf);

impl Drop for Aside {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The folder FROM copied to TO, its files and its folders (no link); BUT, where it lies in FROM, is left out.
fn copy_all(
    from: &std::path::Path,
    to: &std::path::Path,
    but: &std::path::Path,
) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)?.flatten() {
        let (f, t) = (e.path(), to.join(e.file_name()));
        if f == but {
            continue;
        }
        match e.file_type() {
            Ok(kind) if kind.is_dir() => copy_all(&f, &t, but)?,
            // (a deck that runs may take a file away meanwhile)
            Ok(kind) if kind.is_file() => {
                let _ = std::fs::copy(&f, &t);
            }
            _ => {}
        }
    }
    Ok(())
}

/// Whether this process may do WHAT (`libc::R_OK`, `W_OK`, `X_OK`) at P: asked of the system, nothing opened.
fn may(p: &std::path::Path, what: libc::c_int) -> bool {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(p.as_os_str().as_bytes())
        // SAFETY: a C string that lives through the call.
        .is_ok_and(|c| unsafe { libc::access(c.as_ptr(), what) } == 0)
}

/// That the deck can keep its record at P: the file, where there is one, is one it may read and write, and the
/// folder it lies in (the nearest folder above that is there, where the deck has still to make the rest) one it
/// may write in. Nothing is made and nothing opened: what is missing is the deck's to make, as the deck makes it.
fn keepable(p: &std::path::Path) -> anyhow::Result<()> {
    if p.is_file() {
        anyhow::ensure!(
            may(p, libc::R_OK | libc::W_OK),
            "{} cannot be read and written",
            p.display()
        );
    } else if p.exists() {
        anyhow::bail!("{} is no file", p.display());
    }
    let mut folder = p.parent();
    while let Some(d) = folder {
        if std::fs::symlink_metadata(d).is_ok() {
            break;
        }
        folder = d.parent();
    }
    match folder {
        Some(d) if d.is_dir() && may(d, libc::W_OK | libc::X_OK) => Ok(()),
        Some(d) => anyhow::bail!("{}: no folder a record can be kept in", d.display()),
        None => anyhow::bail!("{}: no folder to keep it in", p.display()),
    }
}

/// A check changes nothing it looks at: from here on this process keeps its record (`STURNUS_SESSIONS`), its tasks
/// (`STURNUS_TASKS`), its cache (`STURNUS_CACHE`) and its mailbox (`AMAIL_HOME`) in copies made now, and the copies
/// go with what is returned.
///
/// Why: a check reads the machine as the new version would, and a deck that reads writes: it binds sessions, moves
/// the record's tables on, does once what is done once and holds it for done, takes up what sessions left for it in
/// the mailbox (a task's change that a sandbox could not write), and tells amail how every session stands
/// (`deck.json`). A check that is run before a version becomes the current one is not that version yet (the install
/// may be given up, and the version in use goes on with all of it), and on macOS it sees less than the deck will
/// (`paths::shut`): what it would write could be wrong for good, and what it would take up would be lost.
///
/// The record must be one the deck can keep where it is (`keepable`: a place where none can be fails the check, as
/// a record that cannot be opened did when the check opened it). The tasks never held an install back (a deck
/// whose task store fails says so on its page and goes on): what can be copied of them is.
///
/// The copies lie in the folder an install names (`STURNUS_CHECK_DIR`, which the install takes away when the check
/// is over, however it ended), else in the temporary folder, where a check clears away what an earlier one that
/// was ended left an hour ago or more.
///
/// To be called before any thread is started: it sets the process's environment.
pub fn aside() -> anyhow::Result<Aside> {
    use std::os::unix::fs::DirBuilderExt;
    use sturnus_base::paths;
    let tmp = std::env::var_os("STURNUS_CHECK_DIR")
        .map(std::path::PathBuf::from)
        .filter(|d| d.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    for e in std::fs::read_dir(&tmp).into_iter().flatten().flatten() {
        let old = e
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|d| d.as_secs() > 3600);
        if old
            && e.file_name()
                .to_string_lossy()
                .starts_with("sturnus-check-")
        {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
    let dir = tmp.join(format!(
        "sturnus-check-{}-{}",
        std::process::id(),
        (now() * 1e6) as u64
    ));
    std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
    let aside = Aside(dir.clone());
    // (as it really lies: it is left out of what is copied, were the temporary folder to lie in the cache)
    let dir = dir.canonicalize()?;
    let (record, tasks, cache, mail) = (
        dir.join("sessions.db"),
        dir.join("tasks.db"),
        dir.join("cache"),
        dir.join("mail"),
    );
    let from = std::path::absolute(paths::sessions_db())?;
    keepable(&from)?;
    if from.is_file() {
        sturnus_store::snapshot(&from, &record)?;
    }
    let from = paths::tasks_db();
    if from.is_file() && sturnus_store::snapshot(&from, &tasks).is_err() {
        for end in ["", "-wal", "-journal"] {
            let _ = std::fs::remove_file(format!("{}{end}", tasks.display()));
        }
    }
    let (live, live_mail) = (paths::cache(), paths::mail_home());
    for (from, to) in [(&live, &cache), (&live_mail, &mail)] {
        if from.is_dir() {
            copy_all(&from.canonicalize()?, to, &dir)?;
        }
    }
    // (a place is also a name: the deck's own model runs are known by the cache they work in, its own windows by
    // the mailbox the programs in them name. The copies stand for the places copied)
    paths::cache_stands_for(&live.to_string_lossy());
    paths::mail_stands_for(&live_mail.to_string_lossy());
    // SAFETY: the caller starts no thread before this (`sturnus check` calls it first of all).
    unsafe {
        std::env::set_var("STURNUS_SESSIONS", &record);
        std::env::set_var("STURNUS_TASKS", &tasks);
        std::env::set_var("STURNUS_CACHE", &cache);
        std::env::set_var("AMAIL_HOME", &mail);
        std::env::remove_var("STURNUS_CHECK_DIR");
    }
    Ok(aside)
}

/// The check itself, on a deck that is loaded and not running: the line it says.
pub fn look(cfg: &Config, sessions: &dyn Sessions) -> anyhow::Result<String> {
    // (a check names no panes)
    cfg.hold(
        json!({"pane_titles": false})
            .as_object()
            .cloned()
            .unwrap_or_default(),
    );
    sessions.collect()?;
    let started =
        json!({"kind": "claude", "name": "check", "group": "check", "cwd": "/", "at": now()});
    sessions.launched_put(
        &"0".repeat(12),
        started.as_object().cloned().unwrap_or_default(),
    );
    sessions.collect()?;
    let state = sessions.state();
    Ok(format!(
        "ok: {} sessions, {} groups, {} messages",
        len(&state, "sessions")?,
        len(&state, "groups")?,
        len(&state, "talk")?
    ))
}

struct Check;

impl Plugin for Check {
    fn name(&self) -> &str {
        "check"
    }

    fn inject(&self) -> Inject {
        Inject::new([api::CONFIG, api::SESSIONS, api::WEB])
    }

    fn apply(&self, ctx: Context, _config: Value) -> LocalBoxFuture<anyhow::Result<()>> {
        Box::pin(async move {
            let cfg = ctx.get::<Config>(api::CONFIG)?;
            let sessions = (*ctx.get::<Arc<dyn Sessions>>(api::SESSIONS)?).clone();
            let short = whole(&*ctx.get::<Web>(api::WEB)?);
            if !short.is_empty() {
                anyhow::bail!("the deck is not whole: {}", short.join("; "));
            }
            // (a look reads the machine's processes and terminals: on a worker thread, as the deck's own loop has it)
            let said = tokio::task::spawn_blocking(move || look(&cfg, &*sessions)).await??;
            println!("{said}");
            Ok(())
        })
    }
}

/// The check as a plugin, loaded after the parts: it fails to start where the check fails, with why.
pub fn plugin() -> Rc<dyn Plugin> {
    Rc::new(Check)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::api::Done;

    /// A web side with every route and action of the lists on its tables, as a deck with all its parts has them.
    fn whole_web() -> (tempfile::TempDir, Web) {
        use crate::web::{Answer, Reply};
        let dir = tempfile::tempdir().unwrap();
        let access =
            Arc::new(crate::access::Access::open(&dir.path().join("access.json")).unwrap());
        let web = Web::new(
            access,
            Arc::new(crate::tailnet::NoTailnet),
            dir.path().join("web"),
        );
        for (method, places) in [("GET", api::GET), ("POST", api::POST)] {
            for p in places {
                let route: crate::web::Route = Arc::new(|_| Answer::empty(204));
                if p.exact {
                    web.route_exact(p.order, method, p.path, route);
                } else {
                    web.route(p.order, method, p.path, route);
                }
            }
        }
        for (name, _, _) in api::ACTIONS {
            web.action(name, Arc::new(|_| Ok((true, Reply::Msg(String::new())))));
        }
        (dir, web)
    }

    #[test]
    fn a_deck_with_every_route_and_action_of_the_lists_is_whole() {
        let (_dir, web) = whole_web();
        assert_eq!(whole(&web), Vec::<String>::new());
    }

    #[test]
    fn what_a_deck_is_short_of_or_holds_beyond_the_lists_is_named() {
        use crate::web::{Answer, Reply};
        let route = || -> crate::web::Route { Arc::new(|_| Answer::empty(204)) };
        // (short of one route and one action)
        let (_dir, web) = whole_web();
        let (routes, _) = web.answered();
        assert_eq!(routes.len(), api::GET.len() + api::POST.len());
        let state = web.route(20, "GET", "/api/state", route()); // (a second of the same: taken off below)
        web.remove(state);
        assert_eq!(whole(&web), Vec::<String>::new());
        let say = web.action("say", Arc::new(|_| Ok((true, Reply::Msg(String::new())))));
        web.remove(say);
        assert_eq!(
            whole(&web),
            ["nothing answers the action say (the part `sessions`)"]
        );
        // (a route in the place of another method's, at another place in the chain, or of a prefix where the path
        // itself is meant: none of them is the one the list names)
        let (_dir, web) = whole_web();
        web.route(20, "POST", "/api/state", route());
        web.route(25, "GET", "/api/state", route());
        web.route(60, "GET", "/api/phone/inbox", route());
        web.action(
            "made_up",
            Arc::new(|_| Ok((true, Reply::Msg(String::new())))),
        );
        assert_eq!(
            whole(&web),
            [
                "GET /api/state is answered and is on no list",
                "GET /api/phone/inbox is answered and is on no list",
                "POST /api/state is answered and is on no list",
                "the action made_up is answered and is on no list",
            ]
        );
        // (and an empty deck is short of all of them)
        let dir = tempfile::tempdir().unwrap();
        let access =
            Arc::new(crate::access::Access::open(&dir.path().join("access.json")).unwrap());
        let web = Web::new(
            access,
            Arc::new(crate::tailnet::NoTailnet),
            dir.path().join("web"),
        );
        assert_eq!(
            whole(&web).len(),
            api::GET.len() + api::POST.len() + api::ACTIONS.len()
        );
    }

    /// A sessions' part that counts its looks and shows a state of the test's own.
    struct Seen {
        looks: Mutex<Vec<usize>>,
        launched: Mutex<Vec<(String, Obj)>>,
        state: Obj,
    }

    impl Sessions for Seen {
        fn collect(&self) -> anyhow::Result<()> {
            let started = self.launched.lock().unwrap().len();
            self.looks.lock().unwrap().push(started);
            Ok(())
        }
        fn state(&self) -> Arc<Obj> {
            Arc::new(self.state.clone())
        }
        fn launched_put(&self, marker: &str, l: Obj) {
            self.launched.lock().unwrap().push((marker.into(), l));
        }
        fn find(&self, _: &str) -> Option<Obj> {
            None
        }
        fn note(&self, _: &str, _: bool) {}
        fn say(&self, _: &Obj) -> anyhow::Result<Done> {
            unreachable!()
        }
        fn everyone(&self) -> Arc<Vec<Obj>> {
            Arc::default()
        }
        fn all(&self) -> Arc<Vec<Obj>> {
            Arc::default()
        }
        fn everyone_update(&self, _: &str, _: Obj) {}
        fn state_put(&self, _: Obj) {}
        fn changed_notify(&self) {}
        fn changed_wait(&self, _: f64) {}
        fn launched_kept(&self, _: &str) -> bool {
            false
        }
        fn find_name(&self, _: &str) -> Option<Obj> {
            None
        }
        fn pending_put(&self, _: &str, _: &str) {}
        fn linking_put(&self, _: &str, _: Obj) {}
        fn projects(&self) -> Arc<dyn api::Projects> {
            unreachable!()
        }
        fn talk_all(&self) -> Vec<Obj> {
            vec![]
        }
    }

    fn seen(state: Value) -> Seen {
        Seen {
            looks: Mutex::default(),
            launched: Mutex::default(),
            state: state.as_object().cloned().unwrap(),
        }
    }

    #[test]
    fn a_check_looks_twice_names_no_panes_and_says_what_it_saw() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config.json");
        let cfg = Config::load_at(&file);
        assert_eq!(cfg.get("pane_titles"), json!(true));
        let s = seen(json!({"sessions": [{}, {}, {}], "groups": {"a": {}, "b": {}}, "talk": [1]}));
        assert_eq!(
            look(&cfg, &s).unwrap(),
            "ok: 3 sessions, 2 groups, 1 messages"
        );
        // (the first look before anything was started, the second with the one thing started from the page)
        assert_eq!(*s.looks.lock().unwrap(), vec![0, 1]);
        let launched = s.launched.lock().unwrap();
        assert_eq!(launched[0].0, "000000000000");
        assert_eq!(
            (
                &launched[0].1["kind"],
                &launched[0].1["name"],
                &launched[0].1["cwd"]
            ),
            (&json!("claude"), &json!("check"), &json!("/"))
        );
        // (held for this run, and not written down)
        assert_eq!(cfg.get("pane_titles"), json!(false));
        assert!(!file.exists());
        assert_eq!(Config::load_at(&file).get("pane_titles"), json!(true));
    }

    #[test]
    fn a_state_that_cannot_be_counted_fails_the_check() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = Config::load_at(&dir.path().join("config.json"));
        let s = seen(json!({"sessions": [], "groups": {}}));
        assert!(look(&cfg, &s).unwrap_err().to_string().contains("no talk"));
    }
}
