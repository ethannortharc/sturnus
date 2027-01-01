//! The tasks' part. The Python's tests of it, ported under their own names (`tests/test_app.py`: the class `Tidying`,
//! and `test_a_task_changed_is_read_anew_by_the_matters_at_once`), this port's own (each word of the person's on a
//! task, a tick, the tidying, the routes and the action through the kernel), and the same tasks and sessions gone
//! through by the Python and by this.
//!
//! Every test runs in a world of its own (`p16::world`); the parts this one calls are stand-ins: no model is asked, no
//! session is typed into.

mod p16;

use std::sync::Arc;

use p16::{Matters, Model, Places, Sessions, Summaries, World, line, obj, session, world};
use serde_json::{Value, json};
use sturnus_base::{Lang, now, py, with_lang};
use sturnus_deck::api::{self, Obj, Sessions as _, Tasks as _};
use sturnus_deck::config::Config;
use sturnus_deck::tasks::{DAY, Tasks, With, task_shown, tasks_between};
use sturnus_mail::Closed;

struct Made {
    tasks: Arc<Tasks>,
    sessions: Arc<Sessions>,
    summaries: Arc<Summaries>,
    model: Arc<Model>,
    matters: Arc<Matters>,
    places: Arc<Places>,
}

/// The part in a world, the sessions of the page given.
fn made(w: &World, sessions: Vec<Obj>) -> Made {
    let places = Arc::new(Places::new(w));
    let sessions = Sessions::new(places.clone(), sessions);
    let summaries = Arc::new(Summaries::default());
    let model = Arc::new(Model::default());
    let matters = Arc::new(Matters::default());
    let tasks = Arc::new(Tasks::new(With {
        cfg: Arc::new(Config::load()),
        model: model.clone(),
        sessions: sessions.clone(),
        summaries: summaries.clone(),
    }));
    tasks
        .matters
        .set(Some(matters.clone() as Arc<dyn api::Matters>));
    Made {
        tasks,
        sessions,
        summaries,
        model,
        matters,
        places,
    }
}

/// `A.task_do(op)`: the id.
fn task_do(op: Value) -> String {
    sturnus_mail::task_do(op).unwrap().unwrap()
}

fn get(tid: &str) -> Obj {
    sturnus_mail::task_get(tid).unwrap()
}

fn act(m: &Made, b: Value) -> (bool, String) {
    line(&m.tasks.act_task(&obj(b)).unwrap())
}

// ---------- the Python's tests ----------

/// Tasks nobody has touched for long: put aside, then archived; what the person set, and what a session is on, stay.
#[test]
fn test_long_untouched_tasks_are_put_aside_and_archived() {
    let w = world();
    let m = made(&w, vec![]);
    let (day, now) = (DAY, now());
    let mk = |title: &str, status: &str, age: f64, who: &str, session: Option<Value>| {
        let tid = task_do(
            json!({"do": "add", "who": "summary", "scope": "p-tidy", "scope_name": "tidy", "title": title, "at": now - age * day}),
        );
        let mut op =
            json!({"do": "set", "who": who, "id": tid, "status": status, "at": now - age * day});
        if let Some(s) = session {
            op["session"] = s;
        }
        task_do(op);
        tid
    };
    let (old_wait, new_wait) = (
        mk("waited long", "waiting", 9.0, "summary", None),
        mk("waited a little", "waiting", 2.0, "summary", None),
    );
    let held = mk("the person says it waits", "waiting", 9.0, "person", None);
    let on_it = mk(
        "someone is on it",
        "waiting",
        9.0,
        "summary",
        Some(json!({"name": "work-1", "sid": "claude:abc", "kind": "claude"})),
    );
    let (old_doing, done_long, done_now) = (
        mk("left half done", "doing", 20.0, "summary", None),
        mk("finished long ago", "done", 10.0, "summary", None),
        mk("finished today", "done", 0.0, "summary", None),
    );
    let got = m
        .tasks
        .tasks_sweep(&[session(json!({}))], Some(now))
        .unwrap();
    let st = |tid: &str| {
        let t = get(tid);
        (
            t["status"].as_str().unwrap().to_string(),
            py::truthy(&t["archived"]),
        )
    };
    assert_eq!(
        [
            &old_wait, &new_wait, &held, &on_it, &old_doing, &done_long, &done_now
        ]
        .map(|x| st(x)),
        [
            ("backlog".into(), false),
            ("waiting".into(), false),
            ("waiting".into(), false),
            ("waiting".into(), false),
            ("backlog".into(), false),
            ("done".into(), true),
            ("done".into(), false)
        ]
    );
    assert_eq!((got, m.sessions.notes().len()), ((2, 1), 1));
    assert_eq!(
        m.tasks
            .tasks_sweep(&[session(json!({}))], Some(now))
            .unwrap(),
        (0, 0)
    ); // (once tidied, nothing more to do)
    assert_eq!(
        m.tasks
            .tasks_sweep(&[session(json!({}))], Some(now + 31.0 * day))
            .unwrap()
            .1,
        3
    ); // (put aside for a month, ended for a week: put away)
    assert_eq!(st(&old_wait), ("backlog".into(), true));
    assert_eq!(
        task_shown(&obj(json!({"status": "backlog"})), &[]),
        "backlog"
    );
    let working = session(json!({"state": "working"}));
    assert_eq!(
        task_shown(&obj(json!({"status": "backlog"})), &[&working]),
        "working"
    ); // (a session at work on it: that shows)
    let ids = |archived| -> Vec<String> {
        sturnus_mail::tasks_query(None, Closed::All, None, 500, 5.0, archived)
            .unwrap()
            .iter()
            .map(|t| t["id"].as_str().unwrap().to_string())
            .collect()
    };
    let shown = ids(Some(false));
    assert!(
        shown.contains(&new_wait)
            && !shown.contains(&old_wait)
            && ids(Some(true)).contains(&old_wait)
    );
}

/// (the Python's `test_a_task_changed_is_read_anew_by_the_matters_at_once`, of the class that tests the matters: the
/// action `task` tells them to read the tasks anew, and puts the page's tasks at once)
#[test]
fn test_a_task_changed_is_read_anew_by_the_matters_at_once() {
    let w = world();
    let m = made(&w, vec![]);
    task_do(
        json!({"do": "add", "who": "person", "id": "t-1", "scope": "p1", "scope_name": "sturnus", "title": "a part"}),
    );
    let done = m
        .tasks
        .act_task(&obj(json!({"do": "set", "id": "t-1", "status": "done"})))
        .unwrap();
    assert_eq!(p16::answer(&done), json!({"ok": true}));
    // (a page that marks a part done sees it done on its next reading)
    assert_eq!(*m.matters.anew.lock().unwrap(), 1);
    let put = m.sessions.put.lock().unwrap().clone();
    assert_eq!(put.len(), 1);
    assert_eq!(put[0]["tasks"][0]["id"], "t-1");
    assert_eq!(put[0]["tasks"][0]["status"], "done");
    assert_eq!(get("t-1")["status"], "done");
    // (with the matters not loaded, nothing is told and the rest goes on)
    m.tasks.matters.set(None);
    assert_eq!(
        act(&m, json!({"do": "set", "id": "t-1", "now": "again"})),
        (true, String::new())
    );
    assert_eq!(*m.matters.anew.lock().unwrap(), 1);
    // (longer than is kept: how much there is, by characters, and with its spaces run together as they are kept)
    let long = |n: usize| {
        let b = json!({"do": "set", "id": "t-1", "now": "字".repeat(n), "next": format!("zq{}", " ".repeat(500))});
        p16::answer(&m.tasks.act_task(&obj(b)).unwrap())
    };
    assert_eq!(long(401), json!({"ok": true, "cut": {"now": 400}}));
    assert_eq!(get("t-1")["now"].as_str().unwrap().chars().count(), 400);
    assert_eq!(long(400), json!({"ok": true}));
}

// ---------- this port's own ----------

#[test]
fn every_word_of_the_person_on_a_task_is_done_and_said() {
    let w = world();
    let s1 = session(
        json!({"id": "claude:s1", "name": "work-1", "cwd": w.p("ws/app"), "state": "idle"}),
    );
    let m = made(&w, vec![s1.clone()]);
    let app = m.places.pkey("app");
    // (a project or a workspace first, and a title)
    assert_eq!(
        act(&m, json!({"do": "add", "scope": "", "title": "x"})),
        (false, "先选一个项目或工作区".into())
    );
    assert_eq!(
        act(&m, json!({"do": "add", "scope": "p-none", "title": "x"})),
        (false, "先选一个项目或工作区".into())
    );
    assert_eq!(
        act(&m, json!({"do": "add", "scope": app, "title": " \n "})),
        (false, "先写任务名".into())
    );
    // (added, and given to a session as it is written down)
    let done = m
        .tasks
        .act_task(&obj(
            json!({"do": "add", "scope": app, "title": "A new page", "now": "n", "sid": "claude:s1"}),
        ))
        .unwrap();
    let a = p16::answer(&done);
    assert_eq!((&a["ok"], &a["msg"]), (&json!(true), &json!("记下了")));
    let tid = a["id"].as_str().unwrap().to_string();
    let t = get(&tid);
    assert_eq!(
        (&t["status"], &t["scope_name"], &t["sessions"][0]["name"]),
        (&json!("doing"), &json!("app"), &json!("work-1"))
    );
    // (the page's tasks, at once)
    let put = m.sessions.put.lock().unwrap().last().cloned().unwrap();
    assert_eq!(put["tasks"][0]["id"], json!(tid));
    assert_eq!(put["tasks"][0]["shown"], "paused"); // (its session is idle on it)
    // the person's word on its fields
    assert_eq!(
        act(
            &m,
            json!({"do": "set", "id": tid, "title": "The new page", "status": "waiting", "next": null})
        ),
        (true, String::new())
    );
    assert_eq!(
        (&get(&tid)["title"], &get(&tid)["status"]),
        (&json!("The new page"), &json!("waiting"))
    );
    assert_eq!(
        act(&m, json!({"do": "set", "id": tid, "status": "nonsense"})),
        (
            false,
            "a task is one of: todo, doing, waiting, backlog, done, dropped".into()
        )
    );
    // archived and brought back, one or several
    assert_eq!(
        act(&m, json!({"do": "archive", "id": tid})),
        (true, "「The new page」已归档".into())
    );
    assert!(py::truthy(&get(&tid)["archived"]));
    assert_eq!(
        with_lang(Some(Lang::En), || act(
            &m,
            json!({"do": "unarchive", "id": tid})
        )),
        (true, "“The new page” brought back".into())
    );
    let other = task_do(
        json!({"do": "add", "who": "person", "scope": app, "scope_name": "app", "title": "Another"}),
    );
    assert_eq!(
        act(
            &m,
            json!({"do": "archive", "ids": [tid, other, "t-nope", 5]})
        ),
        (true, "归档了 2 件".into())
    ); // (one that is not there is passed over; fixed in 0.45.1: and not counted)
    assert_eq!(
        act(&m, json!({"do": "unarchive", "ids": [other]})),
        (true, "1 件取消归档".into())
    );
    assert_eq!(
        act(&m, json!({"do": "aside", "ids": [other]})),
        (true, "1 件移到搁置".into())
    );
    assert_eq!(get(&other)["status"], "backlog");
    // linked, unlinked, given
    assert_eq!(
        act(&m, json!({"do": "link", "id": other, "sid": "claude:gone"})),
        (false, "这个会话已经不在了".into())
    );
    assert_eq!(
        act(&m, json!({"do": "link", "id": other, "sid": "claude:s1"})),
        (true, "work-1 关联上了这个任务".into())
    );
    assert_eq!(get(&other)["status"], "backlog"); // (linking moves only a task that was to do)
    assert_eq!(
        act(&m, json!({"do": "unlink", "id": other, "name": "work-1"})),
        (true, "不再关联".into())
    );
    assert_eq!(get(&other)["sessions"], json!([]));
    assert_eq!(
        act(&m, json!({"do": "give", "id": other, "sid": "claude:s1"})),
        (true, "已发给 work-1".into())
    );
    let said = m.sessions.said.lock().unwrap().clone();
    assert_eq!(said.len(), 1);
    assert_eq!(said[0]["id"], "claude:s1");
    assert!(said[0]["text"].as_str().unwrap().starts_with(&format!(
        "接着做任务 {other}「Another」。开始时运行 amail task start {other}"
    )));
    assert_eq!(
        (&get(&other)["status"], &get(&other)["sessions"][0]["name"]),
        (&json!("doing"), &json!("work-1"))
    );
    // (the words did not get there: nothing has changed)
    *m.sessions.say_answer.lock().unwrap() = (false, json!("work-1 已经退出了"));
    task_do(json!({"do": "set", "who": "person", "id": other, "status": "todo"}));
    assert_eq!(
        act(&m, json!({"do": "give", "id": other, "sid": "claude:s1"})),
        (false, "work-1 已经退出了".into())
    );
    assert_eq!(get(&other)["status"], "todo");
    // deleted; then neither it nor a word of no meaning
    assert_eq!(
        act(&m, json!({"do": "delete", "id": other})),
        (true, "删掉了「Another」".into())
    );
    assert_eq!(
        act(&m, json!({"do": "set", "id": other})),
        (false, format!("no task {other} (amail task)"))
    );
    assert_eq!(
        act(&m, json!({"do": "frobnicate", "id": tid})),
        (false, "不知道要做什么".into())
    );
    assert_eq!(
        act(&m, json!({"do": "set"})),
        (false, "no task  (amail task)".into())
    );
    // (what the store cannot take is said so, and nothing is saved)
    let store = w.dir.join("state/tasks.db");
    let mut perm = std::fs::metadata(&store).unwrap().permissions();
    use std::os::unix::fs::PermissionsExt;
    perm.set_mode(0o400);
    std::fs::set_permissions(&store, perm.clone()).unwrap();
    let (ok, said) = act(&m, json!({"do": "set", "id": tid, "now": "x"}));
    perm.set_mode(0o600);
    std::fs::set_permissions(&store, perm).unwrap();
    assert!(!ok);
    assert!(
        said.starts_with("任务库现在写不进去，这次没有保存："),
        "{said}"
    );
}

#[test]
fn a_task_shows_its_sessions_as_they_stand_and_the_one_each_touched_last() {
    let w = world();
    let base = (now() - 2.0 * DAY).floor() + 0.5;
    let sessions = vec![
        session(
            json!({"id": "claude:s1", "name": "work-1", "state": "working", "title": "On the login"}),
        ),
        session(json!({"id": "codex:t2", "name": "cx-2", "kind": "codex", "state": "idle"})),
        session(json!({"id": "claude:s3", "name": "old-3", "state": "gone"})),
        session(json!({"id": "claude:s4", "name": "hid-4", "state": "waiting", "hidden": true})),
    ];
    let m = made(&w, sessions.clone());
    let link = |tid: &str, name: &str, sid: &str, at: f64| {
        task_do(
            json!({"do": "set", "who": name, "id": tid, "session": {"name": name, "sid": sid, "kind": sid.split(':').next()}, "at": at}),
        );
    };
    let one = task_do(
        json!({"do": "add", "who": "person", "id": "t-seed01", "scope": "p-x", "scope_name": "x", "title": "Login", "now": "half done", "at": base}),
    );
    let two = task_do(
        json!({"do": "add", "who": "person", "id": "t-seed02", "scope": "p-x", "scope_name": "x", "title": "Docs", "at": base + 10.0}),
    );
    link(&one, "work-1", "claude:s1", base + 100.0);
    link(&one, "old-3", "claude:s3", base + 200.0);
    link(&one, "hid-4", "claude:s4", base + 300.0);
    link(&two, "cx-2", "codex:t2", base + 400.0);
    link(&two, "work-1", "claude:s1", base + 500.0); // (work-1 touched Docs last: it is on Docs)
    let rows = m.tasks.tasks_tick(&sessions);
    let row = |id: &str| {
        rows.iter()
            .find(|r| r["id"] == id)
            .cloned()
            .unwrap_or_default()
    };
    assert_eq!(
        m.tasks.tasks_current(),
        obj(
            json!({"cx-2": "t-seed02", "work-1": "t-seed02", "hid-4": "t-seed01", "old-3": "t-seed01"})
        )
    );
    let names = |r: &Obj| -> Vec<(Value, Value, Value)> {
        r["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| (x["name"].clone(), x["live"].clone(), x["st"].clone()))
            .collect()
    };
    assert_eq!(
        names(&row("t-seed01")),
        [
            (json!("hid-4"), json!(false), Value::Null), // (hidden: not shown as live)
            (json!("old-3"), json!(false), Value::Null),
            (json!("work-1"), json!(true), json!("working")),
        ]
    );
    // (work-1 is on Docs now: Login does not light up with it)
    assert_eq!(
        (
            row("t-seed01")["shown"].clone(),
            row("t-seed02")["shown"].clone()
        ),
        (json!("todo"), json!("working"))
    );
    assert_eq!(row("t-seed01")["sessions"][2]["title"], "On the login");
    // its page: how to go back to one that has ended, and the line a session is given
    let v = m.tasks.task_view("t-seed01").unwrap();
    let resume: Vec<Value> = v["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["resume"].clone())
        .collect();
    assert_eq!(
        resume,
        [
            json!("claude --resume s4"),
            json!("claude --resume s3"),
            Value::Null
        ]
    );
    assert_eq!(
        v["brief"],
        "接着做任务 t-seed01「Login」。之前记下的，供参考，以实际情况为准：现状：half done。开始时运行 amail task start t-seed01；有进展用 amail task update t-seed01 --now \"现状\" --next \"接着做\"；做完运行 amail task done t-seed01。"
    );
    // (linking a session changes none of its fields: its log says only what it was added with)
    let log: Vec<Value> = v["log"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["what"].clone())
        .collect();
    assert_eq!(log, [json!("half done"), json!("added")]);
    assert_eq!(
        with_lang(Some(Lang::En), || m.tasks.task_brief(&get("t-seed02"))),
        "Pick up task t-seed02 \"Docs\". Start with: amail task start t-seed02. As it moves: amail task update t-seed02 --now \"where it stands\" --next \"next step\". When finished: amail task done t-seed02."
    );
    assert!(
        m.tasks
            .task_view("t-nope")
            .is_err_and(|e| sturnus_mail::is_value_error(&e))
    );
    // (beyond the page's list: those that mention something, a project's, the archive)
    let found = |q: &str, scope: &str, closed: bool, archived: bool| -> Vec<Value> {
        m.tasks.tasks_find(q, scope, closed, archived).unwrap()["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["id"].clone())
            .collect()
    };
    assert_eq!(
        found("", "", false, false),
        [json!("t-seed02"), json!("t-seed01")]
    );
    assert_eq!(found("half", "", false, false), [json!("t-seed01")]);
    assert_eq!(found("", "p-other", true, false), Vec::<Value>::new());
    task_do(json!({"do": "archive", "who": "person", "id": "t-seed02"}));
    assert_eq!(found("", "", false, true), [json!("t-seed02")]);
    assert_eq!(found("Docs", "", false, false), [json!("t-seed02")]); // (a search finds the archived too)
}

#[test]
fn a_tick_applies_what_sandboxes_left_brings_the_reports_in_once_and_says_a_failure_once() {
    let w = world();
    let ws = w.p("ws");
    let s1 = session(
        json!({"id": "claude:s1", "name": "work-1", "cwd": format!("{ws}/app"), "project": sturnus_mail::key_of("p", &format!("{ws}/app")), "state": "working"}),
    );
    let m = made(&w, vec![s1.clone()]);
    // (a conversation that ended, found by its file: placed by the folder it ran in)
    let proj = w.dir.join("home/.claude/projects/-ws-lib");
    std::fs::create_dir_all(&proj).unwrap();
    std::fs::write(
        proj.join("gone1.jsonl"),
        json!({"type": "user", "cwd": format!("{ws}/lib"), "message": {"content": "hi"}})
            .to_string()
            + "\n",
    )
    .unwrap();
    let old = now() - 5.0 * DAY;
    *m.summaries.reports.data.lock().unwrap() = obj(json!({
        "claude:s1": {"name": "work-1", "kind": "claude", "at": now() - 3600.0,
                      "r": {"goal": "Login fixes", "now": "half", "next": ["tests", "docs"],
                            "decisions": [{"what": "use a token", "by": "user"}], "refs": ["src/login.rs"]}},
        "claude:gone1": {"name": "old-1", "kind": "claude", "at": old, "r": {"goal": "Library cleanup", "now": "done", "next": []}},
        "codex:nowhere": {"name": "cx", "kind": "codex", "at": old, "r": {"goal": "Lost"}},
        "claude:empty": {"name": "e", "kind": "claude", "at": old, "r": {}},
    }));
    *m.summaries.sums.data.lock().unwrap() =
        obj(json!({"claude:s1": {"title": "The login, as summed up"}}));
    // (a change a sandbox could not write to the store, left in the mailbox)
    let ops = w.dir.join("mail/task-ops");
    std::fs::create_dir_all(&ops).unwrap();
    std::fs::write(
        ops.join("1-a.json"),
        json!({"do": "add", "who": "work-1", "id": "t-5a0d01", "scope": "p-x", "title": "From a sandbox"}).to_string(),
    )
    .unwrap();
    let rows = m.tasks.tasks_tick(std::slice::from_ref(&s1));
    let titles: Vec<(Value, Value)> = rows
        .iter()
        .map(|r| (r["title"].clone(), r["status"].clone()))
        .collect();
    assert_eq!(
        titles,
        [
            (json!("From a sandbox"), json!("todo")),
            (json!("The login, as summed up"), json!("doing")),
            (json!("Library cleanup"), json!("done")),
        ]
    ); // (the ended one came in done: on the page's list for the week after it ended)
    assert!(std::fs::read_dir(&ops).unwrap().next().is_none());
    let all = sturnus_mail::tasks_query(None, Closed::All, None, 50, 5.0, None).unwrap();
    let lib = all
        .iter()
        .find(|t| t["title"] == "Library cleanup")
        .unwrap();
    assert_eq!(
        (&lib["status"], &lib["scope"], &lib["scope_name"]),
        (
            &json!("done"),
            &json!(sturnus_mail::key_of("p", &format!("{ws}/lib"))),
            &json!("lib")
        )
    );
    let login = all
        .iter()
        .find(|t| t["title"] == "The login, as summed up")
        .unwrap();
    assert_eq!(
        (
            &login["next"],
            &login["decisions"][0]["what"],
            &login["results"]
        ),
        (
            &json!("tests；docs"),
            &json!("use a token"),
            &json!(["src/login.rs"])
        )
    );
    assert_eq!(all.len(), 3);
    assert_eq!(
        sturnus_mail::task_meta("imported", None)
            .unwrap()
            .as_deref(),
        Some("1")
    );
    assert_eq!(m.sessions.notes(), []);
    // (the tasks the page sees: read again only when the store was written)
    assert_eq!(m.tasks.tasks_tick(std::slice::from_ref(&s1)).len(), 3);
    // a store that cannot be read is said once, and the page keeps the list it has
    let store = w.dir.join("state/tasks.db");
    std::fs::rename(&store, w.dir.join("state/elsewhere.db")).unwrap();
    std::fs::create_dir(&store).unwrap();
    assert_eq!(m.tasks.tasks_tick(std::slice::from_ref(&s1)).len(), 3);
    assert_eq!(m.tasks.tasks_tick(std::slice::from_ref(&s1)).len(), 3);
    let notes = m.sessions.notes();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].0.starts_with("任务库出错："), "{notes:?}");
    assert!(!notes[0].1);
}

#[test]
fn a_long_list_is_looked_over_by_the_summary_model_and_what_it_says_is_done() {
    let w = world();
    let m = made(&w, vec![]);
    let base = (now() - 2.0 * DAY).floor() - 1800.0;
    for i in 0..7 {
        task_do(json!({
            "do": "add", "who": "summary", "id": format!("t-tidy0{i}"), "scope": "p-lib", "scope_name": "lib",
            "title": format!("Thing {i}"), "now": if i == 3 { "finished, released" } else { "" },
            "at": base + 3600.0 * f64::from(i),
        }));
    }
    for i in 0..3 {
        task_do(
            json!({"do": "add", "who": "summary", "scope": "p-few", "scope_name": "few", "title": format!("Few {i}"), "at": base}),
        );
    }
    m.model.answer(Ok(
        "Here: {\"merge\": [{\"keep\": \"t-tidy01\", \"drop\": [\"t-tidy02\", \"t-other\"]}, {\"keep\": [1]}], \"done\": [{\"id\": \"t-tidy03\", \"now\": \"released\"}, \"x\"]} ok".into(),
    ));
    // (the list of p-few is too short to need it; the one of p-lib is looked over)
    assert!(m.tasks.tidy_tasks().is_err()); // (`[1] in ids`: unhashable, as the Python raises)
    let asked = m.model.asked();
    assert_eq!(asked.len(), 1);
    let (prompt, role) = &asked[0];
    assert_eq!(role, "summary");
    assert!(
        prompt.starts_with("你在整理「lib」的任务列表，让它一直干净可用。"),
        "{prompt}"
    );
    assert!(
        prompt.contains("\n\nt-tidy06｜todo｜Thing 6｜｜｜42 小时前\n"),
        "{prompt}"
    );
    assert!(prompt.contains("t-tidy03｜todo｜Thing 3｜finished, released｜｜45 小时前"));
    assert!(prompt.ends_with("拿不准就不动，什么都不用动就给两个空列表。"));
    assert!(prompt.contains("只输出 JSON：{\"merge\": [{\"keep\""));
    // (the merge before the bad one was made)
    assert!(
        sturnus_mail::task_get("t-tidy02").is_err(),
        "merged into t-tidy01"
    );
    // (not again for six hours, nor while the list has not changed)
    m.model.answer(Ok("{}".into()));
    m.tasks.tidy_tasks().unwrap();
    assert_eq!(m.model.asked().len(), 1);

    // a list looked over for the first time: what it says is done
    drop(m);
    drop(w);
    let w2 = world();
    let m = made(&w2, vec![]);
    for i in 0..6 {
        task_do(json!({
            "do": "add", "who": "summary", "id": format!("t-tidy1{i}"), "scope": "p-lib", "scope_name": "lib",
            "title": format!("Thing {i}"), "at": base + 3600.0 * f64::from(i),
        }));
    }
    m.model.answer(Ok(
        "{\"merge\": [{\"keep\": \"t-tidy11\", \"drop\": [\"t-tidy12\"]}], \"done\": [{\"id\": \"t-tidy13\", \"now\": \"released\"}]}".into(),
    ));
    m.tasks.tidy_tasks().unwrap();
    assert_eq!(
        (
            &get("t-tidy13")["status"],
            &get("t-tidy13")["now"],
            sturnus_mail::task_get("t-tidy12").is_err()
        ),
        (&json!("done"), &json!("released"), true)
    );
    // (an answer with nothing in braces: the Python's AttributeError)
    drop(m);
    drop(w2);
    let w3 = world();
    let m = made(&w3, vec![]);
    for i in 0..6 {
        task_do(
            json!({"do": "add", "who": "summary", "scope": "p-lib", "scope_name": "lib", "title": format!("T {i}"), "at": base}),
        );
    }
    m.model.answer(Ok("nothing to do".into()));
    let e = m.tasks.tidy_tasks().unwrap_err();
    assert_eq!(
        sturnus_deck::util::repr_of(&e),
        "AttributeError(\"'NoneType' object has no attribute 'group'\")"
    );
}

#[test]
fn a_session_s_tasks_are_its_project_s_else_its_workspace_s() {
    let w = world();
    let m = made(&w, vec![]);
    let (app, wkey) = (m.places.pkey("app"), m.places.wkey());
    assert_eq!(
        m.tasks
            .scope_of(&obj(json!({"project": app, "workspace": wkey}))),
        Some((app.clone(), "app".into()))
    );
    assert_eq!(
        m.tasks.scope_of(&obj(json!({"workspace": wkey}))),
        Some((wkey.clone(), "ws".into()))
    );
    assert_eq!(
        m.tasks.scope_of(&obj(json!({"project": "p-gone"}))),
        Some(("p-gone".into(), "p-gone".into()))
    ); // (a key nobody knows: its own name)
    assert_eq!(m.tasks.scope_of(&obj(json!({"project": ""}))), None);
    assert_eq!(
        m.tasks.scope_at(&w.p("ws/app/src")),
        Some((app, "app".into()))
    );
    assert_eq!(
        m.tasks.scope_at(&w.p("ws/notes")),
        Some((wkey, "ws".into()))
    );
    assert_eq!(m.tasks.scope_at("/elsewhere"), None);
    assert_eq!(m.tasks.scope_name("p-none"), Value::Null);
}

#[test]
fn the_tasks_of_a_span_are_those_ended_or_touched_in_it() {
    let _w = world();
    let base = (now() - 10.0 * DAY).floor();
    let mk = |id: &str, at: f64, status: &str| {
        task_do(
            json!({"do": "add", "who": "person", "id": id, "scope": "p-x", "title": id, "at": at}),
        );
        task_do(json!({"do": "set", "who": "person", "id": id, "status": status, "at": at}));
    };
    mk("t-span01", base, "doing");
    mk("t-span02", base + DAY, "done");
    mk("t-span03", base + 3.0 * DAY, "done");
    mk("t-span04", base - 30.0 * DAY, "done");
    let ids = |since, until| -> Vec<String> {
        tasks_between(since, until)
            .unwrap()
            .iter()
            .map(|t| t["id"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(ids(base - 1.0, base + 2.0 * DAY), ["t-span02", "t-span01"]);
    assert_eq!(ids(base + 2.0 * DAY, now()), ["t-span03"]);
    // (fixed in 0.45.1: 0 is a time like any other, the ended ones too; the Python gave the open ones only)
    assert_eq!(
        ids(0.0, now()),
        ["t-span03", "t-span02", "t-span01", "t-span04"]
    );
}

// ---------- the part as a plugin: its routes and its action on the web side ----------

#[test]
fn the_plugin_answers_the_page_and_goes_with_its_routes() {
    use sturnus_deck::access::Access;
    use sturnus_deck::tailnet::NoTailnet;
    use sturnus_deck::web::{Answer, Req, Web};
    use sturnus_kernel::{Inject, plugin_fn};

    let w = world();
    let page = w.dir.join("web");
    std::fs::create_dir_all(&page).unwrap();
    std::fs::write(page.join("index.html"), "<title>Sturnus</title>").unwrap();
    let web = Arc::new(Web::new(
        Arc::new(Access::open(&w.dir.join("access.json")).unwrap()),
        Arc::new(NoTailnet),
        page,
    ));
    let cookie = format!(
        "deck={}",
        web.access.login(&web.access.token(), "browser").0.unwrap()
    );
    let places = Arc::new(Places::new(&w));
    let app = places.pkey("app");
    let sessions = Sessions::new(places, vec![]);
    // (what the web side has to say goes on the page's line of events: the sessions' part puts that on)
    let s = sessions.clone();
    web.set_note(Arc::new(move |text, ok| s.note(text, ok)));
    task_do(
        json!({"do": "add", "who": "person", "id": "t-web01", "scope": app, "scope_name": "app", "title": "From the web"}),
    );

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .unwrap();
    rt.block_on(sturnus_kernel::run(|root| async move {
        let ask = |method: &str, path: &str, body: Option<Value>| -> Answer {
            let h = [
                ("Host", "127.0.0.1:7788"),
                ("Cookie", cookie.as_str()),
                ("X-Deck", "1"),
            ];
            let mut req = Req::new(method, path, "127.0.0.1", &h);
            req.body = body.map(|b| b.to_string().into_bytes()).unwrap_or_default();
            web.handle(&req)
        };
        let json_of =
            |a: &Answer| -> Value { serde_json::from_slice(&a.body).unwrap_or(Value::Null) };
        let (web_, sessions_) = (web.clone(), sessions.clone());
        let below = plugin_fn("below", Inject::default(), move |ctx, _| {
            ctx.provide(api::CONFIG, Arc::new(Config::load()))?;
            ctx.provide(
                api::MODELS,
                Arc::new(Arc::new(Model::default()) as Arc<dyn api::Model>),
            )?;
            ctx.provide(api::WEB, web_.clone())?;
            ctx.provide(
                api::SESSIONS,
                Arc::new(sessions_.clone() as Arc<dyn api::Sessions>),
            )?;
            ctx.provide(
                api::SUMMARIES,
                Arc::new(Arc::new(Summaries::default()) as Arc<dyn api::Summaries>),
            )?;
            Ok(())
        });
        root.plugin(&below, Value::Null)
            .unwrap()
            .settled()
            .await
            .unwrap();
        let fiber = root
            .plugin(&sturnus_deck::tasks::plugin(), Value::Null)
            .unwrap();
        fiber.settled().await.unwrap();

        let a = ask("GET", "/api/tasks", None);
        assert_eq!(a.status, 200);
        assert_eq!(json_of(&a)["tasks"][0]["id"], "t-web01");
        let a = ask("GET", "/api/tasks?q=nothing+like+it", None);
        assert_eq!(json_of(&a), json!({"ok": true, "tasks": []}));
        let a = ask("GET", "/api/task?id=t-web01", None);
        assert_eq!(
            (a.status, json_of(&a)["task"]["title"].clone()),
            (200, json!("From the web"))
        );
        let a = ask("GET", "/api/task?id=t-nope", None);
        assert_eq!(
            (a.status, json_of(&a)),
            (
                404,
                json!({"ok": false, "msg": "no task t-nope (amail task)"})
            )
        );
        let a = ask(
            "POST",
            "/api/task",
            Some(json!({"do": "add", "scope": app, "title": "Posted"})),
        );
        let got = json_of(&a);
        assert_eq!((&got["ok"], &got["msg"]), (&json!(true), &json!("记下了")));
        let a = ask(
            "POST",
            "/api/task",
            Some(json!({"do": "delete", "id": "t-web01"})),
        );
        assert_eq!(
            json_of(&a),
            json!({"ok": true, "msg": "删掉了「From the web」"})
        );
        // (the line goes on the page's events, as every action's does)
        assert_eq!(
            sessions.notes().last().cloned(),
            Some(("删掉了「From the web」".to_string(), true))
        );
        assert!(
            sessions
                .state()
                .get("tasks")
                .and_then(Value::as_array)
                .is_some_and(|t| t.len() == 1)
        );

        fiber.dispose().await;
        assert_ne!(json_of(&ask("GET", "/api/tasks", None))["ok"], json!(true));
        assert_eq!(
            json_of(&ask("POST", "/api/task", Some(json!({"do": "x"}))))["msg"],
            "不认识的操作 task"
        );
    }));
}

// ---------- the same tasks and sessions gone through by the Python and by this ----------

const SIDE: &str = r#"
import importlib.machinery, importlib.util, json, os, sys, threading, time, types


def load(name, path):
    loader = importlib.machinery.SourceFileLoader(name, path)
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader(name, loader))
    loader.exec_module(module)
    return module


S = load('sturnus', os.environ['STURNUS_PY'])
A = S.A
plan = json.load(open(sys.argv[2]))
asked, answers, notes, said = [], [], [], []
"PLACES"


def ask_model(prompt, cfg, role, **kw):
    asked.append([prompt, role])
    a = answers.pop(0)
    if isinstance(a, dict):
        raise RuntimeError(a['raise'])
    return a


S.ask_model = ask_model
d = S.Deck.__new__(S.Deck)
d.cfg = S.config()
d.reports = types.SimpleNamespace(data={})
d.sums = types.SimpleNamespace(data={}, decisions=[])
d.tasks_seen, d.tasks_kept, d.tidied = (0, []), 0, {}
d.tasks_lock, d.tasks_current, d.tasks_error = threading.Lock(), {}, ''
d.lock, d.state, d.everyone, d.matters_tasks_at = threading.Lock(), {'sessions': []}, [], 1
d.note = lambda text, ok=True: notes.append([text, ok])
say_answer = [True, {'msg': 'typed', 'how': 'type'}]


def act(what, body, lang=None):
    if what == 'say':
        said.append(body)
        return tuple(say_answer)
    return S.Deck.act(d, what, body, lang)


d.act = act


def err(e):
    return {'raised': type(e).__name__, 'words': str(e)}


out = []
for st in plan:
    S._REQ.lang = st.get('lang')
    do, r = st['do'], None
    try:
        if do == 'places':
            d.projects = Places(st['ws'], st['projects'])
        elif do == 'sessions':
            d.state['sessions'], d.everyone = st['sessions'], st['sessions']
        elif do == 'reports':
            d.reports.data, d.sums.data = st['reports'], st['sums']
        elif do == 'seed':
            r = A.task_do(st['op'])
        elif do == 'tick':
            r = {'rows': d.tasks_tick(st['sessions']), 'current': d.tasks_current}
        elif do == 'brief':
            r = d.task_brief(A.task_get(st['id']))
        elif do == 'view':
            r = d.task_view(st['id'])
        elif do == 'find':
            r = d.tasks_find(st['q'], st['scope'], st['closed'], st['archived'])
        elif do == 'scope_of':
            r = d.scope_of(st['s'])
        elif do == 'scope_at':
            r = d.scope_at(st['folder'])
        elif do == 'scope_name':
            r = d.scope_name(st['key'])
        elif do == 'say_answer':
            say_answer[:] = st['answer']
        elif do == 'act':
            ok, msg = d.act('task', st['b'])
            r = {'ok': ok, 'msg': msg, 'said': said[:], 'anew': d.matters_tasks_at == 0, 'tasks': d.state.get('tasks')}
            said.clear()
            d.matters_tasks_at = 1
        elif do == 'get':
            r = A.task_get(st['id'])
        elif do == 'tidy':
            answers[:] = st['answers']
            d.tidy_tasks()
            r = {'asked': asked[:]}
            asked.clear()
        elif do == 'sweep':
            r = list(d.tasks_sweep(st['sessions'], st['now']))
        elif do == 'between':
            r = S.tasks_between(st['since'], st['until'])
        elif do == 'meta':
            r = A.task_meta(st['key'])
        elif do == 'shown':
            r = d.task_shown(st['t'], st['live'])
    except Exception as e:
        r = err(e)
        if do == 'tidy':
            r['asked'] = asked[:]
            asked.clear()
    out.append({'r': r, 'notes': notes[:]})
    notes.clear()
print(json.dumps(out, ensure_ascii=False))
"#;

/// The plan: the same world made on both sides (a workspace with two projects, sessions, reports, tasks with fixed ids
/// and times), then every view of this part and every word of the person's, step by step.
fn plan(w: &World, base: f64) -> Vec<Value> {
    let places = Places::new(w);
    let (app, lib, wkey) = (places.pkey("app"), places.pkey("lib"), places.wkey());
    let ws = w.p("ws");
    let h = |n: f64| base + 3600.0 * n;
    let pane = json!({"mux": "zellij", "session": "work", "pane": "3"});
    let sessions = json!([
        {"id": "claude:s1", "name": "work-1", "kind": "claude", "state": "working", "cwd": format!("{ws}/app"), "project": app,
         "workspace": wkey, "loc": pane, "title": "On the login", "tool": null, "tool_at": null, "tool_end": null},
        {"id": "codex:t2", "name": "cx-2", "kind": "codex", "state": "idle", "cwd": format!("{ws}/lib"), "project": lib, "workspace": wkey,
         "title": "Notes", "tool": "AskUserQuestion", "tool_at": 5, "tool_end": 9},
        {"id": "claude:s3", "name": "old-3", "kind": "claude", "state": "gone", "title": "x"},
        {"id": "claude:s4", "name": "hid-4", "kind": "claude", "state": "waiting", "hidden": true},
        {"id": "codex:s5", "name": "cur-5", "kind": "codex", "state": "idle", "stale": true, "workspace": wkey},
        {"id": "claude:s6", "name": "ask-6", "kind": "claude", "state": "working", "tool": "AskUserQuestion", "tool_at": 9, "tool_end": 5},
    ]);
    let mut p = vec![
        json!({"do": "places", "ws": ws, "projects": places.projects}),
        json!({"do": "sessions", "sessions": sessions}),
        json!({"do": "reports", "reports": {
            "claude:s1": {"name": "work-1", "kind": "claude", "at": h(30.0),
                          "r": {"goal": "Login fixes", "now": "half", "next": ["tests", "docs"],
                                "decisions": [{"what": "use a token", "by": "user"}, {"what": "keep the form", "by": "agent"}],
                                "refs": ["src/login.rs"]}},
            "claude:gone1": {"name": "old-1", "kind": "claude", "at": h(-80.0), "r": {"goal": "Library cleanup", "now": "done", "next": ["more"]}},
            "claude:gone2": {"name": "old-2", "kind": "claude", "at": h(40.0), "r": {"goal": "Recent and open", "now": "mid", "next": ["finish"]}},
            "codex:nowhere": {"name": "cx", "kind": "codex", "at": h(-80.0), "r": {"goal": "Lost"}},
            "claude:empty": {"name": "e", "kind": "claude", "at": h(-80.0), "r": {}},
        }, "sums": {"claude:s1": {"title": "The login, as summed up"}, "claude:gone1": {"title": ""}}}),
    ];
    let seed = |op: Value| json!({"do": "seed", "op": op});
    let link = |id: &str, name: &str, sid: &str, at: f64| {
        seed(
            json!({"do": "set", "who": name, "id": id, "session": {"name": name, "sid": sid, "kind": sid.split(':').next()}, "at": at}),
        )
    };
    p.extend([
        seed(json!({"do": "add", "who": "person", "id": "t-seed01", "scope": app, "scope_name": "app", "title": "Login page", "now": "half done", "next": "tests", "at": h(1.0)})),
        seed(json!({"do": "set", "who": "summary", "id": "t-seed01", "status": "doing",
                    "decisions": [{"topic": "auth", "what": "a token", "by": "user"}, {"what": "no cookies", "by": "agent"}, {"what": "short"}],
                    "results": ["src/a.rs", "src/b.rs"], "at": h(1.5)})),
        link("t-seed01", "work-1", "claude:s1", h(2.0)),
        link("t-seed01", "cx-2", "codex:t2", h(3.0)),
        link("t-seed01", "hid-4", "claude:s4", h(3.5)),
        seed(json!({"do": "add", "who": "person", "id": "t-seed02", "scope": app, "scope_name": "app", "title": "Docs", "at": h(4.0)})),
        seed(json!({"do": "set", "who": "summary", "id": "t-seed02", "status": "waiting", "at": h(4.5)})),
        link("t-seed02", "old-3", "claude:s3", h(5.0)),
        seed(json!({"do": "add", "who": "person", "id": "t-seed03", "scope": app, "scope_name": "app", "title": "Refactor", "at": h(6.0)})),
        link("t-seed03", "work-1", "claude:s1", h(7.0)),
        link("t-seed03", "ask-6", "claude:s6", h(7.5)),
        seed(json!({"do": "add", "who": "person", "id": "t-seed04", "scope": app, "scope_name": "app", "title": "Shipped long ago", "at": h(-300.0)})),
        seed(json!({"do": "set", "who": "person", "id": "t-seed04", "status": "done", "at": h(-290.0)})),
        seed(json!({"do": "add", "who": "person", "id": "t-seed05", "scope": app, "scope_name": "app", "title": "Some day", "at": h(8.0)})),
        seed(json!({"do": "set", "who": "person", "id": "t-seed05", "status": "backlog", "at": h(8.5)})),
        seed(json!({"do": "add", "who": "summary", "id": "t-seed06", "scope": wkey, "scope_name": "ws", "title": "Workspace chores", "at": h(9.0)})),
        link("t-seed06", "cur-5", "codex:s5", h(9.5)),
        seed(json!({"do": "add", "who": "summary", "id": "t-seed07", "scope": app, "scope_name": "app", "title": "Waited long", "at": h(-200.0)})),
        seed(json!({"do": "set", "who": "summary", "id": "t-seed07", "status": "waiting", "at": h(-200.0)})),
        seed(json!({"do": "add", "who": "summary", "id": "t-seed08", "scope": app, "scope_name": "app", "title": "Ended recently", "at": h(10.0)})),
        seed(json!({"do": "set", "who": "summary", "id": "t-seed08", "status": "dropped", "at": h(10.5)})),
    ]);
    // (two tasks a session was put on at the same moment: the one listed later, the older, is the one it is on)
    p.extend([
        seed(json!({"do": "add", "who": "person", "id": "t-seed09", "scope": lib, "scope_name": "lib", "title": "Tie one", "at": h(19.0)})),
        seed(json!({"do": "add", "who": "person", "id": "t-seed10", "scope": lib, "scope_name": "lib", "title": "Tie two", "at": h(19.0)})),
        link("t-seed09", "cx-2", "codex:t2", h(20.0)),
        link("t-seed10", "cx-2", "codex:t2", h(20.0)),
        seed(json!({"do": "set", "who": "person", "id": "t-seed10", "now": "touched after", "at": h(21.0)})),
    ]);
    for i in 0..7 {
        p.push(seed(json!({
            "do": "add", "who": "summary", "id": format!("t-tidy0{i}"), "scope": lib, "scope_name": "lib",
            "title": format!("Lib thing {i}"), "now": if i == 3 { "released already" } else { "" },
            "next": if i == 4 { "x".repeat(100) } else { String::new() }, "at": h(11.0 + f64::from(i)),
        })));
    }
    let s = sessions.as_array().unwrap().clone();
    p.extend([
        // (the first tick: the store trimmed, the reports brought in, the long-untouched tidied)
        json!({"do": "tick", "sessions": s}),
        json!({"do": "tick", "sessions": s}),
        json!({"do": "tick", "sessions": s[..2]}),
        json!({"do": "meta", "key": "imported"}),
        json!({"do": "brief", "id": "t-seed01"}),
        json!({"do": "brief", "id": "t-seed03"}),
        json!({"do": "brief", "id": "t-seed01", "lang": "en"}),
        json!({"do": "view", "id": "t-seed01"}),
        json!({"do": "view", "id": "t-seed02"}),
        json!({"do": "view", "id": "t-nope"}),
        json!({"do": "view", "id": ""}),
        json!({"do": "find", "q": "", "scope": "", "closed": false, "archived": false}),
        json!({"do": "find", "q": "Login", "scope": "", "closed": false, "archived": false}),
        json!({"do": "find", "q": "", "scope": app, "closed": true, "archived": false}),
        json!({"do": "find", "q": "", "scope": "", "closed": false, "archived": true}),
        json!({"do": "find", "q": "long ago", "scope": "", "closed": false, "archived": false}),
        json!({"do": "scope_of", "s": {"project": app, "workspace": wkey}}),
        json!({"do": "scope_of", "s": {"workspace": wkey}}),
        json!({"do": "scope_of", "s": {"project": "p-gone"}}),
        json!({"do": "scope_of", "s": {}}),
        json!({"do": "scope_at", "folder": format!("{ws}/app/src")}),
        json!({"do": "scope_at", "folder": format!("{ws}/notes")}),
        json!({"do": "scope_at", "folder": "/elsewhere"}),
        json!({"do": "scope_name", "key": lib}),
        json!({"do": "scope_name", "key": wkey}),
        json!({"do": "scope_name", "key": "p-none"}),
        json!({"do": "shown", "t": {"status": "todo"}, "live": [s[1]]}),
        json!({"do": "shown", "t": {"status": "doing"}, "live": [s[5]]}),
        json!({"do": "shown", "t": {"status": "dropped"}, "live": [s[0]]}),
    ]);
    let act = |b: Value| json!({"do": "act", "b": b});
    let act_en = |b: Value| json!({"do": "act", "b": b, "lang": "en"});
    let get = |id: &str| json!({"do": "get", "id": id});
    p.extend([
        act(json!({"do": "add", "scope": "", "title": "x"})),
        act_en(json!({"do": "add", "scope": app, "title": "  "})),
        act(json!({"do": "add", "scope": app, "title": "New from the page", "now": "n", "next": "x", "sid": "claude:s1"})),
        act(json!({"do": "add", "scope": wkey, "title": "On the workspace"})),
        act(json!({"do": "set", "id": "t-seed05", "status": "doing", "now": "moving", "title": null})),
        get("t-seed05"),
        act(json!({"do": "archive", "id": "t-seed05"})),
        act_en(json!({"do": "unarchive", "id": "t-seed05"})),
        // (fixed in 0.45.1: those changed are counted, not the ids asked)
        {
            let mut x = act(json!({"do": "aside", "ids": ["t-seed01", "t-nope", 5]}));
            x["level"] = json!(["/r/msg/n", "/r/msg/msg"]);
            x
        },
        act_en(json!({"do": "archive", "ids": ["t-seed02", "t-seed03"]})),
        act(json!({"do": "unarchive", "ids": ["t-seed02"]})),
        act(json!({"do": "unlink", "id": "t-seed01", "name": "cx-2"})),
        get("t-seed01"),
        act(json!({"do": "link", "id": "t-seed02", "sid": "codex:t2"})),
        act(json!({"do": "link", "id": "t-seed03", "sid": "nobody"})),
        act_en(json!({"do": "link", "id": "t-seed05", "sid": "claude:s1"})),
        act(json!({"do": "give", "id": "t-seed02", "sid": "claude:s1"})),
        get("t-seed02"),
        json!({"do": "say_answer", "answer": [false, "work-1 停在一个授权或选择提示上"]}),
        act(json!({"do": "give", "id": "t-seed05", "sid": "claude:s1"})),
        act(json!({"do": "delete", "id": "t-seed06"})),
        act(json!({"do": "set", "id": "t-seed01", "status": "nonsense"})),
        act(json!({"do": "frobnicate", "id": "t-seed01"})),
        act(json!({"do": "set", "id": "t-nope"})),
        act(json!({"do": "set", "id": "t-seed"})),
        get("t-seed06"),
        json!({"do": "tick", "sessions": s}),
        // (the list of the project most lately touched first, then the other: one list a time)
        json!({"do": "tidy", "answers": ["{\"merge\": [], \"done\": []}"]}),
        json!({"do": "tidy", "answers": ["Here: {\"merge\": [{\"keep\": \"t-tidy01\", \"drop\": [\"t-tidy02\", \"t-other\", 3]}, {\"keep\": \"t-none\", \"drop\": []}, \"x\"], \"done\": [{\"id\": \"t-tidy03\", \"now\": \"released, it says\"}, {\"id\": 7}]} and some words"]}),
        get("t-tidy01"),
        get("t-tidy02"),
        get("t-tidy03"),
        json!({"do": "tidy", "answers": ["{}"]}),
        json!({"do": "sweep", "sessions": s, "now": h(24.0 * 40.0)}),
        json!({"do": "between", "since": h(-1.0), "until": h(12.0)}),
        // (fixed in 0.45.1: from 0, the ended ones too; the Python gave the open ones only)
        json!({"do": "between", "since": 0.0, "until": h(12.0), "level": ["/r"]}),
        json!({"do": "tick", "sessions": s}),
    ]);
    p
}

/// The same plan, gone through by this part.
fn rust_side(w: &World, plan: &[Value]) -> Vec<Value> {
    let m = made(w, vec![]);
    let mut places: Option<Arc<Places>> = None;
    let mut sessions_now: Vec<Obj> = vec![];
    let err = |e: anyhow::Error| -> Value {
        let name = if sturnus_mail::is_value_error(&e) {
            "ValueError".to_string()
        } else {
            sturnus_store::py::name_of(&e)
        };
        json!({"raised": name, "words": py::str_of(&e)})
    };
    let rows = |v: Vec<Obj>| Value::Array(v.into_iter().map(Value::Object).collect());
    let mut out = vec![];
    let mut tasks = m.tasks.clone();
    let mut sessions = m.sessions.clone();
    for st in plan {
        let lang = (st["lang"] == "en").then_some(Lang::En);
        let r = with_lang(lang, || -> Value {
            let list = |k: &str| -> Vec<Obj> {
                st[k]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|x| x.as_object().unwrap().clone())
                    .collect()
            };
            match st["do"].as_str().unwrap() {
                "places" => {
                    // (the part made anew over the workspace the plan names)
                    let pl = Arc::new(Places::new(w));
                    sessions = Sessions::new(pl.clone(), sessions_now.clone());
                    *sessions.say_answer.lock().unwrap() =
                        (true, json!({"msg": "typed", "how": "type"}));
                    tasks = Arc::new(Tasks::new(With {
                        cfg: Arc::new(Config::load()),
                        model: m.model.clone(),
                        sessions: sessions.clone(),
                        summaries: m.summaries.clone(),
                    }));
                    tasks
                        .matters
                        .set(Some(m.matters.clone() as Arc<dyn api::Matters>));
                    places = Some(pl);
                    Value::Null
                }
                "sessions" => {
                    sessions_now = list("sessions");
                    sessions.set(sessions_now.clone());
                    Value::Null
                }
                "reports" => {
                    *m.summaries.reports.data.lock().unwrap() =
                        st["reports"].as_object().unwrap().clone();
                    *m.summaries.sums.data.lock().unwrap() =
                        st["sums"].as_object().unwrap().clone();
                    Value::Null
                }
                "seed" => match sturnus_mail::task_do(st["op"].clone()) {
                    Ok(id) => json!(id),
                    Err(e) => err(e),
                },
                "tick" => {
                    let r = tasks.tasks_tick(&list("sessions"));
                    json!({"rows": rows(r), "current": tasks.tasks_current()})
                }
                "brief" => match sturnus_mail::task_get(st["id"].as_str().unwrap()) {
                    Ok(t) => json!(tasks.task_brief(&t)),
                    Err(e) => err(e),
                },
                "view" => match tasks.task_view(st["id"].as_str().unwrap()) {
                    Ok(v) => Value::Object(v),
                    Err(e) => err(e),
                },
                "find" => Value::Object(
                    tasks
                        .tasks_find(
                            st["q"].as_str().unwrap(),
                            st["scope"].as_str().unwrap(),
                            st["closed"] == true,
                            st["archived"] == true,
                        )
                        .unwrap(),
                ),
                "scope_of" => json!(tasks.scope_of(st["s"].as_object().unwrap())),
                "scope_at" => json!(tasks.scope_at(st["folder"].as_str().unwrap())),
                "scope_name" => tasks.scope_name(st["key"].as_str().unwrap()),
                "say_answer" => {
                    let a = st["answer"].as_array().unwrap();
                    *sessions.say_answer.lock().unwrap() = (a[0] == true, a[1].clone());
                    Value::Null
                }
                "act" => {
                    let done = tasks.act_task(st["b"].as_object().unwrap()).unwrap();
                    let a = p16::answer(&done);
                    // (a brief given is said to the sessions' `say` as Sturnus's, which the Python never said: checked
                    // here, and left out of what is compared)
                    let said: Vec<Value> = sessions
                        .said
                        .lock()
                        .unwrap()
                        .drain(..)
                        .map(|mut b| {
                            if let Some(o) = b.shift_remove(sturnus_deck::sessions::SAID_KEY) {
                                let o = sturnus_deck::deck_said::Offer::of_json(&o).unwrap();
                                assert_eq!(
                                    o.judge(b["text"].as_str().unwrap()),
                                    Some(sturnus_deck::deck_said::Kind::Task)
                                );
                            }
                            Value::Object(b)
                        })
                        .collect();
                    let anew = std::mem::take(&mut *m.matters.anew.lock().unwrap()) > 0;
                    let msg = a.get("msg").cloned().unwrap_or(Value::Null);
                    // (`(ok, msg)` as the Python's act gives it: a line, or the data without `ok`)
                    let msg = match &done.1 {
                        sturnus_deck::web::Reply::Msg(_) => msg,
                        sturnus_deck::web::Reply::Data(d) => Value::Object(d.clone()),
                    };
                    json!({"ok": a["ok"], "msg": msg, "said": said, "anew": anew,
                           "tasks": sessions.state().get("tasks").cloned().unwrap_or(Value::Null)})
                }
                "get" => match sturnus_mail::task_get(st["id"].as_str().unwrap()) {
                    Ok(t) => Value::Object(t),
                    Err(e) => err(e),
                },
                "tidy" => {
                    for a in st["answers"].as_array().unwrap() {
                        m.model.answer(Ok(a.as_str().unwrap().to_string()));
                    }
                    let r = tasks.tidy_tasks();
                    let asked: Vec<Value> = m
                        .model
                        .asked
                        .lock()
                        .unwrap()
                        .drain(..)
                        .map(|(p, r)| json!([p, r]))
                        .collect();
                    m.model.answers.lock().unwrap().clear();
                    match r {
                        Ok(()) => json!({"asked": asked}),
                        Err(e) => {
                            let mut v = err(e);
                            v["asked"] = json!(asked);
                            v
                        }
                    }
                }
                "sweep" => {
                    let (a, b) = tasks
                        .tasks_sweep(&list("sessions"), st["now"].as_f64())
                        .unwrap();
                    json!([a, b])
                }
                "between" => rows(
                    tasks_between(st["since"].as_f64().unwrap(), st["until"].as_f64().unwrap())
                        .unwrap(),
                ),
                "meta" => {
                    json!(sturnus_mail::task_meta(st["key"].as_str().unwrap(), None).unwrap())
                }
                "shown" => {
                    let live = list("live");
                    let live: Vec<&Obj> = live.iter().collect();
                    json!(task_shown(st["t"].as_object().unwrap(), &live))
                }
                other => panic!("no step {other}"),
            }
        });
        let notes: Vec<Value> = sessions
            .notes
            .lock()
            .unwrap()
            .drain(..)
            .map(|(t, ok)| json!([t, ok]))
            .collect();
        out.push(json!({"r": r, "notes": notes}));
    }
    drop(places);
    out
}

/// A world for one side: the conversation file of a session that ended, the folders of the workspace.
fn fixture(w: &World) {
    let proj = w.dir.join("home/.claude/projects/-ws-lib");
    std::fs::create_dir_all(&proj).unwrap();
    std::fs::write(
        proj.join("gone1.jsonl"),
        json!({"type": "user", "cwd": w.p("ws/lib"), "message": {"content": "hi"}}).to_string()
            + "\n",
    )
    .unwrap();
    std::fs::write(
        proj.join("gone2.jsonl"),
        json!({"type": "user", "cwd": w.p("ws/notes"), "message": {"content": "hi"}}).to_string()
            + "\n",
    )
    .unwrap();
    // (a change a sandbox left for the store: applied by the first tick)
    let ops = w.dir.join("mail/task-ops");
    std::fs::create_dir_all(&ops).unwrap();
    std::fs::write(
        ops.join("1-a.json"),
        json!({"do": "add", "who": "work-1", "id": "t-5a0d01", "scope": "p-sandbox", "title": "From a sandbox", "at": 1000.5}).to_string(),
    )
    .unwrap();
}

#[test]
fn the_same_tasks_gone_through_by_the_python_and_by_this() {
    // (the Python side first, in a world of its own; then this side in another, made the same way: the paths the
    // two are given differ, so each side's plan is its own world's, and what they give is compared with each world's
    // folder named the same)
    // (every time the plan gives lies days from now, and half an hour off the hour: what is counted in hours ago or
    // days ago is the same on both sides, a moment apart)
    let base = (now() - 2.0 * DAY).floor() - 1800.0 + 0.25;
    let py_world = world();
    fixture(&py_world);
    let py_plan = plan(&py_world, base);
    let plan_file = py_world.dir.join("plan.json");
    std::fs::write(&plan_file, py::dumps(&json!(py_plan), true)).unwrap();
    let side = SIDE.replace("\"PLACES\"", p16::PLACES_PY);
    let py_side = p16::python(
        &py_world.dir,
        &side,
        &[&plan_file.to_string_lossy()],
        &py_world.env(),
    );
    let py_dir = py_world.dir.to_string_lossy().into_owned();
    let py_ws_keys = [
        sturnus_mail::key_of("p", &py_world.p("ws/app")),
        sturnus_mail::key_of("p", &py_world.p("ws/lib")),
        sturnus_mail::key_of("w", &py_world.p("ws")),
    ];
    drop(py_world);

    let w = world();
    fixture(&w);
    let plan = plan(&w, base);
    let rust = rust_side(&w, &plan);
    let keys = [
        sturnus_mail::key_of("p", &w.p("ws/app")),
        sturnus_mail::key_of("p", &w.p("ws/lib")),
        sturnus_mail::key_of("w", &w.p("ws")),
    ];
    // (each world's folder and keys under one name)
    let mut py_text = py_side.replace(&py_dir, "<world>");
    for (k, name) in py_ws_keys.iter().zip(["<app>", "<lib>", "<ws>"]) {
        py_text = py_text.replace(k.as_str(), name);
    }
    let mut rust_text =
        py::dumps(&json!(rust), false).replace(&*w.dir.to_string_lossy(), "<world>");
    for (k, name) in keys.iter().zip(["<app>", "<lib>", "<ws>"]) {
        rust_text = rust_text.replace(k.as_str(), name);
    }
    let rust: Vec<Value> = py::loads(&rust_text).unwrap().as_array().unwrap().clone();
    p16::same(&plan, &py_text, &rust);
    // (and the steps reached what they were for: the Python's side is the measure, so it is asked)
    let got = py::loads(&py_text).unwrap();
    let step = |i: usize| got[i]["r"].clone();
    let at = |what: &str| plan.iter().position(|s| s["do"] == what).unwrap();
    let first_tick = step(at("tick"));
    assert!(
        first_tick["rows"].as_array().unwrap().len() >= 10,
        "{first_tick}"
    );
    assert!(
        got[at("tick")]["notes"][0][0]
            .as_str()
            .unwrap()
            .starts_with("任务整理："),
        "the first tick tidied: {}",
        got[at("tick")]
    );
    let tidy = step(at("tidy"));
    assert_eq!(tidy["asked"].as_array().unwrap().len(), 1, "{tidy}");
    let lib = step(at("tidy") + 1);
    assert!(
        lib["asked"][0][0].as_str().unwrap().contains("「lib」"),
        "{lib}"
    );
}

// ---------- the faults the Python had here, put right in 0.45.1 ----------

/// porting.md, "The tasks and the queue (brief 16)": what was kept as the Python had it, and is put right.
mod fixed_in_0451 {
    use super::*;

    #[test]
    fn a_tidying_answer_followed_by_more_words_holding_a_brace_is_read() {
        // (good JSON, then words that hold a '}': the Python's greedy `\{.*\}` took both for one text, and the
        // tidying failed with "Extra data")
        let w = world();
        let m = made(&w, vec![]);
        let base = (now() - 2.0 * DAY).floor() - 1800.0;
        for i in 0..6 {
            task_do(json!({
                "do": "add", "who": "summary", "id": format!("t-tidy2{i}"), "scope": "p-lib", "scope_name": "lib",
                "title": format!("Thing {i}"), "at": base + 3600.0 * f64::from(i),
            }));
        }
        m.model.answer(Ok(
            "{\"merge\": [], \"done\": [{\"id\": \"t-tidy23\", \"now\": \"released\"}]}\n（格式：{merge, done}）".into(),
        ));
        m.tasks.tidy_tasks().unwrap();
        assert_eq!(get("t-tidy23")["status"], json!("done"));
    }

    #[test]
    fn several_at_once_counts_those_changed() {
        // (the Python counted the ids asked: one not there, deleted, or already so, was counted too)
        let w = world();
        let m = made(&w, vec![]);
        let app = m.places.pkey("app");
        let add = |t: &str| {
            task_do(
                json!({"do": "add", "who": "person", "scope": app, "scope_name": "app", "title": t}),
            )
        };
        let (a, b, c, d) = (add("A"), add("B"), add("C"), add("D"));
        task_do(json!({"do": "set", "who": "person", "id": b, "status": "backlog"}));
        task_do(json!({"do": "delete", "who": "person", "id": c}));
        task_do(json!({"do": "archive", "who": "person", "id": d}));
        assert_eq!(
            act(&m, json!({"do": "aside", "ids": [a, b, c, "t-nope", 5]})),
            (true, "1 件移到搁置".into())
        );
        assert_eq!(get(&a)["status"], "backlog");
        let done = m
            .tasks
            .act_task(&obj(json!({"do": "archive", "ids": [a, b, c, d]})))
            .unwrap();
        assert_eq!(
            (p16::answer(&done)["n"].clone(), line(&done).1),
            (json!(2), "归档了 2 件".into())
        );
        assert_eq!(
            with_lang(Some(Lang::En), || act(
                &m,
                json!({"do": "unarchive", "ids": [a, d, "t-nope"]})
            )),
            (true, "2 brought back".into())
        );
        assert!(!py::truthy(&get(&d)["archived"]));
        // (none there: none counted, and the store asked nothing it cannot answer)
        assert_eq!(
            act(&m, json!({"do": "archive", "ids": ["t-nope"]})),
            (true, "归档了 0 件".into())
        );
    }

    #[test]
    fn a_report_with_neither_a_title_nor_a_goal_is_passed_over_and_the_import_noted() {
        let w = world();
        let ws = w.p("ws");
        let app = sturnus_mail::key_of("p", &format!("{ws}/app"));
        let ss: Vec<Obj> = (1..=3)
            .map(|i| {
                session(json!({"id": format!("claude:s{i}"), "name": format!("work-{i}"), "cwd": format!("{ws}/app"), "project": app, "state": "working"}))
            })
            .collect();
        let m = made(&w, ss.clone());
        *m.summaries.reports.data.lock().unwrap() = obj(json!({
            "claude:s1": {"name": "work-1", "kind": "claude", "at": now() - 60.0, "r": {"goal": "First", "now": "half", "next": ["more"]}},
            "claude:s2": {"name": "work-2", "kind": "claude", "at": now() - 60.0, "r": {"goal": "  ", "now": "something", "next": ["x"]}},
            "claude:s3": {"name": "work-3", "kind": "claude", "at": now() - 60.0, "r": {"goal": "Third", "now": "begun"}},
        }));
        // (the Python: ValueError('a task needs a title') at the second, `imported` never noted, and every hour the
        // first written again over what was changed since)
        m.tasks.import_tasks(&ss).unwrap();
        assert_eq!(
            sturnus_mail::task_meta("imported", None)
                .unwrap()
                .as_deref(),
            Some("1")
        );
        let mut titles: Vec<String> =
            sturnus_mail::tasks_query(None, Closed::All, None, 50, 5.0, None)
                .unwrap()
                .iter()
                .map(|t| py::py_str(&t["title"]))
                .collect();
        titles.sort();
        assert_eq!(titles, ["First", "Third"]);
    }
}
