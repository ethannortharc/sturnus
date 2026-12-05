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
        was = S.time.sleep

        def stop(n):
            raise Stop()
        S.time.sleep = stop
        try:
            P.facts_loop(deck)
        except Stop:
            pass
        finally:
            S.time.sleep = was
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
                use_("Bash", json!({"command": "cd lib && git -C ../app status; (pushd 'notes/sub' && ls)", "working_directory": "app"})),
                use_("Grep", json!({"path": "~/src/software/workspace/lib"})),
                use_("Glob", json!({"target_directory": "/nowhere/at/all"})),
                use_("NotebookEdit", json!({"notebook_path": "lib/n.ipynb"})),
                use_("Bash", json!({"command": ["cd", "app"]})),
                use_("Other", json!({"file_path": "app/x"})),
                json!({"type": "text", "text": "tool_use"}),
            ]),
            said(vec![use_("Write", json!({"file_path": "app/.claude/worktrees/feat/x.rs"}))]),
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
    let rust = rust_side(&plan, &r);
    same(&plan, &py_side, &rust);
}
