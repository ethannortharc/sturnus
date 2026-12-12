//! The deck's own typing, Enter pressed only once it has read its words back standing alone on a line of the pane
//! (`Terms::type_seen`, `sturnus_terms::echo`).
//!
//! Into panes of a tmux server of the test's own: its own socket in a short folder of its own (a socket's path has a
//! length limit), started by the test and ended by `kill-server` on that socket; every tmux command run with an
//! environment as bare as a service's (no LANG, no TERM; a PATH, a HOME of the test's own), so what a service sees is
//! what is tested. In its panes small stand-in programs: one that echoes what is typed after a prompt mark, the same
//! with a draft already typed, one that echoes nothing (a menu). No agent is started, and no other tmux server or
//! Zellij is touched. Zellij is asked through a stand-in `run()` only. Where tmux is not on this machine, the tests
//! that need it say so and look at nothing.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;
use sturnus_terms::{Env, Loc, Ran, Terms, Typed};

/// A tmux server of the test's own, ended when dropped.
struct Server {
    dir: tempfile::TempDir,
    tmux: String,
    sock: String,
    env: Env,
    terms: Terms,
}

impl Server {
    /// The server, or None where there is no tmux here.
    fn new() -> Option<Server> {
        let Some(tmux) = sturnus_terms::which("tmux") else {
            eprintln!("no tmux here: not looked at");
            return None;
        };
        // (in /tmp, not under TMPDIR: a socket's path must be short)
        let dir = tempfile::Builder::new()
            .prefix("st-")
            .tempdir_in("/tmp")
            .unwrap();
        std::fs::create_dir_all(dir.path().join("home")).unwrap();
        let sock = dir.path().join("s").to_string_lossy().into_owned();
        let bin = Path::new(&tmux).parent().unwrap().to_string_lossy();
        let env: Env = [
            ("PATH", format!("{bin}:/usr/bin:/bin:/usr/sbin:/sbin")),
            (
                "HOME",
                dir.path().join("home").to_string_lossy().into_owned(),
            ),
            ("TMUX_TMPDIR", dir.path().to_string_lossy().into_owned()),
            // (the panes' shell: what tmux would take from the account is the person's)
            ("SHELL", "/bin/sh".into()),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        let bare = env.clone();
        let run = move |argv: &[String], timeout: u64, given: Option<&Env>| {
            sturnus_terms::run::run(argv, timeout, Some(given.unwrap_or(&bare)))
        };
        let terms = sturnus_terms::setup(
            Arc::new(|| json!({})),
            dir.path().join("cache"),
            dir.path().join("none.wasm"),
            "0.0.0",
        )
        .with_run(Arc::new(run));
        Some(Server {
            dir,
            tmux,
            sock,
            env,
            terms,
        })
    }

    /// tmux asked on the test's own socket (started by the first session made, with no configuration read).
    fn tm(&self, args: &[&str]) -> Ran {
        let mut argv = vec![
            self.tmux.clone(),
            "-u".into(),
            "-f".into(),
            "/dev/null".into(),
            "-S".into(),
            self.sock.clone(),
        ];
        argv.extend(args.iter().map(|a| a.to_string()));
        sturnus_terms::run::run(&argv, 10, Some(&self.env))
    }

    fn p(&self, x: &str) -> PathBuf {
        self.dir.path().join(x)
    }

    /// A pane of a session NAME of its own, running the stand-in SCRIPT with the file it writes what it read to;
    /// its place, once its prompt shows.
    fn pane(&self, name: &str, script: &str) -> Loc {
        let f = self.p(&format!("{name}.sh"));
        std::fs::write(&f, script).unwrap();
        let got = self.p(&format!("{name}.got"));
        let cmd = format!("/bin/sh {} {}", f.display(), got.display());
        let r = self.tm(&[
            "new-session",
            "-d",
            "-s",
            name,
            "-x",
            "100",
            "-y",
            "20",
            &cmd,
        ]);
        assert_eq!(r.returncode, 0, "{r:?}");
        let pane = self.tm(&["display", "-p", "-t", name, "#{pane_id}"]);
        // (as the deck's `tmux().place` makes it; made here, since that reads the panes of a server once every two
        // seconds)
        let loc = Loc {
            mux: "tmux".into(),
            session: format!("tmux:{name}"),
            pane: pane.stdout.trim().to_string(),
            sock: Some(sturnus_base::py::realpath(&self.sock)),
        };
        self.until(&loc, |s| s.contains('>') || s.contains("Pick one"));
        loc
    }

    /// What the pane shows, as plain lines.
    fn screen(&self, loc: &Loc) -> Vec<String> {
        let r = self.tm(&["capture-pane", "-p", "-t", &loc.pane]);
        sturnus_terms::echo::lines(&r.stdout)
            .into_iter()
            .filter(|l| !l.is_empty())
            .collect()
    }

    /// Waits (three seconds at most) until what the pane shows passes OK.
    fn until(&self, loc: &Loc, ok: impl Fn(&str) -> bool) {
        let since = Instant::now();
        while since.elapsed() < Duration::from_secs(3) {
            if ok(&self.screen(loc).join("\n")) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("the pane never showed it: {:?}", self.screen(loc));
    }

    /// What the stand-in in NAME's pane read, once an Enter came (None while none has).
    fn got(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.p(&format!("{name}.got")))
            .ok()
            .map(|s| s.trim_end_matches('\n').to_string())
    }

    /// Waits for what NAME's stand-in read (three seconds at most).
    fn got_soon(&self, name: &str) -> Option<String> {
        let since = Instant::now();
        while since.elapsed() < Duration::from_secs(3) {
            if let Some(g) = self.got(name) {
                return Some(g);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        None
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // (its own server only, by its own socket)
        self.tm(&["kill-server"]);
    }
}

// Rename only once the line has been written. A reader may see an empty file after redirection.
/// A stand-in that shows a prompt mark, echoes what is typed after it (the terminal's own echo), and writes down the
/// line once Enter comes.
const ECHOES: &str = "printf '> '\nIFS= read -r line\nprintf '%s\\n' \"$line\" > \"$1.tmp\" && mv \"$1.tmp\" \"$1\"\nexec sleep 600\n";
/// A stand-in that echoes nothing typed (a menu that takes the keys), and writes down the line once Enter comes.
const SILENT: &str = "stty -echo\nprintf 'Pick one:\\n  1. first\\n  2. second\\n'\nIFS= read -r line\nprintf '%s\\n' \"$line\" > \"$1.tmp\" && mv \"$1.tmp\" \"$1\"\nexec sleep 600\n";

#[test]
fn words_that_stand_alone_after_a_prompt_mark_are_sent() {
    let Some(s) = Server::new() else { return };
    let loc = s.pane("alone", ECHOES);
    let since = Instant::now();
    let r = s.terms.type_seen(&loc, "continue");
    eprintln!(
        "one typing (read, type, read back, Enter) took {:?}",
        since.elapsed()
    );
    assert_eq!(r, Typed::Sent);
    assert_eq!(s.got_soon("alone").as_deref(), Some("continue"));
    // (in Chinese too)
    let loc = s.pane("zh", ECHOES);
    assert_eq!(s.terms.type_seen(&loc, "继续"), Typed::Sent);
    assert_eq!(s.got_soon("zh").as_deref(), Some("继续"));
}

#[test]
fn a_draft_on_the_input_line_stands_as_it_was_and_no_enter_comes() {
    let Some(s) = Server::new() else { return };
    let loc = s.pane("draft", ECHOES);
    // (the person's half sentence, not sent)
    let r = s.tm(&["send-keys", "-t", &loc.pane, "-l", "half a sen"]);
    assert_eq!(r.returncode, 0);
    s.until(&loc, |x| x.contains("> half a sen"));
    let since = Instant::now();
    let r = s.terms.type_seen(&loc, "continue");
    eprintln!("one typing that was taken back took {:?}", since.elapsed());
    assert_eq!(r, Typed::Mixed(true));
    s.until(&loc, |x| x.lines().any(|l| l == "> half a sen"));
    assert!(!s.screen(&loc).join("\n").contains("continue"));
    assert_eq!(s.got("draft"), None, "an Enter came");
    // (what stands is the person's: their Enter sends it, and only it)
    s.tm(&["send-keys", "-t", &loc.pane, "Enter"]);
    assert_eq!(s.got_soon("draft").as_deref(), Some("half a sen"));
}

#[test]
fn words_a_menu_swallows_have_nothing_more_sent() {
    let Some(s) = Server::new() else { return };
    let loc = s.pane("menu", SILENT);
    let before = s.screen(&loc);
    let r = s.terms.type_seen(&loc, "continue");
    assert_eq!(r, Typed::NotShown);
    assert_eq!(s.screen(&loc), before);
    assert_eq!(s.got("menu"), None, "an Enter came");
    // (no backspace either: what was typed is still where the keys went, as the test's own Enter shows)
    s.tm(&["send-keys", "-t", &loc.pane, "Enter"]);
    assert_eq!(s.got_soon("menu").as_deref(), Some("continue"));
}

#[test]
fn a_pane_that_cannot_be_read_has_nothing_typed() {
    let Some(s) = Server::new() else { return };
    let loc = Loc {
        pane: "%999".into(),
        ..s.pane("gone", ECHOES)
    };
    assert_eq!(s.terms.type_seen(&loc, "continue"), Typed::Unseen);
}

/// Zellij as a stand-in `run()` answers it: the screen before and after (AFTER: what typing makes of it, or None
/// when the screen does not change), and whether it takes `--pane-id` for each action (OLD: which it does not).
/// Backspaces take what was typed out again, and Enter goes.
struct Zellij {
    asked: Mutex<Vec<Vec<String>>>,
    typed: Mutex<bool>,
}

fn zellij(after: Option<&'static str>, old: &'static [&'static str]) -> (Arc<Zellij>, Terms) {
    zellij_that(after, old, "")
}

/// The same, with a fault (FAULT): `stuck`, backspaces take nothing out; `no-enter`, the Enter key is refused.
fn zellij_that(
    after: Option<&'static str>,
    old: &'static [&'static str],
    fault: &'static str,
) -> (Arc<Zellij>, Terms) {
    let z = Arc::new(Zellij {
        asked: Mutex::new(Vec::new()),
        typed: Mutex::new(false),
    });
    let zz = z.clone();
    let run = move |argv: &[String], _timeout: u64, _env: Option<&Env>| {
        zz.asked.lock().unwrap().push(argv.to_vec());
        let verb = argv.get(4).map(String::as_str).unwrap_or("");
        if old.contains(&verb) {
            return Ran::new(1, "", "error: unexpected argument '--pane-id' found");
        }
        match verb {
            "dump-screen" => {
                let typed = *zz.typed.lock().unwrap();
                let shown = match after {
                    Some(a) if typed => a,
                    _ => "> \n",
                };
                Ran::new(0, shown, "")
            }
            "write-chars" => {
                *zz.typed.lock().unwrap() = true;
                Ran::new(0, "", "")
            }
            "write" if argv.last().map(String::as_str) == Some("13") && fault == "no-enter" => {
                Ran::new(1, "", "error: no such pane")
            }
            "write" if argv.last().map(String::as_str) == Some("127") && fault != "stuck" => {
                *zz.typed.lock().unwrap() = false;
                Ran::new(0, "", "")
            }
            _ => Ran::new(0, "", ""),
        }
    };
    let dir = std::env::temp_dir();
    let t = sturnus_terms::setup(Arc::new(|| json!({})), &dir, dir.join("none.wasm"), "0.0.0")
        .with_run(Arc::new(run));
    (z, t)
}

impl Zellij {
    /// The actions asked but for reading the screen, each as `verb args…` (what follows `--pane-id 3 --`).
    fn actions(&self) -> Vec<String> {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .filter(|a| a.get(4).map(String::as_str) != Some("dump-screen"))
            .map(|a| {
                let mut w = vec![a[4].clone()];
                w.extend(a.iter().skip(8).cloned());
                w.join(" ")
            })
            .collect()
    }
}

#[test]
fn zellij_is_asked_by_pane_and_an_older_one_has_nothing_typed() {
    let loc = Loc::zellij("work", "3");
    // (alone: the words, then Enter as its byte)
    let (z, t) = zellij(Some("> continue\n"), &[]);
    assert_eq!(t.type_seen(&loc, "continue"), Typed::Sent);
    assert_eq!(z.actions(), vec!["write-chars continue", "write 13"]);
    assert!(
        z.asked
            .lock()
            .unwrap()
            .iter()
            .all(|a| a[..3] == ["zellij", "--session", "work"] && a[5..7] == ["--pane-id", "3"])
    );
    // (after a draft: as many backspaces as the words have characters)
    let (z, t) = zellij(Some("> half继续\n"), &[]);
    assert_eq!(t.type_seen(&loc, "继续"), Typed::Mixed(true));
    assert_eq!(z.actions(), vec!["write-chars 继续", "write 127 127"]);
    // (the backspaces went and the words stand there still: not said to be out)
    let (z, t) = zellij_that(Some("> half继续\n"), &[], "stuck");
    assert_eq!(t.type_seen(&loc, "继续"), Typed::Mixed(false));
    assert_eq!(z.actions(), vec!["write-chars 继续", "write 127 127"]);
    // (cut in two by the line's end: they went in, and are taken out)
    let (z, t) = zellij(Some("> a draft to the line's end contin\nue\n"), &[]);
    assert_eq!(t.type_seen(&loc, "continue"), Typed::Mixed(true));
    assert_eq!(z.actions().len(), 2);
    // (a draft of one dash is a draft)
    let (_, t) = zellij(Some("> -continue\n"), &[]);
    assert_eq!(t.type_seen(&loc, "continue"), Typed::Mixed(true));
    // (alone, and the Enter is refused: they stand there, and that is what is said)
    let (z, t) = zellij_that(Some("> continue\n"), &[], "no-enter");
    assert_eq!(t.type_seen(&loc, "continue"), Typed::Unsent);
    assert_eq!(z.actions(), vec!["write-chars continue", "write 13"]);
    // (not shown: nothing more)
    let (z, t) = zellij(None, &[]);
    assert_eq!(t.type_seen(&loc, "continue"), Typed::NotShown);
    assert_eq!(z.actions(), vec!["write-chars continue"]);
    // (a Zellij too old to be asked by pane: nothing typed, and its plugin is not asked instead)
    for old in [
        &["dump-screen", "write-chars", "write"][..],
        &["write-chars"][..],
    ] {
        let (z, t) = zellij(Some("> continue\n"), old);
        assert_eq!(t.type_seen(&loc, "continue"), Typed::Unseen, "{old:?}");
        assert!(
            z.asked
                .lock()
                .unwrap()
                .iter()
                .all(|a| !a.iter().any(|x| x == "pipe" || x == "13")),
            "{:?}",
            z.asked.lock().unwrap()
        );
    }
}
