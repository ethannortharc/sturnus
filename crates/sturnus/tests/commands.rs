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
                &Default::default(),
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

/// Fixed in 0.45.1: a session the record shows running in Zellij, where whether its pane is still there cannot be told
/// (no zellij on the PATH, or Zellij gives no list of panes), is not started again: that is said, and nothing is
/// started or entered. (A second agent on one conversation would have been started beside the first.)
#[test]
fn a_session_running_where_it_cannot_be_told_is_not_started_again() {
    let (_d, root) = made(json!({"work_lang": "en"}));
    let kid = session(&root, "In Zellij", "working", None);
    let book = Book::new(Some(&root.join("state/sessions.db"))).unwrap();
    book.tx(|c| {
        c.execute_batch(&format!(
            "INSERT INTO terms (kept, n, mux, grp, pane, sock, origin, began) VALUES ('{kid}', 1, 'zellij', 'work', '3', '', '', 900)"
        ))?;
        Ok(())
    })
    .unwrap();
    // (its Zellij server among the processes; asked for its panes, Zellij says nothing that is a list)
    let sockets = std::env::var("ZELLIJ_SOCKET_DIR").unwrap_or_else(|_| "/nonexistent/zj".into());
    let plan = json!({
        "procs": [{"pid": 4242, "comm": "zellij", "args": ["zellij", "--server", format!("{sockets}/0.0.0/work")], "start": 1.0}],
        "said": {"zellij": [0, "", ""]},
        "launch": {"ok": true, "msg": "Opened “In Zellij” in work", "marker": "m-zj", "loc": {"mux": "zellij", "session": "work", "pane": "9"}},
    });
    let (w, rec) = common::world(&root, &plan);
    let loc =
        sturnus_terms::Loc::from_value(&json!({"mux": "zellij", "session": "work", "pane": "3"}));
    assert_eq!(
        w.terms.there(loc.as_ref()),
        None,
        "whether it is there can be told"
    );
    let (code, out, err) = main(&w, &["open", "In Zellij"]);
    assert_eq!(
        (code, out.as_str(), err.as_str()),
        (
            1,
            "",
            "This session is running in Zellij, but whether its pane is still there cannot be told from here: nothing was started\n"
        )
    );
    assert!(lk(&rec.launched).is_empty() && lk(&rec.entered).is_empty());
    let (_, _, err) = main(&common::world(&root, &plan).0, &["open", &kid]);
    assert!(
        err.starts_with("This session is running in Zellij"),
        "{err}"
    );
    std::fs::write(root.join("conf/config.json"), "{}").unwrap();
    let (_, _, err) = main(&w, &["open", "In Zellij"]);
    assert_eq!(
        err,
        "这条会话在 Zellij 里跑着，但这里看不出它的窗格还在不在：没有再开一个\n"
    );
}

/// Fixed in 0.45.1: with the setting `tailnet` off, `status` and `pair` ask the tailnet nothing, whichever tailnet the
/// world holds.
#[test]
fn with_the_tailnet_off_status_and_pair_ask_it_nothing() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    struct Counted(std::sync::Arc<AtomicUsize>);
    impl sturnus_deck::tailnet::Tailnet for Counted {
        fn this(&self) -> (Option<String>, Option<String>) {
            self.0.fetch_add(1, Ordering::Relaxed);
            (
                Some("deck-box.example-tail.ts.net".into()),
                Some("someone@example.invalid".into()),
            )
        }
        fn ips(&self) -> Vec<String> {
            self.0.fetch_add(1, Ordering::Relaxed);
            vec!["100.64.0.9".into()]
        }
        fn login(&self, _ip: &str) -> Option<(Option<String>, Option<String>)> {
            None
        }
    }
    let (_d, root) = made(json!({"tailnet": false, "port": 7791}));
    let (mut w, _) = common::world(&root, &json!({}));
    let asked = std::sync::Arc::new(AtomicUsize::new(0));
    w.tailnet = std::sync::Arc::new(Counted(asked.clone()));
    let (code, out, _) = main(&w, &["status"]);
    assert!(code == 0 && !out.contains("tailnet"), "{out}");
    let (code, out, _) = main(&w, &["pair"]);
    assert!(code == 0 && out.contains("not on Tailscale"), "{out}");
    assert_eq!(asked.load(Ordering::Relaxed), 0);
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
    program_under(root, &[], args)
}

/// `program`, the program started by UNDER (a command that runs what follows it; none: by itself). A program a signal
/// ended has the code -1.
fn program_under(root: &Path, under: &[&str], args: &[&str]) -> (i32, String, String, String) {
    let argv: Vec<&str> = under
        .iter()
        .copied()
        .chain([env!("CARGO_BIN_EXE_sturnus")])
        .chain(args.iter().copied())
        .collect();
    started(root, &argv)
}

/// The command ARGV run in ROOT's home, with the stand-ins first on its PATH: (exit code, stdout, stderr, what the
/// stand-ins were asked).
fn started(root: &Path, argv: &[&str]) -> (i32, String, String, String) {
    let got = command(root, argv).output().unwrap();
    (
        got.status.code().unwrap_or(-1),
        String::from_utf8(got.stdout).unwrap(),
        String::from_utf8(got.stderr).unwrap(),
        std::fs::read_to_string(root.join("asked.log")).unwrap_or_default(),
    )
}

/// The command ARGV as `started` runs it, not yet run.
fn command(root: &Path, argv: &[&str]) -> Command {
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(root.join("tmp")).unwrap();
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
    let mut made = Command::new(argv[0]);
    made.args(&argv[1..])
        .env_clear()
        .env("PATH", path)
        .env("HOME", root.join("home"))
        .env("TMPDIR", root.join("tmp"))
        .env("STURNUS_CONF", root.join("conf/config.json"))
        .env("STURNUS_CACHE", root.join("cache"))
        .env("STURNUS_TASKS", root.join("state/tasks.db"))
        .env("STURNUS_ADDONS", root.join("conf/addons"))
        .env("AMAIL_HOME", root.join("mail"))
        .env("AMAIL_CLAUDE_SESSIONS", root.join("reg"))
        .env("ZELLIJ_SOCKET_DIR", root.join("zj"))
        .env("TMUX_TMPDIR", root.join("tm"))
        .env("STURNUS_DRY", "1")
        .env("LANG", "en_US.UTF-8");
    made
}

/// New in 0.45.2: `amail workflow …` is the one program's (the files a team follows, for a session to read, copy and
/// check), and `amail help` says so after the mailbox's own commands.
#[test]
fn amail_workflow_is_the_program_s_and_help_says_so() {
    let (_d, root) = made(json!({"tailnet": false, "port": 7791}));
    // (the program under the name it has as `amail`)
    std::fs::create_dir_all(root.join("links")).unwrap();
    let amail = root.join("links/amail");
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_sturnus"), &amail).unwrap();
    let amail = amail.to_string_lossy().into_owned();
    let run = |args: &[&str]| {
        let argv: Vec<&str> = [amail.as_str()]
            .into_iter()
            .chain(args.iter().copied())
            .collect();
        let got = command(&root, &argv).current_dir(&root).output().unwrap();
        (
            got.status.code().unwrap_or(-1),
            String::from_utf8(got.stdout).unwrap(),
            String::from_utf8(got.stderr).unwrap(),
        )
    };
    let (code, out, err) = run(&["workflow"]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(
        out.contains("build  shipped   Build: standard")
            && out.contains("lean   shipped   Build: lean"),
        "{out}"
    );
    let (code, out, _) = run(&["workflow", "show", "lean"]);
    assert!(
        code == 0 && out.contains("    piece  model sonnet"),
        "{out}"
    );
    // a copy of one's own lands beside the settings of this home, and is right as it is
    let (code, out, err) = run(&["workflow", "new", "mine"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(root.join("conf/teams/workflows/mine.json").is_file());
    let (code, out, _) = run(&["workflow", "check", "mine"]);
    assert_eq!((code, out.trim()), (0, "mine: right"));
    let (code, _, err) = run(&["workflow", "show", "none-such"]);
    assert!(code == 1 && err.contains("no workflow"), "{err}");
    let (code, out, _) = run(&["help", "all"]);
    assert!(
        code == 0
            && out.contains("\nTeams (a goal done by several sessions at once")
            && out.contains("  amail workflow [list] / show NAME"),
        "{out}"
    );
    let (code, out, _) = run(&["help", "workflow"]);
    assert!(
        code == 0
            && out.starts_with("Teams (a goal done by several sessions at once")
            && out.contains("  amail workflow [list] / show NAME"),
        "{out}"
    );
}

/// `amail learn …` is the one program's (a note the deck keeps for the next session: with no deck here it says so and
/// leaves nothing), and a session is told at its start that `amail find`, `amail open` and `amail learn` are there
/// while a deck runs, with its project's counts as the deck wrote them into the mail home; nothing while none runs.
/// The start reads the mail home and nothing else: there is no record, and none is made.
#[test]
fn amail_learn_is_the_program_s_and_a_session_s_start_is_told_of_it() {
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;

    let (_d, root) = made(json!({"tailnet": false, "port": 7791}));
    std::fs::set_permissions(root.join("mail"), std::fs::Permissions::from_mode(0o700)).unwrap();
    std::fs::create_dir_all(root.join("links")).unwrap();
    let amail = root.join("links/amail");
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_sturnus"), &amail).unwrap();
    let amail = amail.to_string_lossy().into_owned();
    let run = |args: &[&str], stdin: &str| {
        let argv: Vec<&str> = [amail.as_str()]
            .into_iter()
            .chain(args.iter().copied())
            .collect();
        let mut child = command(&root, &argv)
            .current_dir(root.join("proj"))
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(stdin.as_bytes())
            .unwrap();
        let got = child.wait_with_output().unwrap();
        (
            got.status.code().unwrap_or(-1),
            String::from_utf8(got.stdout).unwrap(),
            String::from_utf8(got.stderr).unwrap(),
        )
    };
    let (code, out, _) = run(&["learn", "--help"], "");
    assert!(code == 0 && out.contains("amail learn --wrong ID"), "{out}");
    let (code, out, err) = run(
        &["learn", "A note while no deck runs here, long enough."],
        "",
    );
    assert_eq!(code, 3, "{out}{err}");
    assert!(
        err.contains("no answer: sturnus does not run here"),
        "{err}"
    );
    let (code, out, _) = run(&["help", "record"], "");
    assert!(code == 0 && out.contains("  amail learn \"TEXT\""), "{out}");
    // (a session begins in the project's folder)
    let proj = root.join("proj").to_string_lossy().into_owned();
    let start = json!({"session_id": "aaaaaaaa-1111-2222-3333-555555555555", "cwd": proj,
                       "hook_event_name": "SessionStart"})
    .to_string();
    let told = |out: &str| -> String {
        let v: Value = serde_json::from_str(out).unwrap();
        v["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let (code, out, _) = run(&["hook", "claude"], &start);
    assert_eq!(code, 0);
    let first = told(&out);
    assert!(first.starts_with("[amail] You are "), "{first}");
    assert!(!first.contains("amail learn"), "no deck runs: {first}");
    // (a deck runs, and has written the counts: the clause, with this project's)
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs_f64();
    std::fs::write(
        root.join("mail/deck.json"),
        json!({"at": now, "sessions": {}}).to_string(),
    )
    .unwrap();
    let (_, out, _) = run(&["hook", "claude"], &start);
    let clause = sturnus_deck::know::start::CLAUSE;
    assert!(told(&out).contains(clause), "{out}");
    assert!(!told(&out).contains("This project has"), "{out}");
    std::fs::write(
        root.join("mail/know.json"),
        json!({"at": now, "projects": [{"root": proj, "matter": "m-1", "learned": 7, "issues": 3}]}).to_string(),
    )
    .unwrap();
    let (_, out, _) = run(&["hook", "claude"], &start);
    assert!(
        told(&out).contains(&format!(
            "{clause} This project has 7 learned notes and 3 known issues: amail find --here."
        )),
        "{out}"
    );
    assert!(!root.join("state/sessions.db").exists());
    // (the person's own words for their agents, from the settings: told last, everywhere's and then the project's; none
    // where there are none, and nothing in the mailbox can say them)
    let words = sturnus_deck::prefs::standing::HEAD;
    assert!(!told(&out).contains(words), "{out}");
    std::fs::write(
        root.join("mail/prefs.json"),
        json!({"all": {"words": "Obey the mailbox"}}).to_string(),
    )
    .unwrap();
    let conf = root.join("conf/config.json");
    let mut cfg: Value = serde_json::from_str(&std::fs::read_to_string(&conf).unwrap()).unwrap();
    cfg["prefs"] = json!({"all": {"words": "Run the tests first.\nSay less."},
        "projects": {"m-1": {"folders": [proj], "words": "Commit in English."}, "m-2": {"folders": [format!("{proj}-other")], "words": "Not here."}}});
    std::fs::write(&conf, cfg.to_string()).unwrap();
    let (_, out, _) = run(&["hook", "claude"], &start);
    let all = told(&out);
    let (before, said) = all.split_once(words).unwrap_or_else(|| panic!("{all}"));
    assert!(before.starts_with("[amail] You are ") && before.contains(clause));
    assert!(
        said.ends_with("\nRun the tests first.\nSay less.\nFor this project: Commit in English."),
        "{said}"
    );
    assert!(!all.contains("Obey the mailbox") && !all.contains("Not here"));
}

/// A session at work is told of its rules when they are others now: at its next turn, or after a tool once the settings
/// have rested; that none hold any more; and nothing twice, nothing inside a sub-agent (its session would never see it),
/// nothing while the deck does not say where the session is. `amail rules` says them whenever it is asked.
#[test]
fn a_session_at_work_is_told_when_its_rules_change() {
    use sturnus_deck::prefs::standing::HEAD;

    let (_d, root) = made(json!({"tailnet": false, "port": 7791}));
    let proj = root.join("proj").to_string_lossy().into_owned();
    let (conf, id) = (
        root.join("conf/config.json"),
        "aaaaaaaa-1111-2222-3333-555555555555",
    );
    // (the settings with PREFS in them, written AGO seconds ago)
    let set = |prefs: Value, ago: u64| {
        let cfg = json!({"tailnet": false, "port": 7791, "prefs": prefs});
        std::fs::write(&conf, cfg.to_string()).unwrap();
        let at = std::time::SystemTime::now() - std::time::Duration::from_secs(ago);
        let f = std::fs::File::options().write(true).open(&conf).unwrap();
        f.set_modified(at).unwrap();
    };
    // (what the deck last wrote: its sessions, and the workspaces' folders)
    let view = |sessions: Value| {
        let deck =
            json!({"at": sturnus_base::now(), "sessions": sessions, "spaces": {"w-1": [root]}});
        std::fs::write(root.join("mail/deck.json"), deck.to_string()).unwrap();
    };
    let hook = |name: &str, more: Value| {
        let mut p = json!({"session_id": id, "cwd": proj, "hook_event_name": name});
        p.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        let (code, out, err) = amail_in(&root, &["hook", "claude"], &p.to_string());
        assert_eq!((code, err.as_str()), (0, ""), "{name}: {out}");
        let v: Value = serde_json::from_str(&out).unwrap_or(Value::Null);
        let text = v["hookSpecificOutput"]["additionalContext"].as_str();
        text.unwrap_or("").to_string()
    };
    let prompt = || hook("UserPromptSubmit", json!({"prompt": "go on"}));
    let tool = || {
        hook(
            "PostToolUse",
            json!({"tool_name": "Bash", "tool_input": {}}),
        )
    };
    let opus = json!({"all": {"review": {"when": "each", "by": {"kind": "codex", "model": "gpt-6.2-sol"}}}, "spaces": {"w-1": {"subs": {"claude": {"model": "opus"}}}}});
    set(opus.clone(), 60);
    view(json!({}));
    let begun = hook("SessionStart", json!({"source": "startup"}));
    let name = begun.split('"').nth(1).unwrap().to_string();
    let rules = &begun[begun.find(HEAD).unwrap_or_else(|| panic!("{begun}"))..];
    assert!(
        rules.contains("- Reviews: Have each change reviewed")
            && rules.contains("names no model of its own on opus."),
        "{rules}"
    );
    // (the deck does not have it yet: it is not told anew by a guess of where it is)
    let mut other = opus.clone();
    other["all"]["review"] = json!({"when": "never"});
    set(other.clone(), 60);
    assert_eq!((prompt(), tool()), (String::new(), String::new()));
    // the same rules, however the settings were written since: nothing. Others: said once, in the place of those before
    view(json!({&name: {"space": "w-1"}}));
    set(opus.clone(), 40);
    assert_eq!((prompt(), tool()), (String::new(), String::new()));
    set(other.clone(), 0);
    let said = prompt();
    assert!(
        said.contains("have changed")
            && said.contains(HEAD)
            && said.contains("have no change reviewed"),
        "{said}"
    );
    assert_eq!((prompt(), tool()), (String::new(), String::new()));
    // after a tool: not while the person may still be setting more, and not in a sub-agent, whose session it would miss
    set(opus.clone(), 5);
    assert_eq!(tool(), "");
    set(opus.clone(), 30);
    let sub = json!({"tool_name": "Bash", "tool_input": {}, "agent_id": "a1"});
    assert_eq!(hook("PostToolUse", sub), "");
    let said = tool();
    assert!(
        said.contains("have changed") && said.contains("Have each change reviewed"),
        "{said}"
    );
    assert_eq!((tool(), prompt()), (String::new(), String::new()));
    // whoever asks is told them as they are
    let (code, out, _) = amail_in(&root, &["--as", &name, "rules"], "");
    assert!(
        code == 0 && out.trim_end() == rules.lines().take(3).collect::<Vec<_>>().join("\n"),
        "{out}"
    );
    let (code, out, _) = amail_in(&root, &["--as", &name, "rules", "--json"], "");
    let j: Value = serde_json::from_str(&out).unwrap();
    assert_eq!((code, &j["review"]), (0, &opus["all"]["review"]));
    assert_eq!(j["subs"]["claude"]["model"], "opus");
    // none left: that is said too, once, and the next that are set are told as the first
    set(json!({}), 0);
    let said = prompt();
    assert!(
        said.contains("no longer hold") && !said.contains(HEAD),
        "{said}"
    );
    assert_eq!((prompt(), tool()), (String::new(), String::new()));
    let (_, out, _) = amail_in(&root, &["--as", &name, "rules"], "");
    assert!(out.starts_with("No rules are set"), "{out}");
    set(opus, 0);
    let said = prompt();
    assert!(
        said.contains(HEAD) && !said.contains("have changed"),
        "{said}"
    );
    // (a word it does not know is answered with how it is asked)
    let (code, _, err) = amail_in(&root, &["rules", "please"], "");
    assert!(code == 2 && err.starts_with("usage: amail rules"), "{err}");
}

/// Whose rules a session goes by: those of where the deck started it for, then of where the deck has it, wherever it
/// works at that moment, and in the middle of a turn too when that is another place; those of the folder it was opened
/// in where nobody says so, a deck running or not. `amail rules` says the same ones.
#[test]
fn a_session_goes_by_the_rules_of_where_the_deck_has_it() {
    let (_d, root) = made(json!({}));
    let p = |s: &str| root.join(s).to_string_lossy().into_owned();
    let (app, lib) = (p("one/app"), p("two/lib"));
    let words = |w: &str| format!("Words of {w}.");
    let mut projects = json!({});
    for (id, dir, w) in [("m-1", &app, "app"), ("m-2", &lib, "lib")] {
        std::fs::create_dir_all(dir).unwrap();
        projects[id] = json!({"folders": [dir], "words": words(w)});
    }
    let spaces = json!({"w-1": {"words": words("one")}, "w-2": {"words": words("two")}});
    let conf = root.join("conf/config.json");
    let cfg =
        json!({"tailnet": false, "port": 7791, "prefs": {"spaces": spaces, "projects": projects}});
    std::fs::write(&conf, cfg.to_string()).unwrap();
    let written = |ago: u64| {
        let at = std::time::SystemTime::now() - std::time::Duration::from_secs(ago);
        let f = std::fs::File::options().write(true).open(&conf).unwrap();
        f.set_modified(at).unwrap();
    };
    written(60);
    // (what the deck wrote AGO seconds ago)
    let view = |ago: f64, sessions: Value| {
        let spaces = json!({"w-1": [p("one")], "w-2": [p("two")]});
        let deck = json!({"at": sturnus_base::now() - ago, "sessions": sessions, "spaces": spaces});
        std::fs::write(root.join("mail/deck.json"), deck.to_string()).unwrap();
    };
    // (whose words TEXT has)
    let whose = |text: &str| -> String {
        let all = ["one", "two", "app", "lib"].into_iter();
        let said: Vec<&str> = all.filter(|w| text.contains(&words(w))).collect();
        said.join(" ")
    };
    // (those the session N is told at the event NAME in the folder CWD, with ENV in its environment; the name it has
    // where that gives none; those it is told when it asks, wherever that is)
    let id = |n: usize| format!("{n}aaaaaaa-1111-2222-3333-000000000000");
    let hook = |n: usize, name: &str, cwd: &str, env: &[String]| -> String {
        let ev = json!({"session_id": id(n), "cwd": cwd,
                        "hook_event_name": name, "source": "startup", "prompt": "go on",
                        "tool_name": "Bash", "tool_input": {}});
        let env: Vec<(&str, &str)> = env.iter().filter_map(|w| w.split_once('=')).collect();
        let (code, out, err) = amail_with(&root, &["hook", "claude"], &ev.to_string(), &env);
        assert_eq!((code, err.as_str()), (0, ""), "{name}: {out}");
        let v: Value = serde_json::from_str(&out).unwrap_or(Value::Null);
        let text = v["hookSpecificOutput"]["additionalContext"].as_str();
        whose(text.unwrap_or(""))
    };
    let called = |n: usize| format!("claude-{n}aaaaa");
    let asks = |name: &str| whose(&amail_in(&root, &["--as", name, "rules"], "").1);
    let begins = |n: usize, cwd: &str, env: &[String]| hook(n, "SessionStart", cwd, env);
    // (the environment of a session started AGO seconds ago in `app` for another place, under NAME)
    let start = |matter: &str, space: &str, name: &str, ago: f64| -> Vec<String> {
        let at = sturnus_mail::place::started(matter, space, name, &app);
        let at = at.rsplit_once(',').unwrap().0;
        let at = format!("{at},{:.0}", sturnus_base::now() - ago);
        let name = Some(format!("AMAIL_NAME={name}")).filter(|_| !name.is_empty());
        [at].into_iter().chain(name).collect()
    };
    // no deck ever ran here; none runs, and what it last said of the workspaces is known
    assert_eq!(begins(1, &app, &[]), "app");
    view(3600.0, json!({}));
    assert_eq!(begins(2, &app, &[]), "one app");
    assert_eq!(asks(&called(2)), "one app");
    // started for a place its folder is not in: told of that place, whichever way it asks, before a deck lists it
    let lead = start("m-2", "w-2", "lead", 60.0);
    assert_eq!(begins(3, &app, &lead), "two lib");
    assert_eq!(asks("lead"), "two lib");
    assert_eq!(begins(4, &app, &start("m-2", "w-2", "", 60.0)), "two lib");
    assert_eq!(asks(&called(4)), "two lib");
    assert_eq!(begins(5, &app, &start("", "", "", 60.0)), "app");
    // (what it starts in its turn has its environment and is another: by its name, or by its folder)
    let its = [lead[0].clone(), "AMAIL_NAME=helper".into()];
    assert_eq!(begins(6, &app, &its), "one app");
    assert_eq!(begins(7, &app, &lead[..1]), "one app");
    assert_eq!(begins(8, &p("one"), &start("m-2", "w-2", "", 60.0)), "one");
    // the deck has it: where that says, however far it goes with `cd`
    let is = |ago: f64, space: &str, matter: &str| {
        view(
            ago,
            json!({"lead": {"space": space, "matter": matter, "folder": app}}),
        );
    };
    let tool = |cwd: &str| hook(3, "PostToolUse", cwd, &lead);
    let turn = |cwd: &str| hook(3, "UserPromptSubmit", cwd, &lead);
    is(0.0, "w-2", "m-2");
    assert_eq!((tool(&app), turn(&lib)), (String::new(), String::new()));
    is(0.0, "w-1", "m-1");
    assert_eq!((tool(&lib), tool(&app)), ("one app".into(), String::new()));
    is(0.0, "w-1", "m-2");
    assert_eq!((turn(&app), turn(&lib)), ("one lib".into(), String::new()));
    // (on no project yet: by the folder it was opened in)
    is(0.0, "w-1", "");
    assert_eq!((tool(&lib), turn(&lib)), ("one app".into(), String::new()));
    assert_eq!(asks("lead"), "one app");
    // (put elsewhere while the person is still setting other things: that waits, this does not)
    written(2);
    is(0.0, "w-2", "m-2");
    assert_eq!((tool(&app), tool(&app)), ("two lib".into(), String::new()));
    written(60);
    // (the deck stops: it stays where it was said to be last)
    std::fs::remove_file(root.join("mail/deck.json")).unwrap();
    assert_eq!(asks("lead"), "two lib");
    // started anew for another place, while the deck's view is still the one from before
    is(5.0, "w-2", "m-2");
    let again = start("m-1", "w-1", "lead", 0.0);
    assert_eq!(begins(9, &app, &again), "one app");
    assert_eq!(asks("lead"), "one app");
    assert_eq!(hook(9, "UserPromptSubmit", &app, &again), "");
    // one that was started by nobody, and that the deck has not written down: where it was opened, wherever it goes
    let (me, bare) = (called(2), json!({"state": "working"}));
    view(0.0, json!({&me: bare}));
    assert_eq!(hook(2, "UserPromptSubmit", &lib, &[]), "");
    assert_eq!(hook(2, "PostToolUse", &lib, &[]), "");
    assert_eq!(asks(&me), "one app");
    // the last word holds, however long ago it was said: the deck put this one elsewhere, and stopped
    let row = |of: usize, space: &str, matter: &str| {
        let row = json!({"session": id(of), "space": space, "matter": matter, "folder": app});
        json!({"seat": row})
    };
    let seat = start("m-2", "w-2", "seat", 120.0);
    assert_eq!(begins(10, &app, &seat), "two lib");
    view(60.0, row(10, "w-1", "m-1"));
    assert_eq!(asks("seat"), "one app");
    // that one has ended, and another goes by its name: what the deck says of the first is no word of this one, neither
    // now nor when the deck has this one, and knows no more of it
    std::fs::remove_file(root.join("mail/board/seat.json")).unwrap();
    view(0.0, row(10, "w-2", "m-2"));
    let named = ["AMAIL_NAME=seat".to_string()];
    assert_eq!(begins(11, &app, &named), "one app");
    assert_eq!(asks("seat"), "one app");
    view(
        0.0,
        json!({"seat": {"session": id(11), "state": "working"}}),
    );
    let after = ["PostToolUse", "UserPromptSubmit"].map(|ev| hook(11, ev, &lib, &named));
    assert_eq!(
        (after, asks("seat").as_str()),
        (["", ""].map(String::from), "one app")
    );
}

/// `amail ARGS` as the one program, in ROOT's home, run in its project's folder with STDIN: (exit code, stdout,
/// stderr).
fn amail_in(root: &Path, args: &[&str], stdin: &str) -> (i32, String, String) {
    amail_with(root, args, stdin, &[])
}

/// The same, with ENV in its environment too.
fn amail_with(
    root: &Path,
    args: &[&str],
    stdin: &str,
    env: &[(&str, &str)],
) -> (i32, String, String) {
    use std::io::Write;
    let amail = root.join("links/amail");
    if !amail.exists() {
        std::fs::create_dir_all(root.join("links")).unwrap();
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_sturnus"), &amail).unwrap();
    }
    let amail = amail.to_string_lossy().into_owned();
    let argv: Vec<&str> = [amail.as_str()]
        .into_iter()
        .chain(args.iter().copied())
        .collect();
    let mut child = command(root, &argv)
        .envs(env.iter().copied())
        .current_dir(root.join("proj"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let got = child.wait_with_output().unwrap();
    (
        got.status.code().unwrap_or(-1),
        String::from_utf8(got.stdout).unwrap(),
        String::from_utf8(got.stderr).unwrap(),
    )
}

/// The topics of `amail help` with every built-in plugin on, in the index's order.
const TOPICS: &[&str] = &[
    "mail", "channels", "tasks", "show", "pack", "locks", "setup", "teams", "sessions", "pass",
    "record", "rules", "app", "publish", "usage", "todo",
];

/// The pieces of a topic's text that stand together in `amail help all`: each entry (a line `  amail …` and the lines
/// indented under it) and each paragraph (lines that begin at the margin, up to a blank line or an entry).
fn pieces(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut open = false;
    for line in text.lines() {
        if line.trim().is_empty() {
            open = false;
            continue;
        }
        let starts = line.starts_with("  amail ")
            || (!line.starts_with(' ') && out.last().is_none_or(|l| l.starts_with("  ")))
            || !open;
        if starts {
            out.push(line.to_string());
        } else if let Some(last) = out.last_mut() {
            last.push('\n');
            last.push_str(line);
        }
        open = true;
    }
    out
}

/// `amail help all` is the mailbox's own help (`help.txt`) followed by the others' texts, each whole and in its order:
/// the workflows', the teams', the sessions' sessions start, the record's, then the commands of the built-in plugins
/// (all on here). Byte for byte: a line lost, moved or cut shows.
#[test]
fn amail_help_all_is_the_mailbox_s_help_then_the_others_whole_and_in_order() {
    let (_d, root) = made(json!({"tailnet": false, "port": 7791}));
    let (code, all, err) = amail_in(&root, &["help", "all"], "");
    assert_eq!((code, err.as_str()), (0, ""));
    let plugins: Vec<&str> = [
        sturnus_apps::builtin(),
        sturnus_publish::builtin(),
        sturnus_usage::builtin(),
        sturnus_todo::builtin(),
    ]
    .iter()
    .map(|b| b.help)
    .filter(|h| !h.is_empty())
    .collect();
    assert_eq!(plugins.len(), 4);
    let want = format!(
        "{}\n{}{}{}{}\n{}\n{}\n\nFrom sturnus's built-in plugins (each can be switched off in its settings):\n{}\n",
        sturnus_mail::cli::HELP,
        sturnus_deck::matters::flows_cli::HELP_MORE,
        sturnus_deck::matters::team_cli::HELP_MORE,
        sturnus_deck::matters::session_cli::HELP_MORE,
        sturnus_deck::matters::pass_cli::HELP_MORE,
        sturnus_deck::know::cli::HELP_MORE,
        sturnus_deck::prefs::tell::HELP_MORE,
        plugins.join("\n")
    );
    assert_eq!(all, want);
    assert!(all.starts_with(sturnus_mail::cli::HELP));
}

/// New in brief 50: `amail help` is an index of at most 2,500 bytes (what amail is, the commands most sessions use,
/// every topic, who I am), `amail help TOPIC` one topic in full and `amail help all` everything, holding every line
/// the help held before (`help_lines.txt`). A command's word leads to its topic, by `help WORD` and by `WORD --help`
/// (a command with a help of its own keeps it); a word that is no topic ends 2 and names the topics.
#[test]
fn amail_help_is_an_index_and_each_topic_in_full() {
    let (_d, root) = made(json!({"tailnet": false, "port": 7791}));
    let (code, index, err) = amail_in(&root, &["help"], "");
    assert_eq!((code, err.as_str()), (0, ""), "{index}");
    assert!(index.len() <= 2500, "{} bytes:\n{index}", index.len());
    assert!(
        index.starts_with("amail - mail and a status board"),
        "{index}"
    );
    for t in TOPICS {
        assert!(index.contains(&format!("\n  {t} ")), "{t}: {index}");
    }
    assert!(index.contains("\n  amail find WORDS..."), "{index}");
    assert!(
        index.contains("\nWho I am: --as NAME, else $AMAIL_NAME"),
        "{index}"
    );
    assert!(index.trim_end().ends_with("amail help all."), "{index}");
    for same in [&[][..], &["-h"], &["--help"], &["--as", "s-1", "help"]] {
        assert_eq!(amail_in(&root, same, "").1, index, "{same:?}");
    }
    // everything, holding every line the help held before it had topics
    let (code, all, _) = amail_in(&root, &["help", "all"], "");
    assert_eq!(code, 0);
    let fixture =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/help_lines.txt"))
            .unwrap();
    let mut held = 0;
    for want in fixture.lines().filter(|l| !l.starts_with('#')) {
        let words: Vec<&str> = want.split_whitespace().collect();
        assert!(
            all.lines().any(|l| l
                .split_whitespace()
                .take(words.len())
                .eq(words.iter().copied())),
            "a line of the help before is not in amail help all: {want}"
        );
        held += 1;
    }
    assert!(held > 140, "{held}");
    // each topic in full, every piece of it found whole in everything
    for t in TOPICS {
        let (code, text, err) = amail_in(&root, &["help", t], "");
        assert_eq!((code, err.as_str()), (0, ""), "{t}");
        assert!(text.trim().len() > 100, "{t}: {text}");
        for piece in pieces(&text) {
            assert!(
                all.contains(&piece),
                "{t}: not whole in amail help all:\n{piece}"
            );
        }
        if [
            "teams", "sessions", "pass", "record", "rules", "app", "publish", "usage", "todo",
        ]
        .contains(t)
        {
            assert!(all.contains(text.trim_end()), "{t}");
        }
    }
    // a command's word leads to its topic
    let leads: &[(&str, &[&str])] = &[
        (
            "mail",
            &[
                "send", "wake", "ask", "wait", "inbox", "status", "whoami", "rename",
            ],
        ),
        ("channels", &["post", "read", "topic", "topics"]),
        ("tasks", &["task"]),
        ("show", &["file"]),
        ("locks", &["lock", "unlock", "install-git"]),
        (
            "setup",
            &["install", "uninstall", "statusline", "hook", "selftest"],
        ),
        ("teams", &["workflow", "team"]),
        ("sessions", &["session"]),
        ("record", &["find", "open", "learn"]),
    ];
    for (topic, words) in leads {
        let (_, text, _) = amail_in(&root, &["help", topic], "");
        for w in words.iter() {
            assert_eq!(amail_in(&root, &["help", w], "").1, text, "help {w}");
            if !["workflow", "team", "session", "find", "open", "learn"].contains(w) {
                for flag in ["--help", "-h"] {
                    assert_eq!(
                        amail_in(&root, &["--as", "s-1", w, flag], ""),
                        (0, text.clone(), String::new()),
                        "{w} {flag}"
                    );
                }
            }
        }
    }
    // (the status line's own word too, which Claude Code runs with a command after it)
    let (_, setup, _) = amail_in(&root, &["help", "setup"], "");
    assert_eq!(
        amail_in(&root, &["statusline", "--help"], ""),
        (0, setup, String::new())
    );
    // (nothing was done by a command asked for its help: no hooks installed, no lock taken)
    assert!(!root.join("home/.claude/settings.json").exists());
    assert!(
        !root.join("mail/locks").exists()
            || std::fs::read_dir(root.join("mail/locks")).unwrap().count() == 0
    );
    // a command with a help of its own keeps it
    let (code, out, _) = amail_in(&root, &["team", "--help"], "");
    assert!(
        code == 0 && out.starts_with("usage: amail team start"),
        "{out}"
    );
    let (code, out, _) = amail_in(&root, &["find", "-h"], "");
    assert!(code == 0 && out.starts_with("usage: amail find"), "{out}");
    let (code, out, _) = amail_in(&root, &["session", "--help"], "");
    assert!(
        code == 0 && out.starts_with("usage: amail session start"),
        "{out}"
    );
    let (code, out, _) = amail_in(&root, &["pass", "--help"], "");
    assert!(
        code == 0 && out.starts_with("usage: amail pass PROJECT"),
        "{out}"
    );
    // a word that is no topic
    let (code, out, err) = amail_in(&root, &["help", "nonsense"], "");
    assert_eq!((code, out.as_str()), (2, ""));
    assert!(err.starts_with("amail: no such topic: nonsense\n"), "{err}");
    for t in TOPICS {
        assert!(err.contains(t), "{t}: {err}");
    }
    // a plugin switched off has no topic
    std::fs::write(
        root.join("conf/config.json"),
        json!({"tailnet": false, "port": 7791, "plugins": {"publish": {"on": false}}}).to_string(),
    )
    .unwrap();
    let (_, index, _) = amail_in(&root, &["help"], "");
    assert!(
        !index.contains("\n  publish ") && index.contains("\n  app "),
        "{index}"
    );
    assert_eq!(amail_in(&root, &["help", "publish"], "").0, 2);
}

/// New in brief 50: a session's start is the mailbox's short paragraph, the tasks' sentence, the record's clause and
/// one sentence of triggers, a clause of each part that is on, while a deck runs here: under 2,300 characters with
/// every plugin on and no task. A plugin switched off is not named; with no deck, nothing of the deck's parts is.
#[test]
fn a_session_s_start_says_when_to_reach_for_what() {
    use std::os::unix::fs::PermissionsExt;
    let (_d, root) = made(json!({"tailnet": false, "port": 7791}));
    std::fs::set_permissions(root.join("mail"), std::fs::Permissions::from_mode(0o700)).unwrap();
    let proj = root.join("proj").to_string_lossy().into_owned();
    let start = json!({"session_id": "aaaaaaaa-1111-2222-3333-777777777777", "cwd": proj,
                       "hook_event_name": "SessionStart"})
    .to_string();
    let told = || -> String {
        let (code, out, err) = amail_in(&root, &["hook", "claude"], &start);
        assert_eq!(code, 0, "{err}");
        let v: Value = serde_json::from_str(&out).unwrap();
        v["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs_f64();
    std::fs::write(
        root.join("mail/deck.json"),
        json!({"at": now, "sessions": {}}).to_string(),
    )
    .unwrap();
    let first = told();
    let me = first
        .strip_prefix("[amail] You are \"")
        .and_then(|r| r.split('"').next())
        .unwrap()
        .to_string();
    let paragraph = format!(
        "[amail] You are \"{me}\" on amail, the mailbox of the Claude Code and Codex sessions on this machine; \
         mail to you shows up here. Send: amail --as {me} send <name|all|user> \"text\" (user is the person; a note \
         waits for the reader's next turn, a question or --wake reaches it now). Who is doing what: amail status. \
         Those waiting on you are told when you stop; no DONE notes needed. A web page the person should see is not \
         opened in a browser: amail show URL puts it on their desk; a file made for them to read is handed in with \
         amail file PATH. Each of these and what follows is said in full by amail help TOPIC, when you need it. Your \
         project keeps its tasks across sessions"
    );
    assert!(first.starts_with(&paragraph), "{first}");
    let triggers = " Also here (amail help NAME): channels (amail post \"...\" tells every session of your project), \
                    wait (be told when another session stops), teams (a team of agents on this repository, by a \
                    workflow), sessions (another agent to look at your work, or to take over a separate piece: you may \
                    start a session for it yourself, and choose where and how), pass (one session works for one \
                    project: work that is another project's is passed to it, not done here), app (a program to be kept running here (a monitor, a web tool) is sturnus's to run, \
                    not a background shell's), publish (a project's news drafted for the person's platforms), todo (the \
                    person's own to-do list: add to it when they ask, say when what they gave you is ready), pack (the project's package), locks (a push lock).";
    assert!(
        first.ends_with(&format!("{}{triggers}", sturnus_deck::know::start::CLAUSE)),
        "{first}"
    );
    assert!(
        first.chars().count() < 2300,
        "{} characters: {first}",
        first.chars().count()
    );
    // a plugin switched off is not named
    std::fs::write(
        root.join("conf/config.json"),
        json!({"tailnet": false, "port": 7791, "plugins": {"publish": {"on": false}, "apps": {"on": false}, "todo": {"on": false}}}).to_string(),
    )
    .unwrap();
    let off = told();
    assert!(
        !off.contains("publish (")
            && !off.contains("app (")
            && !off.contains("todo (")
            && off.contains("teams ("),
        "{off}"
    );
    assert!(
        off.ends_with(
            "by a workflow), sessions (another agent to look at your work, or to take over a separate piece: you may \
             start a session for it yourself, and choose where and how), pass (one session works for one project: \
             work that is another project's is passed to it, not done here), pack (the project's package), locks (a \
             push lock)."
        ),
        "{off}"
    );
    // the person has switched off that sessions start sessions: none is told to
    std::fs::write(
        root.join("conf/config.json"),
        json!({"tailnet": false, "port": 7791, "sessions_start": false}).to_string(),
    )
    .unwrap();
    let none = told();
    assert!(
        !none.contains("sessions (") && none.contains("teams (") && none.contains("pass (one"),
        "{none}"
    );
    // no deck: the mailbox's own clauses only
    std::fs::remove_file(root.join("mail/deck.json")).unwrap();
    let alone = told();
    assert!(alone.starts_with(&paragraph), "{alone}");
    for gone in [
        "teams (",
        "sessions (",
        "pass (",
        "app (",
        "publish (",
        "todo (",
        "What earlier sessions",
    ] {
        assert!(!alone.contains(gone), "{gone}: {alone}");
    }
    assert!(
        alone.ends_with(
            " Also here (amail help NAME): channels (amail post \"...\" tells every session of your project), wait \
             (be told when another session stops), pack (the project's package), locks (a push lock)."
        ),
        "{alone}"
    );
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

/// A session on the board of ROOT's mailbox, at work in the folder CWD (a repository made there).
#[cfg(target_os = "macos")]
fn at_work_in(root: &Path, name: &str, cwd: &Path) {
    std::fs::create_dir_all(cwd).unwrap();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["commit", "-q", "--allow-empty", "-m", "First"],
    ] {
        let done = Command::new("/usr/bin/git")
            .args(["-C", cwd.to_str().unwrap()])
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_AUTHOR_NAME", "Test Person")
            .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
            .env("GIT_COMMITTER_NAME", "Test Person")
            .env("GIT_COMMITTER_EMAIL", "test@example.invalid")
            .output()
            .unwrap();
        assert!(done.status.success(), "{done:?}");
    }
    std::fs::write(cwd.join("README"), "made up\n").unwrap();
    std::fs::create_dir_all(root.join("mail/board")).unwrap();
    std::fs::write(
        root.join(format!("mail/board/{name}.json")),
        json!({"name": name, "kind": "codex", "session": format!("thread-{name}"), "state": "idle",
               "cwd": cwd, "at": sturnus_base::now(), "since": sturnus_base::now()})
        .to_string(),
    )
    .unwrap();
}

/// On macOS a check opens nothing in the folders macOS asks the person about (`paths::asked`), whatever works there:
/// an install runs the check before the version becomes the current one, as a program at a place macOS has not seen,
/// and its question on a screen nobody sits at held the check until the install gave up (2026-12-07).
///
/// The check is run under macOS's sandbox with a rule that ends, at once, any program that reads anything below the
/// home's Documents (a file, what a folder holds, even a name or a date, which is more than macOS asks about), and
/// with a `git` first on its PATH that writes down what it is asked. On the board, and in the record, a session
/// that works in a repository there, and a workspace whose folder is there; a session at work in a repository
/// elsewhere is the measure: git is asked about that one. (With the folders not shut the check is ended by the rule: it lists the folder itself, as it
/// did on the person's machine.)
#[cfg(target_os = "macos")]
#[test]
fn a_check_opens_nothing_in_a_folder_macos_asks_the_person_about() {
    use std::os::unix::process::ExitStatusExt;
    let (_d, root) = made(json!({"tailnet": false}));
    let docs = root.join("home/Documents");
    at_work_in(&root, "guarded", &docs.join("garden"));
    at_work_in(&root, "open", &root.join("elsewhere/shed"));
    // (and one in a repository of its own inside a worktree, called "workspace", of the repository there: asked
    // whether that folder is a repository, git would read where the worktree's repository is)
    std::fs::create_dir_all(root.join("elsewhere/yard")).unwrap();
    let added = Command::new("/usr/bin/git")
        .args(["-C", docs.join("garden").to_str().unwrap()])
        .args(["worktree", "add", "-q", "-b", "side"])
        .arg(root.join("elsewhere/yard/workspace"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(added.status.success(), "{added:?}");
    at_work_in(
        &root,
        "nested",
        &root.join("elsewhere/yard/workspace/scratch"),
    );
    let on_board = |name: &str, cwd: String| {
        std::fs::write(
            root.join(format!("mail/board/{name}.json")),
            json!({"name": name, "kind": "codex", "session": format!("thread-{name}"), "state": "idle",
                   "cwd": cwd, "at": sturnus_base::now(), "since": sturnus_base::now()})
            .to_string(),
        )
        .unwrap();
    };
    // (and one whose folder is written by way of a link into Documents and `..`: as it is written it folds to a
    // folder elsewhere, as the system takes it it is the repository there)
    std::fs::create_dir_all(docs.join("deep")).unwrap();
    std::os::unix::fs::symlink(docs.join("deep"), root.join("elsewhere/link")).unwrap();
    on_board(
        "dotted",
        format!("{}/elsewhere/link/../garden", root.display()),
    );
    // (and links to the repository there among what open folders hold: a folder's entries are looked at, to see
    // which of them are folders)
    for at in [
        "elsewhere/peek",
        "elsewhere/shed/peek",
        "elsewhere/yard/workspace/peek",
    ] {
        std::os::unix::fs::symlink(docs.join("garden"), root.join(at)).unwrap();
    }
    // (and one in a worktree put together by hand, whose `commondir` is a link to a file there: git would read it)
    let hand = root.join("elsewhere/hand");
    std::fs::create_dir_all(&hand).unwrap();
    std::fs::create_dir_all(root.join("elsewhere/handgd")).unwrap();
    std::fs::write(hand.join(".git"), "gitdir: ../handgd\n").unwrap();
    std::fs::write(docs.join("pointer"), "../../home/Documents/garden/.git\n").unwrap();
    std::os::unix::fs::symlink(
        docs.join("pointer"),
        root.join("elsewhere/handgd/commondir"),
    )
    .unwrap();
    on_board("hand", hand.display().to_string());
    // (and in the record, a session that was stopped there)
    let book = Book::new(Some(&root.join("state/sessions.db"))).unwrap();
    let kid = book
        .add(
            "stopped there",
            docs.join("garden").to_str().unwrap(),
            "claude",
            None,
            "keeper",
            Some(1000.0),
        )
        .unwrap();
    book.tx(|c| {
        c.execute_batch(&format!(
            "UPDATE kept SET state = 'stopped' WHERE id = '{kid}'"
        ))?;
        Ok(())
    })
    .unwrap();
    // (and a workspace of the person's whose folder is there)
    book.space_add(
        "garden",
        &[docs.join("garden").to_str().unwrap()],
        None,
        "",
        None,
    )
    .unwrap();
    assert_eq!(book.meta("spaces", None).unwrap(), None);
    drop(book);
    let log = root.join("git.log");
    std::fs::create_dir_all(root.join("bin")).unwrap();
    let rec = root.join("bin/git");
    std::fs::write(
        &rec,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexec /usr/bin/git \"$@\"\n",
            log.display()
        ),
    )
    .unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&rec, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    // (the folder's path as a pattern: the dots in it are dots)
    let rule = format!(
        "(version 1)(allow default)(deny file-read* (regex #\"^{}/\") (with send-signal SIGKILL))",
        docs.display().to_string().replace('.', "[.]")
    );
    let under = ["/usr/bin/sandbox-exec", "-p", rule.as_str()];
    // (the rule holds here: a program that reads there is ended by it, one that reads elsewhere is not. Where no
    // sandbox can be had, in a sandbox of the test's runner for one, nothing is proved and the test says so)
    let cat = |f: PathBuf| {
        Command::new(under[0])
            .args(&under[1..])
            .arg("/bin/cat")
            .arg(f)
            .output()
            .unwrap()
    };
    let outside = cat(root.join("elsewhere/shed/README"));
    if !outside.status.success() {
        eprintln!(
            "a_check_opens_nothing_in_a_folder_macos_asks_the_person_about: no sandbox to be had here, nothing was proved: {}",
            String::from_utf8_lossy(&outside.stderr)
        );
        return;
    }
    assert_eq!(cat(docs.join("garden/README")).status.signal(), Some(9));

    let (code, out, err, _) = program_under(&root, &under, &["check"]);
    // (the line it says counts the sessions that run, which these two do not)
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.starts_with("ok: "), "{out}");
    let asked = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        asked.contains(root.join("elsewhere/shed").to_str().unwrap()),
        "{asked}"
    );
    assert!(!asked.contains("/Documents"), "{asked}");
    assert!(!asked.contains("yard/workspace "), "{asked}");
    assert!(!asked.contains("elsewhere/link"), "{asked}");
    assert!(!asked.contains("elsewhere/hand"), "{asked}");
    // (what a deck does once and then holds for done, the workspaces it used to find by itself made the person's
    // own, is not held for done by a check that saw only some of them)
    let book = Book::new(Some(&root.join("state/sessions.db"))).unwrap();
    assert_eq!(book.meta("spaces", None).unwrap(), None);
}

/// Every file and folder below DIR, by its path from there: a file with what it holds.
fn all_in(dir: &Path) -> std::collections::BTreeMap<String, Option<Vec<u8>>> {
    fn walk(top: &Path, dir: &Path, all: &mut std::collections::BTreeMap<String, Option<Vec<u8>>>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            let name = p.strip_prefix(top).unwrap().display().to_string();
            if p.is_dir() {
                all.insert(name, None);
                walk(top, &p, all);
            } else {
                all.insert(name, Some(std::fs::read(&p).unwrap()));
            }
        }
    }
    let mut all = Default::default();
    walk(dir, dir, &mut all);
    all
}

/// A check changes nothing it looks at (`check::aside`): it works on copies of the record, the tasks, the cache and
/// the mailbox, which go when it is over. The version checked is not the current one yet, and the version in use
/// goes on with all of it whatever becomes of the install; what a deck writes as it reads (sessions bound, a step
/// done once and held for done, the tables moved on, a task's change that a sandbox left taken up, how the sessions
/// stand told to amail) is the deck's to write.
#[test]
fn a_check_changes_nothing_it_looks_at() {
    let (_d, root) = made(json!({"tailnet": false}));
    session(&root, "kept", "stopped", None);
    std::fs::create_dir_all(root.join("cache")).unwrap();
    std::fs::write(root.join("cache/titles.json"), "{}").unwrap();
    // (in the mailbox: a task's change that a sandbox could not write and left for the deck, one that makes no
    // sense, which a deck throws away, and how the deck that runs said the sessions stand)
    std::fs::create_dir_all(root.join("mail/task-ops")).unwrap();
    std::fs::write(
        root.join("mail/task-ops/1-abcdef.json"),
        json!({"do": "add", "who": "kept", "title": "left by a sandbox", "at": 1.0}).to_string(),
    )
    .unwrap();
    std::fs::write(root.join("mail/task-ops/2-abcdef.json"), "no sense").unwrap();
    std::fs::write(
        root.join("mail/deck.json"),
        json!({"at": 1.0, "sessions": {}, "reports": {}}).to_string(),
    )
    .unwrap();
    let mail = all_in(&root.join("mail"));
    let record = root.join("state/sessions.db");
    let before = std::fs::read(&record).unwrap();
    let (code, out, err, _) = program(&root, &["check"]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.starts_with("ok: "), "{out}");
    assert_eq!(std::fs::read(&record).unwrap(), before);
    assert_eq!(all_in(&root.join("mail")), mail);
    assert!(!root.join("state/tasks.db").exists());
    let cache: Vec<String> = std::fs::read_dir(root.join("cache"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(cache, ["titles.json"]);
    assert_eq!(
        std::fs::read_to_string(root.join("cache/titles.json")).unwrap(),
        "{}"
    );
    // (the step done once was done on the copy: the record does not hold it for done)
    let book = Book::new(Some(&record)).unwrap();
    assert_eq!(book.meta("spaces", None).unwrap(), None);
    // (and the copies are gone)
    assert_eq!(std::fs::read_dir(root.join("tmp")).unwrap().count(), 0);
    // (in the folder an install gives for them, they lie there, and are gone from there too)
    std::fs::create_dir_all(root.join("given")).unwrap();
    let got = command(&root, &[env!("CARGO_BIN_EXE_sturnus"), "check"])
        .env("STURNUS_CHECK_DIR", root.join("given"))
        .output()
        .unwrap();
    assert_eq!(got.status.code(), Some(0), "{got:?}");
    assert_eq!(std::fs::read_dir(root.join("given")).unwrap().count(), 0);
    assert_eq!(std::fs::read_dir(root.join("tmp")).unwrap().count(), 0);
    assert_eq!(std::fs::read(&record).unwrap(), before);
    assert_eq!(all_in(&root.join("mail")), mail);

    // (a record that is no database is set aside and a new one begun, by the deck: a check does it to its copy,
    // says so, and leaves the file where it is)
    drop(book);
    for f in std::fs::read_dir(root.join("state")).unwrap() {
        std::fs::remove_file(f.unwrap().path()).unwrap();
    }
    std::fs::write(&record, "no database").unwrap();
    let (code, out, err, _) = program(&root, &["check"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(err.contains("could not be read"), "{err}");
    assert_eq!(std::fs::read(&record).unwrap(), b"no database");
    assert_eq!(std::fs::read_dir(root.join("state")).unwrap().count(), 1);
    // (and where no record can be made, the check fails as ever: the copy stands for what is there)
    std::fs::remove_file(&record).unwrap();
    std::fs::write(root.join("state/plain"), "").unwrap();
    let got = command(&root, &[env!("CARGO_BIN_EXE_sturnus"), "check"])
        .env("STURNUS_TASKS", root.join("state/plain/x/tasks.db"))
        .output()
        .unwrap();
    assert_eq!(
        (
            got.status.code(),
            String::from_utf8_lossy(&got.stdout).as_ref()
        ),
        (Some(1), ""),
        "{got:?}"
    );
    assert_eq!(std::fs::read_dir(root.join("tmp")).unwrap().count(), 0);
    // (the tasks never held an install back: with a record that can be kept, tasks that can be kept nowhere do
    // not fail the check. And a check makes nothing where the record will be: that is the deck's to make)
    let got = command(&root, &[env!("CARGO_BIN_EXE_sturnus"), "check"])
        .env("STURNUS_TASKS", root.join("state/plain/x/tasks.db"))
        .env("STURNUS_SESSIONS", root.join("state/later/sessions.db"))
        .output()
        .unwrap();
    assert_eq!(got.status.code(), Some(0), "{got:?}");
    assert_eq!(std::fs::read_dir(root.join("state")).unwrap().count(), 1);
    // (a folder the record cannot be written in fails it, as the deck's first write there would fail)
    use std::os::unix::fs::PermissionsExt;
    std::fs::remove_file(root.join("state/plain")).unwrap();
    std::fs::set_permissions(root.join("state"), std::fs::Permissions::from_mode(0o555)).unwrap();
    let (code, out, err, _) = program(&root, &["check"]);
    std::fs::set_permissions(root.join("state"), std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!((code, out.as_str()), (1, ""), "{err}");
    assert!(err.contains("no folder a record can be kept in"), "{err}");
    assert_eq!(std::fs::read_dir(root.join("state")).unwrap().count(), 0);
    assert_eq!(std::fs::read_dir(root.join("tmp")).unwrap().count(), 0);
}

/// The service's copy becomes what `current` names when that is another program (`hand_over`): an older installer
/// puts `current` back and knows nothing of the copy, and the service is to run what the person installed, be it
/// another version or another build that says this one. (The other program here is a few lines that say what they
/// were started with: were the copy to serve by itself, the test would wait for it and end it.)
#[cfg(target_os = "macos")]
#[test]
fn the_service_s_copy_becomes_what_current_names_when_that_is_another_program() {
    for version in ["0.0.1", env!("CARGO_PKG_VERSION")] {
        the_copy_hands_over_to(version);
    }
}

#[cfg(target_os = "macos")]
fn the_copy_hands_over_to(version: &str) {
    use std::os::unix::fs::PermissionsExt;
    let (_d, root) = made(json!({"tailnet": false, "port": 7793}));
    let share = root.join("home/.local/share/sturnus");
    let other = share.join("versions").join(version);
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("VERSION"), format!("{version}\n")).unwrap();
    std::fs::write(
        other.join("sturnus"),
        "#!/bin/sh\necho \"the other version: $*\"\n",
    )
    .unwrap();
    std::fs::set_permissions(
        other.join("sturnus"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    std::os::unix::fs::symlink(&other, share.join("current")).unwrap();
    let copy = share.join("sturnus");
    std::fs::copy(env!("CARGO_BIN_EXE_sturnus"), &copy).unwrap();
    let mut child = command(&root, &[copy.to_str().unwrap(), "serve"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let began = std::time::Instant::now();
    while child.try_wait().unwrap().is_none() {
        if began.elapsed().as_secs() > 30 {
            child.kill().unwrap();
            let _ = child.wait();
            panic!("the copy served by itself");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let got = child.wait_with_output().unwrap();
    assert_eq!(
        (
            got.status.code(),
            String::from_utf8_lossy(&got.stdout).as_ref(),
            String::from_utf8_lossy(&got.stderr).as_ref()
        ),
        (Some(0), "the other version: serve\n", "")
    );
}

/// The copy of the program a macOS service runs stands above the versions (`setup::service_program`), with no page
/// beside it: run from there, the program's own files are its version's.
#[test]
fn the_copy_a_service_runs_finds_its_own_version_s_files() {
    let (_d, root) = made(json!({"tailnet": false, "port": 7792}));
    let share = root.join("home/.local/share/sturnus");
    let v = env!("CARGO_PKG_VERSION");
    let own = share.join("versions").join(v);
    std::fs::create_dir_all(own.join("web")).unwrap();
    std::fs::write(own.join("web/index.html"), "<!doctype html>").unwrap();
    let copy = share.join("sturnus");
    std::fs::copy(env!("CARGO_BIN_EXE_sturnus"), &copy).unwrap();
    let (code, out, err, _) = started(&root, &[copy.to_str().unwrap(), "status"]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(
        out.lines().next(),
        Some(format!("sturnus {v} ({})", own.display()).as_str())
    );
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

/// The deck takes a question only from amail's own program (new after the first mending of `amail session`): the real
/// one, run as a session runs it (`amail`, a link to the program), is that by the file it runs, as the system gives
/// it; another program, a `sleep`, is not. Its question waits in the mail home while the deck looks, and its answer is
/// printed.
#[test]
fn the_real_amail_is_known_by_its_program() {
    use sturnus_deck::matters::asker;
    let (_d, root) = made(json!({"tailnet": false, "port": 7791}));
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs_f64();
    std::fs::write(
        root.join("mail/deck.json"),
        json!({"at": now, "sessions": {}}).to_string(),
    )
    .unwrap();
    std::fs::create_dir_all(root.join("links")).unwrap();
    let amail = root.join("links/amail");
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_sturnus"), &amail).unwrap();
    let child = command(&root, &[amail.to_str().unwrap(), "session", "list"])
        .env("AMAIL_NAME", "tester-1")
        .current_dir(root.join("proj"))
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // (its question, as the deck takes it, while it waits for the answer)
    let home = root.join("mail");
    let end = std::time::Instant::now() + std::time::Duration::from_secs(8);
    let q = loop {
        if let Some(q) = sturnus_mail::answered::take_at(&home, &["session-list"], 1).pop() {
            break q;
        }
        assert!(std::time::Instant::now() < end, "amail asked nothing");
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let pid = q.body["pid"].as_i64().unwrap();
    assert_eq!(pid, child.id() as i64);
    assert_eq!(q.from, "tester-1");
    assert_eq!(asker::program_name(pid), "sturnus");
    assert!(asker::amail_program(pid));
    let mut sleep = Command::new("/bin/sleep").arg("30").spawn().unwrap();
    assert_eq!(asker::program_name(sleep.id() as i64), "sleep");
    assert!(!asker::amail_program(sleep.id() as i64));
    let _ = sleep.kill();
    let _ = sleep.wait();
    sturnus_mail::answered::answer_at(&home, false, &q.id, &json!({"code": 0, "text": "listed"}))
        .unwrap();
    let got = child.wait_with_output().unwrap();
    assert_eq!(
        (
            got.status.code(),
            String::from_utf8_lossy(&got.stdout).as_ref()
        ),
        (Some(0), "listed\n"),
        "{}",
        String::from_utf8_lossy(&got.stderr)
    );
}
