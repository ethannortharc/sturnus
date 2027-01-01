//! What the machine's figures are made of: the system's own numbers read and counted, how a session's processes are
//! told from others, the lines over the day, and how little is looked at however often one asks.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use sturnus_machine::routes::own;
use sturnus_machine::sys::{self, Disk, Mem, Proc, Reading, Ticks, linux};
use sturnus_machine::who::{Look, NAMED, key, who};
use sturnus_machine::{DAY, EVERY, Machine, POINTS, Point, disk_level, mem_level, points, share};

const GB: u64 = 1_000_000_000;

fn proc(pid: i64, parent: i64, name: &str, mem: u64, cpu: u64) -> Proc {
    Proc {
        pid,
        parent,
        name: name.into(),
        began: 100.0 + pid as f64,
        mem,
        cpu,
    }
}

#[test]
fn a_session_counts_with_all_it_started_and_a_session_under_a_session_as_itself() {
    let ids = [
        ("claude:a".to_string(), 10),
        ("claude:b".to_string(), 20),
        ("claude:gone".to_string(), 77),
    ];
    let procs = [
        proc(1, 0, "launchd", 1, 0),
        proc(2, 1, "deck", 50, 5),
        proc(3, 2, "git", 7, 1),
        proc(10, 5, "claude", 100, 10),
        proc(11, 10, "zsh", 10, 1),
        proc(12, 11, "node", 1000, 50),
        // (a session started from the first one's shell, and what it runs)
        proc(20, 11, "claude", 200, 20),
        proc(21, 20, "cargo", 3000, 400),
        proc(5, 1, "Terminal", 30, 2),
        proc(30, 1, "Browser", 400, 7),
        proc(31, 30, "Browser", 500, 8),
        // (one whose starter is not to be read, and two that name each other)
        proc(40, 39, "Browser", 1, 0),
        proc(50, 51, "loop", 2, 0),
        proc(51, 50, "loop", 2, 0),
    ];
    let w = who(&procs, &ids, 2, None);
    let of = |l: &[(String, sturnus_machine::who::Sum)]| -> Vec<(String, u64, u64)> {
        l.iter().map(|(k, s)| (k.clone(), s.mem, s.n)).collect()
    };
    assert_eq!(
        of(&w.sessions),
        [("claude:b".into(), 3200, 2), ("claude:a".into(), 1110, 3)],
        "the one that holds the most first; one with no process left out"
    );
    assert_eq!((w.own.mem, w.own.n), (57, 2));
    assert_eq!(
        of(&w.others),
        [
            ("Browser".into(), 901, 3),
            ("Terminal".into(), 30, 1),
            ("loop".into(), 4, 2),
            ("launchd".into(), 1, 1)
        ]
    );
    assert_eq!(w.more.n, 0);
    let all: u64 = procs.iter().map(|p| p.mem).sum();
    let counted = w.sessions.iter().chain(&w.others).map(|(_, s)| s.mem);
    assert_eq!(
        counted.sum::<u64>() + w.own.mem,
        all,
        "each process counted once"
    );
}

#[test]
fn the_processor_is_counted_from_the_look_before_and_a_number_used_again_is_another_process() {
    let was = [
        proc(10, 1, "claude", 1, 1_000),
        proc(11, 10, "cargo", 1, 900),
    ];
    let before = Look {
        at: 9_000.0,
        times: was.iter().map(|p| (key(p), p.cpu)).collect(),
    };
    let mut again = proc(11, 10, "cargo", 1, 40);
    again.began = 9_999.0; // (its number was another's before)
    let now = [
        proc(10, 1, "claude", 1, 1_500),
        again,
        // (one that is older than the look before and was missed by it: what it has had is not all of these seconds)
        proc(12, 1, "Browser", 1, 180_000),
    ];
    let ids = [("claude:a".to_string(), 10)];
    let w = who(&now, &ids, 2, Some(&before));
    assert_eq!(w.sessions[0].1.cpu, 500 + 40);
    // (of the machine's whole time since, all its processors together, in hundredths of it to one place)
    assert_eq!(w.json(Some(5_400.0))["sessions"][0]["cpu"], json!(10.0));
    assert_eq!(w.json(Some(5_400.0))["others"][0]["cpu"], json!(0.0));
    assert_eq!(w.json(None)["sessions"][0]["cpu"], Value::Null);
}

/// Codex's sessions have one service in common, which does the work of all of them; each has a window of its own.
#[test]
fn a_process_several_sessions_name_is_no_one_s_whichever_comes_first() {
    let mut ids = vec![
        ("codex:a".to_string(), 10),
        ("codex:a".to_string(), 50),
        ("codex:b".to_string(), 20),
        ("codex:b".to_string(), 50),
    ];
    let procs = [
        proc(10, 5, "codex", 100, 0),
        proc(20, 5, "codex", 200, 0),
        proc(50, 1, "Codex service", 1000, 0),
        proc(51, 50, "cargo", 3000, 0),
        proc(60, 1, "cargo", 5, 0),
    ];
    for _ in 0..2 {
        let w = who(&procs, &ids, 2, None);
        let of = |l: &[(String, sturnus_machine::who::Sum)], id: &str| {
            l.iter().find(|(x, _)| x == id).map(|(_, s)| (s.mem, s.n))
        };
        assert_eq!(of(&w.sessions, "codex:a"), Some((100, 1)));
        assert_eq!(of(&w.sessions, "codex:b"), Some((200, 1)));
        // (with all it started, under its own name)
        assert_eq!(of(&w.others, "Codex service"), Some((4000, 2)));
        assert_eq!(of(&w.others, "cargo"), Some((5, 1)));
        assert!(w.shared && w.json(None)["shared"] == json!(true));
        ids.reverse();
    }
    // (two with no window of their own, only the service: they run, and what each uses is not told)
    let bare = [("codex:a".to_string(), 50), ("codex:b".to_string(), 50)];
    let w = who(&procs, &bare, 2, None);
    assert_eq!(
        w.sessions,
        [
            ("codex:a".to_string(), Default::default()),
            ("codex:b".to_string(), Default::default())
        ]
    );
    assert!(w.shared);
    // (missed by this look, while what it started was seen: still no one's, whoever comes first)
    let missed: Vec<Proc> = procs.iter().filter(|p| p.pid != 50).cloned().collect();
    for ids in [bare.to_vec(), bare.iter().rev().cloned().collect()] {
        let w = who(&missed, &ids, 2, None);
        assert!(w.sessions.is_empty(), "{:?}", w.sessions);
        assert!(w.others.iter().any(|(n, s)| n == "cargo" && s.n == 2));
    }
    // (a service that is not there any more is nobody's)
    let late = [("codex:a".to_string(), 77), ("codex:b".to_string(), 77)];
    let w = who(&procs, &late, 2, None);
    assert!(w.sessions.is_empty() && !w.shared);
    // (the only session of the service: its work is that session's)
    let one = who(&procs, &ids[..2], 2, None);
    assert!(!one.shared && one.others.iter().all(|(n, _)| n != "Codex service"));
    assert_eq!(one.sessions[0].1.n, 3);
}

#[test]
fn a_session_that_is_over_or_a_sub_agent_has_no_process_of_its_own() {
    let runs = |kind: &str, pid: i64| match pid {
        10 => kind == "claude",
        11 | 50 => kind == "codex",
        _ => false,
    };
    let row = |v: Value| own(v.as_object().unwrap(), &runs);
    assert_eq!(
        row(
            json!({"id": "codex:a", "kind": "codex", "pid": 50, "window_pid": 11, "state": "working"})
        ),
        [("codex:a".to_string(), 11), ("codex:a".to_string(), 50)]
    );
    // (its agent gone without a word, and the number another program's since: that is not the session's. What is still
    // its own stays)
    assert_eq!(
        row(
            json!({"id": "codex:a", "kind": "codex", "pid": 50, "window_pid": 12, "state": "idle"})
        ),
        [("codex:a".to_string(), 50)]
    );
    assert!(
        row(json!({"id": "claude:a", "kind": "claude", "pid": 12, "state": "idle"})).is_empty()
    );
    assert!(
        row(json!({"id": "claude:a", "kind": "claude", "pid": 99, "state": "idle"})).is_empty()
    );
    assert_eq!(
        row(json!({"id": "claude:a", "pid": 10, "window_pid": 10, "state": "idle", "sub": ""})),
        [("claude:a".to_string(), 10)]
    );
    for none in [
        json!({"id": "claude:a", "pid": 10, "state": "gone"}),
        json!({"id": "claude:a", "pid": 10, "state": "ended"}),
        json!({"id": "codex:s", "pid": 50, "state": "working", "sub": "a reader"}),
        json!({"id": "claude:a", "pid": null, "state": "idle"}),
        json!({"id": "claude:a", "pid": 1, "state": "idle"}),
        json!({"pid": 10, "state": "idle"}),
    ] {
        assert!(row(none.clone()).is_empty(), "{none}");
    }
}

#[test]
fn an_agent_is_told_by_its_name_a_version_s_or_the_program_a_runtime_is_at() {
    let runs = |kind: &str, name: &str, line: &[&str]| {
        let line = line.iter().map(|x| x.to_string()).collect();
        sturnus_machine::routes::runs(kind, name, move || Some(line))
    };
    let npm = "/usr/local/lib/node_modules/@anthropic-ai/claude-code/cli.js";
    assert!(runs("claude", "claude", &[]) && runs("codex", "codex", &[]));
    // (Claude Code's program lies in a file named by its version, and Linux says that name)
    assert!(runs("claude", "2.1.178", &["/a/claude/versions/2.1.178"]));
    assert!(!runs("codex", "2.1.178", &[]) && !runs("claude", "2178", &[]));
    assert!(runs("claude", "node", &["node", npm, "--resume"]));
    // (another program that has the number by now, also one with such a word on its line)
    assert!(!runs("claude", "node", &["node", "/w/server.js"]));
    assert!(!runs("codex", "node", &["node", npm]));
    assert!(!runs("claude", "vim", &["vim", "/w/claude/notes.md"]));
    assert!(!runs("claude", "Browser", &[]) && !runs("claude", "", &[]));
}

#[test]
fn the_programs_past_the_first_dozen_are_counted_together() {
    let procs: Vec<Proc> = (0..40)
        .map(|i| proc(100 + i, 1, &format!("p{i:02}"), 1_000 - i as u64, 0))
        .collect();
    let w = who(&procs, &[], 2, None);
    assert_eq!((w.others.len(), w.more.n), (NAMED, 40 - NAMED as u64));
    assert_eq!(w.others[0].0, "p00");
    let all: u64 = procs.iter().map(|p| p.mem).sum();
    assert_eq!(
        w.others.iter().map(|(_, s)| s.mem).sum::<u64>() + w.more.mem,
        all
    );
    let long = who(&[proc(9, 1, &"名".repeat(300), 1, 0)], &[], 2, None);
    assert_eq!(long.others[0].0.chars().count(), 60);
}

#[test]
fn an_app_s_helpers_are_the_app() {
    let of = sys::app_of;
    assert_eq!(
        of(
            "/Applications/A b.app/Contents/Frameworks/X.framework/Helpers/A b Helper.app/Contents/MacOS/h"
        ),
        Some("A b")
    );
    assert_eq!(of("/usr/bin/git"), None);
    assert_eq!(of("/x/.app/y"), None);
    assert_eq!(of(""), None);
}

#[test]
fn the_share_of_the_processor_is_of_the_time_between_and_unknown_when_the_count_began_again() {
    let t = |work, all| Ticks { work, all };
    assert_eq!(share(t(10, 100), t(35, 200)), Some(0.25));
    assert_eq!(share(t(10, 100), t(10, 100)), None);
    assert_eq!(share(t(10, 100), t(5, 50)), None);
    assert_eq!(share(t(50, 100), t(40, 200)), None);
}

#[test]
fn it_is_tight_when_the_system_says_so_and_where_it_does_not_by_what_is_left() {
    let m = |used, tight| Mem {
        total: 1000,
        used,
        tight,
        ..Mem::default()
    };
    // (macOS: a full memory at ease is at ease)
    assert_eq!(mem_level(&m(990, Some(0))), 0);
    assert_eq!(mem_level(&m(300, Some(2))), 2);
    for (used, level) in [(900, 0), (901, 1), (960, 1), (961, 2), (1000, 2)] {
        assert_eq!(mem_level(&m(used, None)), level, "{used}");
    }
    assert_eq!(mem_level(&Mem::default()), 0, "nothing read is no trouble");
    let d = |total, left| disk_level(&Disk { total, left });
    assert_eq!(
        [
            d(1000 * GB, 26 * GB),
            d(1000 * GB, 24 * GB),
            d(1000 * GB, 7 * GB)
        ],
        [0, 1, 2]
    );
    // (a small disk: a tenth, three hundredths)
    assert_eq!(
        [
            d(100 * GB, 11 * GB),
            d(100 * GB, 9 * GB),
            d(100 * GB, 2 * GB)
        ],
        [0, 1, 2]
    );
    assert_eq!(d(0, 0), 0);
}

#[test]
fn what_linux_writes_is_read() {
    let t = linux::ticks("cpu  100 5 45 800 40 3 7 0 9 0\ncpu0 1 2 3 4\n");
    assert_eq!(
        t,
        Ticks {
            work: 160,
            all: 1000
        }
    );
    assert_eq!(linux::ticks("intr 5\n"), Ticks::default());
    let stat = "cpu  9 9\ncpu0 1 2\ncpu1 1 2\ncpu11 1 2\nintr 5\ncpus 7\n";
    assert_eq!((linux::cores(stat), linux::cores("")), (3, 0));
    let m = linux::mem(
        "MemTotal:       16000 kB\nMemFree:  100 kB\nMemAvailable:   4000 kB\nSwapTotal: 2000 kB\nSwapFree: 1500 kB\n",
    );
    assert_eq!(
        (m.total, m.used, m.swap_total, m.swap_used, m.tight),
        (16000 * 1024, 12000 * 1024, 2000 * 1024, 500 * 1024, None)
    );
    assert_eq!(linux::mem(""), Mem::default());
    assert_eq!(linux::own("5000 900 300 1 0 700 0\n"), Some(600));
    assert_eq!(linux::own("5000"), None);
    // (one that holds nothing but files' pages is there; a thread of the kernel's, all noughts, is not)
    assert_eq!(linux::own("5000 300 300 1 0 700 0"), Some(0));
    assert_eq!(linux::own("0 0 0 0 0 0 0"), None);
    // (an old kernel, which does not say what is available: the files it can drop are not used memory)
    let old = "MemTotal: 100000 kB\nMemFree: 2000 kB\nBuffers: 10000 kB\nCached: 65000 kB\nShmem: 5000 kB\n";
    assert_eq!(linux::mem(old).used, 28_000 * 1024);
    // (nothing said of what is left: not a full machine)
    assert_eq!(linux::mem("MemTotal: 100000 kB\n").used, 0);
    let stat = "42 (a (b) c d) S 1 42 42 0 -1 4194560 100 0 0 0 70 30 0 0 20 0 1 0 555 1000 9\n";
    assert_eq!(linux::time(stat), Some(100));
    assert_eq!(linux::time("42 (x"), None);
}

/// A machine of the test's own: its clock, what it reads, how often it was read and its processes gone through.
struct Made {
    m: Machine,
    at: Arc<Mutex<f64>>,
    now: Arc<Mutex<Reading>>,
    reads: Arc<AtomicUsize>,
    looks: Arc<AtomicUsize>,
    cpu: Arc<AtomicU64>,
}

fn made() -> Made {
    let at = Arc::new(Mutex::new(1_000_000.0));
    let now = Arc::new(Mutex::new(Reading {
        mem: Mem {
            total: 1000,
            used: 400,
            tight: Some(0),
            ..Mem::default()
        },
        disk: Disk {
            total: 500 * GB,
            left: 200 * GB,
        },
        load: [1.5, 1.0, 0.5],
        ..Reading::default()
    }));
    let (reads, looks, cpu) = (
        Arc::<AtomicUsize>::default(),
        Arc::<AtomicUsize>::default(),
        Arc::<AtomicU64>::default(),
    );
    let m = Machine::new(
        {
            let at = at.clone();
            Arc::new(move || *at.lock().unwrap())
        },
        {
            let (now, reads) = (now.clone(), reads.clone());
            Arc::new(move || {
                reads.fetch_add(1, Ordering::SeqCst);
                *now.lock().unwrap()
            })
        },
        {
            let (looks, cpu) = (looks.clone(), cpu.clone());
            Arc::new(move || {
                looks.fetch_add(1, Ordering::SeqCst);
                vec![proc(10, 1, "claude", 9, cpu.load(Ordering::SeqCst))]
            })
        },
        Arc::new(|| vec![("claude:a".to_string(), 10)]),
        4,
    );
    Made {
        m,
        at,
        now,
        reads,
        looks,
        cpu,
    }
}

#[test]
fn many_who_ask_at_once_are_given_one_look() {
    let t = made();
    for _ in 0..20 {
        let v = t.m.view(true, false);
        assert_eq!((&v["ok"], &v["mem"]["used"]), (&json!(true), &json!(400)));
        assert!(v.get("line").is_none());
    }
    assert_eq!(
        (
            t.reads.load(Ordering::SeqCst),
            t.looks.load(Ordering::SeqCst)
        ),
        (1, 1)
    );
    // (the processes are gone through only for who asks for them)
    *t.at.lock().unwrap() += 60.0;
    assert!(t.m.view(false, false).get("who").is_none());
    t.m.pass();
    assert_eq!(t.looks.load(Ordering::SeqCst), 1);
}

#[test]
fn who_uses_the_processor_is_said_from_the_second_look_on_and_not_from_one_long_ago() {
    let t = made();
    let of = |v: &Value| {
        (
            v["who"]["soon"].clone(),
            v["who"]["sessions"][0]["cpu"].clone(),
        )
    };
    assert_eq!(of(&t.m.view(true, false)), (json!(true), Value::Null));
    // (the second look comes soon after the first, and from then on no more often than before)
    *t.at.lock().unwrap() += 1.0;
    assert_eq!(of(&t.m.view(true, false)), (json!(false), json!(0.0)));
    *t.at.lock().unwrap() += 1.0;
    t.m.view(true, false);
    assert_eq!(t.looks.load(Ordering::SeqCst), 2);
    *t.at.lock().unwrap() += 4.0;
    t.cpu.store(2_000_000_000, Ordering::SeqCst); // (two seconds of processor in five, on one of four)
    assert_eq!(of(&t.m.view(true, false)), (json!(false), json!(10.0)));
    *t.at.lock().unwrap() += 600.0;
    assert_eq!(of(&t.m.view(true, false)), (json!(true), Value::Null));
}

#[test]
fn a_share_of_the_processor_is_of_the_time_between_the_two_looks_themselves() {
    let t = made();
    let set = |at: f64, cpu: u64| {
        *t.at.lock().unwrap() = at;
        t.cpu.store(cpu, Ordering::SeqCst);
    };
    let start = *t.at.lock().unwrap();
    t.m.pass();
    // (the figures beside it are given again from the loop's reading: the look at the processes is now)
    set(start + 1.9, 0);
    t.m.view(true, false);
    set(start + 6.9, 5_000_000_000);
    let v = t.m.view(true, false);
    assert_eq!(v["who"]["sessions"][0]["cpu"], json!(25.0), "one of four");
}

#[test]
fn who_asks_for_the_figures_alone_does_not_wait_for_the_processes() {
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let (began, begun) = std::sync::mpsc::channel::<()>();
    let wait = Mutex::new(wait);
    let m = Machine::new(
        Arc::new(|| 5.0),
        Arc::new(Reading::default),
        Arc::new(move || {
            began.send(()).unwrap();
            wait.lock().unwrap().recv().unwrap();
            Vec::new()
        }),
        Arc::new(Vec::new),
        1,
    );
    let slow = {
        let m = m.clone();
        std::thread::spawn(move || m.view(true, false))
    };
    begun.recv().unwrap();
    let (say, said) = std::sync::mpsc::channel();
    {
        let m = m.clone();
        std::thread::spawn(move || {
            m.pass();
            say.send(m.view(false, true)).unwrap();
        });
    }
    let v = said
        .recv_timeout(std::time::Duration::from_secs(20))
        .expect("answered while the processes are gone through");
    assert_eq!(v["ok"], json!(true));
    go.send(()).unwrap();
    assert!(slow.join().unwrap().get("who").is_some());
}

/// The machine asleep for a while: the line has a hole there, and nothing is a mean of before and after.
#[test]
fn a_stretch_with_nothing_read_stays_one() {
    let t = made();
    let step = |by: f64, work: u64, mem: u64| {
        *t.at.lock().unwrap() += by;
        let mut r = t.now.lock().unwrap();
        r.ticks.all += 100;
        r.ticks.work += work;
        r.mem.used = mem;
        drop(r);
        t.m.pass();
    };
    for _ in 0..1000 {
        step(EVERY, 10, 100);
    }
    step(8.0 * 3600.0, 90, 900);
    for _ in 0..1000 {
        step(EVERY, 10, 900);
    }
    let v = t.m.view(false, true);
    let p = v["line"]["points"].as_array().unwrap();
    assert!(p.len() <= POINTS + 1, "{}", p.len());
    assert!(
        p.iter().all(|x| x[3] == json!(100) || x[3] == json!(900)),
        "a mean of before and after"
    );
    let holes: Vec<&Value> = p.iter().filter(|x| x[5] == json!(1)).collect();
    assert_eq!(holes.len(), 1);
    assert_eq!(holes[0][3], json!(900));
    // (what was at work as it woke is no mean of the hours between: not said)
    assert!(p.iter().all(|x| x[2].as_f64().unwrap_or(0.0) < 0.2));
}

/// A few minutes with nothing read, shorter than what one point of a full day stands for: a break all the same.
#[test]
fn a_short_stretch_with_nothing_read_is_a_break_on_a_full_day_too() {
    let mut line = std::collections::VecDeque::new();
    let mut at = 0.0;
    let mut hole = 0.0;
    while at <= DAY {
        if hole == 0.0 && at > 43_260.0 {
            (at, hole) = (at + 180.0, at);
        }
        line.push_back(Point {
            at,
            cpu: Some(0.1),
            mem: if hole == 0.0 { 100 } else { 900 },
            left: 7,
            ticks: Ticks::default(),
        });
        at += EVERY;
    }
    let p = points(&line, DAY);
    assert!(p.len() <= POINTS + 1, "{}", p.len());
    assert!(
        p.iter().all(|x| x[3] == json!(100) || x[3] == json!(900)),
        "a mean of before and after"
    );
    let anew: Vec<&Value> = p.iter().filter(|x| x[5] == json!(1)).collect();
    assert_eq!(anew.len(), 1);
    assert!(anew[0][0].as_f64().unwrap() > hole && anew[0][3] == json!(900));
}

/// The clock set back over some of the readings: they go, and with them what the processor had done by then.
#[test]
fn a_reading_after_the_clock_was_set_back_goes_on_from_the_one_that_is_left() {
    let t = made();
    let pass = |at: f64, all: u64, work: u64| {
        *t.at.lock().unwrap() = at;
        t.now.lock().unwrap().ticks = Ticks { work, all };
        t.m.pass();
    };
    pass(1_000.0, 0, 0);
    pass(1_030.0, 100, 10);
    pass(1_060.0, 200, 20);
    pass(1_030.0, 300, 110);
    let v = t.m.view(false, true);
    let p = v["line"]["points"].as_array().unwrap();
    assert_eq!(p.len(), 2, "{p:?}");
    // (110 of 300 since the one at 1000, not 90 of 100 since the one that is gone)
    assert_eq!((&p[1][0], &p[1][1]), (&json!(1_030.0), &json!(0.367)));
}

/// Between a clock set back, or a long sleep, and the loop's next step: nothing of the future or of the day before.
#[test]
fn the_line_is_of_the_day_up_to_now_when_the_clock_jumps() {
    let t = made();
    let start = *t.at.lock().unwrap();
    for _ in 0..5 {
        t.m.pass();
        *t.at.lock().unwrap() += EVERY;
    }
    let n = || {
        t.m.view(false, true)["line"]["points"]
            .as_array()
            .unwrap()
            .len()
    };
    assert_eq!(n(), 5);
    *t.at.lock().unwrap() = start + 1.0;
    assert_eq!(n(), 1);
    *t.at.lock().unwrap() = start + 2.0 * DAY;
    assert_eq!(n(), 0);
}

#[test]
fn the_line_goes_back_a_day_and_is_given_in_few_points() {
    let t = made();
    let n = (DAY / EVERY) as usize + 500;
    for i in 0..n {
        {
            let mut r = t.now.lock().unwrap();
            r.ticks.all += 100;
            r.ticks.work += if i == n - 1 { 90 } else { 10 };
            r.mem.used = 400 + (i % 2) as u64;
        }
        assert_eq!(t.m.pass(), EVERY);
        *t.at.lock().unwrap() += EVERY;
    }
    let v = t.m.view(false, true);
    let p = v["line"]["points"].as_array().unwrap();
    assert!((POINTS / 2..=POINTS).contains(&p.len()), "{}", p.len());
    let at = |i: usize, k: usize| p[i][k].as_f64().unwrap();
    let last = p.len() - 1;
    let end = *t.at.lock().unwrap() - EVERY;
    assert_eq!(at(last, 0), end);
    assert!(end - at(0, 0) <= DAY && end - at(0, 0) > DAY - 1200.0);
    assert!((at(5, 1) - 0.1).abs() < 0.002 && (at(5, 2) - 0.1).abs() < 0.002);
    // (a busy half minute is not lost in the mean of its point)
    assert!(at(last, 1) < 0.3 && (at(last, 2) - 0.9).abs() < 0.002);
    assert!((400.0..=401.0).contains(&at(5, 3)) && at(5, 4) == (200 * GB) as f64);
    // (the machine's clock set back: the line goes on from there, and never runs backwards)
    *t.at.lock().unwrap() = end - 3600.0;
    t.m.pass();
    let v = t.m.view(false, true);
    let p = v["line"]["points"].as_array().unwrap();
    assert!(
        p.windows(2)
            .all(|w| w[0][0].as_f64().unwrap() < w[1][0].as_f64().unwrap())
    );
}

#[test]
fn this_machine_is_read() {
    let home = std::env::temp_dir();
    let r = sys::reading(&home);
    assert!(r.mem.total > 256 << 20, "{r:?}");
    assert!(
        r.mem.used > r.mem.total / 100 && r.mem.used <= r.mem.total,
        "{r:?}"
    );
    assert!(r.disk.total > GB && r.disk.left <= r.disk.total, "{r:?}");
    assert!(r.ticks.all > r.ticks.work && r.ticks.work > 0, "{r:?}");
    // (this very process, with the memory it holds and the time it has had)
    let mut n = 0u64;
    let t = std::time::Instant::now();
    while t.elapsed().as_millis() < 30 {
        n = n.wrapping_mul(31).wrapping_add(7);
    }
    assert!(std::hint::black_box(n) != 1);
    let all = sys::procs();
    let me = all.iter().find(|p| p.pid == i64::from(std::process::id()));
    let me = me.expect("this process among them");
    assert!(me.mem > 100_000 && me.mem < 4 << 30, "{me:?}");
    // (nanoseconds: more than a hundredth of a second, less than an hour)
    assert!(
        (10_000_000..3_600_000_000_000).contains(&me.cpu),
        "{:?}",
        me.cpu
    );
    assert!(me.parent > 0 && !me.name.is_empty());
}
