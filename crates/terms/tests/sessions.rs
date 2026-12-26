//! The tmux side end to end, on a tmux server of the test's own (its socket under a temporary TMUX_TMPDIR): a group
//! made with a window, found again by its mark, typed into, read, titled, asked whether it is there, a second window and
//! a session of its own; the browser's terminal as a real client of the group; and the server stopped by its PID.
//! What tests/test_sessions.py's trial deck asks of terms.py on its tmux server, asked directly.
//!
//!     cargo test -p sturnus-terms --test sessions
//!
//! Skipped without tmux. Only the processes under this server are looked at.

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{EnvGuard, fresh, lock, sv};
use serde_json::json;
use sturnus_terms::bridge::Bridge;
use sturnus_terms::{Loc, Procs, RealProcs, TmuxOwn, TmuxWindow, Way, way, which};

/// The machine's processes, those under the test's tmux server only.
struct Mine {
    server: Mutex<Option<i64>>,
}

impl Mine {
    fn under(&self, pid: i64) -> bool {
        let Some(server) = *self.server.lock().unwrap() else {
            return false;
        };
        let mut p = pid;
        for _ in 0..30 {
            if p == server {
                return true;
            }
            match RealProcs.proc(p) {
                Some((_, ppid, _)) if ppid > 1 => p = ppid,
                _ => return false,
            }
        }
        false
    }
}

impl Procs for Mine {
    fn pids(&self) -> Vec<i64> {
        RealProcs
            .pids()
            .into_iter()
            .filter(|&p| self.under(p))
            .collect()
    }
    fn proc(&self, pid: i64) -> Option<(String, i64, f64)> {
        RealProcs.proc(pid)
    }
    fn proc_args(&self, pid: i64) -> Option<Vec<String>> {
        self.under(pid).then(|| RealProcs.proc_args(pid)).flatten()
    }
    fn proc_env(&self, pid: i64) -> HashMap<String, String> {
        if self.under(pid) {
            RealProcs.proc_env(pid)
        } else {
            HashMap::new()
        }
    }
    fn proc_cwd(&self, pid: i64) -> Option<String> {
        RealProcs.proc_cwd(pid)
    }
    fn proc_exe(&self, pid: i64) -> String {
        RealProcs.proc_exe(pid)
    }
    fn proc_nfiles(&self, pid: i64) -> Option<i64> {
        RealProcs.proc_nfiles(pid)
    }
    fn proc_nofile(&self, pid: i64) -> Option<i64> {
        RealProcs.proc_nofile(pid)
    }
    fn ancestors(&self, pid: Option<i64>) -> Vec<(i64, String)> {
        RealProcs.ancestors(pid)
    }
    fn mac(&self) -> bool {
        RealProcs.mac()
    }
}

fn until<T>(mut what: impl FnMut() -> Option<T>, why: &str) -> T {
    let end = Instant::now() + Duration::from_secs(10);
    while Instant::now() < end {
        if let Some(v) = what() {
            return v;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("{why}");
}

/// What runs in the panes: a program that says back each line it is given. Not /bin/cat: macOS hides the environment
/// of its own programs, so their mark could not be read (the Python's tests run their stand-in agent with the
/// interpreter's own executable for the same reason).
fn agent() -> Vec<String> {
    let r = std::process::Command::new("python3")
        .args(["-I", "-c", "import sys; print(sys.executable)"])
        .output()
        .unwrap();
    let py = String::from_utf8_lossy(&r.stdout).trim().to_string();
    sv(&[
        &py,
        "-I",
        "-u",
        "-c",
        "import sys\nfor l in sys.stdin: sys.stdout.write(l)",
    ])
}

struct Server(String);

impl Drop for Server {
    fn drop(&mut self) {
        // (stopped by its PID, and what ran in it with it)
        let r = std::process::Command::new("tmux")
            .args(["-S", &self.0, "display-message", "-p", "#{pid}"])
            .output();
        if let Ok(r) = r
            && let Ok(pid) = String::from_utf8_lossy(&r.stdout).trim().parse::<i32>()
        {
            // SAFETY: the tmux server this test started, by its PID.
            unsafe { libc::kill(pid, libc::SIGTERM) };
        }
    }
}

#[test]
fn a_group_its_windows_and_the_browser_s_terminal_on_a_tmux_server_of_the_test_s_own() {
    let tmp = lock();
    if which("tmux").is_none() {
        return; // (needs tmux)
    }
    let d = fresh(&tmp, "sessions");
    sturnus_base::lang::set_work_lang(sturnus_base::lang::Lang::En); // (the words in English: the only test of this binary)
    let mut env = EnvGuard::new();
    // (as the deck runs: a background service, with no locale. tmux then writes what it lists for a terminal that
    // knows no UTF-8, a `_` for every tab and every letter beyond ASCII, unless it is told otherwise (`-u`): with a
    // locale set here, as this test had it, the deck's own reading of tmux was never tried as it really goes)
    env.set("TMUX_TMPDIR", d.join("tm").to_str().unwrap())
        .unset("LANG")
        .unset("LC_ALL")
        .unset("LC_CTYPE")
        // (as from a session's own shell, `sturnus open`: the server that begins keeps nothing of that one)
        .set("AMAIL_NAME", "outer")
        .set("STURNUS_AT", "m-1,w-1,x,1")
        .set("HOME", d.to_str().unwrap());
    let mine = Arc::new(Mine {
        server: Mutex::new(None),
    });
    let t = Arc::new(
        sturnus_terms::setup(
            Arc::new(|| json!({"terminal": "tmux-window"})),
            d.join("cache"),
            d.join("w.wasm"),
            "0",
        )
        .with_procs(mine.clone()),
    );
    // SAFETY: getuid cannot fail.
    let sock = format!("{}/tm/tmux-{}/default", d.display(), unsafe {
        libc::getuid()
    });
    let _server = Server(sock.clone());
    assert_eq!(way(&t.config(), "").key(), "tmux-window");
    assert_eq!(t.tmux().sockets(), Vec::<String>::new()); // (no server yet)

    // a group made, with a window running what it was given, with its environment
    let cwd = d.display().to_string();
    let (ok, made, loc) = TmuxWindow
        .start(
            &t,
            "tmux:agents",
            "one",
            &cwd,
            &sv(&["STURNUS_NEW=mk1", "AMAIL_NAME=x"]),
            // (a first prompt among its arguments, ending with ';')
            &[agent(), sv(&["the first words;"])].concat(),
            "mk1",
        )
        .unwrap();
    assert!(ok, "{made}");
    assert_eq!(made, "Created tmux group agents. ");
    let loc = loc.expect("its place");
    assert_eq!(
        (loc.mux.as_str(), loc.session.as_str(), loc.sock.as_deref()),
        ("tmux", "tmux:agents", Some(sock.as_str()))
    );
    let server = String::from_utf8_lossy(
        &std::process::Command::new("tmux")
            .args(["-S", &sock, "display-message", "-p", "#{pid}"])
            .output()
            .unwrap()
            .stdout,
    )
    .trim()
    .parse::<i64>()
    .unwrap();
    *mine.server.lock().unwrap() = Some(server);
    assert_eq!(t.tmux().sockets(), vec![sock.clone()]);
    assert_eq!(
        t.tmux().sessions(),
        vec![("tmux:agents".to_string(), sock.clone())]
    );

    // found again by its mark, from its process's environment
    assert_eq!(
        until(|| t.marked("mk1"), "the marked process was not found"),
        loc
    );
    let cat =
        t.a.pids()
            .into_iter()
            .find(|&p| t.env_of(p, "STURNUS_NEW").as_deref() == Some("mk1"))
            .unwrap();
    assert_eq!(
        (
            t.env_of(cat, "AMAIL_NAME").as_deref(),
            t.env_of(cat, "COLORTERM").as_deref()
        ),
        (Some("x"), Some("truecolor"))
    );
    // (its arguments as they were given: a last ';' is no end of tmux's command)
    assert_eq!(
        t.a.proc_args(cat)
            .and_then(|a| a.last().cloned())
            .as_deref(),
        Some("the first words;")
    );
    assert_eq!(
        t.env_of(cat, "TERM")
            .as_deref()
            .map(|v| v.starts_with("tmux") || v.starts_with("screen")),
        Some(true)
    ); // (tmux gives its panes their TERM itself)
    assert_eq!(
        t.cwd_of(cat).map(|c| sturnus_base::py::realpath(&c)),
        Some(sturnus_base::py::realpath(&cwd))
    );

    // typed into and read
    assert_eq!(t.type_in(&loc, "-h hello", true, true), (true, ""));
    until(
        || {
            t.pane_screen(&loc)
                .1
                .matches("-h hello")
                .count()
                .ge(&2)
                .then_some(())
        },
        "what was typed did not show",
    );
    // (words that end with ';' reach the pane to their end: tmux reads a ';' at the end of an argument as the end of
    // its command, and took it off the words; a `\;` there it made a ';')
    for (typed, seen) in [
        ("let x = 1;", "let x = 1;"),
        ("ends with a backslash \\;", "ends with a backslash \\;"),
    ] {
        assert_eq!(t.type_in(&loc, typed, true, true), (true, ""));
        until(
            || (t.pane_screen(&loc).1.matches(seen).count() >= 2).then_some(()),
            &format!("{typed:?} did not reach the pane whole"),
        );
    }
    let (ok, _, w) = t.pane_screen(&loc);
    assert!(ok && w > 0);
    assert_eq!(t.there(Some(&loc)), Some(true));
    assert_eq!(
        t.there(Some(&Loc {
            pane: "%99".into(),
            ..loc.clone()
        })),
        Some(false)
    );
    assert!(t.tmux().title(&loc, "○ one"));
    let title = std::process::Command::new("tmux")
        .args([
            "-u",
            "-S",
            &sock,
            "display-message",
            "-p",
            "-t",
            &loc.pane,
            "#{pane_title}",
        ])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&title.stdout).trim(), "○ one");
    assert_eq!(sturnus_terms::attach_words(&loc), "tmux attach -t agents");

    // a folder, a window's name and a title that tmux would read as formats: taken to the letter (fixed after 0.49.0:
    // `#{l:..}` opened the pane in the folder above, `#H` in the home folder, and showed the machine's name)
    let odd = d.join("x#H").join("#{l:..}");
    std::fs::create_dir_all(&odd).unwrap();
    let odd = odd.display().to_string();
    let (ok, made, hashed) = TmuxWindow
        .start(
            &t,
            "agents",
            "w#H #{l:..}",
            &odd,
            &sv(&["STURNUS_NEW=mk5"]),
            &agent(),
            "mk5",
        )
        .unwrap();
    assert!(ok, "{made}");
    let hashed = hashed.unwrap();
    let shown = |what: &str| {
        let r = std::process::Command::new("tmux")
            .args([
                "-u",
                "-S",
                &sock,
                "display-message",
                "-p",
                "-t",
                &hashed.pane,
                what,
            ])
            .output()
            .unwrap();
        String::from_utf8_lossy(&r.stdout).trim().to_string()
    };
    assert_eq!(shown("#{window_name}"), "w#H #{l:..}");
    let in_it = until(
        || {
            t.a.pids()
                .into_iter()
                .find(|&p| t.env_of(p, "STURNUS_NEW").as_deref() == Some("mk5"))
        },
        "the window's process was not found",
    );
    // (it has its own environment, and nothing of what the first one of the group was given)
    assert_eq!(
        (
            t.env_of(in_it, "AMAIL_NAME"),
            t.env_of(in_it, "STURNUS_AT"),
            t.env_of(in_it, "COLORTERM").as_deref()
        ),
        (None, None, Some("truecolor"))
    );
    assert_eq!(
        t.cwd_of(in_it).map(|c| sturnus_base::py::realpath(&c)),
        Some(sturnus_base::py::realpath(&odd))
    );
    assert!(t.tmux().title(&hashed, "○ two · fix #3 on #H"));
    assert_eq!(shown("#{pane_title}"), "○ two · fix #3 on #H");

    // a second window in the group that is there, and a session of its own
    let (ok, made, two) = TmuxWindow
        .start(&t, "agents", "two", &cwd, &[], &agent(), "mk2")
        .unwrap();
    assert!(ok && made.is_empty(), "{made}");
    let two = two.unwrap();
    assert_ne!(two.pane, loc.pane);
    let group = TmuxOwn.group(None, Some(&json!({"id": "s-abc123def"})), None);
    assert_eq!(group, "st-abc123de");
    let (ok, made, own) = TmuxOwn
        .start(&t, &group, "own", &cwd, &[], &agent(), "mk3")
        .unwrap();
    assert!(ok, "{made}");
    assert_eq!(own.unwrap().session, "tmux:st-abc123de");
    let mut names: Vec<String> = t.tmux().sessions().into_iter().map(|x| x.0).collect();
    names.sort();
    assert_eq!(names, sv(&["tmux:agents", "tmux:st-abc123de"]));
    let (ok, why, _) = TmuxWindow
        .start(&t, "bad name", "x", &cwd, &[], &agent(), "mk4")
        .unwrap();
    assert!(!ok && why == "A group name can use only letters, digits and _ . -");

    // the browser's terminal: a client of its own, grouped with the agent's session, on the agent's pane
    let argv = t.term_argv(&loc);
    assert_eq!(
        argv[..7],
        sv(&["tmux", "-u", "-S", &sock, "new-session", "-t", "=agents"])
    );
    let (bridge, out) = Bridge::start(&t, &loc, 100, 30).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = out;
        while let Some(b) = out.next_chunk() {
            if tx.send(b).is_err() {
                break;
            }
        }
    });
    let web = until(
        || {
            let r = std::process::Command::new("tmux")
                .args(["-S", &sock, "list-sessions", "-F", "#{session_name}"])
                .output()
                .unwrap();
            String::from_utf8_lossy(&r.stdout)
                .lines()
                .find(|l| l.starts_with("deck-web-"))
                .map(String::from)
        },
        "the browser's own session did not come",
    );
    assert_eq!(t.tmux().sessions().len(), 2); // (not a group of its own)
    assert_eq!(t.tmux().clients(), vec![]); // (nor a terminal of the person's: it carries STURNUS_TERM)
    until(
        || t.in_view(&loc).then_some(()),
        "the browser's terminal does not show the pane",
    );
    assert!(!t.in_view(&two));
    bridge.keys(b"through the bridge\r").unwrap();
    until(
        || {
            t.pane_screen(&loc)
                .1
                .contains("through the bridge")
                .then_some(())
        },
        "keys from the page did not reach the pane",
    );
    let mut seen = Vec::new();
    until(
        || {
            while let Ok(b) = rx.try_recv() {
                seen.extend(b);
            }
            String::from_utf8_lossy(&seen)
                .contains("through the bridge")
                .then_some(())
        },
        "the page was not shown the pane",
    );
    let size = || {
        let r = std::process::Command::new("tmux")
            .args([
                "-S",
                &sock,
                "list-clients",
                "-F",
                "#{session_name} #{client_width}x#{client_height}",
            ])
            .output()
            .unwrap();
        String::from_utf8_lossy(&r.stdout)
            .lines()
            .find(|l| l.starts_with(&web))
            .map(|l| l.split(' ').nth(1).unwrap_or("").to_string())
    };
    assert_eq!(until(size, "no client of the browser's"), "100x30");
    bridge.resize(120, 40).unwrap();
    until(
        || (size().as_deref() == Some("120x40")).then_some(()),
        "the browser's terminal was not resized",
    );
    bridge.end();
    until(
        || {
            let r = std::process::Command::new("tmux")
                .args(["-S", &sock, "list-sessions", "-F", "#{session_name}"])
                .output()
                .unwrap();
            (!String::from_utf8_lossy(&r.stdout).contains("deck-web-")).then_some(())
        },
        "the browser's session outlived it",
    ); // (gone once the browser leaves)
    let (ok, why) = t.go_to(Some(&loc), None);
    assert!(
        !ok && why == "No terminal is attached to tmux. Run in a terminal: tmux attach -t agents",
        "{why}"
    );

    // a group with a dot in its name is one group under the name tmux gives it, and keeps nothing of its first window's
    for (mark, given) in [("mk6", vec!["AMAIL_NAME=x"]), ("mk7", vec![])] {
        let new = format!("STURNUS_NEW={mark}");
        let given = [vec![new.as_str()], given].concat();
        let (ok, made, at) = TmuxWindow
            .start(&t, "work.dev", mark, &cwd, &sv(&given), &agent(), mark)
            .unwrap();
        assert!(ok, "{made}");
        assert_eq!(at.unwrap().session, "tmux:work_dev");
        let in_it = until(
            || {
                let mut all = t.a.pids().into_iter();
                all.find(|&p| t.env_of(p, "STURNUS_NEW").as_deref() == Some(mark))
            },
            "the window's process was not found",
        );
        let name = Some("x").filter(|_| mark == "mk6");
        assert_eq!(t.env_of(in_it, "AMAIL_NAME").as_deref(), name);
    }
}
