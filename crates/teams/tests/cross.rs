//! A team across the two programs. The same scripted job (a plan, pieces done, a check that fails once and is put
//! right, a merge, an acceptance that asks for one more round, the second acceptance, the merge into the branch it began
//! from, the job cleared) is driven through the Python `Teams` and the Rust one, each on its own copy of the same
//! repository; then the rows each left (jobs, pieces, job_log, in the order they were written), what each told its
//! stand-in sessions, what its calls returned, and the git history each left (every commit's subject, tree, parents,
//! message and names; the refs; the worktrees; the checkout) are compared. What must differ between two runs is named
//! before the comparison: the job's random id, the temporary folder, the times, and the ids of commits (each commit is
//! named by its subject and tree, which are the same when the work is).
//!
//! The same is done for the pieces taken one by one: `clip`, `guess_check` on made-up repositories, `run_check`, `git`,
//! the workflows and skills read from files (the person's own first, odd numbers in a workflow), plans that can and
//! cannot be taken, and `_mine` on folders that are and are not the job's.
//!
//! It runs `python3` on reference/teams.py and kept.py, with the record pointed into a temporary folder. HOME is left
//! as it is, for both: git is run by both sides, and must read the same configuration on each.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use common::*;
use regex::Regex;
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use sturnus_store::py::{dumps, eq};
use sturnus_store::{Book, dicts};
use sturnus_teams::py::described;
use sturnus_teams::{Teams, clip_v, git as tgit, guess_check, run_check};

const DATES: [(&str, &str); 2] = [
    ("GIT_AUTHOR_DATE", "2026-01-02T03:04:05+0000"),
    ("GIT_COMMITTER_DATE", "2026-01-02T03:04:05+0000"),
];

const SCRIPT: &str = r##"
import importlib.machinery, importlib.util, json, os, subprocess, sys, time


def load(name, path):
    loader = importlib.machinery.SourceFileLoader(name, path)
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader(loader.name, loader))
    loader.exec_module(module)
    return module


here, mode, root, out = sys.argv[1:5]
sys.path.insert(0, os.path.join(here, 'tests'))
import standin  # noqa: E402,F401  (no test starts the real Zellij, nor an agent)
K = load('kept', os.path.join(here, 'kept.py'))
T = load('teams', os.path.join(here, 'teams.py'))
T.SETTLE = 0
DATES = {'GIT_AUTHOR_DATE': '2026-01-02T03:04:05+0000', 'GIT_COMMITTER_DATE': '2026-01-02T03:04:05+0000'}
CHECK = 'test ! -e broken && test -e base.txt'


def git(cwd, *a):
    return subprocess.run(['git', '-C', cwd, '-c', 'user.name=T', '-c', 'user.email=t@example.invalid', *a], check=True, capture_output=True, text=True,
                          env={**os.environ, **DATES}).stdout.strip()


class Stand:
    def __init__(self):
        self.made, self.told, self.state, self.stopped = [], [], {}, []

    def start(self, kind, cwd, prompt, title):
        sid = f's{len(self.made) + 1}'
        self.made.append({'id': sid, 'kind': kind, 'cwd': cwd, 'prompt': prompt, 'title': title})
        self.state[sid] = ('working', 0)
        return sid

    def say(self, sid, text):
        self.told.append([sid, text])
        self.state[sid] = ('working', 0)
        return True

    def standing(self, sid):
        return self.state.get(sid, ('gone', 0))

    def stop(self, sid):
        self.stopped.append(sid)
        self.state[sid] = ('stopped', self.state[sid][1])

    def end(self, sid):
        self.state[sid] = ('idle', time.time())

    def of(self, what):
        return next(s for s in reversed(self.made) if what in s['title'])


def job(repo):
    s = Stand()
    t = T.Teams(K.Book(f'{root}/sessions.db'), s.start, s.say, s.standing, s.stop, home=f'{root}/jobs', own=f'{root}/own')
    res = {}

    def states(jid):
        j = t.job(jid)
        return {'state': j['state'], 'pieces': {p['id']: p['state'] for p in j['pieces']}}

    def write(jid, name, v):
        with open(f'{t.dir(jid)}/{name}', 'w') as f:
            json.dump(v, f)

    def work(sid, files, message='done', rm=()):
        cwd = next(x['cwd'] for x in s.made if x['id'] == sid)
        for name, text in files.items():
            with open(f'{cwd}/{name}', 'w') as f:
                f.write(text)
        for name in rm:
            git(cwd, 'rm', '-q', name)
        git(cwd, 'add', '-A')
        git(cwd, 'commit', '-q', '-m', message)
        s.end(sid)

    def tick():
        t.tick(wait=True)

    jid, why = t.new(repo, 'add three things', 2, 'claude', CHECK, matter='m-1')
    res['jid'], res['new'] = jid, why
    tick()
    res['s0'] = states(jid)
    write(jid, 'PLAN.json', {'pieces': [{'id': 'p1', 'title': 'the first', 'brief': 'write one.txt', 'deps': []},
                                        {'id': 'p2', 'title': 'the second', 'brief': 'write two.txt', 'deps': ['p1']},
                                        {'id': 'p3', 'title': 'the third', 'brief': '  write three.txt\twith a tab\x07 and a bell  '}]})
    s.end(t.job(jid)['lead'])
    tick()
    res['s1'] = states(jid)
    work(s.of('p1')['id'], {'one.txt': '1\n'})
    work(s.of('p3')['id'], {'three.txt': '3\n', 'broken': 'x'})
    tick()
    res['s2'] = states(jid)
    work(s.of('p3')['id'], {}, 'fixed', rm=('broken',))
    tick()
    res['s3'] = states(jid)
    work(s.of('p2')['id'], {'two.txt': '2\n'})
    tick()
    res['s4'] = states(jid)
    write(jid, 'ACCEPT.json', {'ok': False, 'notes': ['four.txt is missing', 7], 'pieces': [{'title': 'the missing file', 'brief': 'write four.txt'}, {'title': '', 'brief': 'x'}]})
    s.end(s.of('验收')['id'])
    tick()
    res['s5'] = states(jid)
    work(s.of('p4')['id'], {'four.txt': '4\n'})
    tick()
    res['s6'] = states(jid)
    write(jid, 'ACCEPT.json', {'ok': True, 'notes': ['all four files are there'], 'pieces': []})
    s.end(s.of('验收')['id'])
    tick()
    res['s7'] = states(jid)
    res['merge'] = list(t.merge(jid))
    res['merge2'] = list(t.merge(jid))
    res['sessions'] = t.sessions(jid)
    res['job'] = t.job(jid)
    res['jobs'] = t.jobs()
    res['by_matter'] = [j['id'] for j in t.jobs(matter='m-1')] + [j['id'] for j in t.jobs(matter='none')]
    res['clear'] = t.clear(jid)
    res['made'], res['told'], res['stopped'] = s.made, s.told, s.stopped
    return res


def units():
    with open(f'{root}/input.json', encoding='utf-8') as f:
        inp = json.load(f)
    out = {}
    out['clip'] = [T.clip(v, n) for v, n in inp['clips']]
    out['guess'] = [T.guess_check(d) for d in inp['guess']]
    out['run'] = [list(T.run_check(cwd, c)) for cwd, c in inp['runs']]
    out['git'] = [list(T.git(cwd, *a)) for cwd, a in inp['gits']]
    out['slow_git'] = list(T.git(inp['repo'], *inp['slow_git'], timeout=1))
    s = Stand()
    t = T.Teams(K.Book(f'{root}/units.db'), s.start, s.say, s.standing, s.stop, home=f'{root}/plans', own=f'{root}/own')
    out['workflows'] = t.workflows()
    fills = {}
    for name in inp['fills']:
        try:
            f = t._fill({'workflow': name, 'goal': 'g', 'branch': 'b', 'base': '0123456789abcdef', 'check': 'c', 'id': 't-1'})
            fills[name] = {k: str(v) for k, v in f.items()}  # (what fills a blank is str() of it: the Rust's Fill holds that text)
        except Exception as e:
            fills[name] = f'{type(e).__name__}: {e}'
    out['fill'] = fills
    w = t.workflow('build')
    out['skills'] = {step: t.skill(w, step, **inp['fill']) for step in ('plan', 'piece', 'back', 'accept')}
    out['own_skill'] = t.skill({'skills': {'plan': 'mine.md'}}, 'plan', **inp['fill'])
    try:
        t.skill({'skills': {}}, 'plan')
    except Exception as e:
        out['no_skill'] = f'{type(e).__name__}: {e}'
    out['plans'] = [[name, *t._plan({'id': name}, {'max_pieces': 3})] for name in inp['plans']]
    out['mine'] = [t._mine({'branch': 'team-0123abcd', 'repo': inp['repo']}, path, branch) for path, branch in inp['mines']]
    return out


res = job(f'{root}/app') if mode == 'job' else units()
with open(out, 'w', encoding='utf-8') as f:
    json.dump(res, f, ensure_ascii=False)
"##;

fn python(dir: &Path, mode: &str) -> Value {
    let script = dir.join("cross.py");
    std::fs::write(&script, SCRIPT).unwrap();
    let out = dir.join(format!("{mode}.json"));
    let tmpdir = dir.join("state/tmp"); // (where standin.py puts its stand-ins: gone with the folder)
    std::fs::create_dir_all(&tmpdir).unwrap();
    let got = Command::new("python3")
        .args([
            "-I",
            "-B",
            "-c",
            "import sys; p = sys.argv[1]; sys.argv = sys.argv[1:]; exec(compile(open(p, encoding='utf-8').read(), p, 'exec'))",
        ])
        .arg(&script)
        .arg(reference())
        .arg(mode)
        .arg(dir)
        .arg(&out)
        .env("STURNUS_TASKS", dir.join("state/tasks.db"))
        .env("STURNUS_SESSIONS", dir.join("state/sessions.db"))
        .env("STURNUS_CONF", dir.join("state/config.json"))
        .env("STURNUS_CACHE", dir.join("state/cache"))
        .env("AMAIL_HOME", dir.join("state/amail"))
        .env("TMPDIR", &tmpdir)
        .env_remove("STURNUS_QUIET")
        .output()
        .expect("python3 is needed: the Python program is the measure");
    assert!(
        got.status.success(),
        "python3 failed:\n{}",
        String::from_utf8_lossy(&got.stderr)
    );
    serde_json::from_str(&std::fs::read_to_string(out).unwrap()).unwrap()
}

fn tmp() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix("sturnus-teams-cross-")
        .tempdir()
        .unwrap();
    let real = std::fs::canonicalize(dir.path()).unwrap();
    (dir, real)
}

fn dg(cwd: &str, args: &[&str]) -> String {
    git_env(cwd, args, &DATES)
}

/// The repository both sides begin from: the same bytes, the same dates, so the same commit.
fn repo_at(root: &Path) -> String {
    let repo = root.join("app").to_string_lossy().into_owned();
    std::fs::create_dir_all(&repo).unwrap();
    dg(&repo, &["init", "-q", "-b", "main"]);
    put(&format!("{repo}/base.txt"), "base\n");
    dg(&repo, &["add", "-A"]);
    dg(&repo, &["commit", "-q", "-m", "base"]);
    repo
}

/// The Python's job(), the same work in the same order.
fn job(root: &Path) -> Value {
    let root_s = root.to_string_lossy().into_owned();
    let repo = format!("{root_s}/app");
    let book = Arc::new(Book::new(Some(&root.join("sessions.db"))).unwrap());
    let stand = Arc::new(Stand::default());
    let t = Arc::new(teams_on(
        &book,
        &stand,
        &format!("{root_s}/jobs"),
        &format!("{root_s}/own"),
    ));
    t.settle.store(0, Ordering::SeqCst);
    let mut res = Map::new();
    let states = |jid: &str| {
        let j = t.job(jid).unwrap().unwrap();
        let ps: Map<String, Value> = pieces(&j)
            .iter()
            .map(|p| (s(p, "id").to_string(), json!(s(p, "state"))))
            .collect();
        json!({"state": s(&j, "state"), "pieces": ps})
    };
    let write = |jid: &str, name: &str, v: Value| {
        put(&format!("{}/{name}", t.dir(jid)), &dumps(&v, true));
    };
    let work = |sid: &str, files: &[(&str, &str)], message: &str, rm: &[&str]| {
        let cwd = stand.made().into_iter().find(|x| x.id == sid).unwrap().cwd;
        for (name, text) in files {
            put(&format!("{cwd}/{name}"), text);
        }
        for name in rm {
            dg(&cwd, &["rm", "-q", name]);
        }
        dg(&cwd, &["add", "-A"]);
        dg(&cwd, &["commit", "-q", "-m", message]);
        stand.end(sid);
    };
    let tick = || t.tick(None, true).unwrap();

    let (jid, why) = t
        .new(
            &repo,
            &json!("add three things"),
            &json!(2),
            "claude",
            &json!(CHECK),
            "m-1",
            "build",
            None,
        )
        .unwrap();
    let jid = jid.unwrap();
    res.insert("jid".into(), json!(jid));
    res.insert("new".into(), json!(why));
    tick();
    res.insert("s0".into(), states(&jid));
    write(
        &jid,
        "PLAN.json",
        json!({"pieces": [{"id": "p1", "title": "the first", "brief": "write one.txt", "deps": []},
                          {"id": "p2", "title": "the second", "brief": "write two.txt", "deps": ["p1"]},
                          {"id": "p3", "title": "the third", "brief": "  write three.txt\twith a tab\u{7} and a bell  "}]}),
    );
    stand.end(s_lead(&t, &jid).as_str());
    tick();
    res.insert("s1".into(), states(&jid));
    work(&stand.of("p1").id, &[("one.txt", "1\n")], "done", &[]);
    work(
        &stand.of("p3").id,
        &[("three.txt", "3\n"), ("broken", "x")],
        "done",
        &[],
    );
    tick();
    res.insert("s2".into(), states(&jid));
    work(&stand.of("p3").id, &[], "fixed", &["broken"]);
    tick();
    res.insert("s3".into(), states(&jid));
    work(&stand.of("p2").id, &[("two.txt", "2\n")], "done", &[]);
    tick();
    res.insert("s4".into(), states(&jid));
    write(
        &jid,
        "ACCEPT.json",
        json!({"ok": false, "notes": ["four.txt is missing", 7], "pieces": [{"title": "the missing file", "brief": "write four.txt"}, {"title": "", "brief": "x"}]}),
    );
    stand.end(&stand.of("验收").id);
    tick();
    res.insert("s5".into(), states(&jid));
    work(&stand.of("p4").id, &[("four.txt", "4\n")], "done", &[]);
    tick();
    res.insert("s6".into(), states(&jid));
    write(
        &jid,
        "ACCEPT.json",
        json!({"ok": true, "notes": ["all four files are there"], "pieces": []}),
    );
    stand.end(&stand.of("验收").id);
    tick();
    res.insert("s7".into(), states(&jid));
    let pair = |(ok, why): (bool, String)| json!([ok, why]);
    res.insert("merge".into(), pair(t.merge(&jid).unwrap()));
    res.insert("merge2".into(), pair(t.merge(&jid).unwrap()));
    res.insert("sessions".into(), Value::Object(t.sessions(&jid).unwrap()));
    res.insert("job".into(), Value::Object(t.job(&jid).unwrap().unwrap()));
    res.insert(
        "jobs".into(),
        Value::Array(
            t.jobs(None, None)
                .unwrap()
                .into_iter()
                .map(Value::Object)
                .collect(),
        ),
    );
    let ids = |rows: Vec<sturnus_store::Row>| -> Vec<Value> {
        rows.iter().map(|j| json!(s(j, "id"))).collect()
    };
    let mut by = ids(t.jobs(Some("m-1"), None).unwrap());
    by.extend(ids(t.jobs(Some("none"), None).unwrap()));
    res.insert("by_matter".into(), Value::Array(by));
    res.insert("clear".into(), json!(t.clear(&jid).unwrap()));
    res.insert(
        "made".into(),
        Value::Array(
            stand.made()
                .iter()
                .map(|m| json!({"id": m.id, "kind": m.kind, "cwd": m.cwd, "prompt": m.prompt, "title": m.title}))
                .collect(),
        ),
    );
    res.insert(
        "told".into(),
        Value::Array(stand.told().iter().map(|(a, b)| json!([a, b])).collect()),
    );
    res.insert("stopped".into(), json!(stand.stopped()));
    Value::Object(res)
}

fn s_lead(t: &Teams, jid: &str) -> String {
    s(&t.job(jid).unwrap().unwrap(), "lead").to_string()
}

/// What may differ between two runs of the same work, named: commits by their subject and tree, the job's id, the
/// temporary folder, and the times.
struct Names {
    commits: BTreeMap<String, String>,
    jid: String,
    root: String,
}

static SHA40: std::sync::LazyLock<Regex> =
    std::sync::LazyLock::new(|| Regex::new(r"[0-9a-f]{40}").unwrap());

impl Names {
    fn of(repo: &str, jid: &str, root: &Path) -> Names {
        let mut commits = BTreeMap::new();
        let all = tgit(
            repo,
            &[
                "cat-file",
                "--batch-all-objects",
                "--batch-check=%(objectname) %(objecttype)",
            ],
        )
        .1;
        for line in all.lines() {
            if let Some(sha) = line.strip_suffix(" commit") {
                let (_, label) = tgit(repo, &["log", "-1", "--format=%s|%T", sha]);
                commits.insert(sha.to_string(), format!("<{label}>"));
            }
        }
        Names {
            commits,
            jid: jid.trim_start_matches("t-").to_string(),
            root: root.to_string_lossy().into_owned(),
        }
    }

    fn text(&self, s: &str) -> String {
        let s = SHA40.replace_all(s, |m: &regex::Captures<'_>| {
            self.commits
                .get(&m[0])
                .cloned()
                .unwrap_or_else(|| m[0].to_string())
        });
        s.replace(&self.root, "ROOT").replace(&self.jid, "JID")
    }

    fn value(&self, v: &Value, key: &str) -> Value {
        match v {
            Value::String(x) => Value::String(self.text(x)),
            Value::Number(_) if ["made", "at", "lead_at"].contains(&key) => json!("T"),
            Value::Array(a) => Value::Array(a.iter().map(|x| self.value(x, key)).collect()),
            Value::Object(o) => Value::Object(
                o.iter()
                    .map(|(k, x)| (self.text(k), self.value(x, k)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }
}

/// The rows a side left, in the order they were written, and the tables as made.
fn rows(db: &Path) -> Value {
    let c = Connection::open(db).unwrap();
    let mut out = Map::new();
    for t in ["jobs", "pieces", "job_log"] {
        let r = dicts(&c, &format!("SELECT * FROM {t} ORDER BY rowid"), []).unwrap();
        out.insert(
            t.into(),
            Value::Array(r.into_iter().map(Value::Object).collect()),
        );
    }
    let schema = dicts(
        &c,
        "SELECT type, name, sql FROM sqlite_master WHERE tbl_name IN ('jobs', 'pieces', 'job_log') ORDER BY name",
        [],
    )
    .unwrap();
    out.insert(
        "schema".into(),
        Value::Array(schema.into_iter().map(Value::Object).collect()),
    );
    Value::Object(out)
}

/// The git history a side left: every commit (subject and tree, its parents, its message and names), the refs, the
/// worktrees, what the checkout holds.
fn history(repo: &str, n: &Names) -> Value {
    let mut commits: Vec<String> = n
        .commits
        .keys()
        .map(|sha| {
            let (_, info) = tgit(
                repo,
                &[
                    "log",
                    "-1",
                    "--format=%P%x00%an <%ae> / %cn <%ce>%x00%B",
                    sha,
                ],
            );
            n.text(&format!("{} <- {info}", n.commits[sha]))
        })
        .collect();
    commits.sort();
    json!({
        "commits": commits,
        "refs": n.text(&tgit(repo, &["for-each-ref", "--format=%(refname) %(objectname)"]).1),
        "worktrees": n.text(&tgit(repo, &["worktree", "list", "--porcelain"]).1),
        "checkout": n.text(&tgit(repo, &["ls-tree", "-r", "HEAD"]).1),
        "status": tgit(repo, &["status", "--porcelain"]).1,
        "head": tgit(repo, &["symbolic-ref", "--short", "HEAD"]).1,
    })
}

#[track_caller]
fn same(what: &str, a: &Value, b: &Value) {
    if eq(a, b) {
        return;
    }
    if let (Value::Object(x), Value::Object(y)) = (a, b) {
        for (k, v) in x {
            let w = y.get(k).unwrap_or(&Value::Null);
            assert!(eq(v, w), "{what}.{k} differs:\n python: {v}\n   rust: {w}");
        }
        panic!(
            "{what}: keys differ: python {:?}, rust {:?}",
            x.keys().collect::<Vec<_>>(),
            y.keys().collect::<Vec<_>>()
        );
    }
    if let (Value::Array(x), Value::Array(y)) = (a, b) {
        for (i, (v, w)) in x.iter().zip(y).enumerate() {
            assert!(eq(v, w), "{what}[{i}] differs:\n python: {v}\n   rust: {w}");
        }
        panic!(
            "{what}: lengths differ: python {}, rust {}",
            x.len(),
            y.len()
        );
    }
    panic!("{what} differs:\n python: {a}\n   rust: {b}");
}

#[test]
fn the_same_job_leaves_the_same_rows_log_and_history_in_both_programs() {
    let (_py_dir, py_root) = tmp();
    let (_rs_dir, rs_root) = tmp();
    let py_repo = repo_at(&py_root);
    let rs_repo = repo_at(&rs_root);
    assert_eq!(
        dg(&py_repo, &["rev-parse", "HEAD"]),
        dg(&rs_repo, &["rev-parse", "HEAD"])
    );

    let py = python(&py_root, "job");
    let rs = job(&rs_root);
    let (pn, rn) = (
        Names::of(&py_repo, py["jid"].as_str().unwrap(), &py_root),
        Names::of(&rs_repo, rs["jid"].as_str().unwrap(), &rs_root),
    );

    // (the job went the whole way, as scripted: else the comparison would be of less than it seems)
    assert_eq!(rs["s7"]["state"], "done", "{}", rs["s7"]);
    assert_eq!(rs["merge"], json!([true, ""]));
    assert_eq!(rs["told"].as_array().unwrap().len(), 1, "{}", rs["told"]);
    assert_eq!(rs["s5"]["pieces"]["p4"], "doing");

    let (py_res, rs_res) = (pn.value(&py, ""), rn.value(&rs, ""));
    same("results", &py_res, &rs_res);
    let (py_rows, rs_rows) = (
        pn.value(&rows(&py_root.join("sessions.db")), ""),
        rn.value(&rows(&rs_root.join("sessions.db")), ""),
    );
    same("rows", &py_rows, &rs_rows);
    same("history", &history(&py_repo, &pn), &history(&rs_repo, &rn));
}

fn unit_inputs(root: &Path) -> Value {
    let r = root.to_string_lossy().into_owned();
    // (made-up repositories, each saying its check another way)
    type Files<'a> = Vec<(&'a str, &'a [u8])>;
    // (read as json.loads reads it: a NaN, the escape of a lone surrogate, nesting deeper than 128)
    let deep = format!(
        r#"{{"scripts": {{"test": "jest"}}, "d": {}{}}}"#,
        "[".repeat(300),
        "]".repeat(300)
    );
    let guess: Vec<(&str, Files<'_>)> = vec![
        (
            "npm-nan",
            vec![
                (
                    "package.json",
                    br#"{"scripts": {"test": "jest"}, "n": NaN}"#,
                ),
                ("go.mod", b"module x"),
            ],
        ),
        (
            "npm-surrogate",
            vec![("package.json", br#"{"scripts": {"check": "\ud800"}}"#)],
        ),
        ("npm-deep", vec![("package.json", deep.as_bytes())]),
        ("empty", vec![]),
        (
            "shell",
            vec![("scripts/check.sh", b"true"), ("Makefile", b"check:\n")],
        ),
        (
            "make-test",
            vec![("Makefile", b"check := 1\ntest:\n\ttrue\n")],
        ),
        (
            "make-crlf",
            vec![("Makefile", b"all:\r\ncheck :\r\n\ttrue\r\n")],
        ),
        ("make-cr", vec![("Makefile", b"x\rtest:\r")]),
        ("make-bytes", vec![("Makefile", b"\xff\xfe\ncheck:\n")]),
        ("make-none", vec![("Makefile", b"build:\n\tcc\n checks:\n")]),
        ("make-dir", vec![("Makefile/x", b"")]),
        (
            "npm-check",
            vec![(
                "package.json",
                br#"{"scripts": {"check": "node c.js", "test": "x"}}"#,
            )],
        ),
        (
            "npm-default",
            vec![
                (
                    "package.json",
                    br#"{"scripts": {"test": "echo \"Error: no test specified\" && exit 1"}}"#,
                ),
                ("go.mod", b"module x"),
            ],
        ),
        (
            "npm-test",
            vec![("package.json", br#"{"scripts": {"test": "jest"}}"#)],
        ),
        (
            "npm-odd",
            vec![
                ("package.json", br#"{"scripts": ["check"]}"#),
                ("Cargo.toml", b""),
            ],
        ),
        (
            "npm-null",
            vec![("package.json", b"null"), ("Package.swift", b"")],
        ),
        (
            "npm-broken",
            vec![("package.json", b"{"), ("pytest.ini", b"")],
        ),
        ("conftest", vec![("conftest.py", b"")]),
        ("unittest", vec![("tests/test_a.py", b"")]),
        (
            "tests-other",
            vec![("tests/a_test.py", b""), ("tests/test_b.txt", b"")],
        ),
    ];
    let mut dirs = Vec::new();
    for (name, files) in guess {
        let d = root.join("guess").join(name);
        std::fs::create_dir_all(&d).unwrap();
        for (f, bytes) in files {
            let p = d.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, bytes).unwrap();
        }
        dirs.push(d.to_string_lossy().into_owned());
    }
    // (the person's own workflows and skills)
    let own = root.join("own");
    std::fs::create_dir_all(own.join("workflows")).unwrap();
    std::fs::create_dir_all(own.join("skills")).unwrap();
    let skills = r#""skills": {"plan": "plan.md", "piece": "piece.md", "back": "back.md", "accept": "accept.md"}"#;
    for (name, more) in [
        ("odd1", r#", "max_pieces": "7", "name": "Odd 一""#),
        ("odd2", r#", "max_pieces": 5.9, "about_en": "five""#),
        ("odd3", r#", "max_pieces": true"#),
        ("odd4", r#", "max_pieces": "x""#),
        ("odd5", r#", "max_pieces": [1]"#),
        ("odd6", r#", "max_pieces": " ١٢ ""#),
        ("odd7", r#", "max_pieces": 0"#),
        ("nan", r#", "x": NaN, "y": "\ud800", "name": "N""#), // (read as json.loads reads it)
    ] {
        put(
            &own.join(format!("workflows/{name}.json")).to_string_lossy(),
            &format!("{{{skills}{more}}}"),
        );
    }
    put(
        &own.join("workflows/.json").to_string_lossy(),
        &format!("{{{skills}}}"),
    );
    put(
        &own.join("workflows/noskills.json").to_string_lossy(),
        r#"{"name": "x"}"#,
    );
    put(&own.join("workflows/notjson.json").to_string_lossy(), "{");
    put(&own.join("workflows/README.md").to_string_lossy(), "{}");
    std::fs::write(
        own.join("skills/mine.md"),
        "Mine:\r\n{{goal}} on {{branch}}\rleft: {{unknown}} {{ goal }} {{{goal}}} {{max_pieces}}\r\n",
    )
    .unwrap();
    // (plans, some that can be taken and some that cannot)
    let plans: Vec<(&str, Vec<u8>)> = vec![
        ("good", br#"{"pieces": [{"id": "p1", "title": "  a\u0000 long\ttitle with \u001b[31m colour  ", "brief": "\t  keep\ttabs\nand lines\u0007\u007f\r\n  ", "deps": [], "x": 1}, {"id": "p2", "title": "two", "brief": "b", "deps": [1, "p1", null]}]}"#.to_vec()),
        ("arabic", "{\"pieces\": [{\"id\": \"p١\", \"title\": \"t\", \"brief\": \"b\"}]}".as_bytes().to_vec()),
        ("many", br#"{"pieces": [{"id": "p1", "title": "a", "brief": "b"}, {"id": "p2", "title": "a", "brief": "b"}, {"id": "p3", "title": "a", "brief": "b"}, {"id": "p4", "title": "a", "brief": "b"}]}"#.to_vec()),
        ("numbers", br#"{"pieces": [{"id": "p1", "title": 5, "brief": 1.5}, {"id": "p2", "title": ["a", 1, null, true], "brief": {"a": "it's", "b": [2.0]}}]}"#.to_vec()),
        ("notlist", br#"{"pieces": {"id": "p1"}}"#.to_vec()),
        ("notdict", br#"{"pieces": ["p1"]}"#.to_vec()),
        ("self", br#"{"pieces": [{"id": "p1", "title": "a", "brief": "b", "deps": ["p1"]}]}"#.to_vec()),
        ("long-id", br#"{"pieces": [{"id": "p1000", "title": "a", "brief": "b"}]}"#.to_vec()),
        ("id-number", br#"{"pieces": [{"id": 1, "title": "a", "brief": "b"}]}"#.to_vec()),
        ("list", br#"[{"pieces": []}]"#.to_vec()),
        ("bytes", b"{\"pieces\": [{\"id\": \"p1\", \"title\": \"a\xffb\", \"brief\": \"b\"}]}".to_vec()),
        ("blank", br#"{"pieces": [{"id": "p1", "title": "   ", "brief": "b"}]}"#.to_vec()),
        ("chain", br#"{"pieces": [{"id": "p3", "title": "c", "brief": "b", "deps": ["p2"]}, {"id": "p2", "title": "b", "brief": "b", "deps": ["p1"]}, {"id": "p1", "title": "a", "brief": "b"}]}"#.to_vec()),
        ("bom", b"\xef\xbb\xbf{\"pieces\": [{\"id\": \"p1\", \"title\": \"a\", \"brief\": \"b\"}]}".to_vec()),
        // (read as json.loads reads it)
        ("nan", br#"{"pieces": [{"id": "p1", "title": "a", "brief": "b", "x": NaN, "y": "\udc00"}], "cost": -Infinity}"#.to_vec()),
        ("missing", Vec::new()),
    ];
    let mut names = Vec::new();
    for (name, bytes) in &plans {
        let d = root.join("plans").join(name);
        std::fs::create_dir_all(&d).unwrap();
        if !bytes.is_empty() {
            std::fs::write(d.join("PLAN.json"), bytes).unwrap();
        }
        names.push(name.to_string());
    }
    // (folders that are and are not a job's worktree: the checkout itself on a branch of the job's name, with a plain
    // folder where that branch's worktree would be; a worktree the job would have made; a link to it)
    let repo = repo_at(&root.join("units"));
    let repo = {
        let to = root.join("units-repo");
        std::fs::rename(&repo, &to).unwrap();
        to.to_string_lossy().into_owned()
    };
    dg(&repo, &["checkout", "-q", "-b", "team-0123abcd-p1"]);
    let plain = format!("{repo}/.claude/worktrees/team-0123abcd-p1");
    std::fs::create_dir_all(&plain).unwrap();
    let made = format!("{repo}/.claude/worktrees/team-0123abcd-p2");
    dg(
        &repo,
        &["worktree", "add", "-q", "-b", "team-0123abcd-p2", &made],
    );
    let link = format!("{r}/link-to-p2");
    std::os::unix::fs::symlink(&made, &link).unwrap();
    let checks = root.join("checks");
    std::fs::create_dir_all(&checks).unwrap();
    let c = checks.to_string_lossy().into_owned();
    json!({
        "clips": [["plain", 10], ["  a\u{0}b\tc\u{1b}[31m  d\u{7f} ", 100], ["一二三四五", 4], ["abc", 3], ["abcd", 3], ["", 5], [null, 5], [0, 5], [5, 5], [1.5, 5], [true, 5], [false, 5],
                  [["a", 1, null, {"k": "it's \"q\""}], 100], [{"a": [1.0, 2]}, 100], ["\u{3000}全角\u{2028}行\u{85}x\u{1c}y", 20], ["x".repeat(30), 12]],
        "guess": dirs,
        "runs": [[c, "true"], [c, "exit 3"], [c, "printf 'a\\377b\\r\\nc'"], [c, "echo out; echo err >&2; exit 1"],
                 [c, "i=0; while [ $i -lt 900 ]; do printf '%s ' $i; i=$((i+1)); done"], [c, "test \"$AMAIL_SKIP\" = 1"],
                 [c, "printf '  padded  \\n\\n'"], [c, "kill -9 $$"], [c, "printf '一二三'; printf 'x' >&2"], [format!("{r}/no-such-folder"), "true"]],
        "gits": [[repo, ["rev-parse", "--verify", "-q", "HEAD^{commit}"]], [repo, ["symbolic-ref", "--short", "-q", "HEAD"]],
                 [repo, ["rev-parse", "--verify", "nope"]], [format!("{r}/no-such-folder"), ["status"]], [repo, ["status", "--porcelain"]]],
        "slow_git": ["-c", "alias.slow=!sleep 3", "slow"],
        "fills": ["build", "odd1", "odd2", "odd3", "odd4", "odd5", "odd6", "odd7", "gone"],
        "fill": {"goal": "the goal\r\nin two lines", "branch": "team-0123abcd", "base": "0123456789ab", "check": "make check", "jobdir": "/j/t-1",
                 "pieces": "- p1: a\n- p2: b", "id": "p1", "title": "T", "brief": "B {{goal}}", "piece_branch": "team-0123abcd-p1", "note": "",
                 "why": "W", "output": "O\nO", "max_pieces": "12"},
        "plans": names,
        "mines": [[plain, "team-0123abcd-p1"], [made, "team-0123abcd-p2"], [link, "team-0123abcd-p2"], ["", "team-0123abcd-p2"],
                  [made, "team-0123abcd-p3"], [made, "other"], [format!("{r}/nothing"), "team-0123abcd-p2"]],
        "repo": repo,
    })
}

/// The Python's units(), the same calls.
fn units(root: &Path, inp: &Value) -> Value {
    let r = root.to_string_lossy().into_owned();
    let a = |v: &Value| v.as_array().unwrap().clone();
    let st = |v: &Value| v.as_str().unwrap().to_string();
    let mut out = Map::new();
    out.insert(
        "clip".into(),
        a(&inp["clips"])
            .iter()
            .map(|x| json!(clip_v(&x[0], x[1].as_u64().unwrap() as usize)))
            .collect(),
    );
    out.insert(
        "guess".into(),
        a(&inp["guess"])
            .iter()
            .map(|d| json!(guess_check(&st(d))))
            .collect(),
    );
    out.insert(
        "run".into(),
        a(&inp["runs"])
            .iter()
            .map(|x| {
                let (ok, said) = run_check(&st(&x[0]), &st(&x[1]), sturnus_teams::CHECK_SECONDS);
                json!([ok, said])
            })
            .collect(),
    );
    out.insert(
        "git".into(),
        a(&inp["gits"])
            .iter()
            .map(|x| {
                let args: Vec<String> = a(&x[1]).iter().map(st).collect();
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                let (code, said) = tgit(&st(&x[0]), &args);
                json!([code, said])
            })
            .collect(),
    );
    let slow: Vec<String> = a(&inp["slow_git"]).iter().map(st).collect();
    let slow: Vec<&str> = slow.iter().map(String::as_str).collect();
    let (code, said) = sturnus_teams::git_timeout(&st(&inp["repo"]), &slow, 1);
    out.insert("slow_git".into(), json!([code, said]));
    let book = Arc::new(Book::new(Some(&root.join("units.db"))).unwrap());
    let stand = Arc::new(Stand::default());
    let t = teams_on(&book, &stand, &format!("{r}/plans"), &format!("{r}/own"));
    out.insert("workflows".into(), Value::Object(t.workflows()));
    let mut fills = Map::new();
    for name in a(&inp["fills"]) {
        let j = json!({"workflow": name, "goal": "g", "branch": "b", "base": "0123456789abcdef", "check": "c", "id": "t-1"});
        let v = match t._fill(j.as_object().unwrap(), &[]) {
            Ok(f) => json!(f),
            Err(e) => json!(described(&e)),
        };
        fills.insert(st(&name), v);
    }
    out.insert("fill".into(), Value::Object(fills));
    let fill: sturnus_teams::Fill = inp["fill"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), st(v)))
        .collect();
    let w = t.workflow("build").unwrap();
    let skills: Map<String, Value> = ["plan", "piece", "back", "accept"]
        .iter()
        .map(|step| (step.to_string(), json!(t.skill(&w, step, &fill).unwrap())))
        .collect();
    out.insert("skills".into(), Value::Object(skills));
    let mine = json!({"skills": {"plan": "mine.md"}});
    out.insert(
        "own_skill".into(),
        json!(t.skill(mine.as_object().unwrap(), "plan", &fill).unwrap()),
    );
    let none = json!({"skills": {}});
    out.insert(
        "no_skill".into(),
        json!(described(
            &t.skill(none.as_object().unwrap(), "plan", &Default::default())
                .unwrap_err()
        )),
    );
    let cap = json!({"max_pieces": 3});
    out.insert(
        "plans".into(),
        a(&inp["plans"])
            .iter()
            .map(|name| {
                let j = json!({"id": name});
                let (got, why) = t._plan(j.as_object().unwrap(), cap.as_object().unwrap()).unwrap();
                let got = got.map_or(Value::Null, |ps| {
                    ps.iter()
                        .map(|p| json!({"id": p.id, "title": p.title, "brief": p.brief, "deps": p.deps}))
                        .collect()
                });
                json!([name, got, why])
            })
            .collect(),
    );
    let j = json!({"branch": "team-0123abcd", "repo": inp["repo"]});
    out.insert(
        "mine".into(),
        a(&inp["mines"])
            .iter()
            .map(|x| json!(t._mine(j.as_object().unwrap(), &st(&x[0]), &st(&x[1]))))
            .collect(),
    );
    Value::Object(out)
}

#[test]
fn the_pieces_one_by_one_answer_as_the_python_s_do() {
    let (_dir, root) = tmp();
    let inp = unit_inputs(&root);
    put(
        &root.join("input.json").to_string_lossy(),
        &serde_json::to_string(&inp).unwrap(),
    );
    let rs = units(&root, &inp);
    let py = python(&root, "units");
    // (what the comparison rests on is there: a plain folder in a checkout on the job's branch is not its worktree)
    assert_eq!(
        rs["mine"],
        json!([false, true, false, false, false, false, false])
    );
    assert!(
        rs["slow_git"][1]
            .as_str()
            .unwrap()
            .ends_with("'slow']' timed out after 1 seconds"),
        "{}",
        rs["slow_git"]
    );
    for k in py.as_object().unwrap().keys() {
        same(k, &py[k], &rs[k]);
    }
    same("units", &py, &rs);
}
