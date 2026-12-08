//! Add-ons: what other programs add to Sturnus (addons.py).
//!
//!     cargo test -p sturnus-addons --test test_addons
//!
//! Everything runs in a temporary folder: its own settings, mailbox and add-ons folder, and one made-up add-on whose
//! program writes down every call it gets.
//! (Ported from tests/test_addons.py, test for test, with their names and comments. The deck's own parts the Python
//! tests reach through `sturnus` are stand-ins here, in common/mod.rs: its settings read and saved, `tx` and the
//! request's language, amail's hook. That `addons.py` is among the files the deck installs (`S.FILES`) is the deck's to
//! test; that `setup` reads STURNUS_ADDONS is tests/setup.rs.)

mod common;

use std::os::unix::fs::PermissionsExt;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use common::{T, manifest, repo, t};
use regex::Regex;
use serde_json::{Value, json};
use sturnus_addons::py::{dumps, eq, get};
use sturnus_addons::{Addons, Words, add, command, held, keep, read, remove};
use sturnus_base::lang::lang_now;
use sturnus_base::{Lang, now, with_lang};

fn words(zh: &str, en: &str) -> Words {
    Words {
        zh: zh.into(),
        en: en.into(),
    }
}

#[track_caller]
fn same(a: Value, b: Value) {
    assert!(eq(&a, &b), "\n  left: {a}\n right: {b}");
}

impl T {
    /// The sample add-on added, given a server and a token it takes, and switched on.
    fn connected(&self, change: Value) -> (Arc<Addons>, Arc<sturnus_addons::Item>) {
        assert!(
            add(&self.ad, &self.source(None, "src", change))
                .unwrap()
                .is_ok()
        );
        let a = self.addons();
        assert!(
            a.act(&json!({"addon": "sample", "values": {"server": "https://archive.example", "token": "good"}}))
                .unwrap()
                .0
        );
        assert!(a.act(&json!({"addon": "sample", "on": true})).unwrap().0);
        let it = a.item("sample").unwrap();
        (a, it)
    }

    fn said(&self) -> Vec<(String, bool)> {
        self.said.lock().unwrap().clone()
    }
}

fn task(it: &sturnus_addons::Item, i: usize) -> sturnus_addons::Task {
    it.lock().m.as_ref().unwrap().tasks[i].clone()
}

fn set_next(it: &sturnus_addons::Item, id: &str, at: f64) {
    it.lock().tasks.get_mut(id).unwrap().next = at;
}

fn last(it: &sturnus_addons::Item, id: &str) -> Value {
    it.lock().tasks[id].last.clone().unwrap_or(Value::Null)
}

#[test]
fn test_it_is_carried() {
    let t = t();
    assert_eq!(t.addons().view(), Vec::<Value>::new());
    assert_eq!(t.ad.home, t.root.join("addons"));
}

#[test]
fn test_addon_json_is_checked() {
    let t = t();
    for (change, why) in [
        (json!({"id": "Bad Id"}), "id"),
        (json!({"id": "x"}), "id"),
        (json!({"api": 2}), "arrangement"),
        (json!({"api": true}), "arrangement"),
        (json!({"run": "/bin/sh"}), "inside"),
        (json!({"run": "../run.py"}), "inside"),
        (json!({"run": "gone.py"}), "not there"),
        (json!({"events": ["turn_end", "reboot"]}), "event"),
        (json!({"tasks": [{"id": "scan", "every": 5}]}), "every"),
        (
            json!({"tasks": [{"id": "scan", "every": 600}, {"id": "scan", "every": 600}]}),
            "once",
        ),
        (json!({"settings": [{"id": "k", "kind": "html"}]}), "kind"),
    ] {
        let said = read(&t.source(None, "src", change.clone())).unwrap_err();
        assert!(said.contains(why), "{change}: {said}");
    }
    let d = t.src();
    std::fs::set_permissions(d.join("run.py"), std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(read(&d).unwrap_err().contains("may not be run"));
    let m = read(&t.src()).unwrap();
    assert_eq!(
        (
            m.id.as_str(),
            &m.name,
            m.about.zh.as_str(),
            m.tasks[0].every
        ),
        ("sample", &words("样例", "Sample"), "A made-up add-on", 600)
    );
}

#[test]
fn test_added_replaced_and_taken_out() {
    let t = t();
    assert!(add(&t.ad, &t.root.join("no-such-folder")).unwrap().is_err());
    add(&t.ad, &t.src()).unwrap().unwrap();
    let dest = t.ad.home.join("sample");
    assert_eq!(
        std::fs::metadata(&dest).unwrap().permissions().mode() & 0o7777,
        0o700
    );
    same(
        t.conf_addons(),
        json!({"sample": {"on": false, "events": ["turn_end", "session_end"]}}),
    );
    keep(&t.ad, "sample", Some(true), None, false).unwrap();
    // (a newer one over it: it stays on, and wants what the new one asks for)
    let m = add(
        &t.ad,
        &t.source(
            None,
            "src",
            json!({"version": "1.3", "events": ["turn_end"]}),
        ),
    )
    .unwrap()
    .unwrap();
    assert_eq!(m.version, "1.3");
    same(
        t.conf_addons(),
        json!({"sample": {"on": true, "events": ["turn_end"]}}),
    );
    assert_eq!(t.addons().view()[0]["version"], "1.3");
    let big = t.source(None, "big", json!({}));
    for i in 0..301 {
        std::fs::write(big.join(format!("f{i}")), "").unwrap();
    }
    assert!(
        add(&t.ad, &big)
            .unwrap()
            .unwrap_err()
            .contains("small folder")
    );
    assert!(!remove(&t.ad, "../sample").unwrap().is_empty()); // (said why not)
    assert_eq!(remove(&t.ad, "sample").unwrap(), "");
    assert!(!dest.exists());
    same(t.conf_addons(), json!({}));
}

#[test]
fn test_one_that_cannot_be_read_is_shown_not_run() {
    let t = t();
    add(&t.ad, &t.src()).unwrap().unwrap();
    std::fs::write(t.ad.home.join("sample/addon.json"), "{").unwrap();
    let a = t.addons();
    let view = a.view();
    assert_eq!(
        (
            view[0]["id"].as_str().unwrap(),
            view[0]["error"]
                .as_str()
                .unwrap()
                .contains("cannot be read")
        ),
        ("sample", true)
    );
    assert!(!a.act(&json!({"addon": "sample", "on": true})).unwrap().0);
    keep(&t.ad, "sample", Some(true), None, false).unwrap();
    a.scan().unwrap();
    assert!(!a.on("sample"));
}

#[test]
fn test_settings_go_to_the_addon_and_the_switch_waits_for_them() {
    let t = t();
    add(&t.ad, &t.src()).unwrap().unwrap();
    let a = t.addons();
    let (ok, msg) = a.act(&json!({"addon": "sample", "on": true})).unwrap(); // (it says it is not ready: the switch stays off)
    assert_eq!((ok, msg.as_str()), (false, "还没连上"));
    assert!(!a.act(&json!({"addon": "nobody", "on": true})).unwrap().0);
    assert!(
        !a.act(
            &json!({"addon": "sample", "values": {"server": "file:///etc/passwd", "token": "good"}})
        )
        .unwrap()
        .0
    ); // (not an address)
    assert!(t.calls(Some("set")).is_empty());
    let (ok, msg) = a
        .act(&json!({"addon": "sample", "values": {"server": "https://archive.example", "token": "wrong", "other": "x", "n": 5}}))
        .unwrap();
    assert_eq!(
        (ok, msg.as_str()),
        (false, "the server did not take that token")
    );
    same(
        t.calls(Some("set")).last().unwrap()["data"].clone(),
        json!({"values": {"server": "https://archive.example", "token": "wrong"}}),
    ); // (only what addon.json names)
    with_lang(Some(Lang::En), || {
        let (ok, msg) = a
            .act(&json!({"addon": "sample", "values": {"server": " https://archive.example ", "token": "good"}}))
            .unwrap();
        assert!(ok, "{msg}");
        let last = t.calls(Some("set")).last().unwrap().clone();
        let dir = a.item("sample").unwrap().lock().dir.clone();
        assert_eq!(
            (
                last["lang"].as_str().unwrap(),
                std::fs::canonicalize(last["cwd"].as_str().unwrap()).unwrap()
            ),
            ("en", std::fs::canonicalize(dir).unwrap())
        );
        a.act(
            &json!({"addon": "sample", "values": {"server": "https://two.example", "token": ""}}),
        )
        .unwrap(); // (a secret left empty: the one it has stays)
        same(
            t.calls(Some("set")).last().unwrap()["data"].clone(),
            json!({"values": {"server": "https://two.example"}}),
        );
        let v = a.view()[0].clone();
        same(
            json!([v["ready"], v["status"]["en"], v["on"]]),
            json!([true, "Connected", false]),
        );
        same(
            Value::Array(
                v["settings"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|f| json!([f["id"], f["value"]]))
                    .collect(),
            ),
            json!([["server", "https://two.example"], ["token", true]]),
        ); // (the secret never comes back)
        same(
            v["rows"].clone(),
            json!([{"name": {"zh": "设备", "en": "Device"}, "value": {"zh": "mac <b>", "en": "mac <b>"}}]),
        );
        same(
            Value::Array(
                v["links"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|l| l["url"].clone())
                    .collect(),
            ),
            json!(["https://two.example"]),
        ); // (only http and https links are shown)
        let (ok, msg) = a.act(&json!({"addon": "sample", "on": true})).unwrap();
        assert_eq!((ok, msg.as_str()), (true, "Sample: on"));
        let v = a.view()[0].clone();
        assert!(v["on"] == true && sturnus_addons::py::truthy(&v["tasks"][0]["next"]));
        assert!(a.act(&json!({"addon": "sample", "on": false})).unwrap().0);
        let v = a.view()[0].clone();
        same(
            json!([v["on"], v["tasks"][0]["next"]]),
            json!([false, null]),
        );
    });
}

#[test]
fn test_the_hook_leaves_events_only_for_those_that_want_them() {
    let t = t();
    add(&t.ad, &t.src()).unwrap().unwrap();
    let left = || t.ls("mail/addons/sample");
    let p = json!({"session_id": "s1", "cwd": "/p", "transcript_path": "/x/s1.jsonl"});
    t.hook("claude", Some("stop"), &p); // (it is off)
    assert!(left().is_empty());
    keep(&t.ad, "sample", Some(true), None, false).unwrap();
    for ev in [
        Some("stop"),
        Some("end"),
        Some("start"),
        Some("prompt"),
        Some("pre"),
        None,
    ] {
        // (it asked for a turn's end and a session's end)
        t.hook("claude", ev, &p);
    }
    assert_eq!(left().len(), 2);
    let e = sturnus_base::get(t.root.join("mail/addons/sample").join(&left()[0])).unwrap();
    same(
        json!({"event": e["event"], "agent": e["agent"], "session": e["session"], "cwd": e["cwd"], "transcript": e["transcript"]}),
        json!({"event": "turn_end", "agent": "claude", "session": "s1", "cwd": "/p", "transcript": "/x/s1.jsonl"}),
    );
    // (settings someone broke: nothing is written anywhere else)
    (t.ad.save_config)(serde_json::Map::from_iter([(
        "addons".to_string(),
        json!({"../x": {"on": true, "events": ["turn_end"]}, "sample": "on"}),
    )]))
    .unwrap();
    t.hook("claude", Some("stop"), &p);
    assert_eq!((left().len(), t.root.join("mail/x").exists()), (2, false));
}

#[test]
fn test_events_reach_the_program_once() {
    let t = t();
    let (a, _it) = t.connected(json!({}));
    let p = json!({"session_id": "s1", "cwd": "/p", "transcript_path": "/x/s1.jsonl"});
    t.hook("claude", Some("stop"), &p);
    t.hook(
        "codex",
        Some("stop"),
        &json!({"session_id": "s2", "cwd": "/p", "transcript_path": "/x/s2.jsonl"}),
    );
    t.step(&a);
    let got = t.calls(Some("events"));
    assert_eq!(got.len(), 1); // (both in one call)
    same(
        Value::Array(
            got[0]["data"]["events"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| json!([e["event"], e["agent"], e["transcript"]]))
                .collect(),
        ),
        json!([
            ["turn_end", "claude", "/x/s1.jsonl"],
            ["turn_end", "codex", "/x/s2.jsonl"]
        ]),
    );
    t.step(&a);
    assert_eq!(t.calls(Some("events")).len(), 1);
    t.hook("claude", Some("stop"), &p);
    a.act(&json!({"addon": "sample", "on": false})).unwrap();
    t.step(&a); // (off since: what was left is dropped, not kept for later)
    assert_eq!(
        (t.calls(Some("events")).len(), t.ls("mail/addons/sample")),
        (1, vec![])
    );
    std::fs::create_dir_all(t.root.join("mail/addons/gone")).unwrap();
    sturnus_base::put(
        t.root.join("mail/addons/gone/1.json"),
        &json!({"event": "turn_end"}),
        false,
    )
    .unwrap();
    t.step(&a);
    assert!(t.ls("mail/addons/gone").is_empty());
    a.act(&json!({"addon": "sample", "on": true})).unwrap();
    std::fs::write(t.root.join("mail/addons/sample/1.json"), "[".repeat(200000)).unwrap(); // (a file that is no event: removed, and the rest goes on)
    t.hook("claude", Some("end"), &p);
    t.step(&a);
    same(
        Value::Array(
            t.calls(Some("events")).last().unwrap()["data"]["events"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| e["event"].clone())
                .collect(),
        ),
        json!(["session_end"]),
    );
    assert!(t.ls("mail/addons/sample").is_empty());
}

#[test]
fn test_tasks_run_by_the_clock_and_when_asked() {
    let t = t();
    let (a, it) = t.connected(json!({}));
    t.step(&a);
    assert!(t.calls(Some("task")).is_empty()); // (not yet its time)
    set_next(&it, "scan", now() - 1.0);
    t.step(&a);
    same(
        Value::Array(
            t.calls(Some("task"))
                .iter()
                .map(|c| c["arg"].clone())
                .collect(),
        ),
        json!(["scan"]),
    );
    let v = a.view()[0]["tasks"][0].clone();
    same(
        json!([v["last"]["ok"], v["last"]["note"]["zh"], v["busy"]]),
        json!([true, "task scan done", false]),
    );
    let next = v["next"].as_f64().unwrap() - now();
    assert!(600.0 - 5.0 < next && next <= 600.0);
    let (ok, _) = a.act(&json!({"addon": "sample", "task": "scan"})).unwrap(); // (the person asks for it now)
    assert!(ok);
    for _ in 0..100 {
        if t.calls(Some("task")).len() == 2 && it.lock().busy.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(t.calls(Some("task")).len(), 2);
    assert!(
        !a.act(&json!({"addon": "sample", "task": "nothing"}))
            .unwrap()
            .0
    );
    assert_eq!(t.said(), vec![]);
    assert!(!t.told.lock().unwrap().is_empty());
    a.act(&json!({"addon": "sample", "on": false})).unwrap();
    let (ok, _) = a.act(&json!({"addon": "sample", "task": "scan"})).unwrap(); // (off: nothing of it is run but state and set)
    assert_eq!((ok, t.calls(Some("task")).len()), (false, 2));
    set_next(&it, "scan", now() - 1.0);
    t.step(&a);
    assert_eq!(t.calls(Some("task")).len(), 2);
}

#[test]
fn test_what_went_wrong_is_said_once() {
    let t = t();
    let (a, it) = t.connected(json!({}));
    std::fs::write(t.root.join("keep/fail"), "").unwrap();
    for _ in 0..2 {
        a.run_task(&it, &task(&it, 0));
    }
    assert_eq!(
        t.said(),
        vec![("插件「样例」：the disk is full".to_string(), false)]
    );
    assert_eq!(a.view()[0]["tasks"][0]["last"]["ok"], false);
    std::fs::remove_file(t.root.join("keep/fail")).unwrap();
    a.run_task(&it, &task(&it, 0));
    std::fs::write(t.root.join("keep/fail"), "").unwrap();
    a.run_task(&it, &task(&it, 0)); // (it worked in between: said again)
    assert_eq!(t.said().len(), 2);
}

#[test]
fn test_one_added_while_the_service_runs_is_seen() {
    let t = t();
    let a = t.addons();
    assert_eq!(a.view(), Vec::<Value>::new());
    add(&t.ad, &t.src()).unwrap().unwrap();
    t.step(&a);
    same(
        Value::Array(
            a.view()
                .iter()
                .map(|v| json!([v["id"], v["looked"], v["status"]["zh"]]))
                .collect(),
        ),
        json!([["sample", true, "还没连上"]]),
    );
    remove(&t.ad, "sample").unwrap();
    t.step(&a);
    assert_eq!(a.view(), Vec::<Value>::new());
    // (what the settings still hold of one that is gone goes after a minute)
    keep(
        &t.ad,
        "sample",
        Some(true),
        Some(&["turn_end".to_string()]),
        false,
    )
    .unwrap();
    a.scan().unwrap();
    assert!(t.conf_addons().get("sample").is_some());
    *a.gone.lock().unwrap().get_mut("sample").unwrap() -= 61.0;
    a.scan().unwrap();
    same(t.conf_addons(), json!({}));
}

#[test]
fn test_links_are_not_followed() {
    let t = t();
    let big = t.root.join("elsewhere");
    std::fs::create_dir_all(&big).unwrap();
    for i in 0..5 {
        std::fs::write(big.join(format!("f{i}")), "").unwrap();
    }
    let makes: [&dyn Fn(&std::path::Path); 3] = [
        &|d| std::os::unix::fs::symlink(&big, d.join("lib")).unwrap(),
        &|d| std::os::unix::fs::symlink(".", d.join("loop")).unwrap(),
        &|d| std::os::unix::fs::symlink("/etc/hosts", d.join("hosts")).unwrap(),
    ];
    for make in makes {
        let d = t.src();
        make(&d);
        let why = add(&t.ad, &d).unwrap().unwrap_err();
        assert!(why.contains("is a link"), "{why}");
    }
    let d = t.src();
    std::fs::rename(d.join("run.py"), big.join("run.py")).unwrap();
    std::os::unix::fs::symlink(big.join("run.py"), d.join("run.py")).unwrap(); // (its program is elsewhere)
    assert!(read(&d).unwrap_err().contains("not a link"));
    assert!(t.ls("addons").is_empty());
}

#[test]
fn test_a_slow_one_holds_up_no_other() {
    let t = t();
    let tasks = json!([{"id": "scan", "every": 600}, {"id": "slow", "every": 600}]);
    let (a, it) = t.connected(json!({"tasks": tasks}));
    let mut other = manifest();
    other["id"] = json!("other");
    add(&t.ad, &t.source(Some(other), "src2", json!({})))
        .unwrap()
        .unwrap();
    a.act(&json!({"addon": "other", "values": {"server": "https://archive.example", "token": "good"}}))
        .unwrap();
    assert!(a.act(&json!({"addon": "other", "on": true})).unwrap().0);
    std::fs::write(t.root.join("keep/slow"), "1.5").unwrap();
    set_next(&it, "slow", now() - 1.0);
    set_next(&a.item("other").unwrap(), "scan", now() - 1.0);
    let began = Instant::now();
    let mut threads = a.step().unwrap();
    assert!(began.elapsed() < Duration::from_secs(1)); // (the look itself waits for nothing)
    assert_eq!(threads.len(), 2);
    threads.remove(0).join().unwrap(); // (add-ons go by name: "other" first)
    same(
        Value::Array(
            t.calls(Some("task"))
                .iter()
                .filter(|c| c["arg"] == "scan")
                .map(|c| c["arg"].clone())
                .collect(),
        ),
        json!(["scan"]),
    ); // (the other one's task is done meanwhile)
    assert!(t.calls(Some("done")).is_empty());
    assert_eq!(it.lock().busy, "task slow");
    let (ok, _) = a
        .act(&json!({"addon": "sample", "values": {"server": "https://three.example"}}))
        .unwrap(); // (it is at work: said at once, not waited for)
    assert_eq!((ok, t.calls(Some("set")).len()), (false, 2));
    assert!(
        a.act(&json!({"addon": "sample", "task": "scan"}))
            .unwrap()
            .0
    ); // (asked twice while it is at work: not run twice)
    assert!(a.step().unwrap().is_empty());
    // (put in again while it is at work: that waits for the work to end)
    let m = add(
        &t.ad,
        &t.source(None, "src", json!({"version": "9", "tasks": tasks})),
    )
    .unwrap()
    .unwrap();
    assert_eq!(m.version, "9");
    assert_eq!(t.calls(Some("done")).len(), 1);
    threads.remove(0).join().unwrap();
    a.scan().unwrap();
    assert!(Arc::ptr_eq(&a.item("sample").unwrap(), &it)); // (it is the same add-on: when its tasks last ran is kept)
    let busy = it.lock().busy.clone();
    let version = it.lock().m.as_ref().unwrap().version.clone();
    assert_eq!(
        (busy, version, last(&it, "slow")["ok"].clone()),
        (String::new(), "9".to_string(), json!(true))
    );
    assert_eq!(
        t.calls(Some("task"))
            .iter()
            .filter(|c| c["arg"] == "slow")
            .count(),
        1
    );
}

#[test]
fn test_it_waits_for_work_to_end_before_the_folder_changes() {
    let t = Arc::new(t());
    let (_a, _it) = t.connected(json!({}));
    let got = Arc::new(Mutex::new(Vec::new()));
    let h = held(&t.ad, "sample", None).unwrap(); // (its program is at work, here or in the service)
    let (t2, g2) = (t.clone(), got.clone());
    let th = std::thread::spawn(move || {
        let m = add(&t2.ad, &t2.source(None, "src", json!({"version": "2"}))).unwrap();
        g2.lock().unwrap().push(m);
    });
    std::thread::sleep(Duration::from_millis(600));
    assert!(got.lock().unwrap().is_empty());
    drop(h);
    th.join().unwrap();
    assert_eq!(got.lock().unwrap()[0].as_ref().unwrap().version, "2");
}

#[test]
fn test_a_program_that_misbehaves_is_only_a_failure() {
    let t = t();
    let tasks: Vec<Value> = ["slow", "loud", "deep", "child"]
        .iter()
        .map(|t| json!({"id": t, "every": 600}))
        .collect();
    let (a, it) = t.connected(json!({"tasks": tasks}));
    let by = |id: &str| {
        it.lock()
            .m
            .as_ref()
            .unwrap()
            .tasks
            .iter()
            .find(|t| t.id == id)
            .unwrap()
            .clone()
    };
    for (tk, why) in [("loud", "JSON"), ("deep", "JSON")] {
        // (3 MB of output; brackets 200,000 deep)
        assert!(a.run_task(&it, &by(tk)));
        assert_eq!(last(&it, tk)["ok"], false);
        assert!(
            last(&it, tk)["note"]["en"].as_str().unwrap().contains(why),
            "{}",
            last(&it, tk)
        );
    }
    assert!(a.run_task(&it, &by("child"))); // (what it left running is stopped with it)
    assert_eq!(last(&it, "child")["ok"], true);
    let pid: i64 = std::fs::read_to_string(t.root.join("keep/child.pid"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let mut gone = false;
    for _ in 0..40 {
        if !sturnus_base::alive(pid) {
            gone = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(gone, "the program it started is still running");
    std::fs::write(t.root.join("keep/slow"), "30").unwrap();
    let was = t.ad.times.lock().unwrap().task;
    t.ad.times.lock().unwrap().task = 1;
    let began = Instant::now();
    let ran = a.run_task(&it, &by("slow"));
    t.ad.times.lock().unwrap().task = was;
    assert!(ran);
    assert!(began.elapsed() < Duration::from_secs(8));
    assert_eq!(
        (
            last(&it, "slow")["ok"].clone(),
            last(&it, "slow")["note"]["en"]
                .as_str()
                .unwrap()
                .contains("stopped")
        ),
        (json!(false), true)
    );
}

#[test]
fn test_the_command_line() {
    let t = t();
    let mut out: Vec<String> = Vec::new();
    let cmd = |argv: &[&str], lang: bool, out: &mut Vec<String>| {
        let argv: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
        command(
            &t.ad,
            &argv,
            &mut |s: &str| out.push(s.to_string()),
            lang.then(|| Arc::new(lang_now) as sturnus_addons::LangOf),
        )
        .unwrap()
    };
    assert_eq!(cmd(&[], false, &mut out), 0);
    assert!(out.last().unwrap().contains("no add-ons"));
    let gone = t.source(None, "src", json!({"run": "gone.py"}));
    assert_eq!(cmd(&["add", gone.to_str().unwrap()], false, &mut out), 1);
    assert!(out.last().unwrap().contains("not added"));
    let src = t.src();
    assert_eq!(cmd(&["add", src.to_str().unwrap()], false, &mut out), 0);
    assert_eq!(cmd(&["on", "sample"], true, &mut out), 1); // (not ready)
    t.addons()
        .act(&json!({"addon": "sample", "values": {"server": "https://archive.example", "token": "good"}}))
        .unwrap();
    assert_eq!(cmd(&["on", "sample"], true, &mut out), 0);
    cmd(&[], false, &mut out);
    assert!(
        Regex::new(r"^sample +on +1\.2 +Sample$")
            .unwrap()
            .is_match(out.last().unwrap()),
        "{}",
        out.last().unwrap()
    );
    assert_eq!(cmd(&["remove", "sample"], false, &mut out), 0);
    assert_eq!(cmd(&["remove", "sample"], false, &mut out), 1);
    assert!(out.last().unwrap().contains("no add-on"));
    assert_eq!(cmd(&["what"], false, &mut out), 1);
}

#[test]
fn test_the_bot_page_says_what_is_done_by_the_clock_from_the_list_as_the_deck_gives_it() {
    // (the page once put an add-on's name, which is {zh, en}, into a line as it came: "[object Object] · [object Object]".
    // So the page's own script is run here on the list as the deck really gives it, not on one written for the test.)
    let t = t();
    let (a, it) = t.connected(json!({}));
    let idle = Value::Array(a.view());
    it.lock().busy = "task scan".into();
    let busy = Value::Array(a.view());
    it.lock().busy = String::new();
    same(
        json!([
            idle[0]["name"],
            idle[0]["tasks"][0]["name"],
            idle[0]["tasks"][0]["next"].as_f64().unwrap() > now(),
            busy[0]["tasks"][0]["busy"]
        ]),
        json!([{"zh": "样例", "en": "Sample"}, {"zh": "扫描", "en": "Scan"}, true, true]),
    );
    let desk = std::fs::read_to_string(repo().join("web/desk.js")).unwrap();
    let band = &desk
        [desk.find("const dkSay = v =>").unwrap()..desk.find("function dkDrawLive() {").unwrap()];
    let js = String::new()
        + "const esc = x => String(x).replace(/&/g, \"&amp;\").replace(/</g, \"&lt;\").replace(/>/g, \"&gt;\").replace(/\"/g, \"&quot;\"), titleOf = s => s.title, dkK = id => \"#/k/\" + id, dkHref = id => \"#/m/\" + id;\n"
        + "const RSPAN = { day: [\"日报\", \"Day\"], week: [\"周报\", \"Week\"] }, rvName = (span, key) => { if (key === \"odd\") throw new Error(\"no\"); return span + \" \" + key; }, dkClock = ts => \"clock\";\n"
        + "let LANG = \"zh\", S = {}; const tt = (zh, en) => LANG === \"en\" ? en : zh, DK = { d: {}, sent: [] };\n"
        + band
        + "\nconst a = JSON.parse(require(\"fs\").readFileSync(0, \"utf8\")), out = [];"
        + "\nfor (const [lang, state] of a) { LANG = lang; S = state; const items = dkLiveItems(), next = dkNextByClock(); out.push([items.map(x => [x.label, x.title, x.href]), next && next.name, dkLiveHtml(items, next)]); }"
        + "\nconsole.log(JSON.stringify(out));";
    let (soon, nowt) = (now() + 5.0, now());
    let with = |extra: Value| {
        let mut b = json!({"sessions": [], "kept": []});
        for (k, v) in extra.as_object().unwrap() {
            b[k] = v.clone();
        }
        b
    };
    let mut off = idle[0].clone();
    off["on"] = json!(false);
    let input = json!([
        ["zh", with(json!({"addons": idle}))],
        ["en", with(json!({"addons": idle}))],
        ["zh", with(json!({"addons": busy}))],
        [
            "zh",
            with(
                json!({"addons": idle, "plans": [{"title": "Look at the <build>", "live": 1, "next": soon}, {"title": "switched off", "live": 0, "next": soon - 4.0}, {"title": "gone by", "live": 1, "next": soon - 600.0}]})
            )
        ],
        [
            "zh",
            with(
                json!({"addons": [off], "review": {"busy": ["day", "2026-12-01"], "left": 2}, "digest": {"busy": "w-1"}, "workspaces": [{"key": "w-1", "name": "personal"}]})
            )
        ],
        [
            "zh",
            with(json!({"review": {"busy": ["look", "2026-W48"]}, "digest": {"busy": "w-gone"}}))
        ],
        ["zh", with(json!({"review": {"busy": ["day", "odd"]}}))],
        [
            "zh",
            with(
                json!({"review": {"busy": null}, "addons": [{"id": "broken", "error": "bad json"}]})
            )
        ],
        [
            "zh",
            json!({"addons": idle, "sessions": (0..6).map(|i| json!({"id": format!("s{i}"), "state": "working", "since": nowt - 6.0 * 5f64.powi(i), "title": format!("T{i}"), "summary": "doing <b>"})).collect::<Vec<_>>(),
                      "kept": (0..6).map(|i| json!({"id": format!("k{i}"), "live": format!("s{i}"), "title": format!("T{i}")})).collect::<Vec<_>>()})
        ],
    ]);
    let mut p = std::process::Command::new("node")
        .arg("-e")
        .arg(&js)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("node");
    use std::io::Write;
    p.stdin
        .take()
        .unwrap()
        .write_all(dumps(&input, true).as_bytes())
        .unwrap();
    let r = p.wait_with_output().unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let out: Value = serde_json::from_slice(&r.stdout).unwrap();
    let out = out.as_array().unwrap();
    assert!(
        out.iter().all(|o| !dumps(o, false).contains("[object")),
        "{out:?}"
    );
    same(
        Value::Array(out.iter().map(|o| o[1].clone()).collect()),
        json!([
            "样例 · 扫描",
            "Sample · Scan",
            null,
            "Look at the <build>",
            null,
            null,
            null,
            null,
            "样例 · 扫描"
        ]),
    ); // (said in the page's language; a task at work is not also "next"; the person's own count, the soonest first)
    same(
        json!([out[2][0], out[0][0]]),
        json!([[["定时任务在跑", "样例 · 扫描", "#/plans"]], []]),
    );
    let html = |i: usize| out[i][2].as_str().unwrap().to_string();
    assert_eq!(
        (
            html(0).contains("href=\"#/plans\" class=\"dk-now next\""),
            html(0).contains("下一个定时任务"),
            html(3).contains("Look at the &lt;build&gt;"),
            html(7)
        ),
        (true, true, true, String::new())
    );
    // (what runs is a track each, four of them at most and the rest behind one line; with four running, what comes next by the clock is not said; a track's line is longer the longer the thing has gone on)
    let many = html(8);
    assert_eq!(
        (
            many.matches("class=\"dk-now st-go").count(),
            many.contains("还有 2 项在跑"),
            many.contains("dk-now next"),
            many.contains("doing &lt;b&gt;") && !many.contains("doing <b>"),
            many.matches("data-dk-since=").count()
        ),
        (4, true, false, true, 4)
    );
    let paces: Vec<f64> = Regex::new(r"--p:([0-9.]+)")
        .unwrap()
        .captures_iter(&many)
        .map(|c| c[1].parse().unwrap())
        .collect();
    let sorted = paces.windows(2).all(|w| w[0] <= w[1]);
    assert_eq!(
        (
            paces.len(),
            sorted,
            0.0 < paces[0] && paces[0] < 0.2,
            *paces.last().unwrap() > 0.5
        ),
        (4, true, true, true)
    );
    // (what the deck is writing by itself is named as the person reads it, and leads to it)
    same(
        out[4][0].clone(),
        json!([
            [
                "在写简报",
                "日报 · day 2026-12-01，后面还有 2 份",
                "#/review/day/2026-12-01"
            ],
            ["在把工作区的会话按事归在一起", "personal", "#/w/w-1"]
        ]),
    );
    same(
        json!([out[5][0], out[6][0]]),
        json!([
            [
                [
                    "在写简报",
                    "往前看 · week 2026-W48",
                    "#/review/week/2026-W48"
                ],
                ["在把工作区的会话按事归在一起", "一个工作区", "#/"]
            ],
            [["在写简报", "日报 · odd", "#/review/day/odd"]]
        ]),
    );
}

#[test]
fn test_the_deck_tells_the_page() {
    // (the deck's own part, a stand-in until the deck is ported: what it does for act('addon', …) is the add-ons' act,
    // then the page told at once of how they stand: Deck.addons_tell)
    let t = t();
    add(&t.ad, &t.src()).unwrap().unwrap();
    let state = Arc::new(Mutex::new(json!({})));
    let me: Arc<OnceLock<Weak<Addons>>> = Arc::new(OnceLock::new());
    let (s2, m2) = (state.clone(), me.clone());
    let tell = Arc::new(move || {
        if let Some(a) = m2.get().and_then(Weak::upgrade) {
            s2.lock().unwrap()["addons"] = Value::Array(a.view());
        }
    });
    let a = Addons::new(
        t.ad.clone(),
        None,
        Some(tell.clone()),
        Some(Arc::new(lang_now)),
    )
    .unwrap();
    me.set(Arc::downgrade(&a)).unwrap();
    let act = |body: Value| {
        let r = a.act(&body);
        tell();
        r.unwrap()
    };
    let (ok, msg) = act(
        json!({"addon": "sample", "values": {"server": "https://archive.example", "token": "good"}}),
    );
    assert!(ok, "{msg}");
    same(
        Value::Array(
            get(&state.lock().unwrap(), "addons")
                .as_array()
                .unwrap()
                .iter()
                .map(|v| json!([v["id"], v["ready"]]))
                .collect(),
        ),
        json!([["sample", true]]),
    );
}

// (fixed in 0.45.1: an add-on's answer is read as json.loads reads it, no longer with serde_json, which took one holding
// a NaN, an Infinity, a lone surrogate's escape or more than 128 levels for none. What a JSON value here cannot hold
// is read as near as it can be: where the Python has nan, -inf, the half character and the int itself, here are None,
// None, U+FFFD and the float nearest it. The page is given none of these: what the deck takes of an answer is its ok
// and note, and of how the add-on stands its ready, status, rows, links and settings)
#[test]
fn added_an_answer_is_read_as_json_loads_reads_it() {
    let t = t();
    let (a, it) = t.connected(json!({}));
    std::fs::write(t.root.join("keep/odd"), "").unwrap();
    let ans = a.call(&it, "state", None, None).unwrap();
    assert_eq!((&ans["ok"], &ans["ready"]), (&json!(true), &json!(true)));
    assert_eq!(
        (&ans["n"], &ans["m"], &ans["x"]),
        (&Value::Null, &Value::Null, &json!("\u{fffd}"))
    );
    assert_eq!(ans["big"], json!(12345678901234567890123.0));
    let mut d = &ans["d"];
    for _ in 0..200 {
        d = &d[0];
    }
    assert_eq!(*d, json!([])); // (201 levels deep, read whole)
}

// (said in porting.md to be put right by the port: `tasks` or `settings` that is a number or true makes the Python's
// read() raise TypeError at every scan (`for t in 5`), and `sturnus addon` fails until the folder is mended by hand.
// Here that add-on is refused, in the words of one whose tasks or settings are not as they should be; 0 and false are
// none, as `or []` makes them in the Python)
#[test]
fn added_tasks_or_settings_that_are_a_number_or_true_refuse_the_addon() {
    let t = t();
    for (change, why) in [
        (json!({"tasks": 5}), "each task needs an id"),
        (json!({"tasks": true}), "each task needs an id"),
        (json!({"tasks": 1.5}), "each task needs an id"),
        (
            json!({"settings": 3}),
            "each setting needs an id and a kind",
        ),
        (
            json!({"settings": true}),
            "each setting needs an id and a kind",
        ),
    ] {
        let said = read(&t.source(None, "src", change.clone())).unwrap_err();
        assert!(said.contains(why), "{change}: {said}");
    }
    let m = read(&t.source(None, "src", json!({"tasks": 0, "settings": false}))).unwrap();
    assert!(m.tasks.is_empty() && m.settings.is_empty());
}
