//! A pane's program begun anew where it stands (`sturnus_terms::anew`): in a tmux server of the test's own (its own
//! socket, ended by `kill-server` on it), and with Zellij as a stand-in `run()` answers it. No agent is started and
//! no other tmux server or Zellij is touched.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;
use sturnus_terms::{Env, Loc, Ran, Stands, Terms};

fn sv(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| w.to_string()).collect()
}

/// What was asked of it: each command line, with the environment it was given.
type Asked = Arc<Mutex<Vec<(Vec<String>, Option<Env>)>>>;

/// The panes of a Zellij: the one its agent ended in, with whether its program has EXITED, and MORE.
fn panes(exited: bool, more: serde_json::Value) -> Ran {
    let mut all =
        vec![json!({"id": 3, "is_plugin": false, "terminal_command": "claude", "exited": exited})];
    all.extend(more.as_array().unwrap().iter().cloned());
    Ran::new(0, &json!(all).to_string(), "")
}

/// Zellij that answers `new-pane` with NEW, and `list-panes` with BEFORE and, once it was asked for one, with AFTER.
fn zellij(new: Ran, before: Ran, after: Ran) -> (Terms, Asked) {
    let asked: Asked = Default::default();
    let a = asked.clone();
    let run = move |argv: &[String], _t: u64, env: Option<&Env>| {
        let mut asked = a.lock().unwrap();
        let word = argv.get(4).map_or("", String::as_str);
        if word == "new-pane" {
            asked.push((argv.to_vec(), env.cloned()));
            return new.clone();
        }
        match (word, asked.is_empty()) {
            ("list-panes", true) => before.clone(),
            ("list-panes", false) => after.clone(),
            _ => Ran::new(0, "", ""),
        }
    };
    let dir = std::env::temp_dir();
    let t = sturnus_terms::setup(Arc::new(|| json!({})), &dir, dir.join("none.wasm"), "0.0.0")
        .with_run(Arc::new(run));
    (t, asked)
}

#[test]
fn zellij_is_told_which_pane_and_what_is_not_certain_counts_as_begun() {
    let loc = Loc::zellij("work", "3");
    let begin = |t: &Terms, on| {
        t.begin_in(
            &loc,
            on,
            "a tab",
            "/tmp",
            &sv(&["STURNUS_NEW=mk"]),
            &sv(&["claude", "--resume", "c1"]),
            "mk",
        )
    };
    let new = || Ran::new(0, "terminal_9\n", "");
    let none = || panes(true, json!([]));
    let marked = || {
        panes(
            true,
            json!([{"id": 9, "is_plugin": false, "terminal_command": "env TERM=x STURNUS_NEW=mk claude"}]),
        )
    };
    let ninth = || Some(Loc::zellij("work", "9"));
    let (t, asked) = zellij(new(), none(), marked());
    assert_eq!(begin(&t, Stands::Alone), Ok(ninth()));
    let (argv, env) = asked.lock().unwrap()[0].clone();
    assert_eq!(
        argv.join(" "),
        "zellij --session work action new-pane --in-place --near-current-pane --close-replaced-pane --name a tab \
         --cwd /tmp -- env TERM=xterm-256color COLORTERM=truecolor STURNUS_NEW=mk claude --resume c1"
    );
    let env = env.unwrap();
    assert_eq!(
        (
            env["ZELLIJ_PANE_ID"].as_str(),
            env["ZELLIJ_SESSION_NAME"].as_str()
        ),
        ("3", "work")
    );
    // (over a shell of the person's: nothing is closed, and it comes back when the new program ends)
    let (t, asked) = zellij(new(), panes(false, json!([])), marked());
    assert_eq!(begin(&t, Stands::Shell), Ok(ninth()));
    let argv = asked.lock().unwrap()[0].0.join(" ");
    assert!(
        argv.contains("--close-on-exit") && !argv.contains("--close-replaced-pane"),
        "{argv}"
    );
    // (listed without the command it was given: the number it printed is known; one that was there before is not it)
    let bare = || {
        panes(
            true,
            json!([{"id": 9, "is_plugin": false, "terminal_command": null}]),
        )
    };
    let (t, _) = zellij(new(), none(), bare());
    assert_eq!(begin(&t, Stands::Alone), Ok(ninth()));
    let (t, _) = zellij(new(), bare(), bare());
    assert!(begin(&t, Stands::Alone).is_err());
    // (no answer in time: it may open yet, and is there or is not)
    let late = || Ran::new(1, "", "Command '['zellij']' timed out after 10 seconds");
    let (t, _) = zellij(late(), none(), marked());
    assert_eq!(begin(&t, Stands::Alone), Ok(ninth()));
    let (t, _) = zellij(late(), none(), none());
    assert_eq!(begin(&t, Stands::Alone), Ok(None));
    // (begun, and its panes cannot be read after)
    let (t, _) = zellij(new(), none(), Ran::new(1, "", "no answer"));
    assert_eq!(begin(&t, Stands::Alone), Ok(None));
    // (it answers 0 and has opened none; one too old for it)
    let (t, _) = zellij(new(), none(), none());
    assert!(begin(&t, Stands::Alone).is_err());
    let (t, _) = zellij(
        Ran::new(2, "", "error: unexpected argument"),
        none(),
        none(),
    );
    let why = begin(&t, Stands::Alone).unwrap_err();
    assert!(why.contains("unexpected argument"), "{why}");
}

#[test]
fn a_pane_is_only_closed_when_its_own_program_has_exited() {
    let begin = |before: Ran| {
        let (t, asked) = zellij(
            Ran::new(0, "terminal_9\n", ""),
            before,
            Ran::new(0, "[]", ""),
        );
        let said = t.begin_in(
            &Loc::zellij("work", "3"),
            Stands::Alone,
            "x",
            "/tmp",
            &[],
            &sv(&["true"]),
            "mk",
        );
        assert!(asked.lock().unwrap().is_empty(), "nothing was asked for");
        said.unwrap_err()
    };
    assert_eq!(begin(panes(false, json!([]))), "another program runs there");
    assert_eq!(begin(Ran::new(0, "[]", "")), "no such pane any more");
    assert_eq!(
        begin(Ran::new(1, "", "no session")),
        "its panes cannot be listed"
    );
}

#[test]
fn a_tmux_pane_stays_when_its_program_ends_and_takes_the_next() {
    let Some(tmux) = sturnus_terms::which("tmux") else {
        eprintln!("no tmux here: not looked at");
        return;
    };
    // (in /tmp, not under TMPDIR: a socket's path must be short)
    let dir = tempfile::Builder::new()
        .prefix("st-")
        .tempdir_in("/tmp")
        .unwrap();
    let sock = dir.path().join("s").to_string_lossy().into_owned();
    let bin = Path::new(&tmux)
        .parent()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let env: Env = [
        ("PATH", format!("{bin}:/usr/bin:/bin")),
        ("HOME", dir.path().to_string_lossy().into_owned()),
        ("TMUX_TMPDIR", dir.path().to_string_lossy().into_owned()),
        ("SHELL", "/bin/sh".to_string()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    let bare = env.clone();
    let t = sturnus_terms::setup(
        Arc::new(|| json!({})),
        dir.path(),
        dir.path().join("none.wasm"),
        "0.0.0",
    )
    .with_run(Arc::new(
        move |argv: &[String], timeout: u64, given: Option<&Env>| {
            sturnus_terms::run::run(argv, timeout, Some(given.unwrap_or(&bare)))
        },
    ));
    let tm = |args: &[&str]| {
        let mut a = sv(&[&tmux, "-u", "-f", "/dev/null", "-S", &sock]);
        a.extend(sv(args));
        sturnus_terms::run::run(&a, 10, Some(&env))
    };
    let until = |what: &str, ok: &dyn Fn() -> bool| {
        let since = Instant::now();
        while !ok() {
            assert!(since.elapsed() < Duration::from_secs(5), "{what}");
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    // (two windows: the first the agent's alone, which ends when a file is there)
    let go = dir.path().join("go");
    let first = format!("while [ ! -e {} ]; do sleep 0.05; done", go.display());
    assert_eq!(
        tm(&[
            "new-session",
            "-d",
            "-s",
            "w",
            "-n",
            "one",
            "/bin/sh",
            "-c",
            &first
        ])
        .returncode,
        0
    );
    tm(&["new-window", "-d", "-t", "w", "-n", "two", "sleep", "300"]);
    // (which of two programs in one terminal the keys go to: the one in front, not the one put aside)
    let aside = "set -m; sleep 300 & echo $! > aside; exec sleep 301";
    let (at, front) = (dir.path().to_string_lossy().into_owned(), "#{pane_pid}");
    tm(&[
        "new-window",
        "-d",
        "-t",
        "w",
        "-n",
        "three",
        "-c",
        &at,
        "/bin/sh",
        "-c",
        aside,
    ]);
    let pid = |t: String| t.trim().parse::<i64>().ok();
    let behind = || pid(std::fs::read_to_string(dir.path().join("aside")).ok()?);
    until("both run", &|| behind().is_some());
    let front = pid(tm(&["display", "-p", "-t", "w:2", front]).stdout);
    assert_eq!(
        [front, behind()].map(|p| sturnus_base::procs::in_front(p.unwrap())),
        [Some(true), Some(false)]
    );
    let show = |f: &str| {
        tm(&["display", "-p", "-t", "w:0", f])
            .stdout
            .trim()
            .to_string()
    };
    let loc = Loc {
        mux: "tmux".into(),
        session: "tmux:w".into(),
        pane: show("#{pane_id}"),
        sock: Some(sturnus_base::py::realpath(&sock)),
    };
    assert!(t.hold(&loc, true));
    std::fs::write(&go, "").unwrap();
    until("it has ended, and its pane is there", &|| {
        show("#{pane_dead}") == "1"
    });
    let out = dir.path().join("out");
    let there = t
        .begin_in(
            &loc,
            Stands::Alone,
            "one",
            dir.path().to_str().unwrap(),
            &sv(&["STURNUS_NEW=mk"]),
            &sv(&[
                "/bin/sh",
                "-c",
                &format!(
                    "echo \"$STURNUS_NEW $(pwd -P)\" > {}; sleep 300;",
                    out.display()
                ),
            ]),
            "mk",
        )
        .unwrap();
    assert_eq!(there, Some(loc.clone()));
    until("the next runs", &|| {
        std::fs::read_to_string(&out).is_ok_and(|s| s.ends_with('\n'))
    });
    assert_eq!(
        std::fs::read_to_string(&out).unwrap().trim(),
        format!(
            "mk {}",
            sturnus_base::py::realpath(dir.path().to_str().unwrap())
        )
    );
    assert_eq!(
        (show("#{window_name}"), show("#{pane_dead}")),
        ("one".into(), "0".into())
    );
    // (and it closes with its program as it did)
    assert_eq!(
        tm(&["show-options", "-p", "-t", &loc.pane, "remain-on-exit"])
            .stdout
            .trim(),
        ""
    );
    // (nor is one taken in which a program runs, whatever it is said to stand on)
    let taken = t.begin_in(&loc, Stands::Alone, "x", "/tmp", &[], &sv(&["true"]), "m3");
    assert!(taken.unwrap_err().contains("still active"));
    // (a shell of the person's is not taken from them)
    assert!(
        t.begin_in(&loc, Stands::Shell, "x", "/tmp", &[], &sv(&["true"]), "m2")
            .is_err()
    );
    assert_eq!(show("#{pane_dead}"), "0");
    tm(&["kill-server"]);
}
