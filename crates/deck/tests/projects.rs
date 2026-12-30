//! The workspaces and projects (`crates/deck/src/projects.rs`): the Python's test that builds `S.Projects(` (the class
//! `OwnSessions` of `tests/test_app.py`), its part that is the projects' own, ported; tests of the rest; and the same
//! made-up folders and git repositories gone through by the Python and by this, every answer compared.
//!
//! Every test points HOME and the cache into a folder of its own; git is run with no settings of the person's.

mod p13;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use p13::{EnvGuard, python, root, same, serial, sh, standins, test_path};
use serde_json::{Value, json};
use sturnus_base::py::{self, Obj};
use sturnus_deck::config::Config;
use sturnus_deck::projects::*;

fn obj(v: Value) -> Obj {
    v.as_object().cloned().unwrap()
}

/// Projects with these settings (`S.Projects(cfg)`), the settings in a file of the test's own.
fn projects(dir: &Path, cfg: Value) -> Projects {
    let f = dir.join("config.json");
    std::fs::write(&f, serde_json::to_string(&cfg).unwrap()).unwrap();
    Projects::new(Arc::new(Config::load_at(&f)))
}

/// What a git command is run with: no settings of the person's, the same author and times every run.
const GIT_ENV: [(&str, &str); 6] = [
    ("GIT_CONFIG_NOSYSTEM", "1"),
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_AUTHOR_NAME", "Test Person"),
    ("GIT_AUTHOR_EMAIL", "test@example.invalid"),
    ("GIT_COMMITTER_NAME", "Test Person"),
    ("GIT_COMMITTER_EMAIL", "test@example.invalid"),
];

fn git(dir: &Path, args: &[&str], date: &str) {
    let mut argv = vec!["git"];
    argv.extend(args);
    let mut env = GIT_ENV.to_vec();
    env.extend([("GIT_AUTHOR_DATE", date), ("GIT_COMMITTER_DATE", date)]);
    sh(dir, &argv, &env);
}

/// A repository at DIR with one commit (a file in it), on branch main.
fn repo(dir: &Path, date: &str) {
    std::fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main"], date);
    std::fs::write(dir.join("README"), "made up\n").unwrap();
    git(dir, &["add", "README"], date);
    git(dir, &["commit", "-q", "-m", "First"], date);
}

struct Case {
    _dir: tempfile::TempDir,
    d: PathBuf,
    _env: EnvGuard,
}

/// A folder of the test's own; HOME and the cache in it, git with no settings of the person's, nor looking above the
/// folder for a repository (one under the build's folder is in this checkout).
fn case(in_tmp: bool) -> Case {
    let (dir, d) = if in_tmp {
        let dir = tempfile::Builder::new()
            .prefix("sturnus-projects-")
            .tempdir()
            .unwrap();
        let d = std::fs::canonicalize(dir.path()).unwrap();
        (dir, d)
    } else {
        root("projects")
    };
    std::fs::create_dir_all(d.join("home")).unwrap();
    std::fs::create_dir_all(d.join("cache")).unwrap(); // (the deck makes it as it starts)
    let bin = standins(&d);
    let mut env = EnvGuard::new();
    env.set("HOME", d.join("home"))
        .set("STURNUS_CACHE", d.join("cache"))
        .set("AMAIL_HOME", d.join("mailbox"))
        .set("PATH", test_path(&bin));
    for (k, v) in GIT_ENV {
        env.set(k, v);
    }
    env.set("GIT_CEILING_DIRECTORIES", d.parent().unwrap());
    Case {
        _dir: dir,
        d,
        _env: env,
    }
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

// ---------- the class OwnSessions of test_app.py: what is the projects' own ----------

/// `test_a_folder_of_projects_a_session_begins_work_in_becomes_a_workspace`: `new_spaces` (the part `spaces`, not
/// ported here) makes a workspace of the folder `Projects.where` says a session's folder is in, when that is lasting and
/// plainly a folder of projects (called "workspace", or holding two repositories). This is what `Projects` answers it.
#[test]
fn test_a_folder_of_projects_a_session_begins_work_in_becomes_a_workspace() {
    let _one = serial();
    let t = case(true);
    let d = &t.d;
    for sub in [
        "learning/workspace/athene",
        "plain/one",
        "many/a/.git",
        "many/b/.git",
        "old/workspace/x",
        "kids/workspace/y",
        "solo/workspace/z",
        "taken/workspace/t",
    ] {
        std::fs::create_dir_all(d.join(sub)).unwrap();
    }
    let p = projects(d, json!({}));
    let ws_of = |cwd: &str| p.r#where(&s(&d.join(cwd)))["workspace"].clone();
    let plainly = |w: &Value| {
        let w = w.as_str().unwrap_or("");
        !w.is_empty() && (py::basename(w) == WS_FOLDER || holds_projects(w))
    };
    // (by itself, nothing under a temporary folder is a workspace)
    assert!(!lasting(&s(&d.join("learning/workspace"))));
    // (a folder called "workspace" under its own folder's name, and one holding two repositories)
    for (cwd, ws) in [
        ("learning/workspace/athene", "learning/workspace"),
        ("learning/workspace", "learning/workspace"),
        ("many/a", "many"),
        ("old/workspace/x", "old/workspace"),
        ("kids/workspace/y", "kids/workspace"),
        ("solo/workspace/z", "solo/workspace"),
        ("taken/workspace/t", "taken/workspace"),
    ] {
        let w = ws_of(cwd);
        assert_eq!(w, json!(s(&d.join(ws))), "{cwd}");
        assert!(plainly(&w), "{cwd}");
    }
    // (not a plain folder: what it is in, if anything, is no folder of the test's)
    let w = ws_of("plain/one");
    assert!(!w.as_str().is_some_and(|w| w.starts_with(&s(d))), "{w}");
    // (the key the deck knows the folder by: its channel and tasks)
    let mut s_ = obj(
        json!({"id": "claude:a", "kind": "claude", "cwd": s(&d.join("learning/workspace/athene"))}),
    );
    p.attribute(&mut s_);
    assert_eq!(
        s_["workspace"],
        json!(sturnus_mail::key_of("w", &s(&d.join("learning/workspace"))))
    );
}

// ---------- beside it ----------

#[test]
fn a_session_is_placed_by_its_folder_its_opening_folder_and_the_person_s_word() {
    let _one = serial();
    let t = case(false);
    let home = t.d.join("home");
    let ws = home.join("src/garden/workspace");
    repo(&ws.join("app"), "2026-11-20T10:00:00Z");
    repo(&ws.join("lib"), "2026-11-20T10:00:00Z");
    std::fs::create_dir_all(ws.join("notes/sub")).unwrap();
    let p = projects(&t.d, json!({}));
    let app_key = sturnus_mail::key_of("p", &s(&ws.join("app/.git")));
    let session = |id: &str, more: Value| {
        let mut o = obj(json!({"id": id, "kind": "claude"}));
        o.extend(obj(more));
        o
    };
    // its folder now: a project's, with its branch
    let mut a = session("claude:a", json!({"cwd": s(&ws.join("app"))}));
    assert!(p.attribute(&mut a));
    assert_eq!(
        (&a["project"], &a["work"], &a["branch"], &a["attrib"]),
        (
            &json!(app_key),
            &json!(s(&ws.join("app"))),
            &json!("main"),
            &json!("cwd")
        )
    );
    assert_eq!(a["workspace"], json!(sturnus_mail::key_of("w", &s(&ws))));
    // it stays on the project it was opened in
    let mut b = session(
        "claude:b",
        json!({"cwd": s(&ws.join("lib")), "home": s(&ws.join("app"))}),
    );
    assert!(p.attribute(&mut b));
    assert_eq!(
        (&b["project"], &b["attrib"]),
        (&json!(app_key), &json!("home"))
    );
    // a plain folder in a workspace: its first level is the project
    let mut c = session("claude:c", json!({"cwd": s(&ws.join("notes/sub"))}));
    p.attribute(&mut c);
    assert_eq!(
        (&c["project"], &c["work"], &c["branch"]),
        (
            &json!(sturnus_mail::key_of("d", &s(&ws.join("notes")))),
            &json!(s(&ws.join("notes"))),
            &json!("")
        )
    );
    // the person's word: the workspace itself, kept in the cache
    p.set_manual(
        "claude:a",
        &format!("w:{}", sturnus_mail::key_of("w", &s(&ws))),
    );
    p.attribute(&mut a);
    assert_eq!(
        (&a["project"], &a["attrib"], &a["workspace"]),
        (
            &Value::Null,
            &json!("manual"),
            &json!(sturnus_mail::key_of("w", &s(&ws)))
        )
    );
    let again = projects(&t.d, json!({}));
    let mut a2 = session("claude:a", json!({"cwd": s(&ws.join("app"))}));
    again.attribute(&mut a2);
    assert_eq!(
        a2["attrib"],
        json!("manual"),
        "the word is kept across a restart"
    );
    assert!(
        again.ever().contains(&s(&ws)),
        "and the workspaces worked in"
    );
    p.set_manual("claude:a", "");
    p.attribute(&mut a);
    assert_eq!(a["attrib"], json!("cwd"));
    // one opened outside any workspace, settled in one: its project dropped unless it is there
    let mut o = session("claude:o", json!({"cwd": s(&home)}));
    assert!(!p.attribute(&mut o));
    assert_eq!((&o["workspace"], &o["attrib"]), (&Value::Null, &json!("")));
    p.settle(&mut o, &s(&ws), "parent");
    assert_eq!(
        (&o["workspace"], &o["attrib"], &o["project"]),
        (
            &json!(sturnus_mail::key_of("w", &s(&ws))),
            &json!("parent"),
            &Value::Null
        )
    );
    assert_eq!(p.wpath(o["workspace"].as_str().unwrap()), Some(s(&ws)));
    let mut k = a.clone();
    p.settle(&mut k, &s(&ws), "group");
    assert_eq!(
        k["project"],
        json!(app_key),
        "its project is in that workspace"
    );
    // the workspaces, and one as a channel
    assert!(p.workspace_paths().contains(&s(&ws)));
    let ch = p.ws_channel(&sturnus_mail::key_of("w", &s(&ws))).unwrap();
    assert_eq!(
        (&ch["name"], &ch["kind"]),
        (&json!("garden"), &json!("workspace"))
    );
    assert!(p.ws_channel("w-000000000000").is_none());
}

/// Nothing is shut again when this is let go, whatever the test came to.
struct Shut;

impl Drop for Shut {
    fn drop(&mut self) {
        sturnus_base::paths::shut(&[]);
    }
}

/// A folder that is shut is not looked into, nor anything below it (`paths::shut`: in a check, the folders macOS
/// asks the person about): no git is run there, a place there is nowhere, a folder there holds nothing; not through
/// a link that leads there, nor from a worktree elsewhere of a repository that lies there. Everything else is looked
/// at as ever.
#[test]
fn nothing_is_looked_at_in_a_folder_that_was_shut() {
    let _one = serial();
    let t = case(true);
    let d = &t.d;
    let date = "2026-11-20T10:00:00Z";
    let docs = d.join("home/Documents");
    repo(&docs.join("ws/a"), date);
    repo(&docs.join("ws/b"), date);
    repo(&docs.join("solo"), date);
    // (a worktree elsewhere of a repository in the folder)
    std::fs::create_dir_all(d.join("work")).unwrap();
    git(
        &docs.join("solo"),
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "side",
            &s(&d.join("work/out")),
        ],
        date,
    );
    // (a repository elsewhere, and beside it a link that leads into the folder)
    repo(&d.join("open/x"), date);
    std::os::unix::fs::symlink(docs.join("solo"), d.join("open/link")).unwrap();
    // (a folder of two repositories, one of them a link into the folder)
    repo(&d.join("many/r1"), date);
    std::os::unix::fs::symlink(docs.join("ws/a"), d.join("many/r2")).unwrap();
    // (a folder of two repositories, one of them a worktree of a repository in the folder)
    repo(&d.join("pair/own"), date);
    git(
        &docs.join("ws/b"),
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "aside",
            &s(&d.join("pair/out")),
        ],
        date,
    );
    // (a folder whose `.git` is a link to a repository's in the folder)
    std::fs::create_dir_all(d.join("lent")).unwrap();
    std::os::unix::fs::symlink(docs.join("solo/.git"), d.join("lent/.git")).unwrap();
    // (one whose `.git` is a link to a file elsewhere that names the repository from the folder, as git reads it;
    // and one whose `.git` file names a folder of git's elsewhere, whose `commondir` names the repository)
    std::fs::create_dir_all(d.join("ptr/deep")).unwrap();
    std::fs::write(
        d.join("ptr/deep/gitfile"),
        "gitdir: ../home/Documents/solo/.git\n",
    )
    .unwrap();
    std::fs::create_dir_all(d.join("lent2")).unwrap();
    std::os::unix::fs::symlink(d.join("ptr/deep/gitfile"), d.join("lent2/.git")).unwrap();
    std::fs::create_dir_all(d.join("gd")).unwrap();
    std::fs::write(d.join("gd/commondir"), "../home/Documents/solo/.git\n").unwrap();
    std::fs::create_dir_all(d.join("lent3")).unwrap();
    std::fs::write(d.join("lent3/.git"), "gitdir: ../gd\n").unwrap();
    // (a `git` that writes down what it is asked, before the real one)
    let log = d.join("git.log");
    let rec = d.join("standin-bin/git");
    std::fs::write(
        &rec,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexec /usr/bin/git \"$@\"\n",
            s(&log)
        ),
    )
    .unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&rec, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let placed = |p: &Projects, f: &Path| p.r#where(&s(f))["project"].is_object();

    // as ever, with nothing shut: each of them is a project's, each folder holds two
    let p = projects(d, json!({}));
    for f in [
        docs.join("solo"),
        docs.join("ws/a/deep/gone"),
        d.join("work/out"),
        d.join("open/link"),
        d.join("open/x"),
    ] {
        assert!(placed(&p, &f), "{f:?}");
    }
    assert!(p.holds(&s(&docs.join("ws"))) && p.holds(&s(&d.join("many"))));
    assert!(p.holds(&s(&d.join("pair"))));
    assert_eq!(p.projects_in(&s(&docs.join("ws"))).len(), 2);
    assert_eq!(p.projects_in(&s(&d.join("many"))).len(), 2);

    // the person's folders shut
    let p = projects(d, json!({}));
    let _shut = Shut;
    sturnus_base::paths::shut(&sturnus_base::paths::asked_under(&s(&d.join("home"))));
    std::fs::write(&log, "").unwrap();
    for f in [
        docs.join("solo"),
        docs.join("ws/a/deep/gone"),
        d.join("work/out"),
        d.join("open/link"),
    ] {
        assert_eq!(
            Value::Object(p.r#where(&s(&f))),
            json!({"project": null, "workspace": null, "work": null, "branch": null}),
            "{f:?}"
        );
    }
    assert!(!p.holds(&s(&docs.join("ws"))));
    assert_eq!(p.projects_in(&s(&docs.join("ws"))), Vec::<Obj>::new());
    // (the link into the folder is passed over: one repository is left, which is no folder of projects)
    assert!(!p.holds(&s(&d.join("many"))));
    let names: Vec<Value> = p
        .projects_in(&s(&d.join("many")))
        .iter()
        .map(|x| x["name"].clone())
        .collect();
    assert_eq!(names, [json!("r1")]);
    // (the worktree is read in its repository, which lies in the folder: passed over as well)
    assert!(!p.holds(&s(&d.join("pair"))));
    // (and so is what a `.git` that is a link leads to; written in other letters, the folder is the same one where
    // the file system takes them for the same)
    let mut nowhere = vec![d.join("lent"), d.join("lent2"), d.join("lent3")];
    if cfg!(target_os = "macos") {
        nowhere.push(d.join("home/documents/solo"));
    }
    for f in nowhere {
        assert!(!placed(&p, &f), "{f:?}");
    }
    // (a session at work there is placed nowhere)
    let mut a = obj(json!({"id": "claude:a", "kind": "claude", "cwd": s(&docs.join("solo"))}));
    p.attribute(&mut a);
    assert_eq!(
        (&a["project"], &a["work"]),
        (&Value::Null, &Value::Null),
        "{a:?}"
    );
    // (elsewhere, as ever)
    assert!(placed(&p, &d.join("open/x")));
    let asked = std::fs::read_to_string(&log).unwrap();
    assert!(asked.contains(&s(&d.join("open/x"))), "{asked}");
    assert!(
        !asked.contains("/Documents")
            && !asked.contains("/documents")
            && !asked.contains("work/out")
            && !asked.contains("open/link")
            && !asked.contains("pair/out")
            && !asked.contains("/lent"),
        "{asked}"
    );
    // (and a repository's facts are not read there)
    let facts = p
        .git_facts(&obj(json!({"path": s(&docs.join("solo")), "key": "k"})))
        .unwrap();
    assert_eq!(facts, None);
    assert!(
        !std::fs::read_to_string(&log)
            .unwrap()
            .contains("/Documents"),
        "{asked}"
    );
}

#[test]
fn a_repository_s_facts_and_the_loop_that_reads_them() {
    let _one = serial();
    let t = case(false);
    let ws = t.d.join("home/src/workspace");
    let app = ws.join("app");
    repo(&app, "2026-11-20T10:00:00Z");
    git(&app, &["tag", "v0.1"], "2026-11-20T10:00:00Z");
    git(
        &app,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "feat",
            &s(&t.d.join("wt/feat")),
        ],
        "2026-11-20T10:00:00Z",
    );
    std::fs::write(t.d.join("wt/feat/x"), "x").unwrap();
    git(&t.d.join("wt/feat"), &["add", "x"], "2026-11-20T11:00:00Z");
    git(
        &t.d.join("wt/feat"),
        &["commit", "-q", "-m", "On feat"],
        "2026-11-20T11:00:00Z",
    );
    git(
        &app,
        &[
            "remote",
            "add",
            "origin",
            "git@example.invalid:team/app.git",
        ],
        "2026-11-20T10:00:00Z",
    );
    std::fs::write(app.join("untracked"), "x").unwrap();
    let p = projects(&t.d, json!({}));
    let at = p.r#where(&s(&app));
    let key = at["project"]["key"].as_str().unwrap().to_string();
    let f = p.git_facts(&obj(at["project"].clone())).unwrap().unwrap();
    assert_eq!(
        (&f["main"], &f["tag"], &f["url"], &f["ahead"]),
        (
            &json!("main"),
            &json!("v0.1"),
            &json!("https://example.invalid/team/app"),
            &Value::Null
        )
    );
    let works = f["works"].as_array().unwrap();
    assert_eq!(works.len(), 2);
    assert_eq!(
        (&works[0]["main"], &works[0]["dirty"], &works[0]["subject"]),
        (&json!(true), &json!(1), &json!("First"))
    );
    assert_eq!(
        (
            &works[1]["branch"],
            &works[1]["ahead"],
            &works[1]["behind"],
            &works[1]["at"]
        ),
        (
            &json!("feat"),
            &json!(1),
            &json!(0),
            &json!(1_795_172_400.0)
        )
    );
    // the loop: projects with sessions on them, unless the page shows others
    let notes = std::sync::Mutex::new(vec![]);
    let note = |t: &str, ok: bool| notes.lock().unwrap().push((t.to_string(), ok));
    assert_eq!(p.facts_loop(&[], None, &note), 5.0);
    assert!(p.facts().is_empty(), "nobody works on it");
    let all = [obj(json!({"project": key}))];
    p.facts_loop(&all, None, &note);
    assert_eq!(p.facts()[&key]["main"], json!("main"));
    let shown: HashSet<String> = HashSet::new();
    p.st().facts.clear();
    p.facts_loop(&all, Some(&shown), &note);
    assert!(p.facts().is_empty(), "the page shows it not");
    assert!(notes.lock().unwrap().is_empty());
}

/// What git could not say is never said to be clean. A worktree whose files git could not go through (its index not
/// readable) had none that are not committed, as one with nothing to commit has; and one at a commit with no branch
/// was never counted against main, though what was made there is on no branch and so in no other place.
#[test]
fn a_worktree_git_could_not_go_through_is_not_said_to_be_clean() {
    let _one = serial();
    let t = case(false);
    let app = t.d.join("home/src/workspace/app");
    let date = "2026-11-20T10:00:00Z";
    repo(&app, date);
    let (feat, loose) = (t.d.join("wt/feat"), t.d.join("wt/loose"));
    git(
        &app,
        &["worktree", "add", "-q", "-b", "feat", &s(&feat)],
        date,
    );
    git(
        &app,
        &["worktree", "add", "-q", "--detach", &s(&loose)],
        date,
    );
    let p = projects(&t.d, json!({}));
    let proj = obj(p.r#where(&s(&app))["project"].clone());
    let works = |p: &Projects| {
        let f = p.git_facts(&proj).unwrap().unwrap();
        let row = |w: &Value| {
            let mut w = obj(w.clone());
            for k in ["path", "at", "head", "subject"] {
                w.remove(k);
            }
            Value::Object(w)
        };
        f["works"]
            .as_array()
            .unwrap()
            .iter()
            .map(row)
            .collect::<Vec<_>>()
    };
    let main = json!({"branch": "main", "main": true, "dirty": 0});
    let side = |branch: &str, dirty: Value, ahead: i64| json!({"branch": branch, "main": false, "dirty": dirty, "ahead": ahead, "behind": 0});
    assert_eq!(
        works(&p),
        [
            main.clone(),
            side("feat", json!(0), 0),
            side("", json!(0), 0)
        ]
    );
    // (a commit with no branch, one file not committed)
    std::fs::write(loose.join("x"), "x").unwrap();
    git(&loose, &["add", "x"], date);
    git(&loose, &["commit", "-q", "-m", "On no branch"], date);
    std::fs::write(loose.join("y"), "y").unwrap();
    assert_eq!(
        works(&p),
        [
            main.clone(),
            side("feat", json!(0), 0),
            side("", json!(1), 1)
        ]
    );
    // (an index git cannot read, of the worktree of a branch and of the main one)
    let unread = |mut w: Value| {
        w["dirty"] = Value::Null;
        w["unsure"] = json!(true);
        w
    };
    std::fs::write(app.join(".git/worktrees/feat/index"), "no index").unwrap();
    assert_eq!(works(&p)[1], unread(side("feat", json!(0), 0)));
    std::fs::write(app.join(".git/index"), "no index").unwrap();
    assert_eq!(works(&p)[0], unread(main));
    // (one whose folder is not there, as on a disk that is not at hand: nothing is known of its files, which is said)
    let away = t.d.join("away");
    std::fs::rename(&feat, &away).unwrap();
    let mut gone = side("feat", Value::Null, 0);
    gone["gone"] = json!(true);
    assert_eq!(works(&p)[1], gone);
    // (a folder in it that may not be opened: git says so beside its answer, and ends well)
    use std::os::unix::fs::PermissionsExt;
    let shut = loose.join("shut");
    std::fs::create_dir(&shut).unwrap();
    std::fs::write(shut.join("z"), "z").unwrap();
    assert_eq!(works(&p)[2], side("", json!(2), 1));
    let mode = |m| std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(m)).unwrap();
    mode(0o000);
    let (open, seen) = (std::fs::read_dir(&shut).is_ok(), works(&p));
    mode(0o755);
    if !open {
        let mut in_part = side("", json!(1), 1);
        in_part["unsure"] = json!(true);
        assert_eq!(seen[2], in_part);
    }
}

/// Between two commits git is asked for nothing but the files of each worktree, and what it is told of then is right all
/// the same once something changes. (Each question was asked anew every half minute: nine programs for a repository with
/// one worktree beside it.)
#[test]
fn git_is_not_asked_twice_for_what_has_not_changed() {
    let _one = serial();
    let t = case(false);
    let app = t.d.join("home/src/workspace/app");
    let date = "2026-11-20T10:00:00Z";
    repo(&app, date);
    let feat = t.d.join("wt/feat");
    git(
        &app,
        &["worktree", "add", "-q", "-b", "feat", &s(&feat)],
        date,
    );
    let (log, meanwhile) = (t.d.join("git.log"), t.d.join("meanwhile"));
    let rec = t.d.join("standin-bin/git");
    std::fs::write(
        &rec,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$3\" >> '{}'\n\
             if [ \"$3\" = status ] && mv '{}' '{}.done' 2>/dev/null; then . '{}.done'; fi\n\
             exec /usr/bin/git \"$@\"\n",
            s(&log),
            s(&meanwhile),
            s(&meanwhile),
            s(&meanwhile)
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&rec, std::fs::Permissions::from_mode(0o755)).unwrap();
    let p = projects(&t.d, json!({}));
    let proj = obj(p.r#where(&s(&app))["project"].clone());
    let facts = || {
        let _ = std::fs::remove_file(&log);
        let f = p.git_facts(&proj).unwrap().unwrap();
        let mut asked: Vec<String> = (std::fs::read_to_string(&log).unwrap().lines())
            .map(String::from)
            .collect();
        asked.sort();
        let rows = f["works"].as_array().unwrap().iter();
        let rows = rows.map(|w| json!([w["subject"], w["dirty"], w["ahead"], w["behind"]]));
        (rows.collect::<Vec<_>>(), asked)
    };
    // (its files have to have lain a while before their times tell of a change)
    std::thread::sleep(std::time::Duration::from_millis(3200));
    let first = json!(["First", 0, null, null]);
    let (rows, asked) = facts();
    assert_eq!(rows, [first.clone(), json!(["First", 0, 0, 0])]);
    assert_eq!(asked.len(), 8, "{asked:?}"); // (one commit, two worktrees at it)
    std::fs::write(feat.join("x"), "x").unwrap();
    let (rows, asked) = facts();
    assert_eq!(rows, [first.clone(), json!(["First", 1, 0, 0])]);
    assert_eq!(asked, ["status", "status"]);
    // (a commit on the branch beside: at once, and once that has lain a while)
    git(&feat, &["add", "x"], date);
    git(&feat, &["commit", "-q", "-m", "On feat"], date);
    let is = [first, json!(["On feat", 0, 1, 0])];
    let (rows, asked) = facts();
    assert_eq!(rows, is);
    assert!(asked.contains(&"worktree".into()), "{asked:?}");
    std::thread::sleep(std::time::Duration::from_millis(3200));
    assert_eq!(facts().0, is);
    let (rows, asked) = facts();
    assert_eq!(rows, is);
    assert_eq!(asked, ["status", "status"]);
    // (a commit made while it was being read: that is seen, and it is read again in a few seconds)
    let age = || {
        let f = p.git_facts(&proj).unwrap().unwrap();
        (
            sturnus_base::now() - f["at"].as_f64().unwrap(),
            f["works"][0]["subject"].clone(),
        )
    };
    let (was, _) = age();
    assert!(was < 5.0, "{was}");
    std::fs::write(
        &meanwhile,
        format!(
            "/usr/bin/git -C '{}' -c user.name=t -c user.email=t@example.invalid commit -q --allow-empty -m Meanwhile\n",
            s(&app)
        ),
    )
    .unwrap();
    let (was, _) = age();
    assert!((25.0..30.0).contains(&was), "{was}");
    let (was, now) = age();
    assert!(was < 5.0, "{was}");
    assert_eq!(now, "Meanwhile");
}

/// A tag may have the name of a branch, and git takes the tag for it: how far a branch is ahead, of the main one or of
/// the one it follows, and the last tag it holds, are asked for by its whole name.
#[test]
fn a_tag_of_a_branch_s_name_is_not_taken_for_the_branch() {
    let _one = serial();
    let t = case(false);
    let app = t.d.join("home/src/workspace/app");
    let date = "2026-11-20T10:00:00Z";
    repo(&app, date);
    let (origin, feat) = (t.d.join("origin.git"), t.d.join("wt/feat"));
    let commit = |at: &Path, name: &str| {
        std::fs::write(at.join(name), name).unwrap();
        git(at, &["add", name], date);
        git(at, &["commit", "-q", "-m", name], date);
    };
    git(&app, &["init", "-q", "--bare", &s(&origin)], date);
    git(&app, &["remote", "add", "origin", &s(&origin)], date);
    git(&app, &["tag", "v1"], date);
    git(&app, &["push", "-q", "-u", "origin", "main"], date);
    git(
        &app,
        &["worktree", "add", "-q", "-b", "feat", &s(&feat)],
        date,
    );
    let base = std::fs::read_to_string(app.join(".git/refs/heads/main")).unwrap();
    commit(&feat, "x");
    commit(&app, "y");
    let p = projects(&t.d, json!({}));
    let proj = obj(p.r#where(&s(&app))["project"].clone());
    let said = || {
        let f = p.git_facts(&proj).unwrap().unwrap();
        let w = &f["works"][1];
        json!([
            f["main"],
            f["ahead"],
            f["behind"],
            f["tag"],
            w["branch"],
            w["ahead"],
            w["behind"]
        ])
    };
    let is = json!(["main", 1, 0, "v1", "feat", 1, 1]);
    assert_eq!(said(), is);
    for name in ["main", "feat"] {
        git(
            &app,
            &["update-ref", &format!("refs/tags/{name}"), base.trim()],
            date,
        );
    }
    let mut both = is;
    both[3] = said()[3].clone(); // (two more tags at the commit of the last)
    assert_eq!(said(), both);
}

#[test]
fn a_commit_whose_subject_holds_a_tab_is_its_worktree_s_last_commit() {
    // git's line was cut at tabs (`%ct%x09%h%x09%s`): a tab in the subject made four pieces of it, and that worktree
    // showed no last commit. (Nor did one whose subject is empty: the line's last tab was stripped with the white
    // space at its end.)
    let _one = serial();
    let t = case(false);
    let app = t.d.join("home/src/workspace/app");
    repo(&app, "2026-11-20T10:00:00Z");
    std::fs::write(app.join("x"), "x").unwrap();
    git(&app, &["add", "x"], "2026-11-20T11:00:00Z");
    git(
        &app,
        &["commit", "-q", "-m", "fix:\tthe tab\tand another"],
        "2026-11-20T11:00:00Z",
    );
    let p = projects(&t.d, json!({}));
    let proj = obj(p.r#where(&s(&app))["project"].clone());
    let last = |p: &Projects| {
        let f = p.git_facts(&proj).unwrap().unwrap();
        let w = f["works"][0].clone();
        (
            w["at"].clone(),
            w["head"].as_str().unwrap().len(),
            w["subject"].clone(),
        )
    };
    let at = json!(py::timegm((2026, 11, 20, 11, 0, 0)) as f64);
    assert_eq!(last(&p), (at, 7, json!("fix:\tthe tab\tand another")));
    git(
        &app,
        &[
            "commit",
            "-q",
            "--allow-empty",
            "--allow-empty-message",
            "-m",
            "",
        ],
        "2026-11-20T12:00:00Z",
    );
    let at = json!(py::timegm((2026, 11, 20, 12, 0, 0)) as f64);
    assert_eq!(last(&p), (at, 7, json!("")));
}

#[test]
fn a_folder_of_worktrees_of_one_repository_holds_one_repository() {
    // `holds_projects` asked only whether `<folder>/.git` was there, and a worktree's `.git` is a file: a folder of two
    // worktrees of one repository (`.claude/worktrees`) "held two repositories", and a session at work there made it a
    // workspace. Repositories are counted by the one each belongs to, as a worktree's `.git` file names it.
    let _one = serial();
    let t = case(false);
    let date = "2026-11-20T10:00:00Z";
    let app = t.d.join("home/src/app");
    repo(&app, date);
    let worktrees = app.join(".claude/worktrees");
    for b in ["a", "b"] {
        git(
            &app,
            &["worktree", "add", "-q", "-b", b, &s(&worktrees.join(b))],
            date,
        );
    }
    assert!(!holds_projects(&s(&worktrees)));
    // (a repository and a worktree of it, side by side: one)
    let pair = t.d.join("home/pair");
    repo(&pair.join("lib"), date);
    git(
        &pair.join("lib"),
        &["worktree", "add", "-q", "-b", "c", &s(&pair.join("lib-c"))],
        date,
    );
    assert!(!holds_projects(&s(&pair)));
    let p = projects(&t.d, json!({}));
    assert!(!p.is_ws(&s(&pair)) && !p.is_ws(&s(&worktrees)));
    // (a worktree of one beside another repository: two)
    repo(&pair.join("other"), date);
    assert!(holds_projects(&s(&pair)));
    // (and two repositories of their own, as before, and folders whose `.git` git would not take: each its own)
    let many = t.d.join("home/many");
    for sub in ["a/.git", "b/.git"] {
        std::fs::create_dir_all(many.join(sub)).unwrap();
    }
    assert!(holds_projects(&s(&many)));
    let odd = t.d.join("home/odd");
    for sub in ["a", "b"] {
        std::fs::create_dir_all(odd.join(sub)).unwrap();
        std::fs::write(odd.join(sub).join(".git"), "gitdir: /nowhere/at/all\n").unwrap();
    }
    assert!(holds_projects(&s(&odd)));
}

#[test]
fn a_temporary_folder_is_a_top_as_the_home_folder_is() {
    // Outside the home folder `where` climbed while the path had more than two `/`, and `ws_of` took the folder above
    // a repository: a repository right in the system's temporary folder was in it as a workspace, and a plain folder
    // under it was put in it whenever the first eighty folders listed in it held two repositories (tests leave many
    // there). A temporary folder is a top now, as the home folder and the root are.
    let _one = serial();
    let t = case(true);
    let d = &t.d;
    let p = projects(d, json!({}));
    let tmp = py::realpath(&std::env::temp_dir().to_string_lossy());
    for top in [tmp, py::realpath("/tmp")] {
        assert_eq!(p.ws_of(&format!("{top}/a-repository")), None, "{top}");
        assert!(!p.is_ws(&top), "{top}");
        assert_eq!(p.named_ws(&top), None);
    }
    std::fs::create_dir_all(d.join("plain/sub")).unwrap();
    assert_eq!(
        p.r#where(&s(&d.join("plain/sub")))["workspace"],
        Value::Null
    );
    // (a folder of projects under it is one still, and a repository in a folder of its own there is in that folder)
    let date = "2026-11-20T10:00:00Z";
    for x in ["pair/x", "pair/y"] {
        repo(&d.join(x), date);
    }
    std::fs::create_dir_all(d.join("pair/notes")).unwrap();
    let w = p.r#where(&s(&d.join("pair/notes")));
    assert_eq!(
        (&w["workspace"], &w["project"]["name"]),
        (&json!(s(&d.join("pair"))), &json!("notes"))
    );
    assert_eq!(
        p.r#where(&s(&d.join("pair/x")))["workspace"],
        json!(s(&d.join("pair")))
    );
}

#[test]
fn what_the_python_failed_at_is_passed_over() {
    // Each of these raised in the Python, or never ended, and the port passes it over: held here.
    let _one = serial();
    let t = case(false);
    let d = &t.d;
    // (`workspaces.json` that is a number stopped the deck at its start, a string gave a set of its letters; an
    // `attrib.json` that is no dict failed at its first use: either is read as nothing kept)
    let cache = d.join("cache");
    for (ever, manual) in [("5", "[1]"), ("\"abc\"", "\"x\""), ("{\"a\": 1}", "7")] {
        std::fs::write(cache.join("workspaces.json"), ever).unwrap();
        std::fs::write(cache.join("attrib.json"), manual).unwrap();
        let p = projects(d, json!({}));
        assert!(
            p.ever().is_empty() && p.st().manual.is_empty(),
            "{ever} {manual}"
        );
        let mut s_ = obj(json!({"id": "claude:x", "kind": "claude", "cwd": s(&d.join("home"))}));
        p.attribute(&mut s_);
        p.set_manual("claude:x", "");
    }
    // (`named_ws` of a path that is not absolute went round for ever)
    let p = projects(d, json!({}));
    assert_eq!(
        (p.named_ws("a/b"), p.named_ws("x"), p.named_ws("")),
        (None, None, None)
    );
    // (`touched`: a line that is JSON and no object, a path or `arguments` that is no text, a command list with other
    // things than text in it, a tool's name that is a list: each raised, and the collect failed while the line was
    // among those read)
    let app = d.join("home/src/app");
    repo(&app, "2026-11-20T10:00:00Z");
    let use_ = |name: Value, input: Value| json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "name": name, "input": input}]}});
    let call = |args: Value| json!({"type": "response_item", "payload": {"type": "function_call", "arguments": args}});
    let lines = [
        json!(["tool_use", 1]),
        json!("a tool_use in words"),
        use_(json!("Edit"), json!({"file_path": 5})),
        use_(json!("Bash"), json!({"command": ["app"]})),
        use_(json!(["Edit"]), json!({"file_path": s(&app.join("x"))})),
        call(json!({"command": "cd app"})),
        call(json!("{\"command\": [\"cd\", 5], \"workdir\": 7}")),
        use_(json!("Edit"), json!({"file_path": s(&app.join("README"))})),
    ];
    let conv = d.join("conv.jsonl");
    std::fs::write(
        &conv,
        lines
            .iter()
            .map(|l| serde_json::to_string(l).unwrap() + "\n")
            .collect::<String>(),
    )
    .unwrap();
    let key = p.r#where(&s(&app))["project"]["key"].clone();
    let got = p.touched(&obj(
        json!({"kind": "claude", "session": "t1", "transcript": s(&conv), "cwd": s(d)}),
    ));
    assert_eq!(
        Value::Object(got),
        json!({key.as_str().unwrap(): 3, s(&app): 3})
    );
}

#[test]
fn where_commands_go_and_remotes_pages_as_the_python_s_patterns_find_them() {
    let pairs = |v: &[(&str, &str)]| -> Vec<(String, String)> {
        v.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    };
    assert_eq!(
        cd_findall("cd lib && git -C ../app status; (pushd 'notes/sub' && ls)"),
        pairs(&[("lib", ""), ("", "../app"), ("'notes/sub'", "")])
    );
    assert_eq!(cd_findall("digit -C x; agit -C y"), pairs(&[]));
    assert_eq!(cd_findall("echo;git -C lib x"), pairs(&[("", "lib")]));
    assert_eq!(
        web_url(Some("git@example.invalid:team/app.git")),
        Some("https://example.invalid/team/app".into())
    );
    assert_eq!(web_url(Some("")), None);
    assert_eq!(web_url(None), None);
}

// ---------- the same folders and repositories gone through by the Python and by this ----------

const SIDE: &str = r#"
import importlib.machinery, importlib.util, json, os, sys, time, types


def load(name, path):
    loader = importlib.machinery.SourceFileLoader(name, path)
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader(name, loader))
    loader.exec_module(module)
    return module


S = load('sturnus', os.environ['STURNUS_PY'])
plan = json.load(open(sys.argv[2]))
P, notes = None, []


class Stop(BaseException):
    pass


def norm(f):
    """A git facts' time of reading, which is now: said so."""
    if isinstance(f, dict) and isinstance(f.get('at'), float) and abs(f['at'] - time.time()) < 3600:
        return dict(f, at='now')
    return f


out = []
for st in plan:
    do, r = st['do'], None
    if do == 'new':
        P = S.Projects(st['cfg'])
    elif do == 'write':
        os.makedirs(os.path.dirname(st['path']), exist_ok=True)
        with open(st['path'], 'w') as f:
            f.write(st['text'])
    elif do == 'read':
        r = open(st['path']).read() if os.path.exists(st['path']) else None
    elif do == 'where':
        r = P.where(st['p'])
    elif do == 'attribute':
        s = st['s']
        r = [P.attribute(s), s]
    elif do == 'settle':
        s = st['s']
        P.settle(s, st['ws'], st['how'])
        r = s
    elif do == 'set_manual':
        P.set_manual(st['sid'], st['v'])
    elif do == 'configured':
        r = P.configured()
    elif do == 'workspace_paths':
        r = P.workspace_paths()
    elif do == 'ws_channel':
        r = P.ws_channel(st['key'])
    elif do == 'channel':
        r = P.channel(P.known.get(st['key']))
    elif do == 'known':
        r = P.known
    elif do == 'wpaths':
        r = P.wpaths
    elif do == 'ever':
        r = sorted(P.ever)
    elif do == 'projects_in':
        r = P.projects_in(st['ws'])
    elif do == 'holds_projects':
        r = S.Projects.holds_projects(st['p'])
    elif do == 'named_ws':
        r = P.named_ws(st['p'])
    elif do == 'ws_of':
        r = P.ws_of(st['root'])
    elif do == 'is_ws':
        r = P.is_ws(st['p'])
    elif do == 'touched':
        r = P.touched(st['s'])
    elif do == 'git_facts':
        r = norm(P.git_facts(P.known[st['key']]))
    elif do == 'facts_loop':
        deck = types.SimpleNamespace(all=st['all'], note=lambda text, ok=True: notes.append([text, ok]))
        if st['shown'] is not None:
            deck.projects_shown = set(st['shown'])
        was = S.time

        class Clock:  # (the module's clock, its sleep ending the loop; subprocess's own waits keep time.sleep as it is)
            def __getattr__(self, k):
                return getattr(was, k)

            @staticmethod
            def sleep(n):
                raise Stop()
        S.time = Clock()
        try:
            P.facts_loop(deck)
        except Stop:
            pass
        finally:
            S.time = was
        r = [{k: norm(v) for k, v in P.facts.items()}, notes[:]]
    elif do == 'places_clear':
        P.places.clear()
    elif do == 'lasting':
        r = S.lasting(st['w'])
    elif do == 'web_url':
        r = S.web_url(st['remote'])
    elif do == 'cd_findall':
        r = S.CD.findall(st['text'])
    out.append(json.loads(json.dumps(r)))  # (as it is now: what is kept may change at a later step)
sys.stdout.write(json.dumps(out))
"#;

/// The repositories and folders both sides go through (made once: neither side changes them). Under R/home, the home
/// folder of both.
fn fixture(r: &Path) {
    let home = r.join("home");
    let ws = home.join("src/software/workspace");
    let day = |h: u32| format!("2026-11-20T{h:02}:00:00Z");
    // a repository right in the home folder: in no workspace
    repo(&home.join("solo"), &day(8));
    // the workspace: app (a worktree, a tag, an upstream, a remote's page), lib (detached), plain folders
    let app = ws.join("app");
    std::fs::create_dir_all(&app).unwrap();
    git(&app, &["init", "-q", "-b", "main"], &day(9));
    std::fs::write(app.join(".gitignore"), ".claude/worktrees/\n").unwrap();
    std::fs::write(app.join("README"), "app\n").unwrap();
    git(&app, &["add", "."], &day(9));
    git(&app, &["commit", "-q", "-m", "First of the app"], &day(9));
    git(&app, &["tag", "v0.1"], &day(9));
    let bare = r.join("bare/app.git");
    std::fs::create_dir_all(&bare).unwrap();
    git(&bare, &["init", "-q", "--bare", "-b", "main"], &day(9));
    git(&app, &["remote", "add", "up", &s(&bare)], &day(9));
    git(&app, &["push", "-q", "up", "main"], &day(9));
    git(
        &app,
        &["branch", "-q", "--set-upstream-to=up/main", "main"],
        &day(9),
    );
    git(
        &app,
        &[
            "remote",
            "add",
            "origin",
            "git@example.invalid:team/app.git",
        ],
        &day(9),
    );
    git(
        &app,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "feat",
            ".claude/worktrees/feat",
        ],
        &day(10),
    );
    let feat = app.join(".claude/worktrees/feat");
    std::fs::write(feat.join("f.txt"), "feat\n").unwrap();
    git(&feat, &["add", "f.txt"], &day(10));
    git(
        &feat,
        &["commit", "-q", "-m", "A feature\twith a tab"],
        &day(10),
    );
    std::fs::write(app.join("main.txt"), "main\n").unwrap();
    git(&app, &["add", "main.txt"], &day(11));
    git(
        &app,
        &[
            "commit",
            "-q",
            "-m",
            &format!("Main moves on {}", "长".repeat(170)),
        ],
        &day(11),
    );
    std::fs::write(app.join("untracked.txt"), "x\n").unwrap();
    std::fs::create_dir_all(app.join("src")).unwrap();
    let lib = ws.join("lib");
    repo(&lib, &day(12));
    git(&lib, &["checkout", "-q", "--detach"], &day(12));
    for d in ["notes/sub/deeper", ".hidden/x", "empty"] {
        std::fs::create_dir_all(ws.join(d)).unwrap();
    }
    std::fs::write(ws.join("file.txt"), "a file\n").unwrap();
    // a folder holding repositories: a, b (no commit yet), c (plain)
    repo(&home.join("src/many/a"), &day(13));
    let b = home.join("src/many/b");
    std::fs::create_dir_all(&b).unwrap();
    git(&b, &["init", "-q", "-b", "main"], &day(13));
    std::fs::create_dir_all(home.join("src/many/c/deep")).unwrap();
    // a configured workspace
    repo(&home.join("src/cfgws/one"), &day(14));
    std::fs::create_dir_all(home.join("src/cfgws/two")).unwrap();
    // a repository with a folder called workspace in it
    repo(&home.join("src/wir"), &day(15));
    std::fs::create_dir_all(home.join("src/wir/workspace/inner")).unwrap();
    // a scratch folder of the person's
    std::fs::create_dir_all(home.join("scratch/x")).unwrap();
    // the conversations whose tool calls say where sessions work
    let lines = |v: &[Value]| {
        v.iter()
            .map(|l| serde_json::to_string(l).unwrap() + "\n")
            .collect::<String>()
    };
    let use_ = |name: &str, input: Value| json!({"type": "tool_use", "name": name, "input": input});
    let said = |items: Vec<Value>| json!({"type": "assistant", "message": {"role": "assistant", "content": items}});
    std::fs::create_dir_all(r.join("t")).unwrap();
    std::fs::write(
        r.join("t/s3.jsonl"),
        lines(&[
            json!({"type": "user", "message": {"content": "hello"}}),
            said(vec![
                use_("Edit", json!({"file_path": "app/src/main.rs"})),
                use_("Read", json!({"file_path": "\"lib/README\""})),
                use_(
                    "Bash",
                    json!({"command": "cd lib && git -C ../app status; (pushd 'notes/sub' && ls)"}),
                ),
                use_("Grep", json!({"path": "~/src/software/workspace/lib"})),
                use_("Glob", json!({"path": "/nowhere/at/all"})),
                use_("NotebookEdit", json!({"notebook_path": "lib/n.ipynb"})),
                use_("Bash", json!({"command": ["cd", "app"]})),
                use_("Other", json!({"file_path": "app/x"})),
                json!({"type": "text", "text": "tool_use"}),
            ]),
            said(vec![use_(
                "Write",
                json!({"file_path": "app/.claude/worktrees/feat/x.rs"}),
            )]),
            json!({"message": "tool_use in words"}),
            json!({"type": "x", "message": {"content": "tool_use"}}),
        ]) + "not json tool_use\n",
    )
    .unwrap();
    std::fs::write(
        r.join("t/s11.jsonl"),
        lines(&[
            json!({"type": "response_item", "payload": {"type": "function_call", "name": "shell", "arguments": "{\"command\": [\"bash\", \"-lc\", \"cd lib && make\"], \"workdir\": \"app\"}"}}),
            json!({"type": "response_item", "payload": {"type": "function_call", "arguments": "not json"}}),
            json!({"type": "response_item", "payload": {"type": "function_call", "arguments": "{\"cwd\": \"notes\", \"command\": \"git -C ../lib log\"}"}}),
            json!({"type": "response_item", "payload": {"type": "custom_tool_call", "name": "apply_patch", "input": "*** Begin Patch\n*** Update File: app/src/lib.rs\n@@\n*** Add File: notes/new.md\n*** Delete File: lib/old.rs\n*** End Patch"}}),
            json!({"type": "response_item", "payload": {"type": "function_call", "arguments": "[1, 2]"}}),
            json!({"type": "response_item", "payload": {"type": "function_call", "arguments": ""}}),
        ]),
    )
    .unwrap();
    std::fs::write(
        r.join("t/s15.jsonl"),
        lines(&[said(vec![
            use_(
                "Edit",
                json!({"file_path": s(&home.join("src/many/a/x.rs"))}),
            ),
            use_(
                "Edit",
                json!({"file_path": s(&home.join("src/many/a/y.rs"))}),
            ),
            use_("Read", json!({"file_path": s(&ws.join("notes/a.md"))})),
        ])]),
    )
    .unwrap();
}

/// What the cache holds when a run begins: the workspaces worked in before, and the person's words.
fn cache(r: &Path) {
    let c = r.join("cache");
    if c.exists() {
        std::fs::remove_dir_all(&c).unwrap();
    }
    std::fs::create_dir_all(c.join("sub")).unwrap();
    let home = r.join("home");
    std::fs::write(
        c.join("workspaces.json"),
        serde_json::to_string(&json!([
            s(&home.join("src/gone")),
            s(&home.join("src/many"))
        ]))
        .unwrap(),
    )
    .unwrap();
    let cfgws = s(&home.join("src/cfgws"));
    let lib = s(&home.join("src/software/workspace/lib/.git"));
    std::fs::write(
        c.join("attrib.json"),
        serde_json::to_string(&json!({"claude:s6": format!("w:{}", sturnus_mail::key_of("w", &cfgws)), "claude:s7": sturnus_mail::key_of("p", &lib), "claude:s8": "p-unknown00000"})).unwrap(),
    )
    .unwrap();
}

fn plan(r: &Path, tmp: &Path) -> Vec<Value> {
    let p = |x: &str| s(&r.join(x));
    let home = r.join("home");
    let h = |x: &str| s(&home.join(x));
    let ws = h("src/software/workspace");
    let w = |x: &str| format!("{ws}/{x}");
    let key = |kind: &str, x: &str| sturnus_mail::key_of(kind, x);
    let mut plan = vec![
        json!({"do": "new", "cfg": {"workspaces": ["~/src/cfgws"]}}),
        json!({"do": "configured"}),
    ];
    let sess = |id: &str, more: Value| {
        let mut o = obj(
            json!({"id": id, "kind": if id.starts_with("codex") { "codex" } else { "claude" }, "name": id, "state": "idle"}),
        );
        o.extend(obj(more));
        Value::Object(o)
    };
    let sessions = [
        sess("claude:s1", json!({"cwd": w("app")})),
        sess("claude:s2", json!({"cwd": w("app/.claude/worktrees/feat")})),
        sess(
            "claude:s3",
            json!({"cwd": ws, "session": "c3", "transcript": p("t/s3.jsonl")}),
        ),
        sess("claude:s4", json!({"cwd": w("lib"), "home": w("app")})),
        sess("codex:s5", json!({"cwd": h("scratch/x"), "home": ws})),
        sess("claude:s6", json!({"cwd": w("notes/sub")})),
        sess("claude:s7", json!({"cwd": w("lib")})),
        sess("claude:s7", json!({"cwd": w("app")})),
        sess("claude:s8", json!({"cwd": w("app")})),
        sess("claude:s9", json!({"cwd": null})),
        sess(
            "claude:s10",
            json!({"cwd": h("scratch/x"), "unknown": true}),
        ),
        sess(
            "codex:s11",
            json!({"cwd": ws, "session": "x11", "transcript": p("t/s11.jsonl")}),
        ),
        sess("claude:s12", json!({"cwd": h("src/many/c/deep")})),
        sess("claude:s13", json!({"cwd": h("solo")})),
        sess("claude:s14", json!({"cwd": h("src/cfgws/two/not/there")})),
        sess(
            "claude:s15",
            json!({"cwd": ws, "home": ws, "transcript": p("t/s15.jsonl")}),
        ),
        sess("claude:s16", json!({"cwd": h("src/wir/workspace/inner")})),
        sess(
            "claude:s17",
            json!({"cwd": "~/src/software/workspace/app/src"}),
        ),
        sess("claude:s18", json!({"cwd": h("")})),
        sess("claude:s19", json!({"cwd": "/"})),
        sess(
            "claude:s20",
            json!({"cwd": h("src/many"), "home": h("src/many/a")}),
        ),
        sess(
            "claude:s21",
            json!({"cwd": h("scratch/x"), "home": h("scratch/x")}),
        ),
        sess("claude:s22", json!({"cwd": ws, "home": h("solo")})),
    ];
    for x in [
        "",
        "app",
        "app/src",
        "app/.claude/worktrees/feat",
        "lib",
        "notes",
        "notes/sub/deeper",
        "empty",
        "file.txt",
        "gone/away",
        ".hidden/x",
    ] {
        plan.push(json!({"do": "where", "p": if x.is_empty() { ws.clone() } else { w(x) }}));
    }
    for x in [
        "solo",
        "src/many/a",
        "src/many/c/deep",
        "src/cfgws",
        "src/cfgws/one",
        "src/cfgws/two",
        "src/wir/workspace/inner",
        "scratch/x",
        "",
        "src",
        "src/many/b",
    ] {
        plan.push(json!({"do": "where", "p": h(x)}));
    }
    plan.push(json!({"do": "where", "p": ""}));
    plan.push(json!({"do": "where", "p": "/"}));
    plan.push(json!({"do": "where", "p": "~/src/software/workspace/lib"}));
    plan.push(json!({"do": "known"}));
    for s_ in &sessions {
        plan.push(json!({"do": "attribute", "s": s_}));
    }
    plan.push(json!({"do": "touched", "s": sessions[2]}));
    plan.push(json!({"do": "touched", "s": sessions[11]}));
    plan.push(json!({"do": "known"}));
    plan.push(json!({"do": "wpaths"}));
    plan.push(json!({"do": "ever"}));
    plan.push(json!({"do": "read", "path": p("cache/workspaces.json")}));
    // (settled into a workspace: the collect's step for the sessions opened outside any)
    let settled = |id: &str, more: Value, ws_: &str, how: &str| {
        let mut st = sess(id, more);
        st["project"] = json!(null);
        json!({"do": "settle", "s": st, "ws": ws_, "how": how})
    };
    plan.push(settled(
        "claude:s10",
        json!({"cwd": h("scratch/x")}),
        &ws,
        "parent",
    ));
    plan.push(json!({"do": "settle", "s": sess("claude:s1", json!({"project": key("p", &w("app/.git")), "work": w("app"), "branch": "main"})), "ws": ws, "how": "group"}));
    plan.push(json!({"do": "settle", "s": sess("claude:s13", json!({"project": key("p", &h("solo/.git")), "work": h("solo"), "branch": "main"})), "ws": h("src/many"), "how": "group"}));
    plan.push(json!({"do": "settle", "s": sess("claude:s23", json!({"project": "p-nobody"})), "ws": h("scratch"), "how": "parent"}));
    plan.push(json!({"do": "wpaths"}));
    // (the person's words)
    plan.push(json!({"do": "set_manual", "sid": "claude:s9", "v": ""}));
    plan.push(
        json!({"do": "set_manual", "sid": "claude:s24", "v": format!("w:{}", key("w", &ws))}),
    );
    plan.push(json!({"do": "set_manual", "sid": "claude:s8", "v": ""}));
    plan.push(json!({"do": "read", "path": p("cache/attrib.json")}));
    plan.push(json!({"do": "attribute", "s": sess("claude:s24", json!({"cwd": h("scratch/x")}))}));
    plan.push(json!({"do": "attribute", "s": sess("claude:s6", json!({"cwd": h("scratch/x")}))}));
    plan.push(json!({"do": "workspace_paths"}));
    for k in [
        key("w", &ws),
        key("w", &h("src/cfgws")),
        key("w", &h("src/many")),
        "w-000000000000".to_string(),
    ] {
        plan.push(json!({"do": "ws_channel", "key": k}));
    }
    for k in [
        key("p", &w("app/.git")),
        key("d", &w("notes")),
        "p-nobody".to_string(),
    ] {
        plan.push(json!({"do": "channel", "key": k}));
    }
    for x in [
        ws.clone(),
        h("src/many"),
        h("src/cfgws"),
        h("scratch"),
        p("nowhere"),
        w("file.txt"),
    ] {
        plan.push(json!({"do": "projects_in", "ws": x}));
    }
    plan.push(json!({"do": "projects_in", "ws": ws}));
    plan.push(json!({"do": "known"}));
    for x in [
        ws.clone(),
        h("src/many"),
        h("src"),
        h(""),
        p("nowhere"),
        w("file.txt"),
    ] {
        plan.push(json!({"do": "holds_projects", "p": x}));
    }
    for x in [
        w("app"),
        h("src/wir/workspace/inner"),
        h("scratch/x"),
        "/".to_string(),
        h(""),
    ] {
        plan.push(json!({"do": "named_ws", "p": x}));
    }
    for x in [
        w("app"),
        h("solo"),
        h("src/cfgws/one"),
        h("src/many/a"),
        h("src/cfgws"),
        "/x".to_string(),
    ] {
        plan.push(json!({"do": "ws_of", "root": x}));
    }
    for x in [
        ws.clone(),
        h("src/cfgws"),
        h(""),
        h("src"),
        h("src/many"),
        "/".to_string(),
        h("scratch"),
    ] {
        plan.push(json!({"do": "is_ws", "p": x}));
    }
    // (the git facts, and the loop that reads them)
    for x in [
        w("app/.git"),
        w("lib/.git"),
        h("solo/.git"),
        h("src/many/a/.git"),
        h("src/many/b/.git"),
        h("src/cfgws/one/.git"),
        h("src/wir/.git"),
    ] {
        plan.push(json!({"do": "git_facts", "key": key("p", &x)}));
    }
    let app = key("p", &w("app/.git"));
    plan.push(json!({"do": "facts_loop", "all": [{"project": app}, {"project": null}, {}], "shown": null}));
    plan.push(json!({"do": "facts_loop", "all": [{"project": app}], "shown": [key("p", &w("lib/.git")), key("p", &h("src/many/b/.git")), key("d", &w("notes"))]}));
    plan.push(json!({"do": "places_clear"}));
    plan.push(json!({"do": "where", "p": w("lib")}));
    // (what is lasting, a remote's page, where commands go)
    let made = tmp.join("lasting");
    std::fs::create_dir_all(&made).unwrap();
    for x in [ws.clone(), p("cache/sub"), s(&made), p("nowhere"), h("")] {
        plan.push(json!({"do": "lasting", "w": x}));
    }
    for x in [
        "git@example.invalid:team/app.git",
        "ssh://git@example.invalid:2222/team/app",
        "https://example.invalid/team/app.git/",
        "https://user:pw@example.invalid/team/app",
        "http://example.invalid/a/b/c",
        "git@example.invalid:team/app.git\n",
        "file:///x/y",
        "",
        "not a url",
        "example.invalid:team/app",
        "ssh://example.invalid/team/app",
        "git@host:a",
        "https://example.invalid/",
        "https://h/a/b\n\n",
        "git@h:o/r.git/",
    ] {
        plan.push(json!({"do": "web_url", "remote": x}));
    }
    for x in [
        "cd app",
        "cd  \"a b\" && pushd x",
        "x; cd 'y'",
        "digit -C x",
        "agit -C x",
        "git -C \"q r\" log",
        "(cd z)",
        "|cd w",
        "echo;git -C lib x",
        "cd",
        "cd\u{1c}far",
        "café git -C u",
        "git\u{3000}-C v",
        "x\ngit -C n",
        "\u{ff9e}git -C m",
        "\u{b2}git -C s",
        "a\u{301}git -C t",
        "cd a;cd b|cd c&cd d",
        "pushd\t'x y'",
        "cdx y",
        ";  cd\nnext",
    ] {
        plan.push(json!({"do": "cd_findall", "text": x}));
    }
    plan
}

fn norm(f: Value) -> Value {
    match f {
        Value::Object(mut o) => {
            if let Some(at) = o.get("at").and_then(Value::as_f64)
                && o["at"].is_f64()
                && (at - sturnus_base::now()).abs() < 3600.0
            {
                o.insert("at".into(), json!("now"));
            }
            Value::Object(o)
        }
        other => other,
    }
}

fn rust_side(plan: &[Value], dir: &Path) -> Vec<Value> {
    let mut p: Option<Projects> = None;
    let mut notes: Vec<Value> = vec![];
    let str_ = |v: &Value| v.as_str().unwrap_or("").to_string();
    let mut out = vec![];
    for st in plan {
        let r = match st["do"].as_str().unwrap() {
            "new" => {
                p = Some(projects(dir, st["cfg"].clone()));
                Value::Null
            }
            do_ => {
                let p = p.as_ref().unwrap();
                match do_ {
                    "read" => {
                        let f = str_(&st["path"]);
                        std::fs::read_to_string(&f).map_or(Value::Null, Value::String)
                    }
                    "where" => Value::Object(p.r#where(&str_(&st["p"]))),
                    "attribute" => {
                        let mut s_ = st["s"].as_object().unwrap().clone();
                        let r = p.attribute(&mut s_);
                        json!([r, s_])
                    }
                    "settle" => {
                        let mut s_ = st["s"].as_object().unwrap().clone();
                        p.settle(&mut s_, &str_(&st["ws"]), &str_(&st["how"]));
                        Value::Object(s_)
                    }
                    "set_manual" => {
                        p.set_manual(&str_(&st["sid"]), &str_(&st["v"]));
                        Value::Null
                    }
                    "configured" => json!(p.configured()),
                    "workspace_paths" => json!(p.workspace_paths()),
                    "ws_channel" => json!(p.ws_channel(&str_(&st["key"]))),
                    "channel" => {
                        let known = p
                            .st()
                            .known
                            .get(&str_(&st["key"]))
                            .and_then(Value::as_object)
                            .cloned();
                        json!(channel(known.as_ref()))
                    }
                    "known" => Value::Object(p.st().known.clone()),
                    "wpaths" => Value::Object(p.st().wpaths.clone()),
                    "ever" => json!(p.ever()),
                    "projects_in" => json!(p.projects_in(&str_(&st["ws"]))),
                    "holds_projects" => json!(holds_projects(&str_(&st["p"]))),
                    "named_ws" => json!(p.named_ws(&str_(&st["p"]))),
                    "ws_of" => json!(p.ws_of(&str_(&st["root"]))),
                    "is_ws" => json!(p.is_ws(&str_(&st["p"]))),
                    "touched" => Value::Object(p.touched(st["s"].as_object().unwrap())),
                    "git_facts" => {
                        let known = p.st().known[&str_(&st["key"])].as_object().unwrap().clone();
                        norm(json!(p.git_facts(&known).unwrap()))
                    }
                    "facts_loop" => {
                        let all: Vec<Obj> = st["all"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|s| s.as_object().unwrap().clone())
                            .collect();
                        let shown: Option<HashSet<String>> =
                            st["shown"].as_array().map(|a| a.iter().map(str_).collect());
                        let said = std::sync::Mutex::new(vec![]);
                        p.facts_loop(&all, shown.as_ref(), &|t, ok| {
                            said.lock().unwrap().push(json!([t, ok]))
                        });
                        notes.extend(said.into_inner().unwrap());
                        let facts: Obj = p.facts().into_iter().map(|(k, v)| (k, norm(v))).collect();
                        json!([facts, notes])
                    }
                    "places_clear" => {
                        sturnus_deck::api::Projects::places_clear(p);
                        Value::Null
                    }
                    "lasting" => json!(lasting(&str_(&st["w"]))),
                    "web_url" => json!(web_url(Some(&str_(&st["remote"])))),
                    "cd_findall" => json!(cd_findall(&str_(&st["text"]))),
                    other => panic!("no step {other}"),
                }
            }
        };
        out.push(r);
    }
    out
}

#[test]
fn the_same_folders_and_repositories_gone_through_by_the_python_and_by_this() {
    let _one = serial();
    let (_dir, r) = root("projects-cross");
    let bin = standins(&r);
    let mut ceiling = EnvGuard::new();
    ceiling.set("GIT_CEILING_DIRECTORIES", r.parent().unwrap());
    let tmp = tempfile::Builder::new()
        .prefix("sturnus-projects-tmp-")
        .tempdir()
        .unwrap();
    fixture(&r);
    let plan = plan(&r, tmp.path());
    let plan_file = r.join("plan.json");
    std::fs::write(&plan_file, py::dumps(&json!(plan), true)).unwrap();
    let p = |x: &str| s(&r.join(x));
    let mut env: Vec<(&str, String)> = vec![
        ("HOME", p("home")),
        ("PATH", test_path(&bin)),
        ("AMAIL_HOME", p("mail")),
        ("STURNUS_CACHE", p("cache")),
        ("STURNUS_CONF", p("conf/config.json")),
        ("STURNUS_TASKS", p("state/tasks.db")),
        ("STURNUS_SESSIONS", p("state/sessions.db")),
        ("AMAIL_CLAUDE_SESSIONS", p("none")),
        ("AMAIL_NAME", "cross-test".into()),
    ];
    for (k, v) in GIT_ENV {
        env.push((k, v.into()));
    }
    // (the folder is under the build's, in this checkout: git looks no further up than the test's own)
    env.push(("GIT_CEILING_DIRECTORIES", s(r.parent().unwrap())));
    if let Ok(t) = std::env::var("TMPDIR") {
        env.push(("TMPDIR", t));
    }
    cache(&r);
    let py_side = python(&r, SIDE, &[&plan_file.to_string_lossy()], &env);
    cache(&r);
    let mut g = EnvGuard::new();
    for (k, v) in &env {
        g.set(k, v);
    }
    sturnus_transcripts::forget();
    let mut rust = rust_side(&plan, &r);
    for v in &mut rust {
        level_tab_subject(v);
    }
    same(&plan, &py_side, &rust);
}

/// fixed in 0.45.1: a tab in a commit's subject no longer hides its worktree's last commit. The Python's shows none
/// for the fixture's commit "A feature<TAB>with a tab": that worktree's last commit is levelled to it here, once seen
/// to be there (`a_commit_whose_subject_holds_a_tab_is_its_worktree_s_last_commit` holds what this one shows).
fn level_tab_subject(v: &mut Value) {
    match v {
        Value::Object(o)
            if o.get("subject").and_then(Value::as_str) == Some("A feature\twith a tab") =>
        {
            assert!(
                o["at"].as_f64().is_some_and(|t| t > 0.0)
                    && o["head"].as_str().is_some_and(|h| !h.is_empty()),
                "{o:?}"
            );
            o.insert("at".into(), json!(0));
            o.insert("head".into(), json!(""));
            o.insert("subject".into(), json!(""));
        }
        Value::Object(o) => o.values_mut().for_each(level_tab_subject),
        Value::Array(a) => a.iter_mut().for_each(level_tab_subject),
        _ => {}
    }
}
