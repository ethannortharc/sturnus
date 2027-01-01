//! terms.py and this crate, side by side: the cases of tests/cross/cases.json run through both, with the same stand-in
//! for amail's process helpers (a table of processes) and for `run()` (it records and answers by rules; nothing is
//! run). For every case, what each call returned, every command line built, its time limit and the environment it was
//! given (as what differs from the process's own) must be the same.
//!
//!     cargo test -p sturnus-terms --test cross
//!
//! It runs `python3` on reference/terms.py (tests/cross/terms_cases.py).
//!
//! And the browser's terminal: the same frames from the page played to the Python's `term_bridge` (reference/sturnus
//! loaded as its tests load it, tests/cross/bridge_side.py) and to the Rust's, with a program of the test's own
//! in the terminal; what the page is sent back must be the same.

mod common;

use std::collections::HashMap;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use common::{EnvGuard, Fake, P, Rule, Runs, frame, lock, read_frame};
use regex::Regex;
use serde_json::{Map, Value, json};
use sturnus_base::lang::{Lang, with_lang};
use sturnus_terms::{Env, Loc, Proc, Ran, Terms, WAYS, loc_of, way, way_named};

fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

fn strs(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| a.iter().map(s).collect())
        .unwrap_or_default()
}

fn loc(v: &Value) -> Loc {
    Loc::from_value(v).unwrap()
}

fn opt_loc(l: Option<Loc>) -> Value {
    l.map(|l| l.to_value()).unwrap_or(Value::Null)
}

fn procs(v: &Value) -> Vec<Proc> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|p| Proc {
            pid: p["pid"].as_i64().unwrap(),
            comm: s(&p["comm"]),
            args: strs(&p["args"]),
            start: p["start"].as_f64().unwrap_or(0.0),
        })
        .collect()
}

fn ran(r: &Ran) -> Value {
    json!([r.returncode, r.stdout, r.stderr])
}

fn said(r: (bool, String)) -> Value {
    json!([r.0, r.1])
}

fn started(r: anyhow::Result<(bool, String, Option<Loc>)>) -> Value {
    match r {
        Ok((ok, words, l)) => json!([ok, words, opt_loc(l)]),
        Err(e) => json!({"raised": e.to_string()}),
    }
}

/// What an environment given to a program differs in from this process's own.
fn envdiff(env: Option<&Env>) -> Value {
    let Some(env) = env else { return Value::Null };
    let here: HashMap<String, String> = std::env::vars_os()
        .map(|(k, v)| {
            (
                k.to_string_lossy().into_owned(),
                v.to_string_lossy().into_owned(),
            )
        })
        .collect();
    let mut set = Map::new();
    for (k, v) in env {
        if here.get(k) != Some(v) {
            set.insert(k.clone(), json!(v));
        }
    }
    let mut unset: Vec<&String> = here.keys().filter(|k| !env.contains_key(*k)).collect();
    unset.sort();
    json!({"set": set, "unset": unset})
}

fn tree(path: &Path) -> Value {
    fn walk(root: &Path, d: &Path, out: &mut Vec<Value>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        let mut es: Vec<_> = rd.flatten().map(|e| e.path()).collect();
        es.sort();
        let (dirs, files): (Vec<_>, Vec<_>) = es.into_iter().partition(|p| p.is_dir());
        for f in files {
            out.push(json!([
                f.strip_prefix(root).unwrap().to_string_lossy(),
                std::fs::read_to_string(&f).unwrap_or_default()
            ]));
        }
        for d in dirs {
            walk(root, &d, out);
        }
    }
    let mut out = Vec::new();
    walk(path, path, &mut out);
    Value::Array(out)
}

/// One call of a case, as terms_cases.py's CALLS make it.
fn call(t: &Terms, name: &str, a: &[Value]) -> Value {
    let arg = |i: usize| a.get(i).cloned().unwrap_or(Value::Null);
    let via = |i: usize| arg(i).as_i64();
    match name {
        "client_session" => json!(sturnus_terms::client_session(&strs(&a[0]))),
        "zellij_clients" => Value::Array(
            t.zellij_clients(&procs(&a[0]))
                .into_iter()
                .map(
                    |c| json!({"pid": c.pid, "session": c.session, "via": c.via, "start": c.start}),
                )
                .collect(),
        ),
        "zellij_sessions" => {
            let ps = a.first().map(procs);
            json!(t.zellij_sessions(ps.as_deref()))
        }
        "procs" => Value::Array(
            t.procs()
                .into_iter()
                .map(|p| json!({"pid": p.pid, "comm": p.comm, "args": p.args, "start": p.start}))
                .collect(),
        ),
        "bg_shells" => {
            let parents: Vec<i64> = a[0]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_i64().unwrap())
                .collect();
            let mut m = Map::new();
            for (k, v) in t.bg_shells(&parents) {
                m.insert(k.to_string(), json!(v));
            }
            Value::Object(m)
        }
        "environ" => json!(t.environ(a[0].as_i64().unwrap())),
        "place_of" => opt_loc(t.place_of(a[0].as_i64().unwrap())),
        "place_from" => opt_loc(t.place_from(&a[0])),
        "term_env" => {
            let more: Vec<(String, String)> = a[0]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), s(v)))
                .collect();
            let more: Vec<(&str, &str)> =
                more.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            envdiff(Some(&t.term_env(&more)))
        }
        "default_lang" => json!(t.default_lang()),
        "zellij_cache_roots" => json!(t.zellij_cache_roots()),
        "zellij_saved" => json!(t.zellij_saved(&s(&a[0]))),
        "set_aside_saved" => json!(t.set_aside_saved(&s(&a[0]))),
        "tmux.sockets" => json!(t.tmux().sockets()),
        "tmux.names" => json!(t.tmux().names(&s(&a[0]))),
        "tmux.place" => opt_loc(t.tmux().place(&s(&a[0]), &s(&a[1]))),
        "tmux.sessions" => json!(t.tmux().sessions()),
        "tmux.clients" => Value::Array(
            t.tmux()
                .clients()
                .into_iter()
                .map(|c| json!({"tty": c.tty, "session": c.session, "pid": c.pid, "sock": c.sock}))
                .collect(),
        ),
        "tmux.focus" => said(t.tmux().focus(&loc(&a[0]), via(1))),
        "tmux.title" => json!(t.tmux().title(&loc(&a[0]), &s(&a[1]))),
        "tmux.type" => json!(
            t.tmux()
                .r#type(&loc(&a[0]), &s(&a[1]), a[2].as_bool().unwrap())
        ),
        "tmux.new" => {
            started(
                t.tmux()
                    .new(&s(&a[0]), &s(&a[1]), &s(&a[2]), &strs(&a[3]), &strs(&a[4])),
            )
        }
        "env_of" => json!(t.env_of(a[0].as_i64().unwrap(), &s(&a[1]))),
        "cwd_of" => json!(t.cwd_of(a[0].as_i64().unwrap())),
        "zj" => {
            let args = strs(&a[1]);
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            ran(&t.zj(
                &s(&a[0]),
                &args,
                a.get(2).and_then(Value::as_u64).unwrap_or(5),
            ))
        }
        "zellij_server" => json!(t.zellij_server(&s(&a[0]))),
        "zellij_room" => match t.zellij_room(&s(&a[0]), &s(&a[1])) {
            Some(r) => json!({"ok": r.ok, "held": r.held, "limit": r.limit, "need": r.need}),
            None => Value::Null,
        },
        "zellij_marked" => opt_loc(t.zellij_marked(&s(&a[0]), &s(&a[1]))),
        "focused" => {
            let mut f: Vec<String> = t.focused(&s(&a[0])).into_iter().collect();
            f.sort();
            json!(f)
        }
        "focus_in" => json!(t.focus_in(&s(&a[0]), &s(&a[1]))),
        "marked" => opt_loc(t.marked(&s(&a[0]))),
        "plugin_v" => json!(t.plugin_v()),
        "clients_of" => json!(t.clients_of(&s(&a[0]))),
        "plugin" => {
            let client = arg(2);
            ran(&t.plugin(&s(&a[0]), &s(&a[1]), client.as_str()))
        }
        "ask_grant" => ran(&t.ask_grant(&s(&a[0]))),
        "in_view" => json!(t.in_view(&loc(&a[0]))),
        "origin_of" => json!(t.origin_of(a[0].as_i64().unwrap())),
        "go_to" => {
            let l = Loc::from_value(&a[0]);
            said(t.go_to(l.as_ref(), via(1)))
        }
        "jump" => said(t.jump(&loc(&a[0]), via(1))),
        // (the Rust's has `tmux -u`, fixed in 0.45.2: levelled, see `common::levelled`)
        "term_argv" => json!(common::levelled(&t.term_argv(&loc(&a[0])))),
        "pane_screen" => {
            let (ok, text, w) = t.pane_screen(&loc(&a[0]));
            json!([ok, text, w])
        }
        "zellij_bring" => {
            t.zellij_bring(&loc(&a[0]), &strs(&a[1]));
            Value::Null
        }
        "loc_of" => opt_loc(loc_of(&a[0])),
        "there" => json!(t.there(Loc::from_value(&a[0]).as_ref())),
        "pane_action" => {
            let args = strs(&a[2]);
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            t.pane_action(&loc(&a[0]), &s(&a[1]), &args)
                .map(|r| ran(&r))
                .unwrap_or(Value::Null)
        }
        "type_in" => {
            let (ok, why) = t.type_in(
                &loc(&a[0]),
                &s(&a[1]),
                a[2].as_bool().unwrap(),
                a.get(3).and_then(Value::as_bool).unwrap_or(true),
            );
            json!([ok, why])
        }
        "rename_pane" => json!(t.rename_pane(&loc(&a[0]), &s(&a[1]))),
        "attach_words" => json!(sturnus_terms::attach_words(&loc(&a[0]))),
        "enter" => match t.enter(&loc(&a[0])) {
            Ok(r) => said(r),
            Err(e) => json!({"raised": e.to_string()}),
        },
        "slug" => json!(sturnus_terms::slug(
            &s(&a[0]),
            &a.get(1).map(s).unwrap_or_else(|| "sturnus".into())
        )),
        "kdl" => json!(sturnus_terms::kdl(&s(&a[0]))),
        "way.label" => json!(way_named(&s(&a[0])).unwrap().label()),
        "way.group" => {
            let w = way_named(&s(&a[0])).unwrap();
            let (space, kept) = (arg(1), arg(2));
            let prefer = arg(3);
            json!(w.group(
                (!space.is_null()).then_some(&space),
                (!kept.is_null()).then_some(&kept),
                prefer.as_str()
            ))
        }
        "way.start" => {
            let w = way_named(&s(&a[0])).unwrap();
            started(w.start(
                t,
                &s(&a[1]),
                &s(&a[2]),
                &s(&a[3]),
                &strs(&a[4]),
                &strs(&a[5]),
                &s(&a[6]),
            ))
        }
        "way.usable" => json!(way_named(&s(&a[0])).unwrap().usable()),
        "way" => json!(way(&a[0], &a.get(1).map(s).unwrap_or_default()).key()),
        "WAYS" => json!(WAYS.iter().map(|w| w.key()).collect::<Vec<_>>()),
        "file" => json!(std::fs::read_to_string(s(&a[0])).unwrap_or_default()),
        "tree" => tree(Path::new(&s(&a[0]))),
        other => panic!("no call {other}"),
    }
}

/// The case's own cache in place of @CACHE, in what a call is given.
fn put(v: &Value, cache: &str) -> Value {
    match v {
        Value::String(x) => json!(x.replace("@CACHE", cache)),
        Value::Array(a) => Value::Array(a.iter().map(|x| put(x, cache)).collect()),
        Value::Object(o) => {
            Value::Object(o.iter().map(|(k, x)| (k.clone(), put(x, cache))).collect())
        }
        other => other.clone(),
    }
}

fn run_case(i: usize, case: &Value, caches: &Path, wasm: &Path) -> Value {
    let cache = caches.join(i.to_string()).display().to_string();
    let mut env = EnvGuard::new();
    if let Some(set) = case.pointer("/env/set").and_then(Value::as_object) {
        for (k, v) in set {
            env.set(k, v.as_str().unwrap());
        }
    }
    for k in case
        .pointer("/env/unset")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
    {
        env.unset(k.as_str().unwrap());
    }
    let table: Vec<P> = case
        .get("procs")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(P::from_value).collect())
        .unwrap_or_default();
    let fake = Fake::new(table);
    let fake = match case.get("mac").and_then(Value::as_bool) {
        Some(mac) => {
            let t = std::mem::take(&mut *fake.table.lock().unwrap());
            Arc::new(Fake {
                table: std::sync::Mutex::new(t),
                mac,
                env_asked: Default::default(),
            })
        }
        None => fake,
    };
    let rules: Vec<Rule> = case
        .get("rules")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(Rule::from_value).collect())
        .unwrap_or_default();
    let runs = Runs::new(rules, Some(fake.clone()));
    let config = case.get("config").cloned().unwrap_or(json!({}));
    let t = sturnus_terms::setup(Arc::new(move || config.clone()), &cache, wasm, "0.0.0-test")
        .with_procs(fake)
        .with_run(runs.func());
    let lang = if case.get("lang").and_then(Value::as_str) == Some("en") {
        Lang::En
    } else {
        Lang::Zh
    };
    let results: Vec<Value> = with_lang(Some(lang), || {
        case["calls"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                let c = put(c, &cache);
                let c = c.as_array().unwrap();
                call(&t, c[0].as_str().unwrap(), &c[1..])
            })
            .collect()
    });
    // (that a new group keeps nothing of what its first session was given is this program's own: tests/test_app.rs)
    let calls: Vec<Value> = runs
        .calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| c.argv.iter().all(|a| a != "set-environment"))
        .map(|c| json!({"argv": c.argv, "timeout": c.timeout, "env": envdiff(c.env.as_ref())}))
        .collect();
    let text = json!({"name": case["name"], "results": results, "calls": calls}).to_string();
    serde_json::from_str(&text.replace(&cache, "@CACHE")).unwrap()
}

/// What may differ between two runs and is not compared: the random part of a name, the time in a folder's name, a
/// number's form (300 and 300.0).
fn norm(v: &Value) -> Value {
    static RANDOM: std::sync::LazyLock<Regex> =
        std::sync::LazyLock::new(|| Regex::new(r"deck-web-[0-9a-f]{6}|-\d{8}-\d{6}").unwrap());
    match v {
        Value::String(x) => {
            json!(
                RANDOM.replace_all(x, |m: &regex::Captures| if m[0].starts_with("deck-web-") {
                    "deck-web-XXXXXX".to_string()
                } else {
                    "-STAMP".to_string()
                })
            )
        }
        Value::Number(n) => json!(n.as_f64().unwrap()),
        Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), norm(x))).collect()),
        other => other.clone(),
    }
}

/// The places the cases name, made: Zellij's saved sessions under HOME (and XDG for Linux), the socket files, a link.
fn make_places(d: &Path) {
    let saved = |root: &Path| {
        for (sub, files) in [
            (
                "contract_version_1/session_info/grp",
                vec![("a.kdl", "one")],
            ),
            (
                "contract_version_2/session_info/grp",
                vec![("b.kdl", "two"), ("sub/c.kdl", "three")],
            ),
            (".hidden/session_info/grp", vec![("x", "hidden")]),
        ] {
            for (f, text) in files {
                let p = root.join(sub).join(f);
                std::fs::create_dir_all(p.parent().unwrap()).unwrap();
                std::fs::write(p, text).unwrap();
            }
        }
        let f = root.join("contract_version_3/session_info/grp");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, "a file, not a folder").unwrap();
    };
    saved(&d.join("home/Library/Caches/org.Zellij-Contributors.Zellij"));
    saved(&d.join("xdg/zellij"));
    for dir in ["home-empty", "xdg-empty", "zj-real"] {
        std::fs::create_dir_all(d.join(dir)).unwrap();
    }
    std::os::unix::fs::symlink(d.join("zj-real"), d.join("zj-link")).unwrap();
    // SAFETY: getuid cannot fail.
    let uid = unsafe { libc::getuid() };
    let sock = d.join(format!("tmx/tmux-{uid}/default"));
    std::fs::create_dir_all(sock.parent().unwrap()).unwrap();
    for f in [sock, d.join("other.sock"), d.join("tmsock")] {
        std::fs::write(f, "").unwrap();
    }
    std::fs::write(d.join("zellij-jump.wasm"), b"\0asm a build of the plugin").unwrap();
}

#[test]
fn the_cases_come_out_the_same_through_the_python_and_the_rust() {
    let tmp = lock();
    let d = common::fresh(&tmp, "cross");
    make_places(&d);
    // (what a terminal's environment changes shows whatever shell the tests are run from)
    let mut env = EnvGuard::new();
    env.set("TERM", "dumb").unset("COLORTERM");
    // (that a terminal is given nothing of the session these are run in is this program's own: tests/test_app.rs. So
    // is which instance of the plugin does it with no terminal attached, and that words are not typed again after a
    // failure)
    for k in sturnus_base::procs::MARKS {
        env.unset(k);
    }
    // SAFETY: getuid cannot fail.
    let uid = unsafe { libc::getuid() };
    let here = env!("CARGO_MANIFEST_DIR");
    let text = std::fs::read_to_string(format!("{here}/tests/cross/cases.json"))
        .unwrap()
        .replace("@HOME", &d.join("home").display().to_string())
        .replace("@UID", &uid.to_string())
        .replace("@D", &d.display().to_string());
    let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
    std::fs::write(d.join("cases.json"), &text).unwrap();
    let wasm = d.join("zellij-jump.wasm");
    let terms_py = format!("{here}/../../reference/terms.py");
    let out = Command::new("python3")
        .arg("-I")
        .arg(format!("{here}/tests/cross/terms_cases.py"))
        .args([
            &terms_py,
            d.join("cases.json").to_str().unwrap(),
            d.join("cache-py").to_str().unwrap(),
            wasm.to_str().unwrap(),
            d.join("py.json").to_str().unwrap(),
        ])
        .output()
        .expect("python3");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let py: Vec<Value> =
        serde_json::from_str(&std::fs::read_to_string(d.join("py.json")).unwrap()).unwrap();
    assert_eq!(py.len(), cases.len());
    let mut differ = Vec::new();
    for (i, case) in cases.iter().enumerate() {
        let rs = run_case(i, case, &d.join("cache-rs"), &wasm);
        let (a, b) = (norm(&py[i]), norm(&rs));
        if a != b {
            differ.push(format!(
                "case {i}: {}\n  python: {}\n  rust:   {}",
                case["name"],
                serde_json::to_string(&a).unwrap(),
                serde_json::to_string(&b).unwrap()
            ));
        }
    }
    let calls: usize = py
        .iter()
        .map(|c| c["calls"].as_array().unwrap().len())
        .sum();
    let results: usize = py
        .iter()
        .map(|c| c["results"].as_array().unwrap().len())
        .sum();
    assert!(
        differ.is_empty(),
        "{} of {} cases differ:\n{}",
        differ.len(),
        cases.len(),
        differ.join("\n\n")
    );
    eprintln!(
        "{} cases, {results} calls of terms, {calls} command lines built: the same",
        cases.len()
    );
}

// ---------- the browser's terminal ----------

enum Step {
    /// A frame from the page: opcode, whole or not, data, masked or not.
    Send(u8, bool, &'static [u8], bool),
    /// Read until what the terminal showed holds this.
    Wait(&'static str),
    /// Read until a frame of this opcode comes.
    WaitOp(u8),
}

use Step::*;

/// The page's side: frames played, and what came back, read to the end of the connection.
fn play(c: &mut std::os::unix::net::UnixStream, steps: &[Step]) -> Vec<(u8, Vec<u8>)> {
    use std::io::Write;
    c.set_read_timeout(Some(std::time::Duration::from_secs(8)))
        .unwrap();
    let mut got: Vec<(u8, Vec<u8>)> = Vec::new();
    let shown = |got: &[(u8, Vec<u8>)]| {
        String::from_utf8_lossy(
            &got.iter()
                .filter(|f| f.0 == 2)
                .flat_map(|f| f.1.clone())
                .collect::<Vec<u8>>(),
        )
        .into_owned()
    };
    for step in steps {
        match step {
            Send(op, fin, data, masked) => c
                .write_all(&frame(*op, *fin, data, masked.then_some([9, 8, 7, 6])))
                .unwrap(),
            Wait(text) => {
                while !shown(&got).contains(text) {
                    match read_frame(c) {
                        Some(f) => got.push(f),
                        None => break,
                    }
                }
            }
            WaitOp(op) => {
                while !got.iter().any(|f| f.0 == *op) {
                    match read_frame(c) {
                        Some(f) => got.push(f),
                        None => break,
                    }
                }
            }
        }
    }
    while let Some(f) = read_frame(c) {
        got.push(f);
    }
    got
}

/// What the page was sent, its pieces of output run together: ["B", text] and [opcode, data].
fn seen(frames: &[(u8, Vec<u8>)]) -> Value {
    let mut out: Vec<Value> = Vec::new();
    for (op, d) in frames {
        let text = String::from_utf8_lossy(d).into_owned();
        if *op == 2
            && let Some(last) = out.last_mut()
            && last[0] == "B"
        {
            last[1] = json!(format!("{}{text}", last[1].as_str().unwrap()));
            continue;
        }
        out.push(if *op == 2 {
            json!(["B", text])
        } else {
            json!([op, text])
        });
    }
    Value::Array(out)
}

fn scenarios() -> Vec<(&'static str, Vec<&'static str>, Vec<Step>)> {
    let sh = |script: &'static str| vec!["/bin/sh", "-c", script];
    vec![
        (
            "keys, a ping, and the page's close",
            vec!["/bin/cat"],
            vec![
                Send(2, true, b"abc\n", true),
                Wait("abc\r\nabc"),
                Send(9, true, b"p1", true),
                WaitOp(10),
                Send(8, true, b"", true),
            ],
        ),
        (
            "a size, then the program ends",
            sh("sleep 0.3; stty size; read x; stty size"),
            vec![
                Wait("24 80"),
                Send(1, true, br#"{"cols": 100, "rows": 30}"#, true),
                Send(2, true, b"\n", true),
            ],
        ),
        (
            "a size that is no JSON ends it",
            vec!["/bin/cat"],
            vec![Send(1, true, b"not json", true)],
        ),
        (
            "a size with a key missing ends it",
            vec!["/bin/cat"],
            vec![Send(1, true, br#"{"cols": 100}"#, true)],
        ),
        (
            "a size too large ends it",
            vec!["/bin/cat"],
            vec![Send(1, true, br#"{"cols": 70000, "rows": 30}"#, true)],
        ),
        (
            "a size as words and a fraction",
            sh("sleep 0.3; read x; stty size"),
            vec![
                Send(1, true, br#"{"cols": "120", "rows": 40.9}"#, true),
                Send(2, true, b"\n", true),
            ],
        ),
        (
            "a size in two pieces",
            sh("sleep 0.3; read x; stty size"),
            vec![
                Send(1, false, b"{\"cols\": 90,", true),
                Send(0, true, b" \"rows\": 20}", true),
                Send(2, true, b"\n", true),
            ],
        ),
        (
            "a ping between the pieces loses the size",
            sh("sleep 0.3; read x; stty size"),
            vec![
                Send(1, false, b"{\"cols\": 90,", true),
                Send(9, true, b"x", true),
                Send(0, true, b" \"rows\": 20}", true),
                WaitOp(10),
                Send(2, true, b"\n", true),
            ],
        ),
        (
            "keys unmasked, and long ones",
            vec!["/bin/cat"],
            vec![
                Send(2, true, b"xyz\n", false),
                Wait("xyz\r\nxyz"),
                Send(2, true, &[b'q'; 200], true),
                Send(2, true, b"\n", true),
                Wait("qq\r\nqqqqqqqqqq"),
                Send(8, true, b"", true),
            ],
        ),
        ("a program that ends by itself", sh("echo bye"), vec![]),
        (
            "a program that cannot be started",
            vec!["/nowhere/not-a-program"],
            vec![],
        ),
    ]
}

#[test]
fn the_page_is_sent_the_same_by_the_python_s_bridge_and_the_rust_s() {
    let tmp = lock();
    let d = common::fresh(&tmp, "cross-bridge");
    let here = env!("CARGO_MANIFEST_DIR");
    let list = scenarios();
    let argvs: Vec<Vec<&str>> = list.iter().map(|x| x.1.clone()).collect();
    // (the Python's: one process, a connection to this socket for each, in turn)
    let path = d.join("b.sock");
    let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
    let mut py = Command::new("python3");
    py.arg("-I")
        .arg(format!("{here}/tests/cross/bridge_side.py"))
        .arg(format!("{here}/../../reference/sturnus"))
        .arg(serde_json::to_string(&argvs).unwrap())
        .arg(&path);
    for (k, v) in [
        ("STURNUS_CONF", "conf/config.json"),
        ("STURNUS_CACHE", "cache"),
        ("AMAIL_HOME", "mail"),
        ("STURNUS_TASKS", "tasks.db"),
        ("AMAIL_CLAUDE_SESSIONS", "none"),
        ("HOME", "home"),
    ] {
        py.env(k, d.join(v));
    }
    py.env("AMAIL_NAME", "terms-cross")
        .env("LANG", "en_US.UTF-8");
    let mut child = py.spawn().unwrap();
    let mut python = Vec::new();
    for _ in &list {
        let (mut c, _) = listener.accept().unwrap();
        let steps = &list[python.len()].2;
        python.push(play(&mut c, steps));
    }
    assert!(child.wait().unwrap().success());
    let t = Arc::new(common::terms(
        &d,
        Fake::new(vec![]),
        &Runs::new(vec![], None),
    ));
    let mut differ = Vec::new();
    for (i, (name, argv, steps)) in list.iter().enumerate() {
        let (mut page, deck) = std::os::unix::net::UnixStream::pair().unwrap();
        let rfile = deck.try_clone().unwrap();
        let (t2, argv) = (
            t.clone(),
            argv.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        );
        let loc = Loc {
            mux: "tmux".into(),
            session: "tmux:t".into(),
            pane: String::new(),
            sock: Some("/nowhere".into()),
        };
        let h = std::thread::spawn(move || {
            sturnus_terms::bridge::term_bridge_with(&t2, rfile, deck, &loc, 80, 24, move |_, _| {
                argv
            })
        });
        let rust = play(&mut page, steps);
        h.join().unwrap();
        let (a, b) = (seen(&python[i]), seen(&rust));
        if a != b || a.as_array().unwrap().last() != Some(&json!([8, ""])) {
            differ.push(format!("{name}\n  python: {a}\n  rust:   {b}"));
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
    eprintln!(
        "{} ways of using the browser's terminal: the page is sent the same",
        list.len()
    );
}
