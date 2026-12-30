//! The record across the two programs. A file the Python made is read by the Rust exactly as the Python reads it, and
//! one the Rust made is read by the Python exactly as the Rust reads it (every reading method, the full-text search
//! too, compared as the JSON the Python writes of them, byte for byte); the Rust goes on with what the Python left; the
//! same work writes the same rows, tables, indexes and pragmas apart from three new lookup indexes; a record of an earlier version is brought up the same.
//!
//! It runs `python3` on reference/kept.py, in a temporary folder, with HOME and the record pointed into it. It needs
//! STURNUS_QUIET unset, as the Python's tests do.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use regex::Regex;
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use sturnus_store::py::{dicts, dumps, mktime, value};
use sturnus_store::{Book, There, nearest, norm};

const SCRIPT: &str = r##"
import importlib.machinery, importlib.util, json, os, sys, time


def load(path):
    loader = importlib.machinery.SourceFileLoader('kept', path)
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader(loader.name, loader))
    loader.exec_module(module)
    return module


K = load(os.environ['KEPT'])
# (the reading the Rust is at: 6 keeps a message whole, which the Python never did; its copies are numbered so, the
# rest of what it writes is the Python's own)
K.SAID_V = 6
mode, path, out = sys.argv[2:5]


def T(*ymdhm):
    return time.mktime((*ymdhm, 0, 0, 0, -1))


def row(**kw):
    s = {'id': 'claude:c1', 'kind': 'claude', 'session': 'c1', 'name': 'work-1', 'state': 'idle', 'at': 1100, 'since': 1090, 'born': 1080,
         'home': '/r/sturnus', 'cwd': '/r/sturnus', 'loc': {'mux': 'zellij', 'session': 'work', 'pane': '3'}, 'pid': 500, 'pid_at': 1070,
         'transcript': '/t/c1.jsonl', 'title': '', 'summary': ''}
    s.update(kw)
    return s


def make(b):
    w = b.space_add('Sturnus 椋鸟', ['/r/sturnus', '/r/sturnus-ios', '/r/sturnus', ''], at=1000)
    b.space_add('Other', ['/r/other'], sid='w-fixed01', grp='tmux:g', at=1001)
    b.place_add('w-fixed01', '/r/other2')
    b.place_main(w, '/r/sturnus-ios')
    b.space_add('Gone', ['/r/gone'], sid='w-gone0001', at=1002)
    b.space_set('w-gone0001', archived=True)
    b.space_set('w-fixed01', name='  Other\tone  ')
    b.meta('v', 'one')
    b.meta('lang', '中文')
    app = row(id='codex:t1', kind='codex', session='t1', pid=None, pid_at=0, loc=None, origin='Codex 桌面应用', at=1150, name='', home='', cwd='/r/other/x')
    k1 = b.bind([row(title='Make sessions last 会话', summary='working on\tit')], now=1100)['claude:c1']
    b.bind([row(replied=1105, branch='main', work='wt')], now=1110)
    b.bind([row(id='claude:c2', session='c2', transcript='/t/c2.jsonl')], now=1160)
    k2 = b.bind([row(id='claude:c2', session='c2', transcript='/t/c2.jsonl'), app], now=1200)['codex:t1']
    k3 = b.add(title='Write the notes 笔记', folder='/r/other/x', kind='codex', at=1300)
    b.start('m1', k3, now=1300)
    b.bind([row(id='claude:c2', session='c2'), app, row(id='codex:t9', kind='codex', session='t9', pid=None, window_pid=88, pid_at=1290, want=k3, mark='m1',
                                                          loc={'mux': 'tmux', 'session': 'tmux:g', 'pane': '%3', 'sock': '/s'})], now=1310)
    b.learn([{'kind': 'claude', 'conv': 'old1', 'path': '/t/old1.jsonl', 'folder': '/r/sturnus/web', 'began': 10, 'at': 50, 'title': 'An old one', 'note': 'left\nhere'},
             {'kind': 'codex', 'conv': 'old2', 'path': '/t/old2.jsonl', 'folder': '/elsewhere', 'began': 20, 'at': 60},
             {'kind': 'codex', 'conv': 'old3', 'folder': '/r/other', 'at': 70},
             {'kind': 'claude', 'conv': 'now', 'folder': '/r/sturnus', 'at': 4900}], now=5000)
    pics = [{'p': '/t/图.jsonl', 'o': 120, 'l': 4000, 'h': 'ab12cd34ef', 't': 'png', 'w': 640, 'ht': 480, 'k': 1},
            {'p': '/t/c1.jsonl', 'o': 9, 'l': 3, 'h': '00ff00ff00', 't': 'jpeg', 'w': 1.5, 'ht': None}]
    b.say(k1, 1, '/t/c1.jsonl', 120, [{'who': 'user', 'text': '把会话改成连续的', 'at': 1101.5}, {'who': 'tool', 'text': 'Bash(ls)', 'at': 1102},
                                      {'who': 'assistant', 'text': '好的，100% done_ok "quoted"', 'at': 1103.25}, {'who': 'user', 'text': '  '},
                                      {'who': 'user', 'text': '', 'pics': pics, 'at': 1104}, {'who': 'user', 'text': 'tab\there\nand 🙂 there', 'at': 1105}], clipped=True)
    b.say(k1, 2, '/t/c2.jsonl', 40, [{'who': 'user', 'text': 'ab', 'at': 1161}, {'who': 'assistant', 'text': 'a_b%c', 'at': 1162}])
    b.say(k1, 2, '/t/c2.jsonl', 80, [{'who': 'user', 'text': 'more of it', 'at': 1163}])
    b.say(k2, 1, '/t/t1.jsonl', 10, [{'who': 'user', 'text': 'codex words 词', 'at': 1201}])
    b.say(k2, 1, '/t/t1.jsonl', 20, [{'who': 'user', 'text': 'codex words 词', 'at': 1201}, {'who': 'assistant', 'text': 'redone', 'at': 1202}], clipped=2, whole=True)
    b.reread('/t/c2.jsonl')
    with b.tx() as c:
        c.execute("UPDATE reads SET v = 3 WHERE path = '/t/t1.jsonl'")
    b.pic_keep(k1, 'ab12cd34ef.png', bytes([137, 80, 78, 71]))
    b.pic_keep(k1, 'bad name.png', b'x')
    b.set(k1, meta={'model': 'opus', 'effort': 'high', 'n': 1.5, '名': '值', 'list': [1, 2.0, None, True, 'a"b']})
    b.set(k1, title='Mine 我的')
    b.set(k1, wt='/r/sturnus/.claude/worktrees/x', wt_branch='x')
    b.set(k2, pinned=True)
    b.set(k3, space='w-fixed01')
    b.set(k1, seen=True)
    b.close(k2, 'moved', now=1400)
    b.bind([row(id='claude:c2', session='c2'), app], now=1410)
    b.bind([], now=1500, there=lambda t: True)
    b.bind([], now=1600, there=lambda t: True)
    b.bind([row(id='claude:c2', session='c2', pid=600, pid_at=1700, loc={'mux': 'zellij', 'session': 'work', 'pane': '7'}, replied=1702)], now=1710, boot=1650)
    b.seen_all()
    p = b.plan_add('Morning check 早', '  look at the build\n', 'codex', '/r/x', ' daily 09:00 ', space='w-fixed01', now=T(2026, 11, 16, 8, 0))
    b.plan_ran(p, k1, now=T(2026, 11, 16, 9, 0))
    b.plan_ran(p, None, now=T(2026, 11, 16, 12, 0), due=False)
    b.plan_ran(p, k2, now=T(2026, 11, 16, 13, 0), due=False)
    p2 = b.plan_add('Every six', 'go', 'claude', '/r/y', 'hours 6', now=T(2026, 11, 16, 8, 0))
    b.plan_set(p2, live=False, now=T(2026, 11, 16, 9, 0))
    b.plan_add('Weekdays', 'w', 'codex', '/r/z', 'weekdays 18:30', now=T(2026, 11, 20, 19, 0))
    b.review_put('day', '2026-11-16', made=1500, whole=1, basis='b', head='一天', body='正文', look='x', looked=1600, junk='ignored')
    b.review_put('week', '2026-W47', made=1600)
    b.review_put('day', '2026-11-16', head='改过')
    old2 = [k['id'] for k in b.all() if k['seg'] and k['seg']['conv'] == 'old2'][0]
    b.set(old2, archived=True)
    b.drop(old2)


def reads(b):
    ids = [k['id'] for k in b.all()]
    # (it hands on whatever a row has: what the Rust keeps beside a step since is none of its own)
    find = lambda *q: [{k: v for k, v in r.items() if k != 'made'} for r in b.find(*q)]
    return {
        'fts': b.fts,
        'spaces': b.spaces(),
        'all': b.all(),
        'get': [b.get(k) for k in ids + ['s-none']],
        'said': [b.said(k) for k in ids],
        'talk': [b.said(k, 3, talk=True) for k in ids],
        'find': [[q, find(q)] for q in ('改成连', 'ab', '100%', 'done_ok', 'Bash', '"quoted"', 'a_b', 'zz', '🙂 th', '词', '  ', 'more of it', 'from the')],
        'find_limit': find('o', 2),
        'reading': [b.reading(p) for p in ('/t/c1.jsonl', '/t/c2.jsonl', '/t/none')],
        'readings': b.readings(),
        'stale': b.stale(),
        'said_n': [b.said_n(k) for k in ids],
        'said_in': [b.said_in(k, 1) for k in ids],
        'asks': [b.asks(k) for k in ids],
        'plans': b.plans(),
        'reviews': b.reviews(),
        'review': [b.review('day', '2026-11-16'), b.review('year', '2026')],
        'meta': [b.meta('v'), b.meta('lang'), b.meta('none')],
        'between': [b.said_between(0, 10 ** 10), b.said_between(1103, 1163)],
        'tally': [b.said_tally(0, 10 ** 10), b.said_tally(1103, 1163)],
        'last': [b.said_last(0, 10 ** 10), b.said_last(0, 1)],
        'quarters': sorted(b.said_quarters()),
        'plan_kept': sorted(b.plan_kept(0)),
        'pic': [b.pic(k, 1, n, i) for k in ids for n in (4, 5) for i in (0, 1, 2, -1)],
        'pic_dir': [b.pic_dir(k) for k in ids + ['../x', '']],
        'pic_kept': [b.pic_kept(k, n) for k in ids for n in ('ab12cd34ef.png', 'bad name.png')],
        'nearest': [K.nearest(b.spaces(), f) for f in ('/r/sturnus/web', '/r/other2/a', '/r/gone', '/x', '')],
        'norm': [K.norm(p) for p in ('~root/x', '~nosuchuser-zz/y', '/r/../r/./a/', 'rel/../x', '//r//a', '')],
    }


b = K.Book(path)
if mode == 'make':
    make(b)
with open(out, 'w', encoding='utf-8') as f:
    f.write('{}' if mode == 'open' else json.dumps(reads(b), ensure_ascii=False))
"##;

/// The Python's kept.py (under `reference/` at this tree's top).
fn kept_py() -> PathBuf {
    std::fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reference/kept.py"))
        .unwrap()
}

/// The Python on the record DB: MODE 'make' (the work, then what it reads), 'read' (what it reads), 'open' (only
/// opened, as a deck starting on it): what it read, as the JSON it writes.
fn python(dir: &Path, mode: &str, db: &Path) -> String {
    let script = dir.join("cross.py");
    std::fs::write(&script, SCRIPT).unwrap();
    let out = dir.join(format!("{mode}.json"));
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let mut cmd = Command::new("python3");
    cmd.args([
        "-I",
        "-c",
        "import sys; p = sys.argv[1]; exec(compile(open(p, encoding='utf-8').read(), p, 'exec'))",
    ])
    .arg(&script)
    .arg(mode)
    .arg(db)
    .arg(&out)
    .env_clear()
    .env("PATH", std::env::var_os("PATH").unwrap_or_default())
    .env("HOME", &home)
    .env("STURNUS_TASKS", home.join("tasks.db"))
    .env("STURNUS_SESSIONS", db)
    .env("STURNUS_CONF", home.join("config.json"))
    .env("STURNUS_CACHE", home.join("cache"))
    .env("AMAIL_HOME", home.join("amail"))
    .env("KEPT", kept_py());
    if let Some(tz) = std::env::var_os("TZ") {
        cmd.env("TZ", tz);
    }
    let got = cmd
        .output()
        .expect("python3 is needed: the Python program is the measure");
    assert!(
        got.status.success(),
        "python3 failed:\n{}",
        String::from_utf8_lossy(&got.stderr)
    );
    std::fs::read_to_string(out).unwrap()
}

fn tmp() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix("sturnus-cross-")
        .tempdir()
        .unwrap();
    let real = std::fs::canonicalize(dir.path()).unwrap();
    (dir, real)
}

fn at(y: i32, mo: i32, d: i32, h: i32, mi: i32) -> f64 {
    mktime(y, mo, d, h, mi, 0).unwrap()
}

fn row(kw: Value) -> Value {
    let mut s = json!({"id": "claude:c1", "kind": "claude", "session": "c1", "name": "work-1", "state": "idle", "at": 1100, "since": 1090, "born": 1080,
         "home": "/r/sturnus", "cwd": "/r/sturnus", "loc": {"mux": "zellij", "session": "work", "pane": "3"}, "pid": 500, "pid_at": 1070,
         "transcript": "/t/c1.jsonl", "title": "", "summary": ""});
    for (k, v) in kw.as_object().unwrap() {
        s[k] = v.clone();
    }
    s
}

fn bind(
    b: &Book,
    rows: &[Value],
    now: f64,
    boot: f64,
    there: Option<There<'_>>,
) -> HashMap<String, String> {
    b.bind(rows, Some(now), boot, there).unwrap()
}

/// The Python's make(), the same work in the same order.
fn make(b: &Book) {
    let w = b
        .space_add(
            "Sturnus 椋鸟",
            &["/r/sturnus", "/r/sturnus-ios", "/r/sturnus", ""],
            None,
            "",
            Some(1000.0),
        )
        .unwrap();
    b.space_add(
        "Other",
        &["/r/other"],
        Some("w-fixed01"),
        "tmux:g",
        Some(1001.0),
    )
    .unwrap();
    b.place_add("w-fixed01", "/r/other2").unwrap();
    b.place_main(&w, "/r/sturnus-ios").unwrap();
    b.space_add("Gone", &["/r/gone"], Some("w-gone0001"), "", Some(1002.0))
        .unwrap();
    b.space_set("w-gone0001", None, None, Some(true)).unwrap();
    b.space_set("w-fixed01", Some("  Other\tone  "), None, None)
        .unwrap();
    b.meta("v", Some("one")).unwrap();
    b.meta("lang", Some("中文")).unwrap();
    let app = row(
        json!({"id": "codex:t1", "kind": "codex", "session": "t1", "pid": null, "pid_at": 0, "loc": null, "origin": "Codex 桌面应用", "at": 1150, "name": "", "home": "", "cwd": "/r/other/x"}),
    );
    let k1 = bind(
        b,
        &[row(
            json!({"title": "Make sessions last 会话", "summary": "working on\tit"}),
        )],
        1100.0,
        0.0,
        None,
    )["claude:c1"]
        .clone();
    bind(
        b,
        &[row(
            json!({"replied": 1105, "branch": "main", "work": "wt"}),
        )],
        1110.0,
        0.0,
        None,
    );
    bind(
        b,
        &[row(
            json!({"id": "claude:c2", "session": "c2", "transcript": "/t/c2.jsonl"}),
        )],
        1160.0,
        0.0,
        None,
    );
    let k2 = bind(
        b,
        &[
            row(json!({"id": "claude:c2", "session": "c2", "transcript": "/t/c2.jsonl"})),
            app.clone(),
        ],
        1200.0,
        0.0,
        None,
    )["codex:t1"]
        .clone();
    let k3 = b
        .add(
            "Write the notes 笔记",
            "/r/other/x",
            "codex",
            None,
            "",
            Some(1300.0),
        )
        .unwrap();
    b.start("m1", &k3, Some(1300.0)).unwrap();
    bind(
        b,
        &[
            row(json!({"id": "claude:c2", "session": "c2"})),
            app.clone(),
            row(
                json!({"id": "codex:t9", "kind": "codex", "session": "t9", "pid": null, "window_pid": 88, "pid_at": 1290, "want": k3, "mark": "m1", "loc": {"mux": "tmux", "session": "tmux:g", "pane": "%3", "sock": "/s"}}),
            ),
        ],
        1310.0,
        0.0,
        None,
    );
    b.learn(
        &[
            json!({"kind": "claude", "conv": "old1", "path": "/t/old1.jsonl", "folder": "/r/sturnus/web", "began": 10, "at": 50, "title": "An old one", "note": "left\nhere"}),
            json!({"kind": "codex", "conv": "old2", "path": "/t/old2.jsonl", "folder": "/elsewhere", "began": 20, "at": 60}),
            json!({"kind": "codex", "conv": "old3", "folder": "/r/other", "at": 70}),
            json!({"kind": "claude", "conv": "now", "folder": "/r/sturnus", "at": 4900}),
        ],
        Some(5000.0),
    )
    .unwrap();
    let pics = json!([{"p": "/t/图.jsonl", "o": 120, "l": 4000, "h": "ab12cd34ef", "t": "png", "w": 640, "ht": 480, "k": 1},
                      {"p": "/t/c1.jsonl", "o": 9, "l": 3, "h": "00ff00ff00", "t": "jpeg", "w": 1.5, "ht": null}]);
    b.say(
        &k1,
        1,
        "/t/c1.jsonl",
        120,
        &[
            json!({"who": "user", "text": "把会话改成连续的", "at": 1101.5}),
            json!({"who": "tool", "text": "Bash(ls)", "at": 1102}),
            json!({"who": "assistant", "text": "好的，100% done_ok \"quoted\"", "at": 1103.25}),
            json!({"who": "user", "text": "  "}),
            json!({"who": "user", "text": "", "pics": pics, "at": 1104}),
            json!({"who": "user", "text": "tab\there\nand 🙂 there", "at": 1105}),
        ],
        1,
        false,
    )
    .unwrap();
    b.say(
        &k1,
        2,
        "/t/c2.jsonl",
        40,
        &[
            json!({"who": "user", "text": "ab", "at": 1161}),
            json!({"who": "assistant", "text": "a_b%c", "at": 1162}),
        ],
        0,
        false,
    )
    .unwrap();
    b.say(
        &k1,
        2,
        "/t/c2.jsonl",
        80,
        &[json!({"who": "user", "text": "more of it", "at": 1163})],
        0,
        false,
    )
    .unwrap();
    b.say(
        &k2,
        1,
        "/t/t1.jsonl",
        10,
        &[json!({"who": "user", "text": "codex words 词", "at": 1201})],
        0,
        false,
    )
    .unwrap();
    b.say(
        &k2,
        1,
        "/t/t1.jsonl",
        20,
        &[
            json!({"who": "user", "text": "codex words 词", "at": 1201}),
            json!({"who": "assistant", "text": "redone", "at": 1202}),
        ],
        2,
        true,
    )
    .unwrap();
    b.reread("/t/c2.jsonl").unwrap();
    b.tx(|c| Ok(c.execute("UPDATE reads SET v = 3 WHERE path = '/t/t1.jsonl'", [])?))
        .unwrap();
    assert!(
        b.pic_keep(&k1, "ab12cd34ef.png", &[137, 80, 78, 71])
            .unwrap()
    );
    assert!(!b.pic_keep(&k1, "bad name.png", b"x").unwrap());
    b.set(&k1, &json!({"meta": {"model": "opus", "effort": "high", "n": 1.5, "名": "值", "list": [1, 2.0, null, true, "a\"b"]}})).unwrap();
    b.set(&k1, &json!({"title": "Mine 我的"})).unwrap();
    b.set(
        &k1,
        &json!({"wt": "/r/sturnus/.claude/worktrees/x", "wt_branch": "x"}),
    )
    .unwrap();
    b.set(&k2, &json!({"pinned": true})).unwrap();
    b.set(&k3, &json!({"space": "w-fixed01"})).unwrap();
    b.set(&k1, &json!({"seen": true})).unwrap();
    b.close(&k2, "moved", Some(1400.0)).unwrap();
    bind(
        b,
        &[row(json!({"id": "claude:c2", "session": "c2"})), app],
        1410.0,
        0.0,
        None,
    );
    bind(b, &[], 1500.0, 0.0, Some(&|_| Some(true)));
    bind(b, &[], 1600.0, 0.0, Some(&|_| Some(true)));
    bind(
        b,
        &[row(
            json!({"id": "claude:c2", "session": "c2", "pid": 600, "pid_at": 1700, "loc": {"mux": "zellij", "session": "work", "pane": "7"}, "replied": 1702}),
        )],
        1710.0,
        1650.0,
        None,
    );
    b.seen_all().unwrap();
    let p = b
        .plan_add(
            "Morning check 早",
            "  look at the build\n",
            "codex",
            "/r/x",
            " daily 09:00 ",
            Some("w-fixed01"),
            Some(at(2026, 11, 16, 8, 0)),
        )
        .unwrap();
    b.plan_ran(&p, Some(&k1), Some(at(2026, 11, 16, 9, 0)), true)
        .unwrap();
    b.plan_ran(&p, None, Some(at(2026, 11, 16, 12, 0)), false)
        .unwrap();
    b.plan_ran(&p, Some(&k2), Some(at(2026, 11, 16, 13, 0)), false)
        .unwrap();
    let p2 = b
        .plan_add(
            "Every six",
            "go",
            "claude",
            "/r/y",
            "hours 6",
            None,
            Some(at(2026, 11, 16, 8, 0)),
        )
        .unwrap();
    b.plan_set(&p2, Some(false), Some(at(2026, 11, 16, 9, 0)))
        .unwrap();
    b.plan_add(
        "Weekdays",
        "w",
        "codex",
        "/r/z",
        "weekdays 18:30",
        None,
        Some(at(2026, 11, 20, 19, 0)),
    )
    .unwrap();
    b.review_put("day", "2026-11-16", &json!({"made": 1500, "whole": 1, "basis": "b", "head": "一天", "body": "正文", "look": "x", "looked": 1600, "junk": "ignored"}))
        .unwrap();
    b.review_put("week", "2026-W47", &json!({"made": 1600}))
        .unwrap();
    b.review_put("day", "2026-11-16", &json!({"head": "改过"}))
        .unwrap();
    let old2 = b
        .all()
        .unwrap()
        .into_iter()
        .find(|k| k["seg"]["conv"] == "old2")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    b.set(&old2, &json!({"archived": true})).unwrap();
    b.drop(&old2).unwrap();
}

/// The Python's reads(), the same readings in the same order.
fn reads(b: &Book) -> Value {
    let ids: Vec<String> = b
        .all()
        .unwrap()
        .iter()
        .map(|k| k["id"].as_str().unwrap().to_string())
        .collect();
    let with = |more: &[&str]| {
        ids.iter()
            .cloned()
            .chain(more.iter().map(|s| s.to_string()))
            .collect::<Vec<_>>()
    };
    let path = |p: Option<PathBuf>| p.map(|p| p.to_string_lossy().into_owned());
    let qs = [
        "改成连",
        "ab",
        "100%",
        "done_ok",
        "Bash",
        "\"quoted\"",
        "a_b",
        "zz",
        "🙂 th",
        "词",
        "  ",
        "more of it",
        "from the",
    ];
    let mut quarters = b.said_quarters().unwrap();
    quarters.sort();
    let mut plan_kept: Vec<String> = b.plan_kept(0.0).unwrap().into_iter().collect();
    plan_kept.sort();
    let mut pic = vec![];
    for k in &ids {
        for n in [4, 5] {
            for i in [0, 1, 2, -1] {
                pic.push(b.pic(k, 1, n, i).unwrap());
            }
        }
    }
    let mut pic_kept = vec![];
    for k in &ids {
        for n in ["ab12cd34ef.png", "bad name.png"] {
            pic_kept.push(path(b.pic_kept(k, n)));
        }
    }
    json!({
        "fts": b.fts,
        "spaces": b.spaces().unwrap(),
        "all": b.all().unwrap(),
        "get": with(&["s-none"]).iter().map(|k| b.get(k).unwrap()).collect::<Vec<_>>(),
        "said": ids.iter().map(|k| b.said(k, 200, false).unwrap()).collect::<Vec<_>>(),
        "talk": ids.iter().map(|k| b.said(k, 3, true).unwrap()).collect::<Vec<_>>(),
        "find": qs.iter().map(|q| json!([q, b.find(q, 40).unwrap()])).collect::<Vec<_>>(),
        "find_limit": b.find("o", 2).unwrap(),
        "reading": (["/t/c1.jsonl", "/t/c2.jsonl", "/t/none"].iter().map(|p| b.reading(p).unwrap()).collect::<Vec<_>>()),
        "readings": b.readings().unwrap(),
        "stale": b.stale().unwrap(),
        "said_n": ids.iter().map(|k| { let (n, p) = b.said_n(k).unwrap(); json!([n, p]) }).collect::<Vec<_>>(),
        "said_in": ids.iter().map(|k| b.said_in(k, 1).unwrap()).collect::<Vec<_>>(),
        "asks": ids.iter().map(|k| b.asks(k).unwrap()).collect::<Vec<_>>(),
        "plans": b.plans().unwrap(),
        "reviews": b.reviews().unwrap(),
        "review": [b.review("day", "2026-11-16").unwrap(), b.review("year", "2026").unwrap()],
        "meta": [b.meta("v", None).unwrap(), b.meta("lang", None).unwrap(), b.meta("none", None).unwrap()],
        "between": [b.said_between(0.0, 1e10).unwrap(), b.said_between(1103.0, 1163.0).unwrap()],
        "tally": [b.said_tally(0.0, 1e10).unwrap(), b.said_tally(1103.0, 1163.0).unwrap()],
        "last": [b.said_last(0.0, 1e10).unwrap(), b.said_last(0.0, 1.0).unwrap()],
        "quarters": quarters,
        "plan_kept": plan_kept,
        "pic": pic,
        "pic_dir": with(&["../x", ""]).iter().map(|k| path(b.pic_dir(k))).collect::<Vec<_>>(),
        "pic_kept": pic_kept,
        "nearest": (["/r/sturnus/web", "/r/other2/a", "/r/gone", "/x", ""].iter().map(|f| nearest(&b.spaces().unwrap(), f)).collect::<Vec<_>>()),
        "norm": (["~root/x", "~nosuchuser-zz/y", "/r/../r/./a/", "rel/../x", "//r//a", ""].iter().map(|p| norm(p)).collect::<Vec<_>>()),
    })
}

/// What the Rust does on a record the Python left: a pass with a session gone on and a new one, more words, a
/// conversation the person deleted not found again, a session archived and deleted.
fn more(b: &Book) {
    let got = bind(
        b,
        &[
            row(
                json!({"id": "claude:c2", "session": "c2", "pid": 600, "pid_at": 1700, "loc": {"mux": "zellij", "session": "work", "pane": "7"}}),
            ),
            row(
                json!({"id": "claude:c5", "session": "c5", "pid": 505, "pid_at": 1790, "name": "five", "loc": {"mux": "zellij", "session": "work", "pane": "9"}, "transcript": "/t/c5.jsonl"}),
            ),
        ],
        1800.0,
        0.0,
        None,
    );
    b.say(
        &got["claude:c5"],
        1,
        "/t/c5.jsonl",
        30,
        &[json!({"who": "user", "text": "继续 from the Rust", "at": 1801})],
        0,
        false,
    )
    .unwrap();
    assert_eq!(
        b.learn(
            &[json!({"kind": "codex", "conv": "old2", "folder": "/elsewhere", "at": 60})],
            Some(5000.0)
        )
        .unwrap(),
        0
    );
    let old1 = b
        .all()
        .unwrap()
        .into_iter()
        .find(|k| k["seg"]["conv"] == "old1")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    b.set(&old1, &json!({"archived": true})).unwrap();
    b.drop(&old1).unwrap();
}

#[track_caller]
fn same_text(rust: &str, python: &str) {
    if rust != python {
        let (r, p): (Value, Value) = (
            serde_json::from_str(rust).unwrap(),
            serde_json::from_str(python).unwrap(),
        );
        for (k, v) in r.as_object().unwrap() {
            if p.get(k) != Some(v) || dumps(v, false) != dumps(&p[k], false) {
                panic!(
                    "'{k}' differs:\n  rust: {}\npython: {}",
                    dumps(v, false),
                    dumps(&p[k], false)
                );
            }
        }
        panic!("differs:\n  rust: {rust}\npython: {python}");
    }
}

#[test]
fn a_record_the_python_made_is_read_by_the_rust_as_the_python_reads_it() {
    let (_t, dir) = tmp();
    let db = dir.join("state").join("sessions.db");
    let py = python(&dir, "make", &db);
    let b = Book::new(Some(&db)).unwrap();
    same_text(&dumps(&reads(&b), false), &py);
    // (and the Rust goes on with what the Python left, and the Python reads that as the Rust does)
    more(&b);
    same_text(&dumps(&reads(&b), false), &python(&dir, "read", &db));
}

#[test]
fn a_record_the_rust_made_is_read_by_the_python_as_the_rust_reads_it() {
    let (_t, dir) = tmp();
    let db = dir.join("state").join("sessions.db");
    let b = Book::new(Some(&db)).unwrap();
    make(&b);
    same_text(&dumps(&reads(&b), false), &python(&dir, "read", &db));
}

const TABLES: [&str; 13] = [
    "spaces",
    "places",
    "kept",
    "segs",
    "terms",
    "meta",
    "said",
    "reads",
    "plans",
    "plan_runs",
    "starts",
    "dropped",
    "reviews",
];

/// Every row of every table, as written, in the order written; the random parts (ids, and times taken from the clock
/// as the work was done) put as what they are.
fn rows_of(db: &Path) -> Value {
    let c = Connection::open(db).unwrap();
    let mut out = Map::new();
    for t in TABLES {
        let mut rows = dicts(&c, &format!("SELECT * FROM {t} ORDER BY rowid"), []).unwrap();
        if t == "said" {
            // (what a step changed, which the Python does not know of: nothing here says it)
            for r in &mut rows {
                assert!(r.shift_remove("made").is_none_or(|m| m.is_null()));
            }
        }
        out.insert(t.into(), json!(rows));
    }
    out.insert(
        "words".into(),
        json!(
            dicts(
                &c,
                "SELECT rowid, text, kept, seg, n FROM words ORDER BY rowid",
                []
            )
            .unwrap()
        ),
    );
    let mut v = Value::Object(out);
    let (id, now) = (
        Regex::new(r"\A[swp]-[0-9a-f]{8}\z").unwrap(),
        sturnus_base::now(),
    );
    fn walk(v: &mut Value, id: &Regex, now: f64, seen: &mut Vec<String>) {
        match v {
            Value::String(s) if id.is_match(s) => {
                let i = seen.iter().position(|x| x == s).unwrap_or_else(|| {
                    seen.push(s.clone());
                    seen.len() - 1
                });
                *v = json!(format!("<id {i}>"));
            }
            Value::Number(n) if n.as_f64().is_some_and(|f| (f - now).abs() < 86400.0) => {
                *v = json!("<now>")
            }
            Value::Array(a) => a.iter_mut().for_each(|x| walk(x, id, now, seen)),
            Value::Object(o) => o.values_mut().for_each(|x| walk(x, id, now, seen)),
            _ => {}
        }
    }
    walk(&mut v, &id, now, &mut vec![]);
    v
}

/// The file's shape: what sqlite_master holds (tables, indexes, the search's own tables, with their SQL), each
/// table's columns, and the pragmas a reader could tell apart.
fn schema(db: &Path) -> Value {
    let c = Connection::open(db).unwrap();
    let master = dicts(
        &c,
        "SELECT type, name, tbl_name, sql FROM sqlite_master ORDER BY type, name",
        [],
    )
    .unwrap();
    let mut info = Map::new();
    for t in TABLES.iter().chain(&["words"]) {
        info.insert(
            t.to_string(),
            json!(dicts(&c, &format!("PRAGMA table_info({t})"), []).unwrap()),
        );
    }
    let mut pragmas = Map::new();
    for p in [
        "journal_mode",
        "user_version",
        "application_id",
        "auto_vacuum",
        "encoding",
        "page_size",
        "foreign_keys",
        "schema_version",
    ] {
        let v = c
            .query_row(&format!("PRAGMA {p}"), [], |r| value(r.get_ref(0)?))
            .unwrap();
        pragmas.insert(p.into(), v);
    }
    json!({"master": master, "columns": info, "pragmas": pragmas})
}

/// 0.50.1 adds exactly these indexes to the Python schema, 0.66.1 this column. Have SQLite build
/// the expected schema on a disposable copy, including its schema_version.
/// The original Python database stays untouched for the read comparisons.
fn expected_schema(python: &Path) -> Value {
    let expected = python.with_extension("expected.db");
    std::fs::copy(python, &expected).unwrap();
    Connection::open(&expected)
        .unwrap()
        .execute_batch(
            "CREATE INDEX terms_active ON terms(kept,n DESC) WHERE ended IS NULL;
             CREATE INDEX reads_kept_clipped ON reads(kept, clipped);
             CREATE INDEX plan_runs_plan_at ON plan_runs(plan, at DESC);
             ALTER TABLE said ADD COLUMN made TEXT;",
        )
        .unwrap();
    schema(&expected)
}

#[test]
fn the_same_work_writes_the_same_rows_and_the_same_tables() {
    let (_t, dir) = tmp();
    let (py_db, rs_db) = (
        dir.join("py").join("sessions.db"),
        dir.join("rs").join("sessions.db"),
    );
    python(&dir, "make", &py_db);
    make(&Book::new(Some(&rs_db)).unwrap());
    let (py, rs) = (rows_of(&py_db), rows_of(&rs_db));
    for t in TABLES.iter().chain(&["words"]) {
        assert_eq!(dumps(&rs[t], false), dumps(&py[t], false), "table {t}");
    }
    assert_eq!(
        dumps(&schema(&rs_db), false),
        dumps(&expected_schema(&py_db), false)
    );
    // (the picture the person sent, kept beside the record, the same)
    let pics = |root: &Path| {
        let d = root.parent().unwrap().join("pics");
        let k = std::fs::read_dir(&d)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect::<Vec<_>>();
        assert_eq!(k.len(), 1);
        std::fs::read_dir(&k[0])
            .unwrap()
            .map(|e| {
                (
                    e.as_ref().unwrap().file_name(),
                    std::fs::read(e.unwrap().path()).unwrap(),
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(pics(&rs_db), pics(&py_db));
}

#[test]
fn a_record_from_an_earlier_version_is_brought_up_the_same() {
    let (_t, dir) = tmp();
    let fresh = dir.join("fresh").join("sessions.db");
    python(&dir, "make", &fresh);
    // (taken back to before worktrees, models, unread words, reading numbers, pictures and the search were kept)
    Connection::open(&fresh)
        .unwrap()
        .execute_batch(
            "ALTER TABLE kept DROP COLUMN wt; ALTER TABLE kept DROP COLUMN wt_branch; ALTER TABLE kept DROP COLUMN meta;
             ALTER TABLE kept DROP COLUMN replied; ALTER TABLE kept DROP COLUMN seen; ALTER TABLE reads DROP COLUMN v;
             ALTER TABLE said DROP COLUMN pics; DROP TABLE words;",
        )
        .unwrap();
    let (py_db, rs_db) = (
        dir.join("py").join("sessions.db"),
        dir.join("rs").join("sessions.db"),
    );
    for d in [&py_db, &rs_db] {
        std::fs::create_dir_all(d.parent().unwrap()).unwrap();
        std::fs::copy(&fresh, d).unwrap();
    }
    python(&dir, "open", &py_db);
    let b = Book::new(Some(&rs_db)).unwrap();
    assert!(b.fts);
    assert_eq!(
        dumps(&schema(&rs_db), false),
        dumps(&expected_schema(&py_db), false)
    );
    assert_eq!(
        dumps(&rows_of(&rs_db), false),
        dumps(&rows_of(&py_db), false)
    );
    // (and what each then reads of it is the same)
    let folder = |d: &Path| format!("{}/", d.parent().unwrap().display());
    same_text(
        &dumps(&reads(&b), false),
        &python(&dir, "read", &py_db).replace(&folder(&py_db), &folder(&rs_db)),
    );
}
