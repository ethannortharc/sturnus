//! The command line by itself: `open` taken to the end with the terminals a recorder (a running session entered; a
//! stopped one given a terminal by the real `launch_session` and entered; one whose terminal never shows up), what
//! the Python cannot be asked (a state the record should not hold), how the service's state is read, and `status` and
//! `pair` run as the program in a home of the test's own, with stand-ins first on its PATH and the tailnet off.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use common::{home, lk};
use serde_json::{Value, json};
use sturnus::commands::{self, service_state_by};
use sturnus_base::run::{Ran, Run};
use sturnus_store::Book;

/// A home under a folder of its own, with the settings CFG, a project folder and a tmux socket (a plain file).
fn made(cfg: Value) -> (tempfile::TempDir, PathBuf) {
    // (in /tmp: a tmux socket's path must sort before the person's own default one, which the terminals know of
    // when it is there, so that a new tmux group is opened on this test's socket; nothing is run on either)
    let dir = tempfile::Builder::new()
        .prefix(".sturnus-cli-")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path().canonicalize().unwrap();
    home(&root);
    std::fs::write(root.join("conf/config.json"), cfg.to_string()).unwrap();
    std::fs::create_dir_all(root.join("proj")).unwrap();
    std::fs::write(root.join("tm.sock"), "").unwrap();
    (dir, root)
}

/// A session in the record, with its open terminal in tmux when PANE is given.
fn session(root: &Path, title: &str, state: &str, pane: Option<&str>) -> String {
    let book = Book::new(Some(&root.join("state/sessions.db"))).unwrap();
    let kid = book
        .add(
            title,
            root.join("proj").to_str().unwrap(),
            "claude",
            None,
            "keeper",
            Some(1000.0),
        )
        .unwrap();
    let sock = root.join("tm.sock");
    book.tx(|c| {
        c.execute_batch(&format!("UPDATE kept SET state = '{state}' WHERE id = '{kid}'"))?;
        if let Some(pane) = pane {
            c.execute_batch(&format!(
                "INSERT INTO terms (kept, n, mux, grp, pane, sock, origin, began) VALUES ('{kid}', 1, 'tmux', 'tmux:garden', '{pane}', '{}', '', 900)",
                sock.display()
            ))?;
        }
        Ok(())
    })
    .unwrap();
    kid
}

/// `commands::main` in that home: (exit code, stdout, stderr).
fn main(w: &commands::World, argv: &[&str]) -> (i32, String, String) {
    let argv: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
    let (mut o, mut e) = (Vec::new(), Vec::new());
    let code = commands::main(w, &argv, &mut o, &mut e);
    (
        code,
        String::from_utf8(o).unwrap(),
        String::from_utf8(e).unwrap(),
    )
}

/// The world of that home, the real `launch_session` in it: the terminals' programs answered by the plan.
fn with_real_launch(root: &Path, plan: &Value) -> (commands::World, common::Recorded) {
    let (mut w, rec) = common::world(root, plan);
    let table = rec.table.clone();
    w.launch = std::sync::Arc::new(
        move |t: &sturnus_terms::Terms, book: &Book, cfg: &Value, kid: &str, prefer: &str| {
            table.arm(); // (from here every look through the processes is one of `marked`'s)
            sturnus_deck::kept::launch_session(
                t,
                book,
                cfg,
                kid,
                "",
                "",
                prefer,
                &Default::default(),
                "",
            )
        },
    );
    (w, rec)
}

fn tmux_here() -> bool {
    if sturnus_terms::which("tmux").is_none() {
        eprintln!("no tmux on this PATH: a launch in tmux is not tried");
        return false;
    }
    true
}

#[test]
fn a_running_session_is_entered_where_it_runs() {
    let (_d, root) = made(json!({"work_lang": "en"}));
    let kid = session(&root, "At work", "working", Some("%1"));
    let sock = root.join("tm.sock").to_string_lossy().into_owned();
    let (w, rec) = common::world(&root, &json!({"panes": {sock.clone(): "%1\n"}}));
    let (code, out, err) = main(&w, &["open", "At work"]);
    assert_eq!((code, out.as_str(), err.as_str()), (0, "", ""));
    assert_eq!(
        *lk(&rec.entered),
        vec![json!({"mux": "tmux", "session": "tmux:garden", "pane": "%1", "sock": sock})]
    );
    assert!(lk(&rec.launched).is_empty() && lk(&rec.slept).is_empty());
    // (and by its id, and by its number in the list `ls` left)
    let (code, out, _) = main(&w, &["ls"]);
    assert_eq!(code, 0);
    assert!(
        out.contains("At work") && out.contains("tmux garden"),
        "{out}"
    );
    assert_eq!(main(&w, &["open", "1"]).0, 0);
    assert_eq!(main(&w, &["open", &kid]).0, 0);
    assert_eq!(lk(&rec.entered).len(), 3);
}

#[test]
fn a_stopped_session_is_given_a_terminal_by_the_launch_and_entered() {
    if !tmux_here() {
        return;
    }
    let (_d, root) = made(json!({"work_lang": "en", "terminal": "tmux-window"}));
    let kid = session(&root, "Gone quiet", "stopped", None);
    // (the group it ran in last: its terminal is opened there again)
    let book = Book::new(Some(&root.join("state/sessions.db"))).unwrap();
    book.tx(|c| {
        c.execute_batch(&format!(
            "INSERT INTO terms (kept, n, mux, grp, pane, sock, origin, began, ended) VALUES ('{kid}', 1, 'tmux', 'tmux:garden', '%0', '', '', 900, 950)"
        ))?;
        Ok(())
    })
    .unwrap();
    let sock = root.join("tm.sock").to_string_lossy().into_owned();
    // (tmux makes the group and says its pane; its server's list of panes, asked next, has no such pane yet)
    let plan = json!({"said": {"tmux": [0, "%7\n", ""]}, "panes": {}});
    let (w, rec) = with_real_launch(&root, &plan);
    w.terms.tmux().place(&sock, "%0"); // (the test's server is known to the terminals)
    let list = |argv: &[String]| argv.iter().any(|a| a == "#{pane_id}\t#{session_name}");
    let (code, out, err) = main(&w, &["open", "Gone quiet"]);
    let ran = lk(&rec.ran).clone();
    let made_it = ran
        .iter()
        .find(|a| a.iter().any(|x| x == "new-session"))
        .unwrap_or_else(|| panic!("no tmux group made: {ran:?}"));
    assert_eq!(
        made_it[..3],
        ["tmux".to_string(), "-S".into(), sock.clone()]
    );
    for want in [
        "garden".to_string(),
        format!("STURNUS_SESSION={kid}"),
        "AMAIL_NAME=keeper".into(),
        root.join("proj").to_string_lossy().into_owned(),
        "claude".into(),
    ] {
        assert!(made_it.contains(&want), "{want} not in {made_it:?}");
    }
    let marker = made_it
        .iter()
        .find_map(|a| a.strip_prefix("STURNUS_NEW="))
        .unwrap()
        .to_string();
    // (the record knows the mark the terminal was opened with)
    let starts = book
        .read(|c| {
            let n: i64 = c.query_row(
                &format!("SELECT COUNT(*) FROM starts WHERE mark = '{marker}' AND kept = '{kid}'"),
                [],
                |r| r.get(0),
            )?;
            Ok(n)
        })
        .unwrap();
    assert_eq!(starts, 1);
    assert!(
        ran.iter().any(|a| list(a)),
        "the new pane was looked up: {ran:?}"
    );
    // (the list of the server's panes answered as tmux does, the pane is not there yet: never shows up)
    assert_eq!(code, 1, "{out}{err}");
    assert!(
        out.starts_with("Created tmux group garden. Opened “Gone quiet” in garden"),
        "{out}"
    );
    assert_eq!(
        err,
        "The terminal was opened but not found yet: run this again in a moment\n"
    );
    assert_eq!(rec.table.marks(), 40);
    assert_eq!(*lk(&rec.slept), vec![0.25; 40]);
    assert!(lk(&rec.entered).is_empty());
}

#[test]
fn a_launched_terminal_found_in_its_server_is_entered() {
    if !tmux_here() {
        return;
    }
    let (_d, root) = made(json!({"terminal": "tmux-window"}));
    session(&root, "再开一个", "stopped", None);
    let sock = root.join("tm.sock").to_string_lossy().into_owned();
    // (one answer for every tmux command: the new pane's id, then the server's panes with their groups)
    let (mut w, rec) = with_real_launch(&root, &json!({"panes": {}}));
    let ran = rec.ran.clone();
    let answer = move |argv: &[String], _: u64, _: Option<&sturnus_base::run::Env>| {
        lk(&ran).push(argv.to_vec());
        if argv.iter().any(|a| a == "new-session" || a == "new-window") {
            Ran::new(0, "%7\n", "")
        } else if argv.iter().any(|a| a == "#{pane_id}\t#{session_name}") {
            Ran::new(0, "%7\tsturnus\n", "")
        } else {
            Ran::new(1, "", "")
        }
    };
    let terms = sturnus_terms::setup(
        std::sync::Arc::new(|| json!({})),
        root.join("cache"),
        root.join("none.wasm"),
        "0.0.0",
    )
    .with_procs(rec.table.clone())
    .with_run(std::sync::Arc::new(answer));
    w.terms = std::sync::Arc::new(terms);
    w.terms.tmux().place(&sock, "%0");
    let (code, out, err) = main(&w, &["open", "再开一个"]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(
        out.starts_with("新建了 tmux 组 sturnus，在 sturnus 里开了「再开一个」"),
        "{out}"
    );
    assert_eq!(
        *lk(&rec.entered),
        vec![json!({"mux": "tmux", "session": "tmux:sturnus", "pane": "%7", "sock": sock})]
    );
    assert_eq!(rec.table.marks(), 0); // (its place came with it: nothing was looked for)
}

#[test]
fn a_state_the_record_should_not_hold_is_listed_as_it_is() {
    // (the Python stops at it with a KeyError, `words[r["state"]]`)
    let (_d, root) = made(json!({"work_lang": "en"}));
    session(&root, "Odd one", "starting", Some("%3"));
    let sock = root.join("tm.sock").to_string_lossy().into_owned();
    let (w, _) = common::world(&root, &json!({"panes": {sock: "%3\n"}}));
    let (code, out, _) = main(&w, &["ls"]);
    assert_eq!(code, 0);
    let line = out.lines().nth(1).unwrap();
    assert_eq!(
        line,
        format!(
            "  1  {} {} {} tmux garden",
            commands::cell("Odd one", 34),
            commands::cell("none", 16),
            commands::cell("starting", 9)
        )
    );
}

#[test]
fn the_service_s_state_as_launchd_and_systemd_say_it() {
    let said = |out: &'static str, err: &'static str, code: i32| {
        move |r: &Run| {
            assert!(
                r.argv()[0] == "launchctl" || r.argv()[0] == "systemctl",
                "{:?}",
                r.argv()
            );
            Ran::new(code, out, err)
        }
    };
    assert_eq!(
        service_state_by(&said("\tstate = running\n", "", 0), true),
        "active"
    );
    assert_eq!(
        service_state_by(
            &said("a = {\n\n   state = waiting\n\tstate = running", "", 0),
            true
        ),
        "waiting"
    );
    assert_eq!(
        service_state_by(&said("", "Could not find service", 113), true),
        "inactive"
    );
    assert_eq!(
        service_state_by(&said("state =  spaced", "", 0), true),
        "inactive"
    );
    assert_eq!(
        service_state_by(&said("  active \n", "", 0), false),
        "active"
    );
    assert_eq!(
        service_state_by(&said("", " Failed to connect to bus \n", 1), false),
        "Failed to connect to bus"
    );
    let asked = std::sync::Mutex::new(Vec::new());
    service_state_by(
        &|r: &Run| {
            lk(&asked).push((r.argv().to_vec(), r.timeout_secs()));
            Ran::new(0, "", "")
        },
        true,
    );
    service_state_by(
        &|r: &Run| {
            lk(&asked).push((r.argv().to_vec(), r.timeout_secs()));
            Ran::new(0, "", "")
        },
        false,
    );
    // SAFETY: getuid cannot fail.
    let uid = unsafe { libc::getuid() };
    assert_eq!(
        *lk(&asked),
        vec![
            (
                vec![
                    "launchctl".to_string(),
                    "print".into(),
                    format!("gui/{uid}/com.giomni.sturnus")
                ],
                10.0
            ),
            (
                vec![
                    "systemctl".to_string(),
                    "--user".into(),
                    "is-active".into(),
                    "sturnus.service".into()
                ],
                20.0
            ),
        ]
    );
}

// ---------- the program, in a home of the test's own ----------

/// Programs this machine has that the program could run: here each only writes down that it was asked.
const STANDINS: [&str; 12] = [
    "launchctl",
    "systemctl",
    "tailscale",
    "zellij",
    "tmux",
    "claude",
    "codex",
    "cursor-agent",
    "pi",
    "open",
    "xdg-open",
    "defaults",
];

/// `sturnus ARGS` run as the program, in ROOT's home: (exit code, stdout, stderr, what the stand-ins were asked).
fn program(root: &Path, args: &[&str]) -> (i32, String, String, String) {
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for n in STANDINS {
        let f = bin.join(n);
        let body = match n {
            "launchctl" => "\tstate = running",
            "systemctl" => "active",
            _ => "",
        };
        std::fs::write(
            &f,
            format!(
                "#!/bin/sh\n# a stand-in: this test reaches no real {n}\necho \"{n} $*\" >> \"{}\"\necho \"{body}\"\nexit 0\n",
                root.join("asked.log").display()
            ),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let got = Command::new(env!("CARGO_BIN_EXE_sturnus"))
        .args(args)
        .env_clear()
        .env("PATH", path)
        .env("HOME", root.join("home"))
        .env("STURNUS_CONF", root.join("conf/config.json"))
        .env("STURNUS_CACHE", root.join("cache"))
        .env("STURNUS_TASKS", root.join("state/tasks.db"))
        .env("STURNUS_ADDONS", root.join("conf/addons"))
        .env("AMAIL_HOME", root.join("mail"))
        .env("AMAIL_CLAUDE_SESSIONS", root.join("reg"))
        .env("ZELLIJ_SOCKET_DIR", root.join("zj"))
        .env("TMUX_TMPDIR", root.join("tm"))
        .env("STURNUS_DRY", "1")
        .env("LANG", "en_US.UTF-8")
        .output()
        .unwrap();
    (
        got.status.code().unwrap_or(-1),
        String::from_utf8(got.stdout).unwrap(),
        String::from_utf8(got.stderr).unwrap(),
        std::fs::read_to_string(root.join("asked.log")).unwrap_or_default(),
    )
}

#[test]
fn status_as_the_program_in_a_home_of_its_own() {
    let (_d, root) = made(json!({"tailnet": false, "port": 7791}));
    let (code, out, err, asked) = program(&root, &["status"]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let lines: Vec<&str> = out.lines().collect();
    let app = common::app();
    assert_eq!(
        lines[0],
        format!("sturnus {} ({})", sturnus_deck::VERSION, app.display())
    );
    if cfg!(target_os = "macos") {
        assert_eq!(
            lines[1],
            format!(
                "service: active (log: {})",
                root.join("home/Library/Logs/sturnus.log").display()
            )
        );
    } else {
        assert_eq!(lines[1], "service: active");
    }
    assert_eq!(lines[2], "http://127.0.0.1:7791");
    // (a Codex service of this machine's that reports to another mailbox than this home's may be named, read from the
    // processes as they are: one line more, of that shape)
    assert!(
        lines.len() == 3
            || (lines.len() == 4
                && lines[3]
                    .starts_with("codex: its background service reports to another mailbox (")),
        "{out}"
    );
    // (the service asked, and nothing else: the tailnet is off)
    let service = if cfg!(target_os = "macos") {
        "launchctl print gui/"
    } else {
        "systemctl --user is-active sturnus.service"
    };
    assert!(
        asked.lines().count() == 1 && asked.starts_with(service),
        "{asked}"
    );
}

#[test]
fn pair_as_the_program_in_a_home_of_its_own() {
    let (_d, root) = made(json!({"tailnet": false}));
    let (code, out, err, asked) = program(&root, &["pair"]);
    assert_eq!((code, err.as_str(), asked.as_str()), (0, "", ""), "{out}");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "In the Sturnus app: + → type it in");
    assert_eq!(
        lines[1],
        "address: (this machine is not on Tailscale: a phone cannot reach it)"
    );
    let code = lines[2]
        .strip_prefix("code:    ")
        .and_then(|r| r.strip_suffix("   (good for 10 minutes, once)"))
        .unwrap();
    assert!(code.len() == 9 && code.as_bytes()[4] == b'-', "{code}");
    assert!(
        code.chars()
            .filter(|c| *c != '-')
            .all(|c| sturnus_deck::access::PAIR_ABC.contains(c))
    );
    // (the code is kept in the access file beside the settings, as a hash, for ten minutes)
    let access: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("conf/access.json")).unwrap())
            .unwrap();
    let key = sturnus_deck::access::Access::key(&code.replace('-', ""));
    let until = access["codes"][&key].as_f64().unwrap();
    assert!((until - sturnus_base::now() - 600.0).abs() < 30.0);
    // (a second code: the first no longer counts)
    let (_, again, _, _) = program(&root, &["pair"]);
    assert_ne!(again, out);
    let access: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("conf/access.json")).unwrap())
            .unwrap();
    assert_eq!(access["codes"].as_object().unwrap().len(), 1);
    assert!(access["codes"].get(&key).is_none());
}

#[test]
fn check_is_there_and_any_other_word_is_the_help() {
    // (install, upgrade and uninstall are ported now and are never run here: run as programs they would reach the
    // service manager and Tailscale. Their tests call the functions with recorders: tests/setup*.rs)
    let (_d, root) = made(json!({"tailnet": false}));
    // (`check` is there: the deck made in this home and looked at, with its one line; no stand-in asked)
    let (code, out, err, asked) = program(&root, &["check"]);
    assert_eq!(
        (code, out.as_str(), err.as_str(), asked.as_str()),
        (0, "ok: 1 sessions, 0 groups, 0 messages\n", "", "")
    );
    for args in [&[][..], &["help"], &["whatever", "else"]] {
        let (code, out, err, asked) = program(&root, args);
        assert_eq!(
            (code, out.as_str(), err.as_str(), asked.as_str()),
            (0, format!("{}\n", commands::HELP).as_str(), "", "")
        );
    }
}
