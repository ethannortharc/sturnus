//! addons across the two programs. The same addon.json files are read by both and what they say, or why not, is
//! compared word for word; the same folder is added by both and the copies compared file by file (modes, times,
//! contents, what is left out) with the settings each wrote; the same actions are taken by both on an add-on of their
//! own, in both languages, and what they answer and what the page is given (`view`) compared byte for byte; and the
//! events amail's real hook (the Python one) leaves are what the Rust hands the add-on.
//!
//! It runs `python3` on reference/sturnus (as its tests/test_addons.py loads it, with its tests/standin.py), in a
//! temporary folder with HOME, the settings, the mailbox and the add-ons pointed into it.

mod common;

use std::collections::BTreeMap;
use std::io::Write;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use common::{PROGRAM, config_of, manifest, reference, save_config_of, tx};
use serde_json::{Value, json};
use sturnus_addons::py::dumps;
use sturnus_addons::{Addons, Setup, TIMES, add, read};
use sturnus_base::lang::lang_now;
use sturnus_base::{Lang, with_lang};

const DRIVER: &str = r#"
import importlib.machinery, importlib.util, json, os, sys
here = sys.argv[1]
sys.path.insert(0, os.path.join(here, 'tests'))
import standin  # noqa: F401  (no test starts the real Zellij)


def load(name):
    loader = importlib.machinery.SourceFileLoader(name, os.path.join(here, name))
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader(name, loader))
    loader.exec_module(module)
    return module


S = load('sturnus')
AD = S.AD
mode, arg = sys.argv[2], json.loads(sys.stdin.read())
if mode == 'read':
    out = [list(AD.read(f)) for f in arg]
elif mode == 'add':
    out = [list(AD.add(f)) for f in arg] + [S.config().get('addons')]
elif mode == 'acts':
    out = []
    a = AD.Addons(lambda text, ok=True: out.append(['note', text, ok]), lambda: None, S.lang_now)
    for lang, b in arg:
        S._REQ.lang = lang
        out.append(list(a.act(b)))
    S._REQ.lang = 'zh'
    out.append(a.view())
elif mode == 'hook':
    for kind, ev, p in arg:
        S.A.addons(kind, ev, p)
    out = None
print(json.dumps(out, ensure_ascii=False))
"#;

/// A side of the comparison: its own settings, mailbox, add-ons folder, and the made-up add-on's notes (`keep`).
struct Side {
    root: PathBuf,
}

impl Side {
    fn new(root: &Path, name: &str) -> Side {
        let root = root.join(name);
        for d in ["keep", "conf", "mail", "home", "tmp"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        Side { root }
    }

    fn setup(&self) -> Arc<Setup> {
        let conf = self.root.join("conf/config.json");
        Arc::new(Setup {
            amail: self.root.join("mail"),
            tx: tx(),
            config: config_of(conf.clone()),
            save_config: save_config_of(conf),
            home: self.root.join("addons"),
            times: Mutex::new(TIMES),
        })
    }

    /// What the Python driver gives for MODE and ARG, run with this side's folders.
    fn python(&self, mode: &str, arg: &Value) -> Value {
        let r = &self.root;
        let mut p = Command::new("python3")
            .arg("-c")
            .arg(DRIVER)
            .arg(reference())
            .arg(mode)
            .env("HOME", r.join("home"))
            .env("TMPDIR", r.join("tmp"))
            .env("STURNUS_CONF", r.join("conf/config.json"))
            .env("STURNUS_CACHE", r.join("cache"))
            .env("AMAIL_HOME", r.join("mail"))
            .env("STURNUS_TASKS", r.join("tasks.db"))
            .env("AMAIL_CLAUDE_SESSIONS", r.join("none"))
            .env("AMAIL_NAME", "addons-test")
            .env("STURNUS_ADDONS", r.join("addons"))
            .env("ZELLIJ_SOCKET_DIR", r.join("zellij"))
            .env("TMUX_TMPDIR", r.join("tmux"))
            .env_remove("STURNUS_QUIET")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("python3");
        p.stdin
            .take()
            .unwrap()
            .write_all(dumps(arg, false).as_bytes())
            .unwrap();
        let out = p.wait_with_output().unwrap();
        assert!(out.status.success(), "python3 failed");
        serde_json::from_slice(&out.stdout).unwrap()
    }
}

fn root() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix("sturnus-addons-cross-")
        .tempdir()
        .unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    (dir, root)
}

/// A folder holding the made-up program and the addon.json given (as raw bytes when it is a string).
fn folder(root: &Path, name: &str, m: &Value) -> String {
    let d = root.join("src").join(name);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("run.py"), PROGRAM).unwrap();
    std::fs::set_permissions(d.join("run.py"), std::fs::Permissions::from_mode(0o755)).unwrap();
    match m {
        Value::String(raw) => std::fs::write(d.join("addon.json"), raw).unwrap(),
        m => std::fs::write(d.join("addon.json"), dumps(m, true)).unwrap(),
    }
    d.to_string_lossy().into_owned()
}

fn with(change: Value) -> Value {
    let mut m = manifest();
    for (k, v) in change.as_object().unwrap() {
        if v.is_null() {
            m.as_object_mut().unwrap().shift_remove(k);
        } else {
            m[k] = v.clone();
        }
    }
    m
}

fn rust_read(f: &str) -> Value {
    match read(Path::new(f)) {
        Ok(m) => json!([m, null]),
        Err(why) => json!([null, why]),
    }
}

#[test]
fn what_an_addon_json_says_or_why_not_is_said_alike() {
    let (_d, root) = root();
    let side = Side::new(&root, "py");
    let long = "长".repeat(600);
    let mut cases: Vec<String> = vec![
        folder(&root, "plain", &manifest()),
        folder(
            &root,
            "odd",
            &with(
                json!({"version": 1.2, "name": {"zh": "", "en": "E"}, "about": long,
                         "events": ["turn_end", "turn_end", "session_start"],
                         "tasks": [{"id": "a1", "every": 60}, {"id": "b-2", "every": 604800, "name": 5, "about": {"zh": "关于"}}],
                         "settings": [{"id": "k1"}, {"id": "k2", "kind": "secret", "hint": 1.5, "name": {"en": "Key"}}]}),
            ),
        ),
        folder(&root, "v-true", &with(json!({"version": true}))),
        folder(&root, "v-list", &with(json!({"version": [1, "a"]}))),
        folder(&root, "v-long", &with(json!({"version": "x".repeat(30)}))),
        folder(
            &root,
            "no-name",
            &with(json!({"name": null, "about": null})),
        ),
        folder(&root, "list", &json!([1])),
        folder(&root, "id-none", &with(json!({"id": null}))),
        folder(&root, "id-bad", &with(json!({"id": "Bad"}))),
        folder(
            &root,
            "id-long",
            &with(json!({"id": format!("a{}", "b".repeat(31))})),
        ),
        folder(&root, "api-none", &with(json!({"api": null}))),
        folder(&root, "api-text", &with(json!({"api": "1"}))),
        folder(&root, "api-float", &with(json!({"api": 1.0}))),
        folder(&root, "api-2", &with(json!({"api": 2}))),
        folder(&root, "api-true", &with(json!({"api": true}))),
        folder(&root, "api-dict", &with(json!({"api": {"v": [1, null]}}))),
        folder(&root, "run-none", &with(json!({"run": null}))),
        folder(&root, "run-empty", &with(json!({"run": ""}))),
        folder(&root, "run-abs", &with(json!({"run": "/bin/sh"}))),
        folder(&root, "run-up", &with(json!({"run": "a/../run.py"}))),
        folder(&root, "run-back", &with(json!({"run": "a\\..\\run.py"}))),
        folder(&root, "run-gone", &with(json!({"run": "gone.py"}))),
        folder(&root, "events-text", &with(json!({"events": "turn_end"}))),
        folder(&root, "events-num", &with(json!({"events": [1]}))),
        folder(&root, "tasks-num", &with(json!({"tasks": [1]}))),
        folder(&root, "tasks-dict", &with(json!({"tasks": {"a": 1}}))),
        folder(&root, "tasks-text", &with(json!({"tasks": "ab"}))),
        folder(
            &root,
            "every-none",
            &with(json!({"tasks": [{"id": "scan"}]})),
        ),
        folder(
            &root,
            "every-59",
            &with(json!({"tasks": [{"id": "scan", "every": 59}]})),
        ),
        folder(
            &root,
            "every-true",
            &with(json!({"tasks": [{"id": "scan", "every": true}]})),
        ),
        folder(
            &root,
            "every-float",
            &with(json!({"tasks": [{"id": "scan", "every": 60.0}]})),
        ),
        folder(
            &root,
            "seven",
            &with(
                json!({"tasks": (0..7).map(|i| json!({"id": format!("t{i}"), "every": 60})).collect::<Vec<_>>()}),
            ),
        ),
        folder(
            &root,
            "kind-null",
            &with(json!({"settings": [{"id": "k", "kind": null}]})),
        ),
        folder(
            &root,
            "nine",
            &with(
                json!({"settings": (0..9).map(|i| json!({"id": format!("s{i}")})).collect::<Vec<_>>()}),
            ),
        ),
        folder(
            &root,
            "twice",
            &with(json!({"settings": [{"id": "s1"}, {"id": "s1", "kind": "url"}]})),
        ),
        folder(&root, "not-utf8", &json!("(written below)")),
        root.join("src/nowhere").to_string_lossy().into_owned(),
    ];
    // (a program that may not be run; one that is a folder; one that is a link; an addon.json that is a folder)
    let d = folder(&root, "run-644", &manifest());
    std::fs::set_permissions(
        format!("{d}/run.py"),
        std::fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    let e = folder(&root, "run-dir", &with(json!({"run": "bin"})));
    std::fs::create_dir(format!("{e}/bin")).unwrap();
    let l = folder(&root, "run-link", &with(json!({"run": "link.py"})));
    std::os::unix::fs::symlink(format!("{l}/run.py"), format!("{l}/link.py")).unwrap();
    let j = folder(&root, "json-dir", &manifest());
    std::fs::remove_file(format!("{j}/addon.json")).unwrap();
    std::fs::create_dir(format!("{j}/addon.json")).unwrap();
    cases.extend([d, e, l, j]);
    // (bytes that are no UTF-8, written as they are)
    let bad = root.join("src/not-utf8/addon.json");
    std::fs::write(&bad, b"{\"id\": \"x\xff\"}").unwrap();
    let py = side.python("read", &json!(cases));
    let rs: Vec<Value> = cases.iter().map(|f| rust_read(f)).collect();
    for (i, f) in cases.iter().enumerate() {
        assert_eq!(dumps(&rs[i], false), dumps(&py[i], false), "{f}");
    }
    assert!(rs.iter().filter(|r| r[0].is_null()).count() > 30);
}

#[test]
fn a_broken_addon_json_is_not_read_by_either() {
    // (why, in the words of Python's json module: the Rust reads an addon.json with `py::loads`)
    let (_d, root) = root();
    let side = Side::new(&root, "py");
    let cases: Vec<String> = [
        "{",
        "",
        "{\"id\": 1,}",
        "\u{feff}{}",
        "[1] [2]",
        "{not json",
        "[[[[1]]]",
    ]
    .iter()
    .enumerate()
    .map(|(i, raw)| folder(&root, &format!("broken-{i}"), &json!(raw)))
    .collect();
    let py = side.python("read", &json!(cases));
    for (i, f) in cases.iter().enumerate() {
        let rs = rust_read(f);
        assert_eq!(dumps(&rs, false), dumps(&py[i], false), "{f}");
        assert!(rs[1].as_str().is_some(), "{f}");
    }
    // (Python's json reads NaN and Infinity, which are no JSON: an addon.json that holds one is taken by both)
    let mut m = dumps(&manifest(), true);
    m.insert_str(1, "\"x\": NaN, ");
    let f = folder(&root, "nan", &json!(m));
    let py = side.python("read", &json!([f]));
    assert_eq!(
        (py[0][0]["id"].as_str(), py[0][1].as_str()),
        (Some("sample"), None)
    );
    assert_eq!(rust_read(&f)[0]["id"].as_str(), Some("sample"));
}

/// Every file and folder under D: (path inside, mode, size, mtime in ns, contents).
fn tree(d: &Path) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    let mut todo = vec![d.to_path_buf()];
    while let Some(p) = todo.pop() {
        let m = std::fs::symlink_metadata(&p).unwrap();
        let rel = p.strip_prefix(d).unwrap().to_string_lossy().into_owned();
        let body = if m.is_file() {
            json!(String::from_utf8_lossy(&std::fs::read(&p).unwrap()))
        } else {
            Value::Null
        };
        let mtime = if m.is_dir() && rel.is_empty() {
            Value::Null // (the top folder's own time is the copy's, renamed into place)
        } else {
            json!(m.mtime() * 1_000_000_000 + m.mtime_nsec())
        };
        out.insert(rel, json!([m.mode() & 0o177777, m.len(), mtime, body]));
        if m.is_dir() {
            for e in std::fs::read_dir(&p).unwrap().flatten() {
                todo.push(e.path());
            }
        }
    }
    out
}

#[test]
fn an_added_folder_is_copied_alike_and_the_settings_say_the_same() {
    let (_d, root) = root();
    let (rs, py) = (Side::new(&root, "rs"), Side::new(&root, "py"));
    let src = PathBuf::from(folder(&root, "full", &manifest()));
    for (rel, body, mode) in [
        ("lib/helper.py", "print(1)", 0o640),
        ("lib/deep/data.json", "{}", 0o600),
        ("lib/__pycache__/x.pyc", "c", 0o644),
        ("old.pyc", "c", 0o644),
        (".git/HEAD", "ref", 0o644),
        (".DS_Store", "x", 0o644),
        ("README 说明.md", "说明", 0o444),
    ] {
        let f = src.join(rel);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, body).unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(mode)).unwrap();
    }
    std::fs::set_permissions(src.join("lib/deep"), std::fs::Permissions::from_mode(0o750)).unwrap();
    let link = PathBuf::from(folder(&root, "linked", &manifest()));
    std::fs::create_dir(link.join("sub")).unwrap();
    std::os::unix::fs::symlink("../run.py", link.join("sub/again.py")).unwrap();
    let big = PathBuf::from(folder(&root, "big", &manifest()));
    std::fs::write(big.join("blob"), vec![7u8; 21 << 20]).unwrap();
    let srcs = [&src, &link, &big, &root.join("src/nowhere")];
    let got = py.python(
        "add",
        &json!(srcs.iter().map(|s| s.to_string_lossy()).collect::<Vec<_>>()),
    );
    let ad = rs.setup();
    let mut mine: Vec<Value> = srcs
        .iter()
        .map(|s| match add(&ad, s).unwrap() {
            Ok(m) => json!([m, null]),
            Err(why) => json!([null, why]),
        })
        .collect();
    mine.push(sturnus_addons::py::get(&(ad.config)(), "addons").clone());
    assert_eq!(dumps(&Value::Array(mine), false), dumps(&got, false));
    let (a, b) = (tree(&rs.root.join("addons")), tree(&py.root.join("addons")));
    let strip = |t: BTreeMap<String, Value>| -> BTreeMap<String, Value> {
        t.into_iter()
            .filter(|(k, _)| !k.starts_with(".sample.lock"))
            .collect()
    };
    assert_eq!(strip(a), strip(b));
    assert!(tree(&rs.root.join("addons/sample")).contains_key("lib/deep/data.json"));
}

#[test]
fn the_same_actions_are_answered_alike_and_the_page_is_given_the_same() {
    let (_d, root) = root();
    let (rs, py) = (Side::new(&root, "rs"), Side::new(&root, "py"));
    let src = PathBuf::from(folder(
        &root,
        "sample",
        &with(
            json!({"tasks": [{"id": "scan", "every": 600, "name": {"zh": "扫描", "en": "Scan"}, "about": "Looks"}]}),
        ),
    ));
    let broken = PathBuf::from(folder(&root, "broken", &with(json!({"id": "broken"}))));
    let ad = rs.setup();
    add(&ad, &src).unwrap().unwrap();
    add(&ad, &broken).unwrap().unwrap();
    py.python(
        "add",
        &json!([src.to_string_lossy(), broken.to_string_lossy()]),
    );
    for s in [&rs, &py] {
        std::fs::write(s.root.join("addons/broken/addon.json"), "[1]").unwrap();
    }
    let acts = json!([
        ["zh", {"addon": "nobody", "on": true}],
        ["zh", {"addon": "broken", "on": true}],
        ["zh", {"addon": "sample", "on": true}],
        ["en", {"addon": "sample", "on": true}],
        ["zh", {"addon": "sample", "values": {"server": "file:///x", "token": "good"}}],
        ["en", {"addon": "sample", "values": {"server": "ftp://x", "token": "good"}}],
        ["zh", {"addon": "sample", "values": {"server": "https://archive.example", "token": "wrong", "n": 5}}],
        ["zh", {"addon": "sample", "values": {"server": " https://archive.example ", "token": "good"}}],
        ["en", {"addon": "sample", "values": {"token": ""}}],
        ["zh", {"addon": "sample", "values": "not a dict"}],
        ["en", {"addon": "sample", "task": "nothing"}],
        ["zh", {"addon": "sample", "task": "scan"}],
        ["zh", {"addon": "sample", "what": 1}],
        ["en", {"addon": "sample", "what": 1}],
        ["zh", {"addon": "sample", "on": 1}],
        ["en", {"addon": "sample", "on": false}],
        ["zh", {"addon": "sample", "on": 0}],
        ["en", {"look": true}],
        ["zh", {"addon": 5}],
    ]);
    let got = py.python("acts", &acts);
    let notes = Arc::new(Mutex::new(Vec::<Value>::new()));
    let n2 = notes.clone();
    let a = Addons::new(
        ad.clone(),
        Some(Arc::new(move |text: &str, ok: bool| {
            n2.lock().unwrap().push(json!(["note", text, ok]))
        })),
        None,
        Some(Arc::new(lang_now)),
    )
    .unwrap();
    let mut mine = Vec::new();
    for x in acts.as_array().unwrap() {
        let lang = if x[0] == "en" { Lang::En } else { Lang::Zh };
        let (ok, msg) = with_lang(Some(lang), || a.act(&x[1]).unwrap());
        mine.extend(notes.lock().unwrap().drain(..));
        mine.push(json!([ok, msg]));
    }
    mine.push(Value::Array(a.view()));
    assert_eq!(dumps(&Value::Array(mine), false), dumps(&got, false));
}

// (fixed in 0.45.1: the Rust read an add-on's answer with serde_json, which refuses NaN, Infinity, the escape of a
// lone surrogate and more than 128 levels, and took such an answer for none ("its answer is not a JSON object"); it
// reads as json.loads reads it now, as the Python does. Here every answer the add-on gives of how it stands holds all
// of those, in what is not shown)
#[test]
fn an_answer_holding_what_serde_json_refuses_is_read_alike() {
    let (_d, root) = root();
    let (rs, py) = (Side::new(&root, "rs"), Side::new(&root, "py"));
    let src = PathBuf::from(folder(&root, "sample", &manifest()));
    let ad = rs.setup();
    add(&ad, &src).unwrap().unwrap();
    py.python("add", &json!([src.to_string_lossy()]));
    for s in [&rs, &py] {
        std::fs::write(s.root.join("keep/odd"), "").unwrap();
    }
    let acts = json!([
        ["en", {"addon": "sample", "values": {"server": "https://archive.example", "token": "good"}}],
        ["zh", {"addon": "sample", "on": true}],
        ["en", {"look": true}],
        ["en", {"addon": "sample", "on": false}], // (and off again: when its task is next is the clock's)
    ]);
    let got = py.python("acts", &acts);
    let a = Addons::new(ad.clone(), None, None, Some(Arc::new(lang_now))).unwrap();
    let mut mine = Vec::new();
    for x in acts.as_array().unwrap() {
        let lang = if x[0] == "en" { Lang::En } else { Lang::Zh };
        let (ok, msg) = with_lang(Some(lang), || a.act(&x[1]).unwrap());
        mine.push(json!([ok, msg]));
    }
    let view = a.view();
    assert_eq!(view[0]["ready"], true, "{}", view[0]); // (taken: an answer, not a failure)
    mine.push(Value::Array(view));
    assert_eq!(dumps(&Value::Array(mine), false), dumps(&got, false));
}

#[test]
fn the_real_hook_of_amail_leaves_what_is_handed_over_here() {
    let (_d, root) = root();
    let rs = Side::new(&root, "rs");
    let ad = rs.setup();
    let src = PathBuf::from(folder(&root, "sample", &manifest()));
    add(&ad, &src).unwrap().unwrap();
    let a = Addons::new(ad.clone(), None, None, None).unwrap();
    assert!(a.act(&json!({"addon": "sample", "values": {"server": "https://archive.example", "token": "good"}})).unwrap().0);
    let p = json!({"session_id": "s1", "cwd": "/p", "transcript_path": "/x/s1.jsonl"});
    rs.python("hook", &json!([["claude", "stop", p]])); // (it is off: nothing is left)
    assert!(!rs.root.join("mail/addons/sample").exists());
    assert!(a.act(&json!({"addon": "sample", "on": true})).unwrap().0);
    rs.python(
        "hook",
        &json!([["claude", "stop", p], ["codex", "end", {"conversation_id": "t2", "cwd": "/q 一", "transcript_path": "/x/t2.jsonl"}],
                ["claude", "start", p], ["claude", "prompt", p]]),
    );
    for th in a.step().unwrap() {
        th.join().unwrap();
    }
    let calls: Vec<Value> = std::fs::read_to_string(rs.root.join("keep/calls.jsonl"))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .filter(|c: &Value| c["verb"] == "events")
        .collect();
    assert_eq!(calls.len(), 1);
    let evs = calls[0]["data"]["events"].as_array().unwrap();
    assert_eq!(
        evs.iter()
            .map(|e| json!([
                e["event"],
                e["agent"],
                e["session"],
                e["cwd"],
                e["transcript"],
                e["at"].is_f64()
            ]))
            .collect::<Vec<_>>(),
        [
            json!(["turn_end", "claude", "s1", "/p", "/x/s1.jsonl", true]),
            json!(["session_end", "codex", "t2", "/q 一", "/x/t2.jsonl", true])
        ]
    );
    assert_eq!(
        evs[0].as_object().unwrap().keys().collect::<Vec<_>>(),
        ["event", "agent", "session", "cwd", "transcript", "at"]
    );
}
