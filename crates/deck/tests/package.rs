//! The package part (`crates/deck/src/package/`): the record of packages over a record in a folder of the test's own.
//! Nothing real is reached: no program but git is started, and git only in the test's own folders, with no settings
//! of the person's.

mod page;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Value, json};
use sturnus_deck::package::facts::{facts, read, version};
use sturnus_deck::package::{Put, Store};
use sturnus_store::Book;

/// One test at a time: some set the environment git runs in.
fn serial() -> MutexGuard<'static, ()> {
    static SERIAL: Mutex<()> = Mutex::new(());
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

/// Environment variables set for a test and put back as they were when it ends.
struct EnvGuard(Vec<(String, Option<std::ffi::OsString>)>);

impl EnvGuard {
    fn set(&mut self, k: &str, v: impl AsRef<std::ffi::OsStr>) -> &mut EnvGuard {
        if !self.0.iter().any(|(x, _)| x == k) {
            self.0.push((k.to_string(), std::env::var_os(k)));
        }
        // SAFETY: every test here that sets the environment holds `serial()`, and leaves no thread behind that reads it.
        unsafe { std::env::set_var(k, v) };
        self
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        for (k, v) in self.0.drain(..).rev() {
            // SAFETY: as in `set`.
            unsafe {
                match v {
                    Some(v) => std::env::set_var(&k, v),
                    None => std::env::remove_var(&k),
                }
            }
        }
    }
}

/// What git is run with, by the test and by the deck: no settings of the person's, a made-up author.
const GIT_ENV: [(&str, &str); 6] = [
    ("GIT_CONFIG_NOSYSTEM", "1"),
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_AUTHOR_NAME", "Test Person"),
    ("GIT_AUTHOR_EMAIL", "test@example.invalid"),
    ("GIT_COMMITTER_NAME", "Test Person"),
    ("GIT_COMMITTER_EMAIL", "test@example.invalid"),
];

/// A folder of the test's own (its real path), HOME in it, git with no settings of the person's and looking for no
/// repository above it.
struct World {
    _dir: tempfile::TempDir,
    d: PathBuf,
    _env: EnvGuard,
}

fn world() -> World {
    let dir = tempfile::Builder::new()
        .prefix("sturnus-package-")
        .tempdir()
        .unwrap();
    let d = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(d.join("home")).unwrap();
    let mut env = EnvGuard(vec![]);
    env.set("HOME", d.join("home"));
    for (k, v) in GIT_ENV {
        env.set(k, v);
    }
    env.set("GIT_CEILING_DIRECTORIES", d.parent().unwrap());
    World {
        _dir: dir,
        d,
        _env: env,
    }
}

/// A git command of the test's own in DIR, its commits made at the time AT: what it printed.
fn git(dir: &Path, args: &[&str], at: f64) -> String {
    let date = format!("{} +0000", at as i64);
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .envs(GIT_ENV)
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_DATE", &date)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn commit(dir: &Path, file: &str, text: &str, subject: &str, at: f64) {
    std::fs::write(dir.join(file), text).unwrap();
    git(dir, &["add", file], at);
    git(dir, &["commit", "-q", "-m", subject], at);
}

/// (the beginning of a long text, for a failure's message)
fn py_cut(t: &str) -> String {
    t.chars().take(400).collect()
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn sample() -> Value {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../package/tests/sample.json");
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

/// A record in a folder of the test's own, with the packages' tables.
fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let book = Arc::new(Book::new(Some(&dir.path().join("sessions.db"))).unwrap());
    (dir, Store::open(book).unwrap())
}

fn taken(p: Put) -> (Value, usize) {
    match p {
        Put::Taken { changed, n } => (changed, n),
        Put::Refused(f) => panic!("refused: {f:?}"),
        Put::Moved => panic!("moved"),
    }
}

fn events(s: &Store, m: &str) -> Vec<Value> {
    s.events(m, 100).unwrap()
}

// ---------- the record ----------

#[test]
fn a_put_is_got_back_as_the_document_with_when_each_item_changed() {
    let (_d, s) = store();
    assert_eq!(s.get("m-1").unwrap(), None);
    let doc = sample();
    let (changed, n) = taken(s.put("m-1", &doc, "agent-a", 1000.0).unwrap());
    assert_eq!(
        changed,
        json!({"about": true,
               "parts": {"added": ["you", "web", "core", "core.rules", "base", "db"], "changed": [], "removed": []},
               "links": {"added": ["you>web:call", "web>core:call", "core>base:call", "core>db:write"],
                         "changed": [], "removed": []},
               "features": {"added": ["f.see"], "changed": [], "removed": []},
               "deploys": {"added": ["mac"], "changed": [], "removed": []}})
    );
    assert_eq!(n, 13);
    let kept = s.get("m-1").unwrap().unwrap();
    assert_eq!(kept.doc, doc);
    assert_eq!(
        kept.at,
        json!({"about": 1000.0,
               "parts": {"you": 1000.0, "web": 1000.0, "core": 1000.0, "core.rules": 1000.0, "base": 1000.0,
                         "db": 1000.0},
               "links": {"you>web:call": 1000.0, "web>core:call": 1000.0, "core>base:call": 1000.0,
                         "core>db:write": 1000.0},
               "features": {"f.see": 1000.0}, "needs": {}, "flows": {}, "deploys": {"mac": 1000.0},
               "guides": {}, "issues": {}, "choices": {}})
    );
    assert_eq!((kept.by.as_str(), kept.newest), ("agent-a", 1000.0));
    assert_eq!(
        events(&s, "m-1"),
        [json!({"n": 1, "at": 1000.0, "kind": "put", "by": "agent-a", "body": changed})]
    );
    // (another matter's package is its own)
    assert_eq!(s.get("m-2").unwrap(), None);
    assert_eq!(
        s.matters().unwrap(),
        ["m-1".to_string()].into_iter().collect()
    );
}

/// The sample with what the second format added: a guide, two issues (one closed), a choice, and a deployment's way
/// in.
fn full() -> Value {
    let mut d = sample();
    d["parts"][2]["also"] = json!(["web/core.js"]);
    d["parts"][2]["gives"][0]["eg"] = json!("curl -s 127.0.0.1:7000/api/state");
    d["deploys"][0]["host"] = json!("这台 Mac");
    d["deploys"][0]["open"] = json!("点菜单栏的图标");
    d["guides"] = json!([{"id": "run", "title": "跑起来", "when": "第一次。", "steps": [{"say": "构建", "cmd": "cargo build"}]}]);
    d["issues"] = json!([{"id": "i.slow", "title": "很慢", "kind": "limit", "state": "open", "at": ["core"]},
                         {"id": "i.old", "title": "旧的", "kind": "bug", "state": "closed"}]);
    d["choices"] = json!([{"id": "c.one", "title": "一个程序", "why": "简单。", "at": ["core"]}]);
    d
}

#[test]
fn the_lists_of_the_second_format_are_kept_as_the_first_s_and_a_first_s_package_reads_as_the_second()
 {
    let (_d, s) = store();
    let doc = full();
    assert_eq!(sturnus_package::check(&doc).0, Vec::<String>::new());
    let (changed, n) = taken(s.put("m-1", &doc, "agent-a", 1000.0).unwrap());
    assert_eq!(
        (
            &changed["guides"],
            &changed["issues"],
            &changed["choices"],
            n
        ),
        (
            &json!({"added": ["run"], "changed": [], "removed": []}),
            &json!({"added": ["i.slow", "i.old"], "changed": [], "removed": []}),
            &json!({"added": ["c.one"], "changed": [], "removed": []}),
            17
        )
    );
    let kept = s.get("m-1").unwrap().unwrap();
    assert_eq!(kept.doc, doc);
    assert_eq!(
        (&kept.at["guides"], &kept.at["issues"], &kept.at["choices"]),
        (
            &json!({"run": 1000.0}),
            &json!({"i.slow": 1000.0, "i.old": 1000.0}),
            &json!({"c.one": 1000.0})
        )
    );
    let mut closed = doc.clone();
    closed["issues"][0]["state"] = json!("closed");
    let (changed, n) = taken(s.put("m-1", &closed, "agent-a", 2000.0).unwrap());
    assert_eq!(
        (changed, n),
        (
            json!({"about": false, "issues": {"added": [], "changed": ["i.slow"], "removed": []}}),
            1
        )
    );
    // (a document of the first format: taken, and read back in the second, its new lists empty)
    let mut first = sample();
    first["format"] = json!("sturnus.package/1");
    for k in ["guides", "issues", "choices"] {
        first.as_object_mut().unwrap().shift_remove(k);
    }
    let (_, n) = taken(s.put("m-2", &first, "agent-a", 1000.0).unwrap());
    assert_eq!(n, 13);
    let kept = s.get("m-2").unwrap().unwrap();
    assert_eq!(kept.doc, sample());
    assert_eq!(kept.doc["format"], "sturnus.package/2");
}

#[test]
fn the_same_document_again_writes_nothing() {
    let (_d, s) = store();
    let doc = sample();
    taken(s.put("m-1", &doc, "agent-a", 1000.0).unwrap());
    let before = s.get("m-1").unwrap().unwrap();
    // (the same values with their keys in another order are the same item)
    let mut again = doc.clone();
    let part = again["parts"][1].as_object_mut().unwrap();
    let title = part.shift_remove("title").unwrap();
    part.insert("title".into(), title);
    let (changed, n) = taken(s.put("m-1", &again, "agent-b", 2000.0).unwrap());
    assert_eq!((changed, n), (json!({"about": false}), 0));
    assert_eq!(s.get("m-1").unwrap().unwrap(), before);
    assert_eq!(events(&s, "m-1").len(), 1);
}

#[test]
fn only_what_changed_moves_and_the_event_names_exactly_it() {
    let (_d, s) = store();
    let mut doc = sample();
    doc["links"]
        .as_array_mut()
        .unwrap()
        .push(json!({"from": "web", "to": "db", "kind": "read", "what": "直接读"}));
    taken(s.put("m-1", &doc, "agent-a", 1000.0).unwrap());
    let mut next = doc.clone();
    next["parts"][1]["does"] = json!("画出页面，也画图。");
    next["links"].as_array_mut().unwrap().remove(4);
    next["features"].as_array_mut().unwrap().push(json!(
        {"id": "f.draw", "title": "画图", "does": "把架构画出来。", "by": ["web"], "state": "doing"}
    ));
    let (changed, n) = taken(s.put("m-1", &next, "agent-b", 2000.0).unwrap());
    assert_eq!(
        changed,
        json!({"about": false,
               "parts": {"added": [], "changed": ["web"], "removed": []},
               "links": {"added": [], "changed": [], "removed": ["web>db:read"]},
               "features": {"added": ["f.draw"], "changed": [], "removed": []}})
    );
    assert_eq!(n, 3);
    let kept = s.get("m-1").unwrap().unwrap();
    assert_eq!(kept.doc, next);
    assert_eq!(
        kept.at,
        json!({"about": 1000.0,
               "parts": {"you": 1000.0, "web": 2000.0, "core": 1000.0, "core.rules": 1000.0, "base": 1000.0,
                         "db": 1000.0},
               "links": {"you>web:call": 1000.0, "web>core:call": 1000.0, "core>base:call": 1000.0,
                         "core>db:write": 1000.0},
               "features": {"f.see": 1000.0, "f.draw": 2000.0}, "needs": {}, "flows": {},
               "deploys": {"mac": 1000.0}, "guides": {}, "issues": {}, "choices": {}})
    );
    // (who sent the change is who last changed the package, though the about is as it was)
    assert_eq!((kept.by.as_str(), kept.newest), ("agent-b", 2000.0));
    let ev = events(&s, "m-1");
    assert_eq!(ev.len(), 2);
    assert_eq!(
        ev[0],
        json!({"n": 2, "at": 2000.0, "kind": "put", "by": "agent-b", "body": changed})
    );
    // (the about changed: its own time moves)
    next["about"]["intro"] = json!("一个例子，改过了。");
    let (changed, n) = taken(s.put("m-1", &next, "agent-c", 3000.0).unwrap());
    assert_eq!((changed, n), (json!({"about": true}), 1));
    let kept = s.get("m-1").unwrap().unwrap();
    assert_eq!(
        (
            &kept.at["about"],
            &kept.at["parts"]["web"],
            kept.by.as_str()
        ),
        (&json!(3000.0), &json!(2000.0), "agent-c")
    );
}

#[test]
fn a_faulty_document_writes_nothing() {
    let (_d, s) = store();
    let mut bad = sample();
    bad["parts"][5]["kind"] = json!("thing");
    assert_eq!(
        s.put("m-1", &bad, "agent-a", 1000.0).unwrap(),
        Put::Refused(vec!["parts[db]: kind 'thing'".into()])
    );
    assert_eq!(s.get("m-1").unwrap(), None);
    assert!(events(&s, "m-1").is_empty());
    // (and over a package that is there, it changes none of it)
    taken(s.put("m-1", &sample(), "agent-a", 1000.0).unwrap());
    let before = s.get("m-1").unwrap().unwrap();
    assert!(matches!(
        s.put("m-1", &bad, "agent-b", 2000.0).unwrap(),
        Put::Refused(_)
    ));
    assert!(matches!(
        s.put("m-1", &json!("no object"), "agent-b", 2000.0).unwrap(),
        Put::Refused(f) if f == ["the document is no object"]
    ));
    assert_eq!(s.get("m-1").unwrap().unwrap(), before);
    assert_eq!(events(&s, "m-1").len(), 1);
}

/// A package is at most what can be handed in whole (2 MiB of JSON): a document past it, however good, is refused, so
/// that patches cannot grow a package past what a session could hand in.
#[test]
fn a_package_of_more_than_two_mebibytes_is_refused() {
    let (_d, s) = store();
    let mut big = sample();
    let parts = big["parts"].as_array_mut().unwrap();
    for i in 0..200 {
        let gives: Vec<Value> = (0..10)
            .map(|j| {
                json!({"id": format!("n{i}.g{j}"), "name": format!("n{i}::g{j}"), "form": "call",
                       "sig": "参".repeat(200), "does": "做".repeat(160)})
            })
            .collect();
        parts.push(json!({"id": format!("n{i}"), "kind": "module", "in": "core", "title": format!("第 {i} 块"),
                          "does": "长".repeat(160), "gives": gives}));
    }
    let (faults, _) = sturnus_package::check(&big);
    assert!(faults.is_empty(), "{faults:?}");
    let bytes = serde_json::to_string(&big).unwrap().len();
    assert!(bytes > 2 << 20, "{bytes}");
    assert_eq!(
        s.put("m-1", &big, "agent-a", 1000.0).unwrap(),
        Put::Refused(vec![format!(
            "the package is {bytes} bytes of JSON, more than a package may be (2 MiB)"
        )])
    );
    assert_eq!(s.get("m-1").unwrap(), None);
    // (a little less is taken)
    big["parts"].as_array_mut().unwrap().truncate(6 + 150);
    taken(s.put("m-1", &big, "agent-a", 1000.0).unwrap());
}

/// The record reads its rows back with a parser that gives up on deep nesting: a document nested deeper than 16 levels
/// (the document itself the first) is refused, however good, rather than kept as a row the page would get empty.
#[test]
fn a_package_nested_deeper_than_sixteen_levels_is_refused() {
    let (_d, s) = store();
    // (the document, `about`, `langs`, a language: four levels; then K lists one in another, in a field the check does
    // not look at)
    let nested = |k: usize| {
        let mut v = json!("后端");
        for _ in 0..k {
            v = json!([v]);
        }
        let mut d = sample();
        d["about"]["langs"][0]["for"] = v;
        d
    };
    let deep = nested(13);
    assert!(sturnus_package::check(&deep).0.is_empty());
    assert_eq!(
        s.put("m-1", &deep, "agent-a", 1000.0).unwrap(),
        Put::Refused(vec![
            "the package is nested deeper than 16 levels, more than a package may be".into()
        ])
    );
    assert_eq!(s.get("m-1").unwrap(), None);
    // (sixteen is as deep as may be)
    taken(s.put("m-1", &nested(12), "agent-a", 1000.0).unwrap());
    assert_eq!(s.get("m-1").unwrap().unwrap().doc, nested(12));
}

/// A put made from a package that is no longer the one there answers that first, before any fault of its own: a patch
/// laid over the old package may make a fault only because it was laid over that one, and is to be laid again, not
/// refused.
#[test]
fn a_put_made_from_a_package_that_changed_is_moved_before_it_is_refused() {
    let (_d, s) = store();
    taken(s.put("m-1", &sample(), "agent-a", 1000.0).unwrap());
    let read = s.get("m-1").unwrap().unwrap().doc;
    let mut later = read.clone();
    later["parts"][1]["does"] = json!("画出页面，改过。");
    taken(s.put("m-1", &later, "agent-b", 2000.0).unwrap());
    let mut bad = read.clone();
    bad["parts"][5]["kind"] = json!("thing");
    assert_eq!(
        s.put_as("m-1", &bad, "x", 3000.0, None, &[], Some(&read))
            .unwrap(),
        Put::Moved
    );
    // (as made from the package there now, its fault is said; with nothing to be made from, likewise)
    assert_eq!(
        s.put_as("m-1", &bad, "x", 3000.0, None, &[], Some(&later))
            .unwrap(),
        Put::Refused(vec!["parts[db]: kind 'thing'".into()])
    );
    assert_eq!(
        s.put_as("m-1", &bad, "x", 3000.0, None, &[], None).unwrap(),
        Put::Refused(vec!["parts[db]: kind 'thing'".into()])
    );
    // (a package that is gone: moved too)
    s.drop("m-1", "him", 4000.0).unwrap();
    assert_eq!(
        s.put_as("m-1", &bad, "x", 5000.0, None, &[], Some(&later))
            .unwrap(),
        Put::Moved
    );
    assert_eq!(s.get("m-1").unwrap(), None);
}

#[test]
fn an_interface_changed_inside_a_part_is_that_part_changed() {
    let (_d, s) = store();
    taken(s.put("m-1", &sample(), "agent-a", 1000.0).unwrap());
    let mut next = sample();
    next["parts"][2]["gives"][0]["sig"] = json!("→ JSON（整页）");
    let (changed, n) = taken(s.put("m-1", &next, "agent-a", 2000.0).unwrap());
    assert_eq!(
        (changed, n),
        (
            json!({"about": false, "parts": {"added": [], "changed": ["core"], "removed": []}}),
            1
        )
    );
    assert_eq!(
        s.get("m-1").unwrap().unwrap().at["parts"]["core"],
        json!(2000.0)
    );
}

#[test]
fn a_list_keeps_its_order_and_a_reordering_is_a_change_that_moves_no_time() {
    let (_d, s) = store();
    taken(s.put("m-1", &sample(), "agent-a", 1000.0).unwrap());
    let mut next = sample();
    next["parts"].as_array_mut().unwrap().reverse();
    next["links"].as_array_mut().unwrap().swap(0, 3);
    let (changed, n) = taken(s.put("m-1", &next, "agent-b", 2000.0).unwrap());
    // (the order is part of the document: the page draws by it. Changed, though no item is)
    let moved = json!({"added": [], "changed": [], "removed": [], "moved": true});
    assert_eq!(
        (changed, n),
        (json!({"about": false, "parts": moved, "links": moved}), 2)
    );
    let kept = s.get("m-1").unwrap().unwrap();
    assert_eq!(kept.doc, next);
    assert_eq!((kept.newest, kept.by.as_str()), (1000.0, "agent-b"));
    let ids: Vec<&str> = kept.doc["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["db", "base", "core.rules", "core", "web", "you"]);
    assert_eq!(events(&s, "m-1").len(), 2);
    // (one taken out of the middle and one put in at the head give the others new places, not a new order)
    let mut third = next.clone();
    third["links"].as_array_mut().unwrap().remove(1);
    let mut first = sample()["features"][0].clone();
    first["id"] = json!("f-new");
    third["features"].as_array_mut().unwrap().insert(0, first);
    let (changed, n) = taken(s.put("m-1", &third, "agent-b", 3000.0).unwrap());
    assert_eq!(n, 2, "{changed}");
    assert!(
        changed["links"].get("moved").is_none() && changed["features"].get("moved").is_none(),
        "{changed}"
    );
    assert_eq!(s.get("m-1").unwrap().unwrap().doc, third);
}

#[test]
fn the_stage_of_life_is_derived_until_it_is_set_and_refuses_what_is_none() {
    let (_d, s) = store();
    // (no package, or one with no deploy: being built; one with a deploy: live)
    assert_eq!(
        s.life("m-1").unwrap(),
        json!({"stage": "building", "outcome": "", "note": "", "at": 0, "set": false})
    );
    let mut undeployed = sample();
    undeployed["deploys"] = json!([]);
    taken(s.put("m-1", &undeployed, "a", 1000.0).unwrap());
    assert_eq!(s.life("m-1").unwrap()["stage"], "building");
    taken(s.put("m-1", &sample(), "a", 1100.0).unwrap());
    assert_eq!(
        s.life("m-1").unwrap(),
        json!({"stage": "live", "outcome": "", "note": "", "at": 0, "set": false})
    );
    // (the stage it was only taken to be in, said by the person: now it is set, and written)
    assert_eq!(
        s.set_life("m-1", "live", "", "", "him", 1200.0).unwrap(),
        Ok(true)
    );
    assert_eq!(
        s.life("m-1").unwrap(),
        json!({"stage": "live", "outcome": "", "note": "", "at": 1200.0, "set": true})
    );
    assert_eq!(events(&s, "m-1").len(), 3);
    // (said again: nothing written)
    assert_eq!(
        s.set_life("m-1", "live", "", "", "him", 1250.0).unwrap(),
        Ok(false)
    );
    assert_eq!(events(&s, "m-1").len(), 3);
    // set: the row and an event from what it was
    let long = "注".repeat(450);
    assert_eq!(
        s.set_life("m-1", "retired", "worked", &long, "him", 1300.0)
            .unwrap(),
        Ok(true)
    );
    let cut = "注".repeat(400);
    assert_eq!(
        s.life("m-1").unwrap(),
        json!({"stage": "retired", "outcome": "worked", "note": cut, "at": 1300.0, "set": true})
    );
    assert_eq!(
        events(&s, "m-1")[0],
        json!({"n": 4, "at": 1300.0, "kind": "stage", "by": "him",
               "body": {"from": "live", "to": "retired", "outcome": "worked", "note": cut}})
    );
    assert_eq!(
        s.set_life("m-1", "retired", "worked", &long, "him", 1400.0)
            .unwrap(),
        Ok(false)
    );
    // (a note changed alone is a change)
    assert_eq!(
        s.set_life("m-1", "retired", "worked", "", "him", 1500.0)
            .unwrap(),
        Ok(true)
    );
    assert_eq!(events(&s, "m-1").len(), 5);
    // refused, in the request's language, and nothing written
    let zh = s.set_life("m-1", "dead", "", "", "him", 1600.0).unwrap();
    assert_eq!(
        zh,
        Err("状态只能是 building、done、live、paused、retired 中的一个".into())
    );
    let en = sturnus_base::with_lang(Some(sturnus_base::Lang::En), || {
        s.set_life("m-1", "done", "fine", "", "him", 1600.0)
            .unwrap()
    });
    assert_eq!(en, Err("The outcome is empty, worked or failed".into()));
    assert_eq!(events(&s, "m-1").len(), 5);
    assert_eq!(s.life("m-1").unwrap()["stage"], "retired");
}

#[test]
fn a_package_dropped_leaves_its_life_and_its_events() {
    let (_d, s) = store();
    assert!(!s.drop("m-1", "him", 900.0).unwrap());
    assert!(events(&s, "m-1").is_empty());
    taken(s.put("m-1", &sample(), "a", 1000.0).unwrap());
    s.set_life("m-1", "paused", "", "放一放", "him", 1100.0)
        .unwrap()
        .unwrap();
    assert!(s.drop("m-1", "him", 1200.0).unwrap());
    assert_eq!(s.get("m-1").unwrap(), None);
    assert!(s.matters().unwrap().is_empty());
    assert_eq!(s.life("m-1").unwrap()["stage"], "paused");
    let ev = events(&s, "m-1");
    assert_eq!(
        ev.iter().map(|e| e["kind"].clone()).collect::<Vec<_>>(),
        [json!("drop"), json!("stage"), json!("put")]
    );
    assert_eq!(ev[0]["body"], json!({"items": 12}));
    assert_eq!(ev[0]["by"], "him");
    // (put again: everything is new)
    let (changed, n) = taken(s.put("m-1", &sample(), "a", 1300.0).unwrap());
    assert_eq!((changed["about"].clone(), n), (json!(true), 13));
    assert_eq!(events(&s, "m-1").len(), 4);
    // (events newest first, as many as asked)
    assert_eq!(s.events("m-1", 2).unwrap().len(), 2);
    assert_eq!(s.events("m-1", 2).unwrap()[1]["kind"], "drop");
}

// ---------- what git says ----------

const DAY: f64 = 86400.0;
const NOW: f64 = 1765000000.0;

#[test]
fn what_git_says_of_a_repository_is_read_whole_and_changes_nothing() {
    let _one = serial();
    let w = world();
    let (main, other, wt) = (w.d.join("main"), w.d.join("other"), w.d.join("wt"));
    std::fs::create_dir_all(&main).unwrap();
    git(&main, &["init", "-q", "-b", "main"], NOW);
    commit(
        &main,
        "VERSION",
        " 0.2.0 \nmore\n",
        "First",
        NOW - 40.0 * DAY,
    );
    commit(&main, "README", "made up\n", "Second", NOW - 35.0 * DAY);
    git(&main, &["tag", "v0.1.0"], NOW - 35.0 * DAY);
    commit(
        &main,
        "README",
        "made up, more\n",
        "Third",
        NOW - 20.0 * DAY,
    );
    // (a worktree, with a file not committed)
    git(
        &main,
        &["worktree", "add", "-q", "-b", "work", &s(&wt)],
        NOW - 20.0 * DAY,
    );
    std::fs::write(wt.join("draft.txt"), "not yet\n").unwrap();
    // (a second repository, made from the first, moves on; with a branch of its own, and one of no shared history)
    git(&w.d, &["clone", "-q", &s(&main), &s(&other)], NOW);
    commit(&other, "README", "theirs\n", "Theirs", NOW - 2.0 * DAY);
    // (and a branch under another name than ours for the very commit our branch `work` is at)
    git(&other, &["branch", "out", "HEAD~1"], NOW);
    git(&other, &["checkout", "-q", "-b", "feature"], NOW);
    commit(&other, "feature.txt", "f\n", "Feature", NOW - 3.0 * DAY);
    git(&other, &["checkout", "-q", "main"], NOW);
    let theirs = git(
        &other,
        &["commit-tree", "HEAD^{tree}", "-m", "Their pages"],
        NOW - 60.0 * DAY,
    );
    git(&other, &["branch", "pages", &theirs], NOW);
    let ours = git(
        &main,
        &["commit-tree", "HEAD^{tree}", "-m", "Our pages"],
        NOW - 50.0 * DAY,
    );
    git(&main, &["branch", "pages", &ours], NOW);
    // (added as the remote origin by its path, and fetched by the test itself: a local path is no network)
    git(&main, &["remote", "add", "origin", &s(&other)], NOW);
    git(&main, &["fetch", "-q", "origin"], NOW);
    git(&main, &["branch", "-q", "-u", "origin/main", "main"], NOW);
    commit(&main, "README", "ours\n", "Fourth", NOW - DAY);
    let short = |dir: &Path, r: &str| git(dir, &["rev-parse", "--short", r], NOW);
    let status_before = git(&main, &["status", "--porcelain"], NOW);
    let index = std::fs::metadata(main.join(".git/index"))
        .unwrap()
        .modified()
        .unwrap();
    // (a file touched and not changed: a plain `git status` would write the index anew, refreshing what it knows)
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    std::fs::File::options()
        .append(true)
        .open(main.join("README"))
        .unwrap()
        .set_modified(later)
        .unwrap();

    let got = read(&s(&main), NOW);
    let want = json!({
        "root": s(&main), "there": true,
        "head": {"branch": "main", "hash": short(&main, "HEAD"), "at": NOW - DAY, "subject": "Fourth"},
        "version": {"text": "0.2.0", "from": "VERSION"},
        "works": [
            {"path": s(&main), "branch": "main", "head": short(&main, "HEAD"), "dirty": 0, "main": true},
            {"path": s(&wt), "branch": "work", "head": short(&main, "work"), "dirty": 1, "main": false}],
        "remotes": [{"name": "origin", "url": s(&other), "host": "", "branches": [
            {"name": "main", "head": short(&main, "origin/main"), "at": NOW - 2.0 * DAY, "local": "main",
             "ahead": 1, "behind": 1},
            {"name": "feature", "head": short(&main, "origin/feature"), "at": NOW - 3.0 * DAY, "local": ""},
            {"name": "out", "head": short(&main, "origin/out"), "at": NOW - 20.0 * DAY, "local": "work",
             "ahead": 0, "behind": 0},
            {"name": "pages", "head": short(&main, "origin/pages"), "at": NOW - 60.0 * DAY, "local": "pages"}]}],
        // (on this machine alone: the commit `main` is ahead by, and a `pages` of ours that shares nothing with theirs)
        "only_here": {"commits": 2, "branches": [["main", 1], ["pages", 1]], "loose": 0},
        "tags": [{"name": "v0.1.0", "at": NOW - 35.0 * DAY, "hash": short(&main, "v0.1.0")}],
        "tags_n": 1,
        "since_tag": 2,
        "commits": {"all": 4, "d30": 2, "first": NOW - 40.0 * DAY, "last": NOW - DAY}});
    // (nothing was changed: not the index, which a status refreshes when it may, nor what git says of the checkout)
    assert_eq!(
        std::fs::metadata(main.join(".git/index"))
            .unwrap()
            .modified()
            .unwrap(),
        index
    );
    assert_eq!(got, want);
    assert_eq!(git(&main, &["status", "--porcelain"], NOW), status_before);
    // (an annotated tag names its commit; the newest tag that is an ancestor counts the commits since)
    git(
        &main,
        &["tag", "-a", "v0.2.0", "-m", "Release"],
        NOW - 0.5 * DAY,
    );
    let got = read(&s(&main), NOW);
    assert_eq!(
        (&got["tags"][0], &got["tags_n"], &got["since_tag"]),
        (
            &json!({"name": "v0.2.0", "at": NOW - 0.5 * DAY, "hash": short(&main, "HEAD")}),
            &json!(2),
            &json!(0)
        )
    );
}

/// A repository whose `core.abbrev` is 4 makes git shorten a commit's name to four characters: the names the facts give
/// of branches and tags are seven at least, as the head's are.
#[test]
fn the_facts_name_commits_with_seven_characters_whatever_the_repository_abbreviates_to() {
    let _one = serial();
    let w = world();
    let (main, other) = (w.d.join("main"), w.d.join("other"));
    std::fs::create_dir_all(&main).unwrap();
    git(&main, &["init", "-q", "-b", "main"], NOW);
    commit(&main, "README", "made up\n", "First", NOW - 3.0 * DAY);
    git(&main, &["tag", "v0.1.0"], NOW - 3.0 * DAY);
    commit(
        &main,
        "README",
        "made up, more\n",
        "Second",
        NOW - 2.0 * DAY,
    );
    git(
        &main,
        &["tag", "-a", "v0.2.0", "-m", "Release"],
        NOW - 2.0 * DAY,
    );
    git(&w.d, &["clone", "-q", &s(&main), &s(&other)], NOW);
    git(&main, &["remote", "add", "origin", &s(&other)], NOW);
    git(&main, &["fetch", "-q", "origin"], NOW);
    git(&main, &["config", "core.abbrev", "4"], NOW);
    assert_eq!(git(&main, &["rev-parse", "--short", "HEAD"], NOW).len(), 4);
    let got = read(&s(&main), NOW);
    let names = |v: &Value, k: &str| -> Vec<usize> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|x| x[k].as_str().unwrap().len())
            .collect()
    };
    assert_eq!(names(&got["remotes"][0]["branches"], "head"), [7]);
    assert_eq!(names(&got["tags"], "hash"), [7, 7]);
    assert_eq!(got["head"]["hash"].as_str().map(str::len), Some(7));
    // (a remote's branch at the commit a local branch is at is still found by it)
    assert_eq!(got["remotes"][0]["branches"][0]["local"], "main");
}

#[test]
fn an_address_s_password_never_leaves_and_a_folder_that_is_no_repository_says_so() {
    let _one = serial();
    let w = world();
    let main = w.d.join("main");
    std::fs::create_dir_all(main.join("sub")).unwrap();
    git(&main, &["init", "-q", "-b", "main"], NOW);
    // (a repository with no commit yet)
    let bare = read(&s(&main), NOW);
    assert_eq!(
        (
            &bare["head"],
            &bare["commits"],
            bare.get("since_tag"),
            &bare["tags_n"]
        ),
        (
            &json!({"branch": "main", "hash": "", "at": 0.0, "subject": ""}),
            &json!({"all": 0, "d30": 0, "first": 0.0, "last": 0.0}),
            None,
            &json!(0)
        )
    );
    commit(&main, "README", "x\n", "First", NOW - DAY);
    git(
        &main,
        &[
            "remote",
            "add",
            "web",
            "https://someone:s3cret@git.example.net/x/y.git",
        ],
        NOW,
    );
    git(
        &main,
        &[
            "remote",
            "add",
            "ssh",
            "ssh://git@git.example.net:2222/x/y.git",
        ],
        NOW,
    );
    git(
        &main,
        &["remote", "add", "scp", "git@git.example.net:x/y.git"],
        NOW,
    );
    let got = read(&s(&main), NOW);
    assert_eq!(
        got["remotes"],
        json!([
            {"name": "scp", "url": "git@git.example.net:x/y.git", "host": "git.example.net", "branches": []},
            {"name": "ssh", "url": "ssh://git@git.example.net:2222/x/y.git", "host": "git.example.net",
             "branches": []},
            {"name": "web", "url": "https://git.example.net/x/y.git", "host": "git.example.net", "branches": []}])
    );
    assert!(!got.to_string().contains("s3cret"));
    assert!(!got.to_string().contains("someone"));
    // (no tag: no count since one, and no version where no file says one)
    assert_eq!((got.get("since_tag"), got.get("version")), (None, None));
    // a folder that is no repository's root, or is no repository, or is not there
    for p in [main.join("sub"), w.d.join("home"), w.d.join("nothing")] {
        assert_eq!(read(&s(&p), NOW), json!({"root": s(&p), "there": false}));
    }
}

#[test]
fn an_answer_is_kept_a_minute_unless_asked_anew() {
    let _one = serial();
    let w = world();
    let main = w.d.join("kept");
    std::fs::create_dir_all(&main).unwrap();
    git(&main, &["init", "-q", "-b", "main"], NOW);
    commit(&main, "README", "x\n", "First", NOW - DAY);
    let root = s(&main);
    assert_eq!(facts(&root, NOW, false)["commits"]["all"], 1);
    commit(&main, "README", "y\n", "Second", NOW - DAY);
    assert_eq!(facts(&root, NOW + 59.0, false)["commits"]["all"], 1);
    assert_eq!(facts(&root, NOW + 59.0, true)["commits"]["all"], 2);
    commit(&main, "README", "z\n", "Third", NOW - DAY);
    assert_eq!(facts(&root, NOW + 100.0, false)["commits"]["all"], 2);
    assert_eq!(facts(&root, NOW + 160.0, false)["commits"]["all"], 3);
}

/// A repository may come from anywhere, and so may its files' kinds, its folders' names and its branches' names; its own
/// configuration may have been written by anyone who could write in its folder. Reading what git says of it follows no
/// link, waits for nothing, lets no name be read as an option, and runs no program its configuration names.
#[test]
fn what_a_repository_holds_writes_nothing_runs_nothing_and_holds_nothing_up() {
    let _one = serial();
    let w = world();
    let root = w.d.join("home/proj");
    std::fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "-q", "-b", "main"], NOW - DAY);
    commit(&root, "a.txt", "one\n", "first", NOW - DAY);
    let r = s(&root);

    // ---- the files that say a version ----
    // (a link is not followed: what it leads to is not the repository's)
    let outside = w.d.join("outside.txt");
    std::fs::write(&outside, "9.9.9\n").unwrap();
    std::os::unix::fs::symlink(&outside, root.join("VERSION")).unwrap();
    std::fs::write(root.join("package.json"), r#"{"version": "1.2.3"}"#).unwrap();
    let from_json = Some(json!({"text": "1.2.3", "from": "package.json"}));
    assert_eq!(version(&r), from_json);
    // (one that leads to what never ends, a pipe nobody writes to, a file larger than such a file ever is: passed
    // over, at once)
    let began = std::time::Instant::now();
    std::fs::remove_file(root.join("VERSION")).unwrap();
    std::os::unix::fs::symlink("/dev/zero", root.join("VERSION")).unwrap();
    let pipe = std::ffi::CString::new(s(&root.join("Cargo.toml"))).unwrap();
    assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o600) }, 0);
    assert_eq!(version(&r), from_json);
    std::fs::remove_file(root.join("VERSION")).unwrap();
    std::fs::write(root.join("VERSION"), "7".repeat(2 << 20)).unwrap();
    assert_eq!(version(&r), from_json);
    assert!(began.elapsed().as_secs_f64() < 2.0, "{:?}", began.elapsed());
    for name in ["VERSION", "Cargo.toml", "package.json"] {
        std::fs::remove_file(root.join(name)).unwrap();
    }

    // ---- a remote's branch held against a local one whose name reads as an option ----
    let (bare, made2) = (w.d.join("up.git"), w.d.join("made-by-merge-base.txt"));
    git(&w.d, &["clone", "-q", "--bare", &r, &s(&bare)], NOW);
    git(&bare, &["branch", "other", "main"], NOW);
    // (a remote whose own name reads as one too)
    git(&root, &["config", "remote.--all.url", &s(&bare)], NOW);
    git(
        &root,
        &[
            "fetch",
            "-q",
            &s(&bare),
            "+refs/heads/*:refs/remotes/--all/*",
        ],
        NOW,
    );
    let dashed = format!("--output={}", s(&made2));
    git(
        &root,
        &[
            "update-ref",
            &format!("refs/heads/{dashed}"),
            "refs/remotes/--all/other",
        ],
        NOW,
    );

    // ---- a worktree in a folder whose name holds line ends, and between them what reads as git's own words ----
    let made = w.d.join("made-by-log.txt");
    let odd = w.d.join(format!(
        "home/w\nHEAD --output={}\nworktree {}",
        s(&made),
        s(&w.d.join("home/nowhere"))
    ));
    git(
        &root,
        &["worktree", "add", "-q", &s(&odd), "-b", "side"],
        NOW - DAY,
    );

    // ---- a commit that says it is signed, and programs the repository's own configuration names ----
    let (ran, prog, raw) = (
        w.d.join("ran.txt"),
        w.d.join("prog.sh"),
        w.d.join("commit.txt"),
    );
    std::fs::write(&prog, format!("#!/bin/sh\necho \"$*\" >> '{}'\n", s(&ran))).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&prog, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let (tree, parent) = (
        git(&root, &["rev-parse", "HEAD^{tree}"], NOW),
        git(&root, &["rev-parse", "HEAD"], NOW),
    );
    let t = (NOW - 100.0) as i64;
    std::fs::write(
        &raw,
        format!(
            "tree {tree}\nparent {parent}\nauthor A <a@example.invalid> {t} +0000\ncommitter A <a@example.invalid> {t} \
             +0000\ngpgsig -----BEGIN PGP SIGNATURE-----\n \n made up\n -----END PGP SIGNATURE-----\n\nsigned, it says\n"
        ),
    )
    .unwrap();
    let signed = git(&root, &["hash-object", "-t", "commit", "-w", &s(&raw)], NOW);
    git(&root, &["update-ref", "refs/heads/main", &signed], NOW);
    for (k, v) in [
        ("core.fsmonitor", s(&prog)),
        ("gpg.program", s(&prog)),
        ("log.showSignature", "true".into()),
    ] {
        git(&root, &["config", k, &v], NOW);
    }
    // (and what changes how git writes an answer: another encoding for what `log` says, a tag named as the branch is)
    git(&root, &["config", "i18n.logOutputEncoding", "UTF-16"], NOW);
    git(&root, &["tag", "main", &parent], NOW);
    let _ = std::fs::remove_file(&ran);

    let v = read(&r, NOW);
    assert!(
        !made.exists() && !made2.exists(),
        "git was made to write a file"
    );
    assert_eq!(v["head"]["branch"], json!("main"));
    assert_eq!(
        std::fs::read_to_string(&ran).unwrap_or_default(),
        "",
        "a program the configuration names was run"
    );
    // (and what it says is so: the head, the worktree by its whole path, the branch by its whole name)
    assert_eq!(
        (
            &v["head"]["subject"],
            &v["head"]["hash"],
            &v["commits"]["all"]
        ),
        (&json!("signed, it says"), &json!(signed[..7]), &json!(2))
    );
    let works = v["works"].as_array().unwrap();
    assert_eq!(works.len(), 2, "{works:?}");
    assert_eq!(
        (
            &works[1]["path"],
            &works[1]["branch"],
            &works[1]["head"],
            &works[1]["dirty"]
        ),
        (
            &json!(s(&odd)),
            &json!("side"),
            &json!(parent[..7]),
            &json!(0)
        )
    );
    assert_eq!(
        (&v["remotes"][0]["name"], &v["remotes"][0]["url"]),
        (&json!("--all"), &json!(s(&bare)))
    );
    let other = v["remotes"][0]["branches"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["name"] == "other")
        .unwrap();
    assert_eq!(
        (&other["local"], &other["ahead"], &other["behind"]),
        (&json!(dashed), &json!(0), &json!(0))
    );
    assert!(v.get("late").is_none());
    assert!(!made.exists() && !made2.exists() && !ran.exists());
}

/// A repository whose own configuration says it is a partial clone has objects that are with its remote, and git
/// fetches one it needs when it needs it — by the program the configuration names for that (`remote.<name>.uploadpack`,
/// `core.sshCommand`), or over the network. Reading what git says fetches nothing: what is not here is not said.
#[test]
fn nothing_is_fetched_for_a_repository_that_says_some_of_it_is_with_its_remote() {
    let _one = serial();
    let w = world();
    let root = w.d.join("home/proj");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(w.d.join("nowhere")).unwrap();
    git(&root, &["init", "-q", "-b", "main"], NOW - 2.0 * DAY);
    commit(&root, "a.txt", "one\n", "one", NOW - 2.0 * DAY);
    git(&root, &["tag", "-a", "v1", "-m", "v1"], NOW - 2.0 * DAY);
    commit(&root, "b.txt", "two\n", "two", NOW - DAY);
    let (tree, tag) = (
        git(&root, &["rev-parse", "HEAD^{tree}"], NOW),
        git(&root, &["rev-parse", "v1"], NOW),
    );
    let (ran, prog) = (w.d.join("ran.txt"), w.d.join("prog.sh"));
    std::fs::write(
        &prog,
        format!("#!/bin/sh\necho \"$*\" >> '{}'\nexit 1\n", s(&ran)),
    )
    .unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&prog, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    for (k, v) in [
        ("core.repositoryformatversion", "1".to_string()),
        ("extensions.partialClone", "origin".into()),
        ("remote.origin.url", s(&w.d.join("nowhere"))),
        ("remote.origin.promisor", "true".into()),
        ("remote.origin.uploadpack", s(&prog)),
        ("core.sshCommand", s(&prog)),
        ("protocol.file.allow", "always".into()),
        ("protocol.ssh.allow", "always".into()),
    ] {
        git(&root, &["config", k, &v], NOW);
    }
    // (the head's tree and the tag's own object are "with the remote")
    for gone in [&tree, &tag] {
        std::fs::remove_file(root.join(".git/objects").join(&gone[..2]).join(&gone[2..])).unwrap();
    }
    for url in [
        s(&w.d.join("nowhere")),
        "ssh://git@host.invalid/x.git".to_string(),
    ] {
        git(&root, &["config", "remote.origin.url", &url], NOW);
        let v = read(&s(&root), NOW);
        assert_eq!(
            std::fs::read_to_string(&ran).unwrap_or_default(),
            "",
            "the remote was asked ({url})"
        );
        // (what is here is said; the tag whose own object is not here is not)
        assert_eq!(
            (
                &v["there"],
                &v["head"]["subject"],
                &v["commits"]["all"],
                &v["tags_n"]
            ),
            (&json!(true), &json!("two"), &json!(2), &json!(0)),
            "{v}"
        );
    }
}

/// Which local branch a remote's branch is held against, where none follows it: its namesake when the two are one line
/// of work (one of them the other further on), else a branch that stands at its very commit, else its namesake.
/// And what is on this machine alone is counted of itself, whatever is held against what: the commits of local
/// branches that no remote's branch holds.
#[test]
fn a_remote_s_branch_is_held_against_its_namesake_unless_they_have_gone_apart() {
    let _one = serial();
    let w = world();
    let root = w.d.join("proj");
    std::fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "-q", "-b", "main"], NOW - 9.0 * DAY);
    commit(&root, "a.txt", "one\n", "A", NOW - 9.0 * DAY);
    let a = git(&root, &["rev-parse", "HEAD"], NOW);
    commit(&root, "a.txt", "two\n", "B", NOW - 8.0 * DAY);
    // (a branch left where the remote's `main` still is: the remote's `main` is our `main` not yet pushed, not that one)
    git(&root, &["branch", "old", &a], NOW);
    // (a snapshot of no shared history, pushed as another remote's `main` from our `public`)
    let snap = git(
        &root,
        &["commit-tree", "HEAD^{tree}", "-m", "Snapshot"],
        NOW - 7.0 * DAY,
    );
    git(&root, &["branch", "public", &snap], NOW);
    // (and a branch of ours and of theirs that went apart, with nothing of ours at theirs)
    git(&root, &["branch", "dev", &a], NOW);
    let theirs = git(
        &root,
        &["commit-tree", "HEAD^{tree}", "-p", &a, "-m", "Theirs"],
        NOW - 6.0 * DAY,
    );
    let ours = git(
        &root,
        &["commit-tree", "HEAD^{tree}", "-p", &a, "-m", "Ours"],
        NOW - 5.0 * DAY,
    );
    git(&root, &["update-ref", "refs/heads/dev", &ours], NOW);
    // (and one that went apart while a copy of ours was left at theirs: the remote's is said to be as the copy is,
    // which is true, and the commit of ours that is nowhere else is still counted)
    let (theirs2, ours2) = (
        git(
            &root,
            &["commit-tree", "HEAD^{tree}", "-p", &a, "-m", "Theirs 2"],
            NOW - 4.0 * DAY,
        ),
        git(
            &root,
            &["commit-tree", "HEAD^{tree}", "-p", &a, "-m", "Ours 2"],
            NOW - 3.0 * DAY,
        ),
    );
    git(&root, &["branch", "feat", &ours2], NOW);
    git(&root, &["branch", "feat-kept", &theirs2], NOW);
    for (name, branch, at) in [
        ("up", "main", &a),
        ("up", "dev", &theirs),
        ("up", "feat", &theirs2),
        ("gh", "main", &snap),
    ] {
        git(
            &root,
            &[
                "config",
                &format!("remote.{name}.url"),
                "https://example.invalid/x.git",
            ],
            NOW,
        );
        git(
            &root,
            &["update-ref", &format!("refs/remotes/{name}/{branch}"), at],
            NOW,
        );
    }
    let v = read(&s(&root), NOW);
    let held = |remote: &str, branch: &str| {
        let r = v["remotes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["name"] == remote)
            .unwrap();
        let b = r["branches"]
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["name"] == branch)
            .unwrap();
        json!([b["local"], b["ahead"], b["behind"]])
    };
    assert_eq!(held("up", "main"), json!(["main", 1, 0]));
    assert_eq!(held("gh", "main"), json!(["public", 0, 0]));
    assert_eq!(held("up", "dev"), json!(["dev", 1, 1]));
    assert_eq!(held("up", "feat"), json!(["feat-kept", 0, 0]));
    // (three commits are on no remote: the one `main` is ahead by, ours of `dev`, ours of `feat`; the branch one
    // stands on first)
    assert_eq!(
        v["only_here"],
        json!({"commits": 3, "branches": [["main", 1], ["dev", 1], ["feat", 1]], "loose": 0})
    );

    // (all of it pushed: nothing is here alone; and with no remote at all the question is not asked)
    for (branch, to) in [("main", "main"), ("dev", "dev2"), ("feat", "feat2")] {
        let at = git(&root, &["rev-parse", &format!("refs/heads/{branch}")], NOW);
        git(
            &root,
            &["update-ref", &format!("refs/remotes/up/{to}"), &at],
            NOW,
        );
    }
    assert_eq!(
        read(&s(&root), NOW)["only_here"],
        json!({"commits": 0, "branches": [], "loose": 0})
    );
    // (a worktree that stands on no branch, with a commit made there: on no branch and on no remote, and counted)
    let side = w.d.join("side");
    git(
        &root,
        &["worktree", "add", "-q", "--detach", &s(&side), &a],
        NOW,
    );
    commit(&side, "c.txt", "made here\n", "Loose", NOW - DAY);
    assert_eq!(
        read(&s(&root), NOW)["only_here"],
        json!({"commits": 1, "branches": [], "loose": 1})
    );
    let alone = w.d.join("alone");
    std::fs::create_dir_all(&alone).unwrap();
    git(&alone, &["init", "-q", "-b", "main"], NOW - DAY);
    commit(&alone, "a.txt", "one\n", "A", NOW - DAY);
    assert_eq!(read(&s(&alone), NOW)["only_here"], Value::Null);
}

/// A git that answers slowly does not hold a reading up for long: what it has not said within the time one reading
/// may take is left out, and the answer says that it is late. (The stand-in answers the first question at once, so
/// that the folder is seen to be a repository however busy the machine is, and waits before each one after it: the
/// second answer comes within the time, the third does not. It waited before the first too, and a machine busy
/// with something else made that one late now and then: the test said the folder was no repository.)
#[test]
fn a_reading_takes_no_longer_than_it_may_and_says_when_it_is_cut_short() {
    let _one = serial();
    let mut w = world();
    let root = w.d.join("proj");
    std::fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "-q", "-b", "main"], NOW - DAY);
    commit(&root, "a.txt", "one\n", "first", NOW - DAY);
    // (a `git` before the real one that waits before it answers, but for the first time it is asked)
    let real = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|d| d.join("git"))
        .find(|p| p.is_file())
        .unwrap();
    let bin = w.d.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(
        bin.join("git"),
        format!(
            "#!/bin/sh\nif [ -e '{asked}' ]; then sleep 1.2; fi\n: > '{asked}'\nexec '{}' \"$@\"\n",
            s(&real),
            asked = s(&bin.join("asked"))
        ),
    )
    .unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(bin.join("git"), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = std::env::join_paths(
        std::iter::once(bin.clone())
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    w._env.set("PATH", path);
    let began = std::time::Instant::now();
    // (two seconds in all: the first answer has all of them on a busy machine, the second comes after 1.2 s, the
    // third would come after 2.4 s)
    let v = sturnus_deck::package::facts::read_within(&s(&root), NOW, 2.0);
    let took = began.elapsed().as_secs_f64();
    assert_eq!(
        (&v["there"], &v["late"]),
        (&json!(true), &json!(true)),
        "{v}"
    );
    assert!((1.6..5.0).contains(&took), "{took}");
}

#[test]
fn the_version_is_the_first_file_that_says_one() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let root = s(d);
    assert_eq!(version(&root), None);
    std::fs::write(
        d.join("package.json"),
        r#"{"name": "x", "version": "3.1.4"}"#,
    )
    .unwrap();
    assert_eq!(
        version(&root),
        Some(json!({"text": "3.1.4", "from": "package.json"}))
    );
    std::fs::write(
        d.join("Cargo.toml"),
        "[package]\nname = \"x\"\nversion.workspace = true\n\n[dependencies]\nversion = \"9\"\n",
    )
    .unwrap();
    assert_eq!(
        version(&root),
        Some(json!({"text": "3.1.4", "from": "package.json"}))
    );
    std::fs::write(
        d.join("Cargo.toml"),
        "[package]\nversion = \"0.1.0\"\n[workspace.package] # the one\nversion = '0.45.0'\n",
    )
    .unwrap();
    assert_eq!(
        version(&root),
        Some(json!({"text": "0.45.0", "from": "Cargo.toml"}))
    );
    std::fs::write(d.join("VERSION"), "\n").unwrap();
    assert_eq!(
        version(&root),
        Some(json!({"text": "0.45.0", "from": "Cargo.toml"}))
    );
    std::fs::write(d.join("VERSION"), format!("  {}  \nnext\n", "v".repeat(50))).unwrap();
    assert_eq!(
        version(&root),
        Some(json!({"text": "v".repeat(40), "from": "VERSION"}))
    );
}

// ---------- how far a package is behind ----------

/// The sample with places in a made repository: `web` in `web/`, `core` in `core/` with its nested `core.rules` in
/// `core/rules/`, `base` in `base.rs`.
fn placed(rev: &str) -> Value {
    let mut d = sample();
    d["about"]["rev"] = json!(rev);
    d["parts"][2]["code"] = json!("core");
    d["parts"][3]["code"] = json!("core/rules");
    d["parts"][4]["code"] = json!("base.rs");
    d
}

/// A folder that is shut (for a check that must open no folder macOS asks the person about) is read by none of the
/// package part's readings: what git says of it, and how far its package is behind, are "not known". (Found in the
/// second review: the overview passed such a folder over and the package's own pages did not.)
#[test]
fn a_folder_that_is_shut_is_not_read_for_its_package() {
    use sturnus_deck::package::behind::behind;
    use sturnus_deck::package::facts::read;
    let _one = serial();
    let w = world();
    let d = w.d.join("repo");
    std::fs::create_dir_all(&d).unwrap();
    git(&d, &["init", "-q", "-b", "main"], NOW);
    commit(&d, "a.rs", "fn a() {}", "First", NOW - 2.0 * DAY);
    let rev = git(&d, &["rev-parse", "--short", "HEAD"], NOW);
    let root = s(&d);
    assert_eq!(read(&root, NOW)["there"], json!(true));
    assert_eq!(
        behind(&root, &placed(&rev), NOW, true)["known"],
        json!(true)
    );
    sturnus_base::paths::shut(&[s(&w.d)]);
    let (facts, lag) = (read(&root, NOW), behind(&root, &placed(&rev), NOW, true));
    sturnus_base::paths::shut(&[]);
    assert_eq!(facts, json!({"root": root, "there": false}));
    assert_eq!(lag, json!({"rev": rev, "known": false}));
    assert_eq!(
        behind(&root, &placed(&rev), NOW, true)["known"],
        json!(true)
    );
    // (a worktree of it in a folder that is shut, the repository itself open: the worktree is not looked at, and is
    // not said to be clean. Found in the third review: its folder was looked at before git was kept from it)
    let side = w.d.join("shut").join("side");
    std::fs::create_dir_all(side.parent().unwrap()).unwrap();
    let side_s = s(&side);
    git(
        &d,
        &["worktree", "add", "-q", "-b", "side", side_s.as_str()],
        NOW,
    );
    std::fs::write(side.join("new.rs"), "x").unwrap();
    let side_of = |f: &Value| {
        f["works"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["branch"] == "side")
            .cloned()
            .unwrap()
    };
    assert_eq!(side_of(&read(&root, NOW))["dirty"], json!(1));
    sturnus_base::paths::shut(&[s(&w.d.join("shut"))]);
    let facts = read(&root, NOW);
    sturnus_base::paths::shut(&[]);
    let there = side_of(&facts);
    assert_eq!(
        (&there["unsure"], &there["dirty"], &there["main"]),
        (&json!(true), &json!(0), &json!(false))
    );
    assert_eq!(facts["there"], json!(true));
    // (nor is one whose files git could not go through, its index not being readable: the main one as little as another)
    for (index, main) in [("worktrees/side/index", false), ("index", true)] {
        let index = d.join(".git").join(index);
        let kept = std::fs::read(&index).unwrap();
        std::fs::write(&index, "no index").unwrap();
        let facts = read(&root, NOW);
        for w in facts["works"].as_array().unwrap() {
            assert_eq!(w["unsure"] == json!(true), w["main"] == json!(main), "{w}");
        }
        std::fs::write(&index, kept).unwrap();
    }
    // (nor one it went through but for a folder it may not open; and one that is not there is said to be gone)
    use std::os::unix::fs::PermissionsExt;
    let inner = side.join("inner");
    std::fs::create_dir(&inner).unwrap();
    std::fs::write(inner.join("a.rs"), "x").unwrap();
    let mode = |m| std::fs::set_permissions(&inner, std::fs::Permissions::from_mode(m)).unwrap();
    mode(0o000);
    let (open, facts) = (std::fs::read_dir(&inner).is_ok(), read(&root, NOW));
    mode(0o755);
    let there = side_of(&facts);
    let is = if open {
        json!([2, null])
    } else {
        json!([1, true])
    };
    assert_eq!(json!([there["dirty"], there["unsure"]]), is);
    std::fs::rename(&side, w.d.join("away")).unwrap();
    let there = side_of(&read(&root, NOW));
    assert_eq!(
        (&there["dirty"], &there["unsure"], &there["gone"]),
        (&json!(0), &Value::Null, &json!(true))
    );
}

#[test]
fn how_far_a_package_is_behind_is_counted_by_part() {
    use sturnus_deck::package::behind::behind;
    let _one = serial();
    let w = world();
    let d = w.d.join("repo");
    std::fs::create_dir_all(d.join("web")).unwrap();
    std::fs::create_dir_all(d.join("core/rules")).unwrap();
    git(&d, &["init", "-q", "-b", "main"], NOW);
    commit(&d, "web/index.html", "<p>", "First", NOW - 4.0 * DAY);
    commit(&d, "core/lib.rs", "fn a() {}", "Second", NOW - 3.0 * DAY);
    let rev = git(&d, &["rev-parse", "--short", "HEAD"], NOW);
    let root = s(&d);

    // level
    assert_eq!(
        behind(&root, &placed(&rev), NOW, true),
        json!({"rev": rev, "known": true, "head": rev, "commits": 0, "files": 0, "parts": {}, "loose": [],
               "loose_n": 0, "since": 0.0})
    );

    // three commits after it: two parts, a nested part, a file that is no part's, and a file renamed into a part
    std::fs::write(d.join("web/app.js"), "x").unwrap();
    std::fs::write(d.join("core/lib.rs"), "fn a() {}\nfn b() {}").unwrap();
    git(&d, &["add", "-A"], NOW);
    git(&d, &["commit", "-q", "-m", "Third"], NOW - 2.0 * DAY);
    commit(&d, "core/rules/one.rs", "fn r() {}", "Fourth", NOW - DAY);
    std::fs::write(d.join("notes.txt"), "n").unwrap();
    git(&d, &["mv", "web/index.html", "base.rs"], NOW);
    git(&d, &["add", "-A"], NOW);
    git(&d, &["commit", "-q", "-m", "Fifth"], NOW - 100.0);
    let head = git(&d, &["rev-parse", "--short", "HEAD"], NOW);
    let want = json!({"rev": rev, "known": true, "head": head, "commits": 3, "files": 5,
                      "parts": {"web": 1, "core": 1, "core.rules": 1, "base": 1},
                      "loose": ["notes.txt"], "loose_n": 1, "since": NOW - 2.0 * DAY});
    assert_eq!(behind(&root, &placed(&rev), NOW, true), want);
    // (kept a minute for the same root, rev, head and places; the head moving is asked anew)
    commit(&d, "more.txt", "m", "Sixth", NOW - 50.0);
    let got = behind(&root, &placed(&rev), NOW + 10.0, false);
    assert_eq!((&got["commits"], &got["loose_n"]), (&json!(4), &json!(2)));
    // (a rev written in full, or in capitals, is the same commit)
    let full = git(&d, &["rev-parse", &rev], NOW);
    assert_eq!(
        behind(&root, &placed(&full.to_uppercase()), NOW, true)["commits"],
        4
    );

    // a rev the repository has not, one that is no hexadecimal name, one that is a name git would take otherwise
    for r in [
        "0123456789abcdef",
        "HEAD~2",
        "main",
        "--all",
        "abc",
        "",
        &"a".repeat(41),
    ] {
        assert_eq!(
            behind(&root, &placed(r), NOW, true),
            json!({"rev": r, "known": false}),
            "{r}"
        );
    }
    let mut none = placed(&rev);
    none["about"].as_object_mut().unwrap().shift_remove("rev");
    assert_eq!(
        behind(&root, &none, NOW, true),
        json!({"rev": "", "known": false})
    );
    // a folder that is no repository, and one that is not there
    let plain = w.d.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    for f in [s(&plain), s(&w.d.join("gone"))] {
        assert_eq!(
            behind(&f, &placed(&rev), NOW, true),
            json!({"rev": rev, "known": false})
        );
    }
}

// ---------- the part as a plugin ----------

/// A model that is never to be asked here.
struct NoModel;

impl sturnus_deck::api::Model for NoModel {
    fn ask(&self, _: &str, _: &str, _: &sturnus_deck::api::Ask) -> anyhow::Result<String> {
        anyhow::bail!("no model is asked in this test")
    }
    fn can_search(&self, _: &str) -> bool {
        false
    }
}

/// The matters' part, as far as the package part asks it: its record.
struct Desk(Arc<sturnus_matters::Matters>);

impl sturnus_deck::api::Matters for Desk {
    fn matters_live(&self) -> sturnus_deck::api::Obj {
        Default::default()
    }
    fn matters_tasks(&self) -> Arc<Vec<Value>> {
        Arc::default()
    }
    fn show_page(
        &self,
        _: &sturnus_deck::api::Obj,
        _: Option<&sturnus_deck::api::Obj>,
        _: Option<f64>,
    ) -> anyhow::Result<Option<sturnus_deck::api::Obj>> {
        Ok(None)
    }
    fn record(&self) -> Arc<sturnus_matters::Matters> {
        self.0.clone()
    }
    fn remembered_view(&self) -> anyhow::Result<Value> {
        Ok(json!({}))
    }
    fn teams_tick(&self) -> anyhow::Result<()> {
        Ok(())
    }
    fn matters_tasks_anew(&self) {}
}

#[test]
fn the_part_is_a_plugin_that_answers_its_routes_and_its_action_and_goes_with_them() {
    use sturnus_deck::access::Access;
    use sturnus_deck::api;
    use sturnus_deck::package::{Parts, plugin};
    use sturnus_deck::tailnet::NoTailnet;
    use sturnus_deck::web::{Req, Web};
    use sturnus_kernel::{Inject, plugin_fn};
    use sturnus_matters::{Matters, Roots};

    let _one = serial();
    let w = world();
    // (the test's folders are temporary ones: here they are where the person's projects are)
    sturnus_matters::set_temp(&[]);
    let home = w.d.join("home");
    let proj = home.join("proj");
    std::fs::create_dir_all(proj.join("src")).unwrap();
    git(&proj, &["init", "-q", "-b", "main"], NOW);
    commit(&proj, "VERSION", "0.3.0\n", "First", NOW - DAY);
    let newrepo = home.join("newrepo");
    std::fs::create_dir_all(&newrepo).unwrap();
    git(&newrepo, &["init", "-q", "-b", "main"], NOW);
    let other = home.join("other");
    std::fs::create_dir_all(&other).unwrap();

    let book = Arc::new(Book::new(Some(&w.d.join("sessions.db"))).unwrap());
    let roots = Arc::new(Roots::new(Some(&s(&home)), &[]));
    let rec = Arc::new(Matters::new(book.clone(), Some(roots.clone()), None, None).unwrap());
    let key = roots.of(&s(&proj)).unwrap();
    let a = Matters::mid("repo", &key);
    // (the matters, in their places: one merged into the first, one put away, one the person made)
    book.tx(|c| {
        for (id, kind, k, title, pos, into, hidden) in [
            ("m-merged", "repo", s(&home.join("merged")), "", 0, Some(a.as_str()), None),
            (a.as_str(), "repo", key.clone(), "", 1, None, None),
            ("m-other", "repo", s(&other), "Other", 2, None, None),
            ("m-hand", "hand", "1.0-ab".to_string(), "Notes", 3, None, None),
            ("m-away", "repo", s(&home.join("away")), "", 4, None, Some(5.0)),
        ] {
            c.execute(
                "INSERT INTO matters (id, kind, key, title, pos, made, into_, hidden) VALUES (?, ?, ?, ?, ?, 1, ?, ?)",
                rusqlite::params![id, kind, k, title, pos, into, hidden],
            )?;
        }
        Ok(())
    })
    .unwrap();

    let page = w.d.join("web");
    std::fs::create_dir_all(&page).unwrap();
    std::fs::write(page.join("index.html"), "<title>Sturnus</title>").unwrap();
    let web = Arc::new(Web::new(
        Arc::new(Access::open(&w.d.join("access.json")).unwrap()),
        Arc::new(NoTailnet),
        page,
    ));
    let cookie = format!(
        "deck={}",
        web.access.login(&web.access.token(), "browser").0.unwrap()
    );
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .unwrap();
    let (proj_key, other_key) = (key.clone(), s(&other));
    rt.block_on(sturnus_kernel::run(|root| async move {
        let ask = |method: &str, path: &str, body: Option<Value>, en: bool| {
            let mut h = vec![
                ("Host", "127.0.0.1:7788"),
                ("Cookie", cookie.as_str()),
                ("X-Deck", "1"),
            ];
            if en {
                h.push(("X-Lang", "en"));
            }
            let mut req = Req::new(method, path, "127.0.0.1", &h);
            req.body = body.map(|b| b.to_string().into_bytes()).unwrap_or_default();
            let a = web.handle(&req);
            (
                a.status,
                serde_json::from_slice::<Value>(&a.body).unwrap_or(Value::Null),
            )
        };
        let get = |path: &str| ask("GET", path, None, false);
        let post = |b: Value| ask("POST", "/api/pack", Some(b), false).1;
        let (book_, web_, desk) = (book.clone(), web.clone(), Arc::new(Desk(rec.clone())));
        let conf = w.d.join("config.json");
        let below = plugin_fn("below", Inject::default(), move |ctx, _| {
            ctx.provide(api::CONFIG, Arc::new(sturnus_deck::config::Config::load_at(&conf)))?;
            ctx.provide(api::MODELS, Arc::new(Arc::new(NoModel) as Arc<dyn api::Model>))?;
            ctx.provide(api::STORE, book_.clone())?;
            ctx.provide(api::WEB, web_.clone())?;
            ctx.provide(
                api::MATTERS,
                Arc::new(desk.clone() as Arc<dyn api::Matters>),
            )?;
            Ok(())
        });
        root.plugin(&below, Value::Null)
            .unwrap()
            .settled()
            .await
            .unwrap();
        let part = plugin(Parts {
            clock: Arc::new(|| NOW),
        });
        let fiber = root.plugin(&part, Value::Null).unwrap();
        fiber.settled().await.unwrap();

        // a repository's matter with no package yet: all there is, and what git says
        let none = json!({"stage": "building", "outcome": "", "note": "", "at": 0, "set": false});
        let (code, v) = get(&format!("/api/pack?id={a}"));
        assert_eq!(code, 200);
        assert_eq!(
            v,
            json!({"ok": true, "matter": {"id": a, "title": "proj", "kind": "repo", "key": proj_key},
                   "pack": null, "at": null, "by": "", "newest": 0, "life": none,
                   "facts": read(&proj_key, NOW), "events": [], "behind": null, "auto": null, "unsure": {},
                   "on": true, "held": false})
        );
        assert_eq!(v["facts"]["version"]["text"], "0.3.0");
        // (a matter of no repository has no facts; one whose folder is no repository says so)
        let (code, v) = get("/api/pack?id=m-hand");
        assert_eq!(
            (code, &v["matter"], &v["facts"]),
            (
                200,
                &json!({"id": "m-hand", "title": "Notes", "kind": "hand", "key": "1.0-ab"}),
                &Value::Null
            )
        );
        assert_eq!(
            get("/api/pack?id=m-other").1["facts"],
            json!({"root": other_key, "there": false})
        );
        // (no such matter, or none asked for)
        for path in ["/api/pack?id=m-none", "/api/pack", "/api/pack?id="] {
            assert_eq!(get(path), (404, json!({"ok": false})), "{path}");
        }

        // put by a folder inside the repository: the matter of its root
        let doc = sample();
        let v = post(json!({"do": "put", "path": s(&proj.join("src")), "doc": doc, "by": "agent-a"}));
        assert_eq!(
            v,
            json!({"ok": true, "msg": "档案已更新：13 处变化", "id": a, "n": 13,
                   "changed": {"about": true,
                     "parts": {"added": ["you", "web", "core", "core.rules", "base", "db"], "changed": [],
                               "removed": []},
                     "links": {"added": ["you>web:call", "web>core:call", "core>base:call", "core>db:write"],
                               "changed": [], "removed": []},
                     "features": {"added": ["f.see"], "changed": [], "removed": []},
                     "deploys": {"added": ["mac"], "changed": [], "removed": []}}})
        );
        let put_event = json!({"n": 1, "at": NOW, "kind": "put", "by": "agent-a", "body": v["changed"]});
        // (asked by the matter merged into it: the same; fresh asks git anew)
        let (code, v) = get("/api/pack?id=m-merged&fresh=1");
        assert_eq!(code, 200);
        assert_eq!(
            v,
            json!({"ok": true, "matter": {"id": a, "title": "proj", "kind": "repo", "key": proj_key},
                   "pack": doc,
                   "at": {"about": NOW,
                          "parts": {"you": NOW, "web": NOW, "core": NOW, "core.rules": NOW, "base": NOW, "db": NOW},
                          "links": {"you>web:call": NOW, "web>core:call": NOW, "core>base:call": NOW,
                                    "core>db:write": NOW},
                          "features": {"f.see": NOW}, "needs": {}, "flows": {}, "deploys": {"mac": NOW},
                          "guides": {}, "issues": {}, "choices": {}},
                   "by": "agent-a", "newest": NOW,
                   "life": {"stage": "live", "outcome": "", "note": "", "at": 0, "set": false},
                   "facts": read(&proj_key, NOW), "events": [put_event],
                   "behind": {"rev": "abc1234", "known": false},
                   // (its rev is no commit of the repository: how far behind is not known, which is not level)
                   "auto": {"mode": "follow", "per_day": 6, "today": 0, "state": "unknown", "next": 0.0, "why": "",
                            "last": null},
                   "unsure": {}, "on": true, "held": false})
        );

        // the rows: each repository not put away, and each other matter with a package
        let row_a = json!({"id": a, "title": "proj", "kind": "repo", "key": proj_key, "has": true,
                           "name": "示例",
                           "life": {"stage": "live", "outcome": "", "set": false}, "intro": "一个例子。",
                           "langs": [{"name": "Rust", "share": 0.8}, {"name": "JavaScript", "share": 0.2}],
                           "counts": {"parts": 6, "interfaces": 2, "features": [1, 1], "needs": [0, 0]},
                           "deploys": [{"id": "mac", "title": "这台 Mac", "kind": "service",
                                        "url": "http://127.0.0.1:7000", "version": "0.1.0", "at": "2026-12-01",
                                        "host": "", "open": ""}],
                           "version": "0.3.0", "last": NOW - DAY, "newest": NOW, "issues": [0, 0], "behind": null,
                           "held": false});
        let row_other = json!({"id": "m-other", "title": "Other", "kind": "repo", "key": other_key, "has": false,
                               "name": "",
                               "life": {"stage": "building", "outcome": "", "set": false}, "intro": "",
                               "langs": [], "counts": null, "deploys": [], "version": "", "last": 0,
                               "newest": 0, "issues": null, "behind": 0, "held": false});
        assert_eq!(
            get("/api/packs"),
            (
                200,
                json!({"ok": true, "now": NOW, "on": true, "rows": [row_a.clone(), row_other.clone()]})
            )
        );
        // (a package on a matter of no repository: a row, with nothing of git)
        let mut notes = sample();
        notes["deploys"] = json!([]);
        notes["about"]["langs"] = json!([{"name": "Go", "share": 0.1}, {"name": "Rust", "share": 0.5},
                                         {"name": "C", "share": 0.2}, {"name": "Zig", "share": 0.15}]);
        let v = post(json!({"do": "put", "id": "m-hand", "doc": notes, "by": "agent-b"}));
        assert_eq!((&v["ok"], &v["n"]), (&json!(true), &json!(12)));
        let row_hand = json!({"id": "m-hand", "title": "Notes", "kind": "hand", "key": "1.0-ab", "has": true,
                              "name": "示例",
                              "life": {"stage": "building", "outcome": "", "set": false}, "intro": "一个例子。",
                              "langs": [{"name": "Rust", "share": 0.5}, {"name": "C", "share": 0.2},
                                        {"name": "Zig", "share": 0.15}],
                              "counts": {"parts": 6, "interfaces": 2, "features": [1, 1], "needs": [0, 0]},
                              "deploys": [], "version": "", "last": 0, "newest": NOW, "issues": [0, 0],
                              "behind": 0, "held": false});
        assert_eq!(
            get("/api/packs").1["rows"],
            json!([row_a, row_other, row_hand])
        );

        // the action's refusals
        let no_folder = json!({"ok": false, "msg": "这个文件夹还没有对应的事情"});
        for p in [s(&newrepo), s(&w.d.join("elsewhere")), s(&other)] {
            assert_eq!(post(json!({"do": "put", "path": p, "doc": sample()})), no_folder, "{p}");
        }
        assert_eq!(
            ask("POST", "/api/pack", Some(json!({"do": "put", "path": s(&newrepo), "doc": sample()})), true).1,
            json!({"ok": false, "msg": "no matter for this folder yet"})
        );
        let mut bad = sample();
        bad["deploys"][0]["at"] = json!("yesterday");
        assert_eq!(
            post(json!({"do": "put", "id": a, "doc": bad})),
            json!({"ok": false, "msg": "档案不合格式（1 处），没有保存", "id": a,
                   "faults": ["deploys[mac]: `at` is no YYYY-MM-DD"]})
        );
        assert_eq!(
            post(json!({"do": "put", "id": "m-none", "doc": sample()})),
            json!({"ok": false, "msg": "没有这件事"})
        );
        assert_eq!(
            post(json!({"do": "zap", "id": a})),
            json!({"ok": false, "msg": "不认识的操作 pack/zap"})
        );
        assert_eq!(
            post(json!({"do": "life", "id": a, "stage": "gone"})),
            json!({"ok": false, "msg": "状态只能是 building、done、live、paused、retired 中的一个"})
        );
        assert_eq!(
            ask("POST", "/api/pack", Some(json!({"do": "life", "id": a, "stage": "done", "outcome": "meh"})), true).1,
            json!({"ok": false, "msg": "The outcome is empty, worked or failed"})
        );
        // the stage set, and set again
        let set = json!({"stage": "done", "outcome": "worked", "note": "够用了", "at": NOW, "set": true});
        assert_eq!(
            post(json!({"do": "life", "id": "m-merged", "stage": "done", "outcome": "worked", "note": "够用了",
                        "by": "him"})),
            json!({"ok": true, "msg": "状态已改", "id": a, "life": set})
        );
        assert_eq!(
            post(json!({"do": "life", "id": a, "stage": "done", "outcome": "worked", "note": "够用了"})),
            json!({"ok": true, "msg": "状态没有变化", "id": a, "life": set})
        );
        let (_, v) = get(&format!("/api/pack?id={a}"));
        assert_eq!(
            (&v["life"], &v["events"][0]["kind"], &v["events"][0]["by"], v["events"].as_array().unwrap().len()),
            (&set, &json!("stage"), &json!("him"), 2)
        );
        // dropped, and dropped again
        assert_eq!(
            post(json!({"do": "drop", "id": "m-hand", "by": "him"})),
            json!({"ok": true, "msg": "档案已从这件事上拿掉", "id": "m-hand"})
        );
        assert_eq!(
            post(json!({"do": "drop", "id": "m-hand"})),
            json!({"ok": false, "msg": "这件事没有档案"})
        );
        assert_eq!(get("/api/packs").1["rows"].as_array().unwrap().len(), 2);

        // a package a session hands in (`amail pack FILE`, found by mind's look): put on the matter of its folder, and
        // the session's own line on what came of it
        let packs = root.get::<Arc<dyn api::Packs>>(api::PACKAGE).unwrap();
        let hand = |v: Value| packs.hand_in(v.as_object().unwrap()).unwrap();
        let mut doc = get(&format!("/api/pack?id={a}")).1["pack"].clone();
        doc["about"]["intro"] = json!("一个例子，改过。");
        doc["features"][0]["title"] = json!("另一个名字");
        let n = get(&format!("/api/pack?id={a}")).1["events"].as_array().unwrap().len();
        assert_eq!(
            hand(json!({"from": "wk-1", "for": s(&proj.join("src")), "cwd": s(&newrepo), "doc": doc})),
            "the package of proj was updated: 2 changes (about; features ~1)"
        );
        let (_, v) = get(&format!("/api/pack?id={a}"));
        assert_eq!(
            (&v["by"], &v["pack"]["about"]["intro"], &v["events"][0]["by"], v["events"].as_array().unwrap().len()),
            (&json!("wk-1"), &json!("一个例子，改过。"), &json!("wk-1"), n + 1)
        );
        // (no folder named: where the session stood; the same again changes nothing)
        assert_eq!(
            hand(json!({"from": "wk-2", "for": "", "cwd": s(&proj), "doc": doc})),
            "the package of proj is as it was: nothing in what you handed in is new"
        );
        let mut bad = doc.clone();
        bad["deploys"][0]["at"] = json!("yesterday");
        assert_eq!(
            hand(json!({"from": "wk-2", "cwd": s(&proj), "doc": bad})),
            "your package of proj was not kept: it is not as the format says (1 fault; amail pack check FILE says them \
             all)\n- deploys[mac]: `at` is no YYYY-MM-DD"
        );
        // (a great many faults: so many said, the rest counted)
        let mut worse = doc.clone();
        worse["parts"] = json!((0..30).map(|i| json!({"id": format!("x{i}")})).collect::<Vec<_>>());
        let said = hand(json!({"from": "wk-2", "cwd": s(&proj), "doc": worse}));
        let lines: Vec<&str> = said.lines().collect();
        assert_eq!(lines.len(), 2 + sturnus_deck::package::routes::FAULTS_TOLD, "{said}");
        assert!(lines.last().unwrap().starts_with("- and ") && lines.last().unwrap().ends_with(" more"), "{said}");
        // (a fault quotes what it found, which may be long: so much of it is told, and no more. A package of more than
        // 2 MiB is refused for that alone)
        let mut long = doc.clone();
        long["deploys"][0]["kind"] = json!("很".repeat(1 << 19));
        let said = hand(json!({"from": "wk-2", "cwd": s(&proj), "doc": long}));
        let lines: Vec<&str> = said.lines().collect();
        assert_eq!(
            (lines.len(), lines[1].chars().count(), lines[1].starts_with("- deploys[mac]: kind '很很"), lines[1].ends_with("很…")),
            (2, 2 + sturnus_deck::package::routes::FAULT_CHARS + 1, true, true),
            "{}", py_cut(&said)
        );
        // (a folder a megabyte long: in no repository, said at once, and no more of it than shows which)
        let began = std::time::Instant::now();
        let far = format!("{}/{}", s(&proj), "d/".repeat(1 << 20));
        let said = hand(json!({"from": "wk-2", "for": far, "cwd": s(&proj), "doc": doc}));
        assert_eq!(said, "the package of proj is as it was: nothing in what you handed in is new");
        let nowhere = format!("/{}", "x".repeat(1 << 20));
        let said = hand(json!({"from": "wk-2", "for": nowhere, "doc": doc}));
        assert!(said.starts_with("your package was not kept: /xxxx") && said.len() < 400, "{}", py_cut(&said));
        assert!(began.elapsed().as_secs_f64() < 3.0, "{:?}", began.elapsed());
        // (a folder no matter is of, no folder at all, nothing of a document: said, and nothing is made or kept)
        for (r, want) in [
            (json!({"from": "wk-2", "cwd": s(&newrepo), "doc": doc}),
             format!("your package was not kept: {} is in no repository that has a matter on the person's desk yet \
                      (one comes to be once they have spoken to a session in it)", s(&newrepo))),
            (json!({"from": "wk-2", "doc": doc}),
             "your package was not kept:  is in no repository that has a matter on the person's desk yet (one comes \
              to be once they have spoken to a session in it)".to_string()),
            (json!({"from": "wk-2", "cwd": s(&proj)}),
             "your package of proj was not kept: it is not as the format says (1 fault; amail pack check FILE says \
              them all)\n- the document is no object".to_string()),
        ] {
            assert_eq!(hand(r), want);
        }
        assert_eq!(
            get(&format!("/api/pack?id={a}")).1["events"].as_array().unwrap().len(),
            n + 1
        );
        // (from a folder that is in no repository, with none named: the project the asking session's work is on, as
        // the desk has it (the person opens sessions in the folder that holds the repositories). A folder named that
        // is in none is refused as before)
        let above = book
            .add("The version, from above", &s(&home), "claude", None, "wk-9", Some(NOW))
            .unwrap();
        book.say(
            &above,
            1,
            "/none/wk-9.jsonl",
            0,
            &[
                json!({"who": "user", "text": "bump the version", "at": NOW}),
                json!({"who": "tool", "text": format!("Edit({}/VERSION)", s(&proj)), "at": NOW + 1.0}),
            ],
            0,
            false,
        )
        .unwrap();
        rec.index(false, None, true, true).unwrap();
        assert_eq!(
            hand(json!({"from": "wk-9", "cwd": s(&home), "doc": doc})),
            "the package of proj is as it was: nothing in what you handed in is new"
        );
        assert!(
            hand(json!({"from": "wk-9", "for": s(&home), "cwd": s(&home), "doc": doc}))
                .starts_with("your package was not kept: "),
        );
        assert!(
            hand(json!({"from": "wk-2", "cwd": s(&home), "doc": doc}))
                .starts_with("your package was not kept: "),
        );
        // (a repository nobody has spoken in, so with no matter yet: its package is not the asker's other project's)
        let fresh = format!("{}/fresh", s(&home));
        std::fs::create_dir_all(format!("{fresh}/.git")).unwrap();
        std::fs::write(format!("{fresh}/.git/HEAD"), "ref: refs/heads/main\n").unwrap();
        assert!(
            hand(json!({"from": "wk-9", "cwd": fresh, "doc": doc}))
                .starts_with("your package was not kept: "),
        );
        // (nor is that of a repository Sturnus counts as no project of the person's, in a hidden folder of the home)
        let hidden = format!("{}/.tools/kit", s(&home));
        std::fs::create_dir_all(format!("{hidden}/.git")).unwrap();
        assert!(
            hand(json!({"from": "wk-9", "cwd": hidden, "doc": doc}))
                .starts_with("your package was not kept: "),
        );
        assert_eq!(get("/api/packs").1["rows"].as_array().unwrap().len(), 2);
        // the overview and what the person says there, asked as the page asks: over the web, of the same part
        let (code, v) = get("/api/overview?quick=1");
        assert_eq!((code, &v["soon"]), (200, &json!(true)));
        let (code, v) = get("/api/overview");
        assert_eq!(
            (code, &v["ok"], &v["on"], &v["mode"]),
            (200, &json!(true), &json!(true), &json!("follow"))
        );
        assert_eq!(get("/api/overview?files=m-none").0, 404);
        assert_eq!(
            get("/api/overview?files=m-hand"),
            (200, json!({"ok": true, "id": "m-hand", "files": null}))
        );
        assert_eq!(
            post(json!({"do": "hold", "id": a, "on": true})),
            json!({"ok": true, "id": a, "held": true})
        );
        assert_eq!(get(&format!("/api/pack?id={a}")).1["held"], json!(true));
        assert_eq!(
            post(json!({"do": "hold", "id": a, "on": false})),
            json!({"ok": true, "id": a, "held": false})
        );
        assert_eq!(
            post(json!({"do": "hold", "id": "m-none", "on": true})),
            json!({"ok": false, "msg": "没有这件事"})
        );
        assert_eq!(
            post(json!({"do": "sort", "id": a, "sort": "nothing"})),
            json!({"ok": false, "msg": "只能归到「软件」或「其他」"})
        );
        assert_eq!(
            post(json!({"do": "switch", "on": false})),
            json!({"ok": true, "on": false})
        );
        assert_eq!(get("/api/packs").1["on"], json!(false));
        assert_eq!(
            post(json!({"do": "update", "id": a})),
            json!({"ok": false, "msg": "项目档案已经整个关掉：先在总览页打开"})
        );
        assert_eq!(
            post(json!({"do": "switch", "on": true})),
            json!({"ok": true, "on": true})
        );
        drop(packs);

        // the part goes, and its routes and its action with it
        fiber.dispose().await;
        assert!(!root.has(api::PACKAGE));
        assert_eq!(get("/api/packs").0, 404);
        assert_eq!(get("/api/overview").0, 404);
        assert_eq!(
            post(json!({"do": "drop", "id": a})),
            json!({"ok": false, "msg": "不认识的操作 pack"})
        );
    }));
    sturnus_matters::set_temp(&[
        "/tmp/",
        "/private/tmp/",
        "/private/var/",
        "/var/folders/",
        "/var/tmp/",
    ]);
}

// ---------- the page ----------

/// What a text is given to see where it comes out: markup, an attribute's end, an entity's beginning.
const MARK: &str = "<xss a=\"1\">&";
/// The same for a name of git's (no space in one; the slash makes two parts of it).
const MARK_REF: &str = "<xss/a=\"1\">&";

/// The sample package with the mark in every text an agent is free to write, and three flows; as the format says.
fn marked() -> Value {
    let mut d = sample();
    // (a text that is there: the mark before it, and no longer than the shortest a text may be)
    let m = |o: &mut Value, k: &str| {
        if let Some(v) = o.get_mut(k)
            && let Some(t) = v.as_str()
        {
            *v = json!(format!("{MARK}{t}").chars().take(20).collect::<String>());
        }
    };
    for k in ["title", "intro", "runs", "rev"] {
        m(&mut d["about"], k);
    }
    d["about"]["aka"] = json!([MARK]);
    d["about"]["stack"] = json!([MARK]);
    for l in d["about"]["langs"].as_array_mut().unwrap() {
        m(l, "name");
        m(l, "for");
    }
    for p in d["parts"].as_array_mut().unwrap() {
        for k in ["title", "does", "code"] {
            m(p, k);
        }
        p["owns"] = json!([MARK]);
        p["also"] = json!([MARK]);
        if let Some(l) = p.get("layer").and_then(Value::as_str) {
            p["layer"] = json!(format!("{MARK}{l}"));
        }
        for g in p
            .get_mut("gives")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            for k in ["name", "sig", "does"] {
                m(g, k);
            }
            g["eg"] = json!(MARK);
        }
    }
    for l in d["links"].as_array_mut().unwrap() {
        m(l, "what");
    }
    for f in d["features"].as_array_mut().unwrap() {
        for k in ["title", "does"] {
            m(f, k);
        }
        f["since"] = json!(MARK);
        f["group"] = json!(MARK);
    }
    for n in d["needs"].as_array_mut().unwrap() {
        for k in ["title", "from"] {
            m(n, k);
        }
    }
    for x in d["deploys"].as_array_mut().unwrap() {
        for k in ["title", "where", "version"] {
            m(x, k);
        }
        x["how"] = json!(MARK);
        x["url"] = json!(format!("https://example.invalid/{MARK_REF}"));
        // (the second round's: where it is, how it is opened, brought up to date and looked at)
        for k in ["host", "open", "check", "data", "logs"] {
            x[k] = json!(MARK);
        }
        x["steps"] = json!([{"say": MARK, "cmd": MARK}, {"say": MARK}]);
    }
    d["guides"] = json!([
        {"id": "g1", "title": MARK, "when": MARK, "note": MARK,
         "steps": [{"say": MARK, "cmd": MARK}, {"say": MARK}]},
        {"id": "g2", "title": MARK, "when": MARK, "steps": [{"say": MARK, "cmd": MARK}]}]);
    d["issues"] = ["bug", "limit", "debt", "risk", "question"]
        .iter()
        .enumerate()
        .map(|(i, kind)| {
            let state = ["open", "doing", "closed"][i % 3];
            json!({"id": format!("i{i}"), "title": MARK, "kind": kind,
                   "state": state, "at": ["web", "core"],
                   "from": MARK, "since": MARK, "note": MARK})
        })
        .collect();
    d["choices"] = json!([
        {"id": "c1", "title": MARK, "why": MARK, "instead": MARK, "at": ["web"]},
        {"id": "c2", "title": MARK, "why": MARK, "at": []}]);
    d["flows"] = (0..3)
        .map(|i| {
            json!({"id": format!("flow{i}"), "title": MARK, "steps": [
                {"at": "web", "does": MARK}, {"at": "core", "does": MARK}, {"at": "db", "does": MARK}]})
        })
        .collect();
    d
}

/// Every text of a package is written by an agent, and every name git has (a branch, a tag, a remote, a worktree's
/// folder, a commit's first line, the version a file says) by whoever made the repository. Drawn by the page's own
/// functions from what the deck's own code answers, none of them comes out as markup, in any of the pages.
#[test]
fn no_text_of_a_package_and_no_name_of_git_s_reaches_a_page_as_markup() {
    use sturnus_deck::package::Pack;
    use sturnus_matters::{Matters, Roots};

    let _one = serial();
    let w = world();
    sturnus_matters::set_temp(&[]);
    let home = w.d.join("home");
    let proj = home.join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    // (a repository whose every name holds the mark: its branches, of which one stands at the very commit of a
    // remote's branch of another name, its tag, its remotes, a worktree's folder, a commit, the version)
    let branch = format!("{MARK_REF}main");
    git(&proj, &["init", "-q", "-b", &branch], NOW - DAY);
    commit(
        &proj,
        "VERSION",
        &format!("{MARK}v\n"),
        &format!("{MARK} first"),
        NOW - DAY,
    );
    let bare = w.d.join("up.git");
    git(&w.d, &["clone", "-q", "--bare", &s(&proj), &s(&bare)], NOW);
    git(&bare, &["branch", "other", &branch], NOW);
    let remote = format!("{MARK_REF}up");
    git(&proj, &["remote", "add", &remote, &s(&bare)], NOW);
    git(&proj, &["fetch", "-q", &remote], NOW);
    git(
        &proj,
        &[
            "remote",
            "add",
            "web",
            &format!("https://example.invalid/{MARK_REF}"),
        ],
        NOW,
    );
    // (and one whose host does: what stands before the first slash)
    git(
        &proj,
        &["remote", "add", "host", &format!("https://{MARK_REF}/x")],
        NOW,
    );
    git(&proj, &["tag", &format!("{MARK_REF}tag")], NOW);
    git(
        &proj,
        &[
            "worktree",
            "add",
            "-q",
            &s(&home.join(format!("{MARK}wt"))),
            "-b",
            &format!("{MARK_REF}side"),
        ],
        NOW,
    );
    commit(
        &proj,
        "a.txt",
        "more\n",
        &format!("{MARK} second"),
        NOW - 100.0,
    );

    let book = Arc::new(Book::new(Some(&w.d.join("sessions.db"))).unwrap());
    let roots = Arc::new(Roots::new(Some(&s(&home)), &[]));
    let rec = Arc::new(Matters::new(book.clone(), Some(roots.clone()), None, None).unwrap());
    let key = roots.of(&s(&proj)).unwrap();
    let (a, bare_id) = (Matters::mid("repo", &key), "m-bare".to_string());
    // (and a folder that is no program's, whose own name and whose files' names hold the mark)
    let notes = home.join(format!("{MARK}notes"));
    std::fs::create_dir_all(&notes).unwrap();
    git(&notes, &["init", "-q", "-b", "main"], NOW);
    commit(&notes, &format!("{MARK}.md"), "# a\n", "A", NOW - DAY);
    commit(&notes, &format!("{MARK}.pdf"), "%PDF\n", "B", NOW - DAY);
    let notes_key = roots.of(&s(&notes)).unwrap();
    let notes_id = Matters::mid("repo", &notes_key);
    book.tx(|c| {
        for (id, k, title, pos) in [
            (a.as_str(), key.clone(), format!("{MARK}matter"), 0),
            (bare_id.as_str(), s(&home.join("none")), format!("{MARK}none"), 1),
            (notes_id.as_str(), notes_key.clone(), format!("{MARK}notes"), 2),
        ] {
            c.execute(
                "INSERT INTO matters (id, kind, key, title, pos, made) VALUES (?, 'repo', ?, ?, ?, 1)",
                rusqlite::params![id, k, title, pos],
            )?;
            // (a word of the person's to each: a matter nothing was said to is not on the desk, nor in the overview)
            c.execute(
                "INSERT INTO went (kept, seg, n, matter, how, why, at) VALUES (?, 0, 0, ?, 'said', '', ?)",
                rusqlite::params![format!("k{pos}"), id, NOW - 60.0],
            )?;
        }
        Ok(())
    })
    .unwrap();
    let pack = Pack::new(
        Store::open(book.clone()).unwrap(),
        Arc::new(Desk(rec.clone())),
        Arc::new(|| NOW),
        Arc::new(NoModel),
        Arc::new(sturnus_deck::config::Config::load_at(
            &w.d.join("config.json"),
        )),
    );
    let doc = marked();
    let (faults, _) = sturnus_package::check(&doc);
    assert!(faults.is_empty(), "{faults:?}");
    taken(
        pack.store
            .put(&a, &doc, &format!("{MARK}by"), NOW - 50.0)
            .unwrap(),
    );
    let mut again = doc.clone();
    again["parts"][1]["title"] = json!(MARK);
    taken(
        pack.store
            .put(&a, &again, &format!("{MARK}by"), NOW - 40.0)
            .unwrap(),
    );
    let set = pack
        .store
        .set_life(
            &a,
            "retired",
            "failed",
            &format!("{MARK}note"),
            "user",
            NOW - 30.0,
        )
        .unwrap();
    assert_eq!(set, Ok(true));

    // (a step of the deck's own that failed, as the deck records one: why is what a model said, anyone's text)
    let kept = pack.store.get(&a).unwrap().unwrap();
    let b = sturnus_deck::package::behind::behind(&key, &kept.doc, NOW, true);
    let why = format!("the answer is no JSON: {MARK}why");
    let (rev, at_head) = (
        b["rev"].as_str().unwrap_or("").to_string(),
        b["head"].as_str().unwrap_or("").to_string(),
    );
    let body = json!({"from": rev, "to": at_head, "commits": 1, "files": 1, "parts": ["core"], "chars": [10, 5],
                      "n": 0, "changed": {}, "unsure": [], "note": "", "dropped": [], "left": [], "held": [],
                      "quiet": false, "failed": why, "asked_at": NOW - 20.0});
    assert!(
        pack.store
            .failed(
                &a,
                NOW - 20.0,
                "sturnus",
                &body,
                &rev,
                &at_head,
                &why,
                &kept.doc
            )
            .unwrap()
    );

    // (what the deck's own code answers the page)
    let view = pack.pack_view(&a, true).unwrap().unwrap();
    assert_eq!(view["auto"]["last"]["failed"], json!(why));
    let none = pack.pack_view(&bare_id, true).unwrap().unwrap();
    let list = pack.packs_view().unwrap();
    let over = pack.overview().unwrap();
    assert_eq!(over["rows"].as_array().unwrap().len(), 3, "{over}");
    let files = pack.overview_files(&notes_id).unwrap().unwrap()["files"].clone();
    assert_eq!(files["list"].as_array().unwrap().len(), 2, "{files}");
    // (and what it answers with every project held, and with packages switched off)
    let act = |v: Value| pack.act(v.as_object().unwrap()).unwrap().0;
    let ids: Vec<Value> = over["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].clone())
        .collect();
    for id in &ids {
        assert!(act(json!({"do": "hold", "id": id, "on": true})));
    }
    let over_held = pack.overview().unwrap();
    let view_held = pack.pack_view(&a, true).unwrap().unwrap();
    for id in &ids {
        assert!(act(json!({"do": "hold", "id": id, "on": false})));
    }
    assert!(act(json!({"do": "switch", "on": false})));
    let over_off = pack.overview().unwrap();
    let view_off = pack.pack_view(&a, true).unwrap().unwrap();
    assert!(act(json!({"do": "switch", "on": true})));
    assert_eq!(
        (&view_held["held"], &view_held["facts"], &view_off["on"]),
        (&json!(true), &Value::Null, &json!(false))
    );
    assert_eq!(
        (&over_held["rows"][0]["held"], &over_off["on"]),
        (&json!(true), &json!(false))
    );
    let told = serde_json::to_string(&view).unwrap();
    for part in ["works", "remotes", "tags", "head", "version"] {
        assert!(
            serde_json::to_string(&view["facts"][part])
                .unwrap()
                .contains("<xss"),
            "the mark is not in what git says of {part}: {}",
            view["facts"][part]
        );
    }
    let other = view["facts"]["remotes"][0]["branches"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["name"] == "other")
        .unwrap();
    // (the remote's `other` is held against a local branch of another name: one that stands at its commit)
    assert_eq!(
        other["local"],
        json!(format!("{MARK_REF}side")),
        "{}",
        py_cut(&told)
    );

    let web = format!("{}/../../web", env!("CARGO_MANIFEST_DIR"));
    let mut p = std::process::Command::new("node")
        .arg(format!("{}/tests/pack_page.js", env!("CARGO_MANIFEST_DIR")))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("node");
    {
        use std::io::Write;
        let input = json!({"web": web, "views": [view, none], "list": list, "over": over,
                           "over_held": over_held, "over_off": over_off, "quiet": [view_held, view_off],
                           "files": {notes_id.as_str(): files}});
        p.stdin
            .take()
            .unwrap()
            .write_all(input.to_string().as_bytes())
            .unwrap();
    }
    let r = p.wait_with_output().unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let out: Vec<(String, String)> = serde_json::from_slice(&r.stdout).unwrap();
    assert!(out.len() > 40, "{}", out.len());
    let (mut texts, mut names) = (0, 0);
    for (what, html) in &out {
        for raw in ["<xss", "a=\"1\"", "[object", "undefined"] {
            if let Some(i) = html.find(raw) {
                let from = html[..i]
                    .char_indices()
                    .rev()
                    .nth(120)
                    .map_or(0, |(j, _)| j);
                let to = html[i..]
                    .char_indices()
                    .nth(120)
                    .map_or(html.len(), |(j, _)| i + j);
                panic!("{what}: {raw} comes out as it is: …{}…", &html[from..to]);
            }
        }
        texts += html.matches("&lt;xss a=&quot;1&quot;&gt;&amp;").count();
        names += html.matches("&lt;xss/a=&quot;1&quot;&gt;&amp;").count();
    }
    // (and they do come out, as text: the pages were drawn from them)
    assert!(texts > 60 && names > 12, "{texts} {names}");
    let drawn = |what: &str| &out.iter().find(|(w, _)| w == what).unwrap().1;
    // (the second round's texts are drawn too: an interface's example, a deployment's host and steps, a guide, an
    // issue, a decision, and the package's lines on its matter's own page and card)
    let marks = |what: &str| {
        drawn(what)
            .matches("&lt;xss a=&quot;1&quot;&gt;&amp;")
            .count()
    };
    for (what, least) in [
        ("zh · api table /", 4),
        // (on the page of running it a row says its first line; opened by its address, the rest: a deployment how
        // it is checked, where its data and its log are and its steps, a guide its steps and its note)
        ("zh · run", 10),
        ("zh · run at mac", 20),
        ("zh · run at g1", 14),
        ("zh · run at g2", 12),
        ("zh · issue i0", 12),
        ("zh · over", 6),
        ("zh · brief", 3),
        ("zh · line", 1),
        // (the overview: a project's name, what it is, its version, where it runs; a folder's own name and each
        // file's; and with every project held or packages off, what is still said without reading anything)
        ("zh · overview", 12),
        ("en · overview", 12),
        ("zh · overview held", 6),
        ("zh · overview off", 6),
        ("zh · overview week", 12),
    ] {
        assert!(
            marks(what) >= least,
            "{what}: {} marks, {least} at least",
            marks(what)
        );
    }
    // (a row that is shut says less than the same row opened)
    assert!(
        marks("zh · run") < marks("zh · run at g2")
            && marks("zh · run at g1") < marks("zh · run at mac")
    );
    // (an answer git was too slow to give in full: said on the page, and the closing check says that nothing is known
    // rather than that all is in order)
    let late = drawn("zh · life late");
    assert!(late.contains("git 这次答得慢"));
    // (the main folder drawn from the head alone says nothing of changes; and no line ends in a separator left over,
    // as that one did, and a remote that is a folder, which has no host)
    assert!(
        !late.contains("· </span>") && !late.contains("干净"),
        "{late}"
    );
    let check = drawn("zh · retire late");
    assert!(
        check.contains("说不准")
            && !check.contains("没有未提交的改动")
            && !check.contains("都收好了"),
        "{check}"
    );
    assert!(drawn("zh · life gone").contains("读不到"));
    // (what git found in a part of a worktree is said, and that it is a part; one whose folder is gone is no worktree
    // that still stands, and is not said to have had nothing in it)
    let (life, check) = (drawn("zh · life part"), drawn("zh · retire part"));
    for said in ["2 处改动没提交", "没全读到", "另有 1 个工作树的目录不在了"]
    {
        assert!(life.contains(said), "{said}: {life}");
    }
    assert!(life.contains("half") && !life.contains("lost"), "{life}");
    for said in [
        "有 2 处改动没提交；有没有没提交的改动，没全读到",
        "1 个工作树的目录不在了",
        "还有 1 个工作树没收掉",
    ] {
        assert!(check.contains(said), "{said}: {check}");
    }
    assert!(!check.contains("没有未提交的改动") && !check.contains("lost"));
    // (the overview names git's branch and tag as text too, and says of a folder that is not there that it is not)
    let page = drawn("zh · overview");
    for said in [
        "&lt;xss/a=&quot;1&quot;&gt;&amp;main",
        "&lt;xss/a=&quot;1&quot;&gt;&amp;tag",
        "&lt;xss a=&quot;1&quot;&gt;&amp;.md",
        "这台机器上没有这个文件夹",
    ] {
        assert!(page.contains(said), "{said}");
    }
    // (why a step of the deck's own failed is what a model said: drawn as text in both languages, where the page says
    // the last step. Found in review: this one paragraph gave it to the page as it was)
    for lang in ["zh", "en"] {
        let keep = drawn(&format!("{lang} · keep"));
        assert!(
            keep.contains("&lt;xss a=&quot;1&quot;&gt;&amp;why"),
            "{keep}"
        );
    }
    // (where a matter stands, in the desk's own three words: a session of it asks the person, one is at work, one has
    // done a turn. Found in review: the page knew other words, and drew none of them)
    let work = drawn("zh · overview at work");
    for said in ["在等你", "在干活", "做完一轮"] {
        assert!(work.contains(said) && !page.contains(said), "{said}");
    }
    // (git not waited for is said so: not a row with nothing in it)
    assert!(drawn("zh · overview late").contains("这次没读到") && !page.contains("这次没读到"));
    // ---- what the second review found ----
    // (the list gone through before a project is retired says, of one that is held or with packages off, that git
    // was not asked: it does not come out as "all closed")
    for (i, how) in [(0, "恢复跟踪"), (1, "到总览页打开项目档案")] {
        let list = drawn(&format!("zh · retire quiet {i}"));
        assert!(
            list.contains("这里没有查") && list.contains(how) && !list.contains("都收好了"),
            "{list}"
        );
        assert!(drawn(&format!("en · retire quiet {i}")).contains("was not checked here"));
    }
    assert!(
        drawn("zh · retire").contains("收尾检查") && !drawn("zh · retire").contains("这里没有查")
    );
    // (the weeks are named by the deck's own dates)
    let week = format!("{}/{} 起的一周", over["weeks"][7][0], over["weeks"][7][1]);
    assert!(page.contains(&week), "{week}");
    // (a tag git did not name is not "all in place"; files not all looked at are said to be so, also when none of
    // those looked at is there; a row of the folded list can be sorted, and handed back)
    assert!(drawn("zh · overview no tag").contains("标签没读到") && !page.contains("标签没读到"));
    let cut = drawn("zh · overview cut");
    for said in [
        "这次看过的那一部分都不在文件夹里",
        "看过的那部分不在文件夹里",
    ] {
        assert!(cut.contains(said) && !page.contains(said), "{said}");
    }
    let old = drawn("zh · overview old");
    for said in ["点一下交回给 Sturnus 判断", "点一下归到"] {
        assert!(old.contains(said), "{said}");
    }
    // (a project held on one page is held on the other at once: nothing read of it before is shown, and what the
    // package's own page had read is let go)
    let acted = |what: &str| serde_json::from_str::<Value>(drawn(what)).unwrap();
    assert_eq!(
        acted("act · hold from the overview"),
        json!({"held": true, "git": null, "files": null, "there": null, "behind": null, "cached": [], "details": []})
    );
    assert_eq!(
        acted("act · hold from the package"),
        json!({"held": true, "git": null, "there": null, "at": 0})
    );
    // (the sentence for a package is put into the line, for its project; what stands there already: place_page.js)
    assert_eq!(
        acted("act · words put"),
        json!({"to": [true], "what": [true]})
    );
    // (and a reading that never ends is given up)
    assert_eq!(drawn("read · given up"), "given up");
    // ---- what the third review found ----
    // (files none of which was looked at are not said to be missing; pictures that are there neither)
    let unread = drawn("zh · overview cut unread");
    for said in ["这次没来得及看文件", "这次没来得及逐个看"] {
        assert!(unread.contains(said) && !cut.contains(said), "{said}");
    }
    assert!(!unread.contains("不在文件夹里"));
    assert!(!drawn("zh · overview cut pictures").contains("看过的那部分不在文件夹里"));
    // (a hold acknowledged on the package's own page shows nothing read before, there or on the desk's card; the
    // other project's line is as it was)
    assert_eq!(
        acted("act · hold on the package page"),
        json!({"held": true, "facts": null, "behind": null, "state": "held", "line": [null, "", true], "other": 1})
    );
    // (packages switched off in the overview: the package's page in sight is drawn again, with nothing of before)
    assert_eq!(
        acted("act · off seen from a package page"),
        json!({"cached": 0, "drawn": true, "list": [false, null, ""]})
    );
    // (an action that gets no answer is given up, said, and its control free again)
    assert_eq!(
        acted("act · no answer"),
        json!({"ok": false, "told": 1, "going": 0})
    );
    assert_eq!(drawn("focus · folded sort"), "true");
    // (held or off, no row offers a switch that would read it, and none says how far behind a package is)
    assert!(
        drawn("zh · overview held").contains("已暂停")
            && !drawn("zh · overview held").contains("跟上了")
    );
    assert!(
        drawn("zh · overview off").contains("已关闭")
            && !drawn("zh · overview off").contains("data-ov-hold")
    );
    assert!(
        view["facts"]["remotes"]
            .to_string()
            .contains("\"host\":\"<xss\"")
    );
    // (the closing check names the branch whose commits are on no remote, as text)
    let check = drawn("zh · retire");
    assert!(
        check.contains("次提交只在这台机器上")
            && check.contains("分支 &lt;xss/a=&quot;1&quot;&gt;&amp;main"),
        "{check}"
    );
    let life = drawn("zh · life");
    for said in [
        "&lt;xss/a=&quot;1&quot;&gt;&amp;main",
        "&lt;xss/a=&quot;1&quot;&gt;&amp;up",
        "&lt;xss a=&quot;1&quot;&gt;&amp;wt",
    ] {
        assert!(life.contains(said), "{said}");
    }
}

/// The overview (`GET /api/overview`): a row for each matter on the desk, sorted software or other by what its folder
/// holds unless the person said or it has a package; where a program's code stands, the files of a folder that is no
/// program's, the words of each day. A project the person holds is not read, and with packages switched off none is.
#[test]
fn the_overview_sorts_every_matter_and_reads_nothing_of_a_project_that_is_held() {
    use sturnus_deck::package::Pack;
    use sturnus_matters::{Matters, Roots};

    let _one = serial();
    let w = world();
    sturnus_matters::set_temp(&[]);
    let home = w.d.join("home");
    // (a program: a manifest, source, a tag with a commit after it, a file that is new and not committed)
    let soft = home.join("soft");
    std::fs::create_dir_all(soft.join("src")).unwrap();
    git(&soft, &["init", "-q", "-b", "main"], NOW);
    commit(
        &soft,
        "Cargo.toml",
        "[package]\nname = \"soft\"\nversion = \"0.3.0\"\n",
        "First",
        NOW - 3.0 * DAY,
    );
    commit(
        &soft,
        "src/main.rs",
        "fn main() {}\n",
        "Main",
        NOW - 2.0 * DAY,
    );
    git(&soft, &["tag", "v0.3.0"], NOW);
    commit(&soft, "README.md", "# soft\n", "Readme", NOW - DAY);
    std::fs::write(soft.join("src/new.rs"), "pub fn n() {}\n").unwrap();
    let head = git(&soft, &["rev-parse", "--short=7", "HEAD"], NOW);
    // (a folder of notes and papers, in which no program is built)
    let notes = home.join("notes");
    std::fs::create_dir_all(notes.join("data")).unwrap();
    git(&notes, &["init", "-q", "-b", "main"], NOW);
    commit(&notes, "a.md", "# a\n", "A", NOW - 2.0 * DAY);
    commit(&notes, "b.pdf", "%PDF-1.4\n", "B", NOW - DAY);
    commit(&notes, "data/c.xlsx", "x", "C", NOW - DAY);
    commit(&notes, "run.sh", "true\n", "D", NOW - DAY);
    // (a file is as old as it was last written, whenever it was committed)
    for (file, at) in [
        ("a.md", NOW - 2.0 * DAY),
        ("b.pdf", NOW - DAY),
        ("data/c.xlsx", NOW - 3.0 * DAY),
    ] {
        std::fs::File::options()
            .write(true)
            .open(notes.join(file))
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs_f64(at))
            .unwrap();
    }

    let book = Arc::new(Book::new(Some(&w.d.join("sessions.db"))).unwrap());
    let roots = Arc::new(Roots::new(Some(&s(&home)), &[]));
    let rec = Arc::new(Matters::new(book.clone(), Some(roots.clone()), None, None).unwrap());
    let (ks, kn) = (roots.of(&s(&soft)).unwrap(), roots.of(&s(&notes)).unwrap());
    let (a, n) = (Matters::mid("repo", &ks), Matters::mid("repo", &kn));
    book.tx(|c| {
        for (id, kind, k, title, pos, into) in [
            (a.as_str(), "repo", ks.clone(), "", 0, None),
            (n.as_str(), "repo", kn.clone(), "", 1, None),
            ("m-gone", "repo", s(&home.join("gone")), "", 2, None),
            ("m-talk", "talk", "s-1".to_string(), "一件事", 3, None),
            ("m-merged", "repo", s(&home.join("merged")), "", 4, Some(a.as_str())),
        ] {
            c.execute(
                "INSERT INTO matters (id, kind, key, title, pos, made, into_) VALUES (?, ?, ?, ?, ?, 1, ?)",
                rusqlite::params![id, kind, k, title, pos, into],
            )?;
        }
        // (the person's words: three of today for the program, of which one to the matter merged into it, one of
        // yesterday; one for the notes three days ago; one for the folder that is gone; one for the talk long ago.
        // A matter nothing was ever said to is not on the desk, and has no row)
        for (i, (m, at)) in [
            (a.as_str(), NOW - 10.0),
            (a.as_str(), NOW - 20.0),
            ("m-merged", NOW - 30.0),
            (a.as_str(), NOW - DAY),
            (n.as_str(), NOW - 3.0 * DAY),
            ("m-gone", NOW - 5.0 * DAY),
            ("m-talk", NOW - 40.0 * DAY),
        ]
        .iter()
        .enumerate()
        {
            c.execute(
                "INSERT INTO went (kept, seg, n, matter, how, why, at) VALUES (?, 0, 0, ?, 'said', '', ?)",
                rusqlite::params![format!("k{i}"), m, at],
            )?;
        }
        Ok(())
    })
    .unwrap();
    let pack = Pack::new(
        Store::open(book.clone()).unwrap(),
        Arc::new(Desk(rec.clone())),
        Arc::new(|| NOW),
        Arc::new(NoModel),
        Arc::new(sturnus_deck::config::Config::load_at(
            &w.d.join("config.json"),
        )),
    );
    let mut doc = full();
    doc["about"]["rev"] = json!(head);
    taken(pack.store.put(&a, &doc, "agent", NOW - 50.0).unwrap());

    let row = |v: &Value, id: &str| {
        v["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == id)
            .cloned()
            .unwrap_or(Value::Null)
    };
    let act = |v: Value| pack.act(v.as_object().unwrap()).unwrap().0;
    // ---- the quick answer, before any folder was read: every matter has its row, with what the record says of it; what
    // is still to be asked of a folder or of git is said to come, and nothing is looked into for it ----
    let quick = pack.overview_quick().unwrap();
    assert_eq!(
        (&quick["ok"], &quick["soon"], &quick["late"]),
        (&json!(true), &json!(true), &json!(false))
    );
    let r = row(&quick, &a);
    assert_eq!(
        (&r["git"], &r["soon"], &r["late"], &r["w7"], &r["sort"]),
        (
            &Value::Null,
            &json!(true),
            &json!(false),
            &json!(4),
            &json!("software")
        ),
        "{r}"
    );
    // (its package is there, but for how far it is behind the code)
    assert_eq!(
        (&r["pack"]["issues"], &r["pack"]["behind"]),
        (&json!([1, 2]), &Value::Null),
        "{r}"
    );
    let r = row(&quick, "m-talk");
    assert_eq!((&r["sort"], &r["soon"]), (&json!("other"), &json!(false)));
    assert!(
        pack.store.sorts().unwrap().is_empty(),
        "a folder was looked through"
    );
    let over = pack.overview().unwrap();
    assert!(over.get("soon").is_none() && row(&over, &a).get("soon").is_none());
    assert_eq!(
        (&over["ok"], &over["on"], &over["mode"], &over["late"]),
        (&json!(true), &json!(true), &json!("follow"), &json!(false)),
        "{}",
        py_cut(&over.to_string())
    );
    assert_eq!(
        over["spend"],
        json!({"steps": 0, "asked": 0.0, "answered": 0.0, "per_day": 6, "all_per_day": 12})
    );
    // (a matter merged into another has no row of its own)
    assert_eq!(row(&over, "m-merged"), Value::Null);

    // ---- the program: sorted by its package, its code read, its words counted by day ----
    let r = row(&over, &a);
    assert_eq!(
        (
            &r["sort"],
            &r["sort_by"],
            &r["folder"],
            &r["there"],
            &r["has"],
            &r["held"],
            &r["under"]
        ),
        (
            &json!("software"),
            &json!("package"),
            &json!(true),
            &json!(true),
            &json!(true),
            &json!(false),
            &json!(true)
        ),
        "{r}"
    );
    assert_eq!(
        r["git"],
        // (`ahead`: against a branch it follows, and this one follows none)
        json!({"there": true, "branch": "main", "dirty": 1, "upstream": false, "ahead": null, "gone": false,
               "last": NOW - DAY, "tag": "v0.3.0", "since_tag": 1, "version": "0.3.0"})
    );
    assert_eq!(r["files"], Value::Null);
    // (git said all the row shows; the person's last word to it, which the page counts the days from)
    assert_eq!(
        (&r["late"], &r["said_at"]),
        (&json!(false), &json!(NOW - 10.0)),
        "{r}"
    );
    let days = r["days"].as_array().unwrap();
    assert_eq!(days.len(), 56);
    assert_eq!(
        (&days[55], &days[54], &days[53]),
        (&json!(3), &json!(1), &json!(0))
    );
    assert_eq!((&r["w7"], &r["w30"]), (&json!(4), &json!(4)));
    // (the day each of the eight weeks began, by the deck's own calendar: the page draws no date of its own)
    let starts = sturnus_matters::day_starts(NOW, 56);
    let first = |i: usize| {
        let d = sturnus_base::py::localtime(starts[i * 7]);
        json!([d.mon, d.mday])
    };
    assert_eq!(over["weeks"], json!((0..8).map(first).collect::<Vec<_>>()));
    // (a word that comes in while an answer is read is of the next answer: it is not counted into this one's days)
    book.tx(|c| {
        c.execute(
            "INSERT INTO went (kept, seg, n, matter, how, why, at) VALUES ('k-after', 0, 0, ?, 'said', '', ?)",
            rusqlite::params![a, NOW + 30.0],
        )?;
        Ok(())
    })
    .unwrap();
    assert_eq!(rec.days(NOW, 56).unwrap()[&a][55], 3);
    assert_eq!(rec.days(NOW + 60.0, 56).unwrap()[&a][55], 4);
    book.tx(|c| {
        c.execute("DELETE FROM went WHERE kept = 'k-after'", [])?;
        Ok(())
    })
    .unwrap();
    let p = &r["pack"];
    assert_eq!(
        (
            &p["rev"],
            &p["behind"],
            &p["issues"],
            &p["issue_kinds"],
            &p["auto"]["state"]
        ),
        (
            &json!(head),
            &json!(0),
            &json!([1, 2]),
            &json!([["limit", 1]]),
            &json!("level")
        ),
        "{p}"
    );
    assert_eq!(p["deploys"][0]["host"], json!("这台 Mac"));
    assert_eq!(
        p["counts"],
        json!({"parts": 6, "interfaces": 2, "features": [1, 1], "needs": [0, 0]}),
        "{p}"
    );

    // ---- the quick answer after a whole one says the same of the code and of the files, but for the lag ----
    let quick = pack.overview_quick().unwrap();
    for id in [&a, &n] {
        let (q, r) = (row(&quick, id), row(&over, id));
        for k in ["git", "files", "sort", "sort_by", "days"] {
            assert_eq!(q[k], r[k], "{k} of {id}");
        }
    }
    assert_eq!(row(&quick, &a)["pack"]["behind"], Value::Null);
    assert_eq!(
        (&row(&quick, &a)["soon"], &row(&quick, &n)["soon"]),
        (&json!(true), &json!(false))
    );

    // ---- the notes: no program is built in the folder, so its files of material are counted ----
    let r = row(&over, &n);
    assert_eq!(
        (
            &r["sort"],
            &r["sort_by"],
            &r["there"],
            &r["has"],
            &r["git"],
            &r["pack"]
        ),
        (
            &json!("other"),
            &json!("folder"),
            &json!(true),
            &json!(false),
            &Value::Null,
            &Value::Null
        ),
        "{r}"
    );
    assert_eq!(
        (&r["files"]["n"], &r["files"]["kinds"], &r["files"]["cut"]),
        (
            &json!(3),
            &json!([["pdf", 1], ["sheet", 1], ["text", 1]]),
            &json!(false)
        ),
        "{r}"
    );
    assert_eq!(r["files"]["recent"].as_array().unwrap().len(), 3);
    assert_eq!(r["days"][52], json!(1));
    // (what the deck saw in the folder is kept beside how it sorted it)
    let kept = pack.store.sorts().unwrap();
    assert_eq!(
        (kept[&n].0.as_str(), kept[&n].1.as_str(), &kept[&n].3),
        (
            "other",
            "folder",
            &json!({"files": 4, "code": 1, "docs": 3, "manifest": ""})
        )
    );

    // ---- a folder that is not on this machine, and a matter with none ----
    let r = row(&over, "m-gone");
    assert_eq!(
        (
            &r["sort"],
            &r["sort_by"],
            &r["folder"],
            &r["there"],
            &r["git"],
            &r["files"]
        ),
        (
            &json!("software"),
            &json!("unread"),
            &json!(true),
            &json!(false),
            &Value::Null,
            &Value::Null
        ),
        "{r}"
    );
    let r = row(&over, "m-talk");
    assert_eq!(
        (
            &r["sort"],
            &r["sort_by"],
            &r["folder"],
            &r["there"],
            &r["under"],
            &r["w30"]
        ),
        (
            &json!("other"),
            &json!("none"),
            &json!(false),
            &json!(false),
            &json!(false),
            &json!(0)
        ),
        "{r}"
    );

    // ---- every file of material in a folder, the newest first ----
    let all = pack.overview_files(&n).unwrap().unwrap();
    let list = all["files"]["list"].as_array().unwrap();
    assert_eq!(
        list.iter()
            .map(|f| f["path"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["b.pdf", "a.md", "data/c.xlsx"],
        "{all}"
    );
    assert_eq!(
        (
            &list[0]["kind"],
            &list[0]["size"],
            &list[0]["at"],
            &all["files"]["more"]
        ),
        (&json!("pdf"), &json!(9), &json!(NOW - DAY), &json!(0))
    );
    assert!(pack.overview_files("m-none").unwrap().is_none());
    assert_eq!(
        pack.overview_files("m-talk").unwrap().unwrap()["files"],
        Value::Null
    );

    // ---- the person's word on what a matter is stands over the folder's, until taken back ----
    assert!(act(json!({"do": "sort", "id": n, "sort": "software"})));
    let r = row(&pack.overview().unwrap(), &n);
    assert_eq!(
        (&r["sort"], &r["sort_by"], &r["files"], &r["git"]["branch"]),
        (
            &json!("software"),
            &json!("you"),
            &Value::Null,
            &json!("main")
        ),
        "{r}"
    );
    assert!(!act(json!({"do": "sort", "id": n, "sort": "program"})));
    assert!(!act(json!({"do": "sort", "id": "m-none", "sort": "other"})));
    // (a matter with no folder is not sorted: there is nothing a sort would show of it)
    assert!(!act(
        json!({"do": "sort", "id": "m-talk", "sort": "software"})
    ));
    assert!(!pack.store.sorts().unwrap().contains_key("m-talk"));
    assert!(act(json!({"do": "sort", "id": n, "sort": ""})));
    let r = row(&pack.overview().unwrap(), &n);
    assert_eq!(
        (&r["sort"], &r["sort_by"]),
        (&json!("other"), &json!("folder")),
        "{r}"
    );
    // (a project with a package may be sorted as other on the person's word, and comes back)
    assert!(act(json!({"do": "sort", "id": a, "sort": "other"})));
    let r = row(&pack.overview().unwrap(), &a);
    assert_eq!(
        (&r["sort"], &r["sort_by"], &r["git"]),
        (&json!("other"), &json!("you"), &Value::Null)
    );
    assert_eq!(r["files"]["kinds"], json!([["text", 1]]));
    assert!(act(json!({"do": "sort", "id": a, "sort": ""})));

    // ---- held: nothing of the project is read, here or on its own page; said in the package's events ----
    assert!(!act(json!({"do": "hold", "id": a})));
    assert!(act(
        json!({"do": "hold", "id": a, "on": true, "by": "user"})
    ));
    let over = pack.overview().unwrap();
    let r = row(&over, &a);
    assert_eq!(
        (
            &r["held"],
            &r["git"],
            &r["files"],
            &r["pack"]["behind"],
            &r["pack"]["auto"]["state"],
            &r["sort"]
        ),
        (
            &json!(true),
            &Value::Null,
            &Value::Null,
            &Value::Null,
            &json!("quiet"),
            &json!("software")
        ),
        "{r}"
    );
    // (not even whether its folder is there is asked)
    assert_eq!((&r["there"], &r["late"]), (&Value::Null, &json!(false)));
    // (what its package says is still there)
    assert_eq!(r["pack"]["issues"], json!([1, 2]));
    let view = pack.pack_view(&a, true).unwrap().unwrap();
    assert_eq!(
        (
            &view["held"],
            &view["on"],
            &view["facts"],
            &view["behind"],
            &view["auto"]["state"]
        ),
        (
            &json!(true),
            &json!(true),
            &Value::Null,
            &Value::Null,
            &json!("held")
        ),
        "{}",
        py_cut(&view.to_string())
    );
    let list = pack.packs_view().unwrap();
    let lr = list["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == json!(a))
        .unwrap();
    assert_eq!(
        (&lr["held"], &lr["version"], &list["on"]),
        (&json!(true), &json!(""), &json!(true)),
        "{lr}"
    );
    let ev = events(&pack.store, &a);
    assert_eq!(
        (&ev[0]["kind"], &ev[0]["body"]),
        (&json!("hold"), &json!({"on": true})),
        "{ev:?}"
    );
    assert_eq!(
        pack.overview_files(&a).unwrap().unwrap()["files"],
        Value::Null
    );
    // (the others are read as before)
    assert_eq!(row(&over, &n)["files"]["n"], json!(3));
    assert!(act(json!({"do": "hold", "id": a, "on": false})));
    assert_eq!(row(&pack.overview().unwrap(), &a)["git"]["dirty"], json!(1));
    // (a matter with no package is held too, with no event: there is no package to say it of)
    assert!(act(json!({"do": "hold", "id": n, "on": true})));
    let r = row(&pack.overview().unwrap(), &n);
    assert_eq!(
        (&r["held"], &r["files"], &r["sort"]),
        (&json!(true), &Value::Null, &json!("other"))
    );
    assert!(events(&pack.store, &n).is_empty());
    assert!(act(json!({"do": "hold", "id": n, "on": false})));

    // ---- packages switched off altogether: no project is read ----
    assert!(!act(json!({"do": "switch"})));
    assert!(act(json!({"do": "switch", "on": false})));
    let over = pack.overview().unwrap();
    assert_eq!(over["on"], json!(false));
    for id in [a.as_str(), n.as_str()] {
        let r = row(&over, id);
        assert_eq!(
            (&r["git"], &r["files"], &r["held"], &r["there"]),
            (&Value::Null, &Value::Null, &json!(false), &Value::Null),
            "{r}"
        );
    }
    let view = pack.pack_view(&a, true).unwrap().unwrap();
    assert_eq!(
        (
            &view["on"],
            &view["held"],
            &view["facts"],
            &view["auto"]["state"]
        ),
        (&json!(false), &json!(false), &Value::Null, &json!("shut"))
    );
    assert_eq!(pack.packs_view().unwrap()["on"], json!(false));
    assert_eq!(
        pack.overview_files(&n).unwrap().unwrap()["files"],
        Value::Null
    );
    assert!(act(json!({"do": "switch", "on": true})));
    assert_eq!(
        row(&pack.overview().unwrap(), &a)["git"]["since_tag"],
        json!(1)
    );
}

/// What the overview says of a folder is asked of the folder itself, and of none before the person lets it. With
/// packages off, or a project held, before the page was ever opened, no folder is looked at and nothing is kept of how
/// one would be sorted. A file git still lists that is gone, or that a link stands for, is not counted, and no link is
/// followed to a file outside the folder. A branch whose upstream a remote no longer has follows one that is gone,
/// which is not "nothing to push". A matter merged into another has no row and no say: its hold and its sort rest, and
/// are its own again on the day it is taken apart. (Found in review.)
#[test]
fn the_overview_asks_the_folder_itself_and_none_before_the_person_lets_it() {
    use sturnus_deck::package::Pack;
    use sturnus_deck::package::overview::BRIEF_KEPT;
    use sturnus_matters::{Matters, Roots};

    let _one = serial();
    let w = world();
    sturnus_matters::set_temp(&[]);
    let home = w.d.join("home");
    // (a program whose branch follows one that no remote has)
    let up = home.join("up");
    std::fs::create_dir_all(up.join("src")).unwrap();
    git(&up, &["init", "-q", "-b", "main"], NOW);
    commit(
        &up,
        "Cargo.toml",
        "[package]\nname = \"up\"\nversion = \"1.0.0\"\n",
        "First",
        NOW - 3.0 * DAY,
    );
    commit(
        &up,
        "src/main.rs",
        "fn main() {}\n",
        "Main",
        NOW - 2.0 * DAY,
    );
    for (k, v) in [
        ("remote.origin.url", s(&w.d.join("nowhere.git"))),
        (
            "remote.origin.fetch",
            "+refs/heads/*:refs/remotes/origin/*".to_string(),
        ),
        ("branch.main.remote", "origin".to_string()),
        ("branch.main.merge", "refs/heads/main".to_string()),
    ] {
        git(&up, &["config", k, &v], NOW);
    }
    // (a folder of material: a file that is there; one git lists that is gone; one a link stands for; one in a folder
    // a link to somewhere else stands for now)
    let (mat, outside) = (home.join("mat"), w.d.join("outside"));
    std::fs::create_dir_all(mat.join("dir")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("x.pdf"), "%PDF-1.4 not the folder's own\n").unwrap();
    git(&mat, &["init", "-q", "-b", "main"], NOW);
    commit(&mat, "a.md", "# a\n", "A", NOW - 2.0 * DAY);
    commit(&mat, "gone.md", "# gone\n", "B", NOW - 2.0 * DAY);
    commit(&mat, "dir/x.pdf", "%PDF-1.4\n", "C", NOW - 2.0 * DAY);
    std::os::unix::fs::symlink(outside.join("x.pdf"), mat.join("l.pdf")).unwrap();
    git(&mat, &["add", "l.pdf"], NOW);
    git(&mat, &["commit", "-q", "-m", "D"], NOW - 2.0 * DAY);
    std::fs::remove_file(mat.join("gone.md")).unwrap();
    std::fs::remove_dir_all(mat.join("dir")).unwrap();
    std::os::unix::fs::symlink(&outside, mat.join("dir")).unwrap();
    std::fs::File::options()
        .write(true)
        .open(mat.join("a.md"))
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs_f64(NOW - 2.0 * DAY))
        .unwrap();

    let book = Arc::new(Book::new(Some(&w.d.join("sessions.db"))).unwrap());
    let roots = Arc::new(Roots::new(Some(&s(&home)), &[]));
    let rec = Arc::new(Matters::new(book.clone(), Some(roots.clone()), None, None).unwrap());
    let (ku, km) = (roots.of(&s(&up)).unwrap(), roots.of(&s(&mat)).unwrap());
    let (u, m) = (Matters::mid("repo", &ku), Matters::mid("repo", &km));
    book.tx(|c| {
        for (id, kind, k, title, pos) in [
            (u.as_str(), "repo", ku.clone(), "", 0),
            (m.as_str(), "repo", km.clone(), "", 1),
            ("m-old", "repo", s(&home.join("old")), "", 2),
            ("m-talk", "talk", "s-1".to_string(), "一件事", 3),
        ] {
            c.execute(
                "INSERT INTO matters (id, kind, key, title, pos, made) VALUES (?, ?, ?, ?, ?, 1)",
                rusqlite::params![id, kind, k, title, pos],
            )?;
        }
        for (i, (mid, at)) in [
            (u.as_str(), NOW - 10.0),
            (m.as_str(), NOW - 20.0),
            ("m-old", NOW - 30.0),
            ("m-talk", NOW - 40.0),
        ]
        .iter()
        .enumerate()
        {
            c.execute(
                "INSERT INTO went (kept, seg, n, matter, how, why, at) VALUES (?, 0, 0, ?, 'said', '', ?)",
                rusqlite::params![format!("k{i}"), mid, at],
            )?;
        }
        Ok(())
    })
    .unwrap();
    let clock = Arc::new(Mutex::new(NOW));
    let c = clock.clone();
    let pack = Pack::new(
        Store::open(book.clone()).unwrap(),
        Arc::new(Desk(rec.clone())),
        Arc::new(move || *c.lock().unwrap()),
        Arc::new(NoModel),
        Arc::new(sturnus_deck::config::Config::load_at(
            &w.d.join("config.json"),
        )),
    );
    let row = |v: &Value, id: &str| {
        v["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == id)
            .cloned()
            .unwrap_or(Value::Null)
    };
    let act = |v: Value| pack.act(v.as_object().unwrap()).unwrap().0;

    // ---- packages off before the page was ever opened: no folder is looked at, nothing is kept of any ----
    assert!(act(json!({"do": "switch", "on": false})));
    let over = pack.overview().unwrap();
    for id in [u.as_str(), m.as_str(), "m-old"] {
        let r = row(&over, id);
        assert_eq!(
            (
                &r["folder"],
                &r["there"],
                &r["sort"],
                &r["sort_by"],
                &r["git"],
                &r["files"],
                &r["late"]
            ),
            (
                &json!(true),
                &Value::Null,
                &json!("software"),
                &json!("unread"),
                &Value::Null,
                &Value::Null,
                &json!(false)
            ),
            "{r}"
        );
    }
    // (a matter with no folder has none to look for, whatever the switch says)
    assert_eq!(row(&over, "m-talk")["there"], json!(false));
    assert_eq!(over["late"], json!(false));
    assert!(pack.store.sorts().unwrap().is_empty());

    // ---- on again, one project held from before: the other is read, the one held is not ----
    assert!(act(json!({"do": "hold", "id": m, "on": true})));
    assert!(act(json!({"do": "switch", "on": true})));
    let over = pack.overview().unwrap();
    let r = row(&over, &m);
    assert_eq!(
        (&r["there"], &r["sort_by"], &r["files"], &r["held"]),
        (&Value::Null, &json!("unread"), &Value::Null, &json!(true)),
        "{r}"
    );
    assert_eq!(pack.store.sorts().unwrap().keys().collect::<Vec<_>>(), [&u]);
    // (the program's branch follows one the remote does not have: not a branch with nothing to push)
    let r = row(&over, &u);
    assert_eq!(
        (&r["there"], &r["sort"], &r["sort_by"]),
        (&json!(true), &json!("software"), &json!("folder")),
        "{r}"
    );
    assert_eq!(
        (&r["git"]["upstream"], &r["git"]["ahead"], &r["git"]["gone"]),
        (&json!(true), &Value::Null, &json!(true)),
        "{r}"
    );
    // (a folder that is not on this machine is said so, once it may be looked for)
    assert_eq!(row(&over, "m-old")["there"], json!(false));

    // ---- the material is counted from the files themselves ----
    assert!(act(json!({"do": "hold", "id": m, "on": false})));
    let r = row(&pack.overview().unwrap(), &m);
    assert_eq!(
        (&r["there"], &r["sort"], &r["sort_by"]),
        (&json!(true), &json!("other"), &json!("folder")),
        "{r}"
    );
    // (git lists two texts and two papers: one text is gone, one paper is a link, one lies beyond a link)
    assert_eq!(
        r["files"],
        json!({"n": 1, "kinds": [["text", 1]],
               "recent": [{"path": "a.md", "at": NOW - 2.0 * DAY, "kind": "text"}], "cut": false,
               // (all four were asked their time, and one is there)
               "seen": 4, "found": 1}),
        "{r}"
    );
    let all = pack.overview_files(&m).unwrap().unwrap();
    assert_eq!(
        all["files"]["list"],
        json!([{"path": "a.md", "at": NOW - 2.0 * DAY, "kind": "text", "size": 4}]),
        "{all}"
    );
    assert_eq!(
        (
            &all["files"]["n"],
            &all["files"]["more"],
            &all["files"]["cut"]
        ),
        (&json!(1), &json!(0), &json!(false))
    );

    // ---- what git said of a program is asked again after a while: the remote's branch is there, one commit behind ----
    git(
        &up,
        &["update-ref", "refs/remotes/origin/main", "HEAD~1"],
        NOW,
    );
    assert_eq!(
        row(&pack.overview().unwrap(), &u)["git"]["gone"],
        json!(true)
    );
    *clock.lock().unwrap() = NOW + BRIEF_KEPT + 1.0;
    // (the quick answer asks git nothing: it gives what git said before, for a while longer, and nothing after that)
    let quick = |at: f64| {
        *clock.lock().unwrap() = at;
        let r = row(&pack.overview_quick().unwrap(), &u);
        (r["git"]["gone"].clone(), r["soon"].clone())
    };
    let later = NOW + BRIEF_KEPT + 1.0;
    assert_eq!(quick(later), (json!(true), json!(true)));
    assert_eq!(
        quick(NOW + 10.0 * BRIEF_KEPT + 1.0),
        (Value::Null, json!(true))
    );
    // (and nothing of a project that is held, nor while packages are off)
    assert!(act(json!({"do": "hold", "id": u, "on": true})));
    assert_eq!(quick(later), (Value::Null, json!(false)));
    assert!(act(json!({"do": "hold", "id": u, "on": false})));
    assert!(act(json!({"do": "switch", "on": false})));
    assert_eq!(quick(later), (Value::Null, json!(false)));
    assert!(act(json!({"do": "switch", "on": true})));
    let r = row(&pack.overview().unwrap(), &u);
    assert_eq!(
        (&r["git"]["upstream"], &r["git"]["ahead"], &r["git"]["gone"]),
        (&json!(true), &json!(1), &json!(false)),
        "{r}"
    );

    // ---- a matter merged into another: no row and no say; its hold and its sort rest until it is taken apart ----
    assert!(act(json!({"do": "hold", "id": "m-old", "on": true})));
    assert!(act(json!({"do": "sort", "id": "m-old", "sort": "other"})));
    let merge = |into: Option<&str>| {
        book.tx(|c| {
            c.execute(
                "UPDATE matters SET into_ = ? WHERE id = 'm-old'",
                rusqlite::params![into],
            )?;
            Ok(())
        })
        .unwrap()
    };
    merge(Some(u.as_str()));
    let over = pack.overview().unwrap();
    assert_eq!(row(&over, "m-old"), Value::Null);
    // (the matter it was merged into is read by its own settings, and has none of the other's)
    let r = row(&over, &u);
    assert_eq!(
        (&r["held"], &r["sort"], &r["sort_by"], &r["git"]["branch"]),
        (
            &json!(false),
            &json!("software"),
            &json!("folder"),
            &json!("main")
        ),
        "{r}"
    );
    assert!(pack.store.held("m-old").unwrap());
    assert_eq!(pack.store.sorts().unwrap()["m-old"].1, "you");
    merge(None);
    let r = row(&pack.overview().unwrap(), "m-old");
    assert_eq!(
        (&r["held"], &r["sort"], &r["sort_by"], &r["there"]),
        (&json!(true), &json!("other"), &json!("you"), &Value::Null),
        "{r}"
    );
}

/// More repositories than are read side by side for one answer: each row says what is so of its own folder, a folder of
/// material among them, one that is held is not read, and one that cannot be read keeps nobody else's row from it.
#[test]
fn many_repositories_read_side_by_side_each_say_what_is_their_own() {
    use sturnus_deck::package::Pack;
    use sturnus_matters::{Matters, Roots};

    let _one = serial();
    let w = world();
    sturnus_matters::set_temp(&[]);
    let home = w.d.join("home");
    let book = Arc::new(Book::new(Some(&w.d.join("sessions.db"))).unwrap());
    let roots = Arc::new(Roots::new(Some(&s(&home)), &[]));
    let rec = Arc::new(Matters::new(book.clone(), Some(roots.clone()), None, None).unwrap());
    let mut ids = vec![];
    for i in 0..15 {
        let d = home.join(format!("p{i}"));
        std::fs::create_dir_all(&d).unwrap();
        git(&d, &["init", "-q", "-b", &format!("b{i}")], NOW);
        if i % 5 == 4 {
            commit(&d, "a.pdf", "%PDF-1.4\n", "A", NOW - DAY);
        } else {
            commit(&d, "Cargo.toml", "[package]\n", "A", NOW - DAY);
            commit(&d, "main.rs", "fn main() {}\n", "B", NOW - DAY);
            for n in 0..i {
                std::fs::write(d.join(format!("new{n}.rs")), "").unwrap();
            }
        }
        ids.push((roots.of(&s(&d)).unwrap(), i));
    }
    // (no repository any more, though it was one when the record noted it)
    std::fs::remove_dir_all(home.join("p7/.git")).unwrap();
    std::fs::write(home.join("p7/.git"), "gitdir: nowhere\n").unwrap();
    book.tx(|c| {
        for (k, i) in &ids {
            let id = Matters::mid("repo", k);
            c.execute(
                "INSERT INTO matters (id, kind, key, title, pos, made) VALUES (?, 'repo', ?, '', ?, 1)",
                rusqlite::params![id, k, i],
            )?;
            c.execute(
                "INSERT INTO went (kept, seg, n, matter, how, why, at) VALUES (?, 0, 0, ?, 'said', '', ?)",
                rusqlite::params![format!("k{i}"), id, NOW - 10.0 - f64::from(*i)],
            )?;
        }
        Ok(())
    })
    .unwrap();
    let pack = Pack::new(
        Store::open(book.clone()).unwrap(),
        Arc::new(Desk(rec.clone())),
        Arc::new(|| NOW),
        Arc::new(NoModel),
        Arc::new(sturnus_deck::config::Config::load_at(
            &w.d.join("config.json"),
        )),
    );
    let of = |i: usize| Matters::mid("repo", &ids[i].0);
    let hold = json!({"do": "hold", "id": of(3), "on": true});
    assert!(pack.act(hold.as_object().unwrap()).unwrap().0);
    let over = pack.overview().unwrap();
    assert_eq!(over["rows"].as_array().unwrap().len(), 15);
    for r in over["rows"].as_array().unwrap() {
        let i = (0..15).find(|i| r["id"] == json!(of(*i))).unwrap();
        let is = (&r["sort"], &r["git"]["branch"], &r["git"]["dirty"]);
        match i {
            3 => assert_eq!(
                (&r["held"], &r["git"], &r["sort_by"]),
                (&json!(true), &Value::Null, &json!("unread"))
            ),
            4 | 9 | 14 => {
                assert_eq!((&r["sort"], &r["files"]["n"]), (&json!("other"), &json!(1)))
            }
            7 => assert_ne!(r["git"]["there"], json!(true), "{r}"),
            _ => assert_eq!(
                is,
                (&json!("software"), &json!(format!("b{i}")), &json!(i)),
                "{r}"
            ),
        }
    }
    assert!(!pack.store.sorts().unwrap().contains_key(&of(3)));
}

/// What the overview asks of git, command by command. The quick answer asks nothing of any project, the desk's own cards
/// ask nothing on its behalf, and a whole one asks where a head stands once. A project held, or packages switched off,
/// while its git is being asked: no further command is begun, the answer on its way shows nothing of it, and nothing of
/// that reading is kept. One made one with another meanwhile has no row in it.
#[test]
fn the_overview_asks_git_no_more_once_the_person_says_so() {
    use sturnus_deck::package::Pack;
    use sturnus_matters::{Matters, Roots};

    let _one = serial();
    let w = world();
    sturnus_matters::set_temp(&[]);
    let home = w.d.join("home");
    let mut heads = vec![];
    for i in 0..3 {
        let d = home.join(format!("p{i}"));
        std::fs::create_dir_all(&d).unwrap();
        git(&d, &["init", "-q", "-b", "main"], NOW);
        commit(&d, "Cargo.toml", "[package]\n", "A", NOW - 2.0 * DAY);
        git(&d, &["tag", "v1"], NOW);
        heads.push(git(&d, &["rev-parse", "--short=7", "HEAD"], NOW));
        commit(&d, "main.rs", "fn main() {}\n", "B", NOW - DAY);
    }
    let book = Arc::new(Book::new(Some(&w.d.join("sessions.db"))).unwrap());
    let roots = Arc::new(Roots::new(Some(&s(&home)), &[]));
    let rec = Arc::new(Matters::new(book.clone(), Some(roots.clone()), None, None).unwrap());
    let ids: Vec<String> = (0..3)
        .map(|i| Matters::mid("repo", &roots.of(&s(&home.join(format!("p{i}")))).unwrap()))
        .collect();
    book.tx(|c| {
        for (i, id) in ids.iter().enumerate() {
            let k = roots.of(&s(&home.join(format!("p{i}")))).unwrap();
            c.execute(
                "INSERT INTO matters (id, kind, key, title, pos, made) VALUES (?, 'repo', ?, '', ?, 1)",
                rusqlite::params![id, k, i as i64],
            )?;
            c.execute(
                "INSERT INTO went (kept, seg, n, matter, how, why, at) VALUES (?, 0, 0, ?, 'said', '', ?)",
                rusqlite::params![format!("k{i}"), id, NOW - 10.0 - i as f64],
            )?;
        }
        Ok(())
    })
    .unwrap();
    let clock = Arc::new(Mutex::new(NOW));
    let c = clock.clone();
    let pack = Pack::new(
        Store::open(book.clone()).unwrap(),
        Arc::new(Desk(rec.clone())),
        Arc::new(move || *c.lock().unwrap()),
        Arc::new(NoModel),
        Arc::new(sturnus_deck::config::Config::load_at(
            &w.d.join("config.json"),
        )),
    );
    let mut doc = full();
    doc["about"]["rev"] = json!(heads[0]);
    taken(pack.store.put(&ids[0], &doc, "agent", NOW - 50.0).unwrap());
    let act = |v: Value| assert!(pack.act(v.as_object().unwrap()).unwrap().0, "{v}");
    let row = |v: &Value, i: usize| {
        let rows = v["rows"].as_array().unwrap();
        rows.iter().find(|r| r["id"] == json!(ids[i])).cloned()
    };

    // (from here on every command git is given is noted; and one that is like what the file `wait` says waits for it to go)
    let (bin, log) = (w.d.join("bin"), w.d.join("log"));
    std::fs::create_dir_all(&bin).unwrap();
    let real = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|p| p.join("git"))
        .find(|p| p.is_file())
        .unwrap();
    let sh = format!(
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{log}'\nif [ -e '{d}/wait' ]; then of=$(cat '{d}/wait'); case \"$*\" in $of) \
         : > '{d}/waits'; while [ -e '{d}/wait' ]; do sleep 0.01; done;; esac; fi\nexec '{real}' \"$@\"\n",
        log = s(&log),
        d = s(&w.d),
        real = s(&real),
    );
    std::fs::write(bin.join("git"), sh).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(bin.join("git"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", s(&bin), std::env::var("PATH").unwrap());
    let mut env = EnvGuard(vec![]);
    env.set("PATH", path);
    let asked = |of: &str| {
        let all = std::fs::read_to_string(&log).unwrap_or_default();
        let _ = std::fs::remove_file(&log);
        all.lines()
            .filter(|l| l.contains(of))
            .map(str::to_string)
            .collect::<Vec<_>>()
    };

    // (CALL answered, with MEANWHILE done while git is at a command like OF for it. What git is asked after that is what
    // `asked` gives then)
    let during = |of: &str, call: &(dyn Fn() -> Value + Sync), meanwhile: &dyn Fn()| {
        std::fs::write(w.d.join("wait"), of).unwrap();
        let _ = std::fs::remove_file(w.d.join("waits"));
        std::thread::scope(|t| {
            let on_its_way = t.spawn(call);
            let by = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while !w.d.join("waits").exists() {
                assert!(std::time::Instant::now() < by, "never asked {of}");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            meanwhile();
            asked("");
            std::fs::remove_file(w.d.join("wait")).unwrap();
            on_its_way.join().unwrap()
        })
    };

    // ---- the desk's data for the overview's page: the desk's, but for what its cards say of releases ----
    let said = rec.desk_said(&json!({}), &[], Some(NOW)).unwrap();
    assert_eq!(asked(""), Vec::<String>::new());
    let mut whole = rec.desk(&json!({}), &[], Some(NOW)).unwrap();
    assert!(!asked("").is_empty());
    for c in whole["cards"].as_array_mut().unwrap() {
        assert_eq!(c["ships"], json!(true));
        (c["bar"], c["ships"], c["ahead"]) = (json!([]), json!(false), json!(0));
    }
    assert_eq!(said, whole);

    // ---- the quick answer, with nothing kept of anything ----
    let quick = pack.overview_quick().unwrap();
    assert_eq!(quick["rows"].as_array().unwrap().len(), 3);
    assert_eq!(asked(""), Vec::<String>::new());

    // ---- one held from before is not asked; the head a package is measured to is asked once ----
    act(json!({"do": "hold", "id": ids[1], "on": true}));
    let over = pack.overview().unwrap();
    let r = row(&over, 0).unwrap();
    assert_eq!(
        (&r["git"]["branch"], &r["pack"]["behind"], &r["late"]),
        (&json!("main"), &json!(1), &json!(false)),
        "{r}"
    );
    let all = asked("");
    assert!(!all.iter().any(|l| l.contains("/p1")), "{all:?}");
    let head = |l: &&String| l.contains("/p0") && l.contains("--abbrev=7");
    assert_eq!(all.iter().filter(head).count(), 1, "{all:?}");
    act(json!({"do": "hold", "id": ids[1], "on": false}));

    // ---- while p0 is being asked: held, then (the next time) packages switched off, p2 made one with p1 meanwhile ----
    for (n, word, back) in [
        (
            1.0,
            json!({"do": "hold", "id": ids[0], "on": true}),
            json!({"do": "hold", "id": ids[0], "on": false}),
        ),
        (
            2.0,
            json!({"do": "switch", "on": false}),
            json!({"do": "switch", "on": true}),
        ),
    ] {
        // (so much later that nothing kept from before is given any more)
        *clock.lock().unwrap() = NOW + n * 3600.0;
        // (what the others are asked meanwhile is not looked at: only what p0 is asked after the word)
        let over = during("*/p0*porcelain=v2*", &|| pack.overview().unwrap(), &|| {
            act(word.clone());
            if n == 2.0 {
                book.tx(|c| {
                    let sql = "UPDATE matters SET into_ = ? WHERE id = ?";
                    c.execute(sql, rusqlite::params![ids[1], ids[2]])?;
                    Ok(())
                })
                .unwrap();
            }
        });
        assert_eq!(asked("/p0"), Vec::<String>::new(), "{word}");
        let r = row(&over, 0).unwrap();
        assert_eq!(
            (&r["git"], &r["there"], &r["pack"]["behind"], &r["late"]),
            (&Value::Null, &Value::Null, &Value::Null, &json!(false)),
            "{word}: {r}"
        );
        assert_eq!(
            (&r["held"], &over["on"]),
            (&json!(n == 1.0), &json!(n == 1.0))
        );
        assert_eq!(row(&over, 2).is_some(), n == 1.0);
        act(back);
        let r = row(&pack.overview_quick().unwrap(), 0).unwrap();
        assert_eq!(
            (&r["git"], &r["soon"]),
            (&Value::Null, &json!(true)),
            "kept: {r}"
        );
    }

    // ---- p1 held while it is sorted anew, and its folder away just then: it is not said to be no repository ----
    let hold = |on: bool| act(json!({"do": "hold", "id": ids[1], "on": on}));
    let (p1, away) = (home.join("p1"), home.join("away"));
    *clock.lock().unwrap() = NOW + 3.0 * DAY;
    let over = during("*/p1*ls-files*", &|| pack.overview().unwrap(), &|| {
        hold(true);
        std::fs::rename(&p1, &away).unwrap();
    });
    assert_eq!(asked("/p1"), Vec::<String>::new());
    assert_eq!(row(&over, 1).unwrap()["git"], Value::Null);
    std::fs::rename(&away, &p1).unwrap();
    hold(false);
    let r = row(&pack.overview_quick().unwrap(), 1).unwrap();
    assert_eq!((&r["git"], &r["soon"]), (&Value::Null, &json!(true)), "{r}");

    // ---- and while its files are read for the row that is open: no more is asked, and none are given ----
    let files = || pack.overview_files(&ids[1]).unwrap().unwrap();
    let v = during("*/p1*show-toplevel*", &files, &|| hold(true));
    assert_eq!(asked("/p1"), Vec::<String>::new());
    assert_eq!(v["files"], Value::Null);
    hold(false);
    assert!(files()["files"].is_object());
}

/// The table of interfaces and what stands beside the map are filled in after the page they stand on. That page drawn
/// anew, they are filled in again: of a project with no repository, of which nothing else is said, they were gone once
/// packages had been switched off somewhere else, and stayed so. What is read beside the map stays where it was
/// scrolled, and the box picked is not brought into sight again (`pack_anew_page.js`).
#[test]
fn what_is_filled_in_after_the_page_is_there_when_the_page_is_drawn_anew() {
    use sturnus_deck::package::Pack;
    use sturnus_matters::{Matters, Roots};

    let _one = serial();
    let w = world();
    let book = Arc::new(Book::new(Some(&w.d.join("sessions.db"))).unwrap());
    let roots = Arc::new(Roots::new(Some(&s(&w.d.join("home"))), &[]));
    let rec = Arc::new(Matters::new(book.clone(), Some(roots), None, None).unwrap());
    let id = "m-hand";
    book.tx(|c| {
        c.execute(
            "INSERT INTO matters (id, kind, key, title, pos, made) VALUES (?, 'hand', '1.0-ab', 'Notes', 0, 1)",
            [id],
        )?;
        Ok(())
    })
    .unwrap();
    let pack = Pack::new(
        Store::open(book).unwrap(),
        Arc::new(Desk(rec)),
        Arc::new(|| NOW),
        Arc::new(NoModel),
        Arc::new(sturnus_deck::config::Config::load_at(
            &w.d.join("config.json"),
        )),
    );
    taken(
        pack.store
            .put(id, &sample(), "agent-a", NOW - 50.0)
            .unwrap(),
    );
    let is = || pack.pack_view(id, true).unwrap().unwrap();
    let on = is();
    let switch = json!({"do": "switch", "on": false});
    assert!(pack.act(switch.as_object().unwrap()).unwrap().0);
    let off = is();
    // (that is all that is new in it)
    let mut same = off.clone();
    same["on"] = json!(true);
    assert_eq!((&on, &off["on"]), (&same, &json!(false)));
    let input = json!({"on": on, "off": off, "part": "core", "other": "web"});
    let Some(d) = page::page("pack_anew_page.js", input) else {
        return;
    };
    assert_eq!(
        d,
        json!({
            "rows": true, "table": true, "table_held": true, "table_let_go": true,
            "side": [true, 1], "side_anew": [true, 120, 1], "other": [true, 0, 2],
        })
    );
}

/// The package's pages are a script and a sheet of their own, loaded over the desk's: the script wraps the desk's three
/// functions and uses its frame, so it comes after it; the desk knows the package's card and where its page is.
#[test]
fn the_page_s_files_are_loaded_over_the_desk_s() {
    let web = format!("{}/../../web", env!("CARGO_MANIFEST_DIR"));
    let read = |name: &str| std::fs::read_to_string(format!("{web}/{name}")).unwrap();
    let page = read("index.html");
    assert!(page.find("\"desk.js\"").unwrap() < page.find("\"pack.js\"").unwrap());
    assert!(page.find("\"desk.css\"").unwrap() < page.find("\"pack.css\"").unwrap());
    // (the overview uses the package pages' own helpers and their panel: it comes after them)
    assert!(page.find("\"pack.js\"").unwrap() < page.find("\"over.js\"").unwrap());
    assert!(page.find("\"pack.css\"").unwrap() < page.find("\"over.css\"").unwrap());
    let (pack, desk, over) = (read("pack.js"), read("desk.js"), read("over.js"));
    assert!(pack.contains("DKP.push('pack')"));
    // (the pages' actions go to the deck through one sender, which gives up one that gets no answer)
    assert!(pack.contains("api('pack', body, "));
    assert!(over.contains("DKP.push('over')"));
    for asked in [
        "'/api/overview'",
        "'/api/overview?files='",
        "pkSend(body)",
        "do: 'switch'",
        "do: 'hold'",
        "do: 'sort'",
    ] {
        assert!(over.contains(asked), "{asked}");
    }
    // (the old address of the list of projects is the overview's; the desk's bar has it as a way in, and takes its
    // address for one of the frame's own)
    assert!(over.contains("h === '/over' || h === '/packs'"));
    assert!(desk.contains("['over', '#/over', "));
    assert!(desk.contains("(desk|over|said|align|mem|learned|model|board|packs)$"));
    assert!(!read("over.css").is_empty());
    assert!(pack.contains("DKC.pack = "));
    // (what the page asks the deck: the routes and the action this part answers)
    for asked in ["/api/pack?id=", "'/api/packs'", "api('pack', "] {
        assert!(pack.contains(asked), "{asked}");
    }
    // (the desk's side: a card key of the package's, the address that is one, the way from a matter's card)
    assert!(desk.contains("(m|board|prod|a|team|pack):"));
    assert!(desk.contains("return 'pack:' + decodeURIComponent(m[1]);"));
    assert!(desk.contains("${dkHref(c.id)}/pack"));
    assert!(!read("pack.css").is_empty());
}

#[test]
fn a_part_of_the_page_drawn_anew_leaves_the_focus_and_the_list_where_they_were() {
    let Some(d) = page::page("redraw_page.js", json!({})) else {
        return;
    };
    // (the control the person was on, by what it is; the page is not scrolled to it)
    assert_eq!(
        d["focus"],
        json!([
            ["the same control", "first 2"],
            ["of several alike the one in its place", "second 2"],
            ["a way by where it leads", "way 2"],
            ["one of them is left", "first 2"],
            ["it is gone", null],
            ["elsewhere on the page", null],
            ["on the section itself", null],
            ["nowhere", null],
        ])
    );
    // (what came in above the row the person has in sight moves the list by as much; what they opened themselves opens
    // where it stands, for the two seconds in which it can come)
    assert_eq!(
        d["stay"],
        json!([
            ["what is above grew", 500, 800],
            ["it shrank", 500, 400],
            ["a row came in above", 500, 540],
            ["in the folded list", 1300, 1600],
            ["at the top", 0, 0],
            ["above the lists", 50, 50],
            ["the row is gone", 500, 500],
            ["a part over what is read grew", 50, 202],
            ["a panel grew by itself", 500, 800],
            ["the person opened something in it", 500, 500],
            ["that was a while ago", 500, 800],
        ])
    );
    // (all that turns without an end began at the same moment, so that it moves in the same frame)
    assert_eq!(
        d["clock"],
        json!([
            ["spin without an end", 1234.5, 0],
            ["spin without an end", null, 0],
            ["spin once", 1234.5, 1234.5],
            ["beat without an end", 1234.5, 1234.5],
        ])
    );
    assert_eq!(
        d["later"],
        json!([[0, 0, 0], [200, 0, 0], [130, -30, 0], [-130, 30, 0]])
    );
    assert_eq!(
        d["written"],
        json!([
            ["words", 0, 1234.5, 1234.5, 1234.5],
            ["a row", 1, 0, 0, 1234.5]
        ])
    );
    // (each by as many steps as it takes twenty of them a second, all in the same frames; what ends moves as it did)
    assert_eq!(
        d["steps"],
        json!([
            "steps(30)",
            "steps(30)",
            "linear",
            "steps(48)",
            "steps(32)",
            "linear",
            "steps(1)"
        ])
    );
    assert_eq!(d["safari"], json!(["linear", "linear", 0, 7]));
    assert_eq!(
        d["calm"],
        json!([
            ["a moment after it was opened", false],
            ["left alone", true],
            ["the pointer moved", false],
            ["left alone again", true],
            ["a key was pressed", false],
            ["another window came to the front", true],
            ["back to this one", false],
            ["a page within it has the keys", false],
        ])
    );
}
