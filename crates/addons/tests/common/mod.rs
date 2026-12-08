//! What the tests of addons share: a temporary folder of their own for each test (its own settings, mailbox and
//! add-ons folder), the deck's functions an add-on service is set up with, and one made-up add-on whose program writes
//! down every call it gets (the Python tests' own).
#![allow(dead_code)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{Map, Value, json};
use sturnus_addons::py::{dumps, get, makedirs, truthy};
use sturnus_addons::{Addons, Config, ID, SaveConfig, Setup, TIMES, Tx};
use sturnus_base::lang::lang_now;

/// A made-up add-on: it writes down every call, keeps what it is set to, and answers as addon.json promises.
/// (The Python test's program, but for where it writes: the folder named by ADDON_TEST_KEEP there, the `keep` beside
/// the add-ons folder here, so that tests running side by side each have their own.)
pub const PROGRAM: &str = r#"#!/usr/bin/env python3
"""A made-up add-on: it writes down every call, keeps what it is set to, and answers as addon.json promises."""
import json, os, sys
here = os.path.dirname(os.path.abspath(__file__))
keep, verb, arg = os.path.join(os.path.dirname(os.path.dirname(here)), 'keep'), sys.argv[1], (sys.argv[2:] + [''])[0]
data = json.loads(sys.stdin.read() or '{}')
with open(os.path.join(keep, 'calls.jsonl'), 'a') as f:
    f.write(json.dumps({'verb': verb, 'arg': arg, 'data': data, 'lang': os.environ.get('STURNUS_LANG'), 'cwd': os.getcwd()}) + '\n')
f = os.path.join(keep, 'set.json')
have = json.load(open(f)) if os.path.exists(f) else {}
if verb == 'set':
    v = dict(have, **data['values'])
    if v.get('token') != 'good':
        print(json.dumps({'ok': False, 'note': 'the server did not take that token'}))
    else:
        json.dump(v, open(f, 'w'))
        print(json.dumps({'ok': True, 'note': {'zh': '已连上', 'en': 'Connected'}}))
elif verb == 'state':
    out = {'ready': bool(have), 'status': {'zh': '已连上' if have else '还没连上', 'en': 'Connected' if have else 'Not connected'},
           'rows': [{'name': {'zh': '设备', 'en': 'Device'}, 'value': 'mac <b>'}, 'not a row'],
           'links': [{'name': 'Open', 'url': have.get('server', 'https://x.example')}, {'name': 'Bad', 'url': 'javascript:alert(1)'}],
           'settings': {'server': have.get('server', ''), 'token': have.get('token', '')}}
    if os.path.exists(os.path.join(keep, 'odd')):  # (and, in what is not shown, what JSON's readers do not all take)
        deep = []
        for _ in range(200):
            deep = [deep]
        out.update(n=float('nan'), m=float('-inf'), x='\ud800', d=deep, big=12345678901234567890123)
    print(json.dumps(out))
elif verb == 'task' and os.path.exists(os.path.join(keep, 'fail')):
    sys.exit('the disk is full')
elif verb == 'task' and arg == 'slow':
    import time
    time.sleep(float(open(os.path.join(keep, 'slow')).read()))
    with open(os.path.join(keep, 'calls.jsonl'), 'a') as f:
        f.write(json.dumps({'verb': 'done', 'arg': arg}) + '\n')
    print(json.dumps({'ok': True}))
elif verb == 'task' and arg == 'loud':
    sys.stdout.write('x' * (3 << 20))
elif verb == 'task' and arg == 'deep':
    sys.stdout.write('[' * 200000)
elif verb == 'task' and arg == 'child':
    import subprocess
    p = subprocess.Popen(['sleep', '300'])
    open(os.path.join(keep, 'child.pid'), 'w').write(str(p.pid))
    print(json.dumps({'ok': True, 'note': 'left one behind'}))
else:
    print(json.dumps({'ok': True, 'note': f'{verb} {arg} done'}))
"#;

pub fn manifest() -> Value {
    json!({"id": "sample", "api": 1, "version": "1.2", "name": {"zh": "样例", "en": "Sample"}, "about": "A made-up add-on", "run": "run.py",
           "events": ["turn_end", "session_end"], "tasks": [{"id": "scan", "every": 600, "name": {"zh": "扫描", "en": "Scan"}}],
           "settings": [{"id": "server", "kind": "url", "name": "Server"}, {"id": "token", "kind": "secret", "name": "Token"}]})
}

/// One test's own folder (TMP in the Python tests), and what is set up on it.
pub struct T {
    pub dir: tempfile::TempDir,
    pub root: PathBuf,
    pub ad: Arc<Setup>,
    pub said: Arc<Mutex<Vec<(String, bool)>>>,
    pub told: Arc<Mutex<Vec<i32>>>,
}

pub fn conf_file(root: &Path) -> PathBuf {
    root.join("conf/config.json")
}

/// The deck's `config()`, as far as add-ons see it: the settings file's keys over the defaults (none of which is
/// `addons`).
pub fn config_of(f: PathBuf) -> Config {
    Arc::new(move || match sturnus_base::get(&f) {
        Some(Value::Object(c)) => Value::Object(c),
        _ => json!({}),
    })
}

/// The deck's `save_config(patch)`: the file read, the patch's keys put over it, written whole, indented by two.
pub fn save_config_of(f: PathBuf) -> SaveConfig {
    Arc::new(move |patch: Map<String, Value>| {
        makedirs(f.parent().unwrap(), 0o777)?;
        let mut c = match sturnus_base::get(&f) {
            Some(Value::Object(c)) => c,
            _ => Map::new(),
        };
        for (k, v) in patch {
            c.insert(k, v);
        }
        sturnus_base::put(&f, &Value::Object(c), true)?;
        Ok(())
    })
}

pub fn tx() -> Tx {
    Arc::new(|zh: &str, en: &str| sturnus_base::tx(zh, en).to_string())
}

pub fn t() -> T {
    let dir = tempfile::Builder::new()
        .prefix("sturnus-addons-")
        .tempdir()
        .unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(root.join("keep")).unwrap();
    let ad = Arc::new(Setup {
        amail: root.join("mail"),
        tx: tx(),
        config: config_of(conf_file(&root)),
        save_config: save_config_of(conf_file(&root)),
        home: root.join("addons"),
        times: Mutex::new(TIMES),
    });
    T {
        dir,
        root,
        ad,
        said: Arc::new(Mutex::new(Vec::new())),
        told: Arc::new(Mutex::new(Vec::new())),
    }
}

impl T {
    pub fn addons(&self) -> Arc<Addons> {
        let (said, told) = (self.said.clone(), self.told.clone());
        Addons::new(
            self.ad.clone(),
            Some(Arc::new(move |text: &str, ok: bool| {
                said.lock().unwrap().push((text.to_string(), ok))
            })),
            Some(Arc::new(move || told.lock().unwrap().push(1))),
            Some(Arc::new(lang_now)),
        )
        .unwrap()
    }

    pub fn calls(&self, verb: Option<&str>) -> Vec<Value> {
        let f = self.root.join("keep/calls.jsonl");
        let text = std::fs::read_to_string(f).unwrap_or_default();
        text.lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
            .filter(|r| verb.is_none_or(|v| r["verb"] == v))
            .collect()
    }

    /// One look of the service's, waited for: what it started is done when this returns.
    pub fn step(&self, a: &Arc<Addons>) {
        for th in a.step().unwrap() {
            th.join().unwrap();
        }
    }

    /// A folder to add an add-on from: the made-up program and an addon.json (MANIFEST with CHANGE).
    pub fn source(&self, manifest: Option<Value>, name: &str, change: Value) -> PathBuf {
        let d = self.root.join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("run.py"), PROGRAM).unwrap();
        std::fs::set_permissions(d.join("run.py"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut m = manifest.unwrap_or_else(manifest_default);
        for (k, v) in change.as_object().unwrap() {
            m[k] = v.clone();
        }
        std::fs::write(d.join("addon.json"), dumps(&m, true)).unwrap();
        d
    }

    pub fn src(&self) -> PathBuf {
        self.source(None, "src", json!({}))
    }

    /// What the settings hold of the add-ons (`S.config()['addons']`).
    pub fn conf_addons(&self) -> Value {
        get(&(self.ad.config)(), "addons").clone()
    }

    /// amail's hook for add-ons, as the Python tests call it (`S.A.addons(kind, ev, p)`): for each add-on that is
    /// switched on and wants to hear of it, a line left in the mailbox. (amail is ported elsewhere; this is its
    /// fifteen lines, reading the same settings and leaving the same files. `the_real_hook_…` in cross.rs runs the
    /// Python one.)
    pub fn hook(&self, kind: &str, ev: Option<&str>, p: &Value) {
        let name = match ev {
            Some("start") => "session_start",
            Some("stop") => "turn_end",
            Some("end") => "session_end",
            _ => return,
        };
        let conf = sturnus_base::get(conf_file(&self.root)).unwrap_or(json!({}));
        let none = Map::new();
        for (aid, c) in get(&conf, "addons").as_object().unwrap_or(&none) {
            if c.is_object()
                && truthy(get(c, "on"))
                && get(c, "events")
                    .as_array()
                    .is_some_and(|e| e.iter().any(|x| x == name))
                && ID.is_match(aid)
            {
                let d = self.root.join("mail/addons").join(aid);
                makedirs(&d, 0o700).unwrap();
                let ns = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos();
                let session = if truthy(get(p, "session_id")) {
                    get(p, "session_id")
                } else {
                    get(p, "conversation_id")
                };
                sturnus_base::put(
                    d.join(format!("{ns}-{}.json", std::process::id())),
                    &json!({"event": name, "agent": kind, "session": session, "cwd": get(p, "cwd"), "transcript": get(p, "transcript_path"), "at": sturnus_base::now()}),
                    false,
                )
                .unwrap();
                std::thread::sleep(std::time::Duration::from_micros(10)); // (each file a name of its own, in order)
            }
        }
    }

    pub fn ls(&self, rel: &str) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.root.join(rel))
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }
}

pub fn manifest_default() -> Value {
    manifest()
}

/// This tree's top (the page under `web/`).
pub fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

/// The folder of the Python program (its sturnus, amail and addons.py, and its tests): `reference/`.
pub fn reference() -> PathBuf {
    repo().join("reference")
}
