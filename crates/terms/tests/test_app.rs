//! The terminals as the deck asks them (terms.py): the groups it makes, the words it types, the sessions it reads,
//! what sessions left running, and the browser's terminal.
//!
//!     cargo test -p sturnus-terms --test test_app
//!
//! (Ported from tests/test_app.py, test for test, with their names and comments: ZellijMade, ZellijTyped,
//! ZellijAsked, LeftRunning.test_what_was_left_running_is_named, ListenerMarked's terminal in the browser, and
//! OwnSessions' pane read from a tmux server of its own. Where the Python put a stand-in in place of one of the
//! module's functions, these put theirs in place of what that function asks: `run()` and amail's process helpers.)

mod common;

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{Call, EnvGuard, Fake, P, Rule, Runs, fresh, lock, sv};
use sturnus_terms::bridge::{TERM_WAIT, accept_key, term_bridge_with};
use sturnus_terms::{HERE_ONLY, Loc, Proc, Ran, Way, ZellijTab, client_session, which};

// ---------- ZellijMade ----------
//
// What a group the deck makes is given. On 2026-12-03 the deck made `software` again after its Zellij crashed: made
// from the deck's own environment (a background service: no TERM, COLORTERM or LANG), every program in it drew without
// colours, and Zellij brought back the layout it had saved, nine tabs whose commands waited for Enter: empty.

/// The locale the stand-in `defaults` gives (the Python's test put 'xx_XX.UTF-8' in default_lang's place), and what
/// default_lang makes of it here.
const LOCALE: &str = "de_DE";

fn made_lang() -> String {
    if !cfg!(target_os = "macos") {
        "C.UTF-8".into()
    } else if Path::new("/usr/share/locale/de_DE.UTF-8").is_dir() {
        "de_DE.UTF-8".into()
    } else {
        "en_US.UTF-8".into()
    }
}

struct Made {
    d: std::path::PathBuf,
    t: sturnus_terms::Terms,
    runs: Arc<Runs>,
    _env: EnvGuard,
}

impl Made {
    /// setUp: `run` records what it is given and answers 0; a group is there once `attach --create-background` made
    /// it (its server among the processes); Zellij's saved sessions are looked for under this test's own HOME.
    fn new(tmp: &common::Tmp, name: &str) -> Made {
        let d = fresh(tmp, name);
        let mut env = EnvGuard::new();
        env.set("HOME", d.join("home").to_str().unwrap())
            .set("XDG_CACHE_HOME", d.join("xdg").to_str().unwrap());
        let procs = Fake::new(vec![]);
        let runs = Runs::new(vec![], Some(procs.clone()));
        let (table, layout) = (procs.clone(), Arc::new(Mutex::new(String::new())));
        let (zj_dir, layout2) = (d.join("zj").display().to_string(), layout.clone());
        *runs.answer.lock().unwrap() = Some(Box::new(move |argv: &[String]| {
            let a: Vec<&str> = argv.iter().map(String::as_str).collect();
            if a[0] == "defaults" {
                return Some(Ran::new(0, &format!("{LOCALE}\n"), ""));
            }
            if a.len() > 3 && a[1..3] == ["attach", "--create-background"] {
                let n = table.lock_table_len();
                table.table.lock().unwrap().push(P::new(
                    9000 + n,
                    "zellij",
                    1,
                    n as f64,
                    &[
                        "zellij",
                        "--server",
                        &format!("{zj_dir}/contract_version_1/{}", a[3]),
                    ],
                ));
            }
            if a.len() > 6 && a[3..5] == ["action", "new-tab"] {
                *layout2.lock().unwrap() = Path::new(a[6])
                    .file_stem()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
            }
            if a.len() > 5 && a[3..6] == ["action", "list-panes", "--json"] {
                let marker = layout.lock().unwrap().clone();
                return Some(Ran::new(
                    0,
                    &format!(
                        r#"[{{"id": 7, "is_plugin": false, "terminal_command": "env STURNUS_NEW={marker} claude"}}]"#
                    ),
                    "",
                ));
            }
            Some(Ran::new(0, "", ""))
        }));
        let t = common::terms(&d, procs, &runs);
        Made {
            d,
            t,
            runs,
            _env: env,
        }
    }

    fn saved(&self, group: &str) -> String {
        let root = &self.t.zellij_cache_roots()[0];
        let d = format!("{root}/contract_version_1/session_info/{group}");
        std::fs::create_dir_all(&d).unwrap();
        for f in ["session-layout.kdl", "session-metadata.kdl"] {
            std::fs::write(format!("{d}/{f}"), format!("{f} of {group}")).unwrap();
        }
        d
    }

    /// The calls of Zellij whose words begin with HEAD.
    fn calls(&self, head: &[&str]) -> Vec<Call> {
        self.runs
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| {
                c.argv[0] == "zellij"
                    && c.argv.len() > head.len()
                    && c.argv[1..1 + head.len()] == *head
            })
            .cloned()
            .collect()
    }

    fn kept(&self, pattern: &str) -> Vec<String> {
        let dir = self.t.cache.join("zellij-saved");
        let mut out: Vec<String> = std::fs::read_dir(&dir)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .filter(|n| n.starts_with(pattern))
                    .map(|n| dir.join(n).display().to_string())
                    .collect()
            })
            .unwrap_or_default();
        out.sort();
        out
    }
}

trait TableLen {
    fn lock_table_len(&self) -> i64;
}

impl TableLen for Arc<Fake> {
    fn lock_table_len(&self) -> i64 {
        self.table.lock().unwrap().len() as i64
    }
}

#[test]
fn test_a_terminal_s_environment_is_a_terminal_window_s() {
    let tmp = lock();
    let m = Made::new(&tmp, "zjmade-env");
    let mut env = EnvGuard::new();
    for (k, v) in [
        ("ZELLIJ_SOCKET_DIR", "/x/zj"),
        ("TMUX_TMPDIR", "/x/tm"),
        ("ZELLIJ", "0"),
        ("ZELLIJ_SESSION_NAME", "here"),
        ("ZELLIJ_PANE_ID", "3"),
        ("TMUX", "/x/s,1,0"),
        ("TMUX_PANE", "%1"),
    ] {
        env.set(k, v);
    }
    for k in ["LANG", "LC_ALL", "TERM", "COLORTERM"] {
        env.unset(k);
    }
    // (nor is the session that opens it, where one does)
    let marks = sturnus_base::procs::MARKS;
    for k in marks {
        env.set(k, "x");
    }
    let e = m.t.term_env(&[("STURNUS_TERM", "1")]);
    assert_eq!(marks.iter().filter(|k| e.contains_key(**k)).count(), 0);
    let got: Vec<Option<&str>> = [
        "TERM",
        "COLORTERM",
        "LANG",
        "STURNUS_TERM",
        "ZELLIJ_SOCKET_DIR",
        "TMUX_TMPDIR",
    ]
    .iter()
    .map(|k| e.get(*k).map(String::as_str))
    .collect();
    let lang = made_lang();
    assert_eq!(
        got,
        vec![
            Some("xterm-256color"),
            Some("truecolor"),
            Some(lang.as_str()),
            Some("1"),
            Some("/x/zj"),
            Some("/x/tm")
        ]
    );
    assert_eq!(HERE_ONLY.iter().filter(|k| e.contains_key(**k)).count(), 0); // (where the deck itself runs is not where the new terminal is)
    env.set("LANG", "zh_CN.UTF-8");
    assert_eq!(m.t.term_env(&[])["LANG"], "zh_CN.UTF-8"); // (a locale the deck has is kept)
}

#[test]
fn test_a_group_made_in_the_background_has_a_terminal_s_environment_and_starts_empty() {
    let tmp = lock();
    let m = Made::new(&tmp, "zjmade-bg");
    let d = m.saved("grp");
    let (ok, made, loc) = {
        let mut env = EnvGuard::new();
        env.unset("LANG").unset("LC_ALL"); // (as the deck runs, a service with no locale: whatever the shell running the tests has)
        ZellijTab
            .start(
                &m.t,
                "grp",
                "tab",
                m.d.to_str().unwrap(),
                &sv(&["AMAIL_NAME=x"]),
                &sv(&["claude"]),
                "mk1",
            )
            .unwrap()
    };
    assert_eq!(
        (ok, loc.map(|l| l.session)),
        (true, Some("grp".to_string())),
        "{made}"
    );
    let order: Vec<String> = m.calls(&[]).iter().map(|c| c.argv[1].clone()).collect();
    assert_eq!(order[..2], ["delete-session", "attach"]); // (what Zellij saved is forgotten before the group is made: not brought back)
    assert_eq!(
        m.calls(&["delete-session"])[0].argv,
        sv(&["zellij", "delete-session", "grp"])
    ); // (no --force: Zellij refuses one that runs)
    let env = m.calls(&["attach", "--create-background"])[0]
        .env
        .clone()
        .unwrap();
    assert_eq!(
        (
            env["TERM"].as_str(),
            env["COLORTERM"].as_str(),
            env["LANG"].clone()
        ),
        ("xterm-256color", "truecolor", made_lang())
    );
    let kept = m.kept("grp-");
    assert_eq!(kept.len(), 1);
    assert_eq!(
        std::fs::read_to_string(format!("{}/session-layout.kdl", kept[0])).unwrap(),
        "session-layout.kdl of grp"
    ); // (copied first, and said where)
    assert!(made.contains(&kept[0]));
    let layout = std::fs::read_to_string(m.t.cache.join("layouts/mk1.kdl")).unwrap();
    assert!(
        layout.contains(
            r#"args "TERM=xterm-256color" "COLORTERM=truecolor" "AMAIL_NAME=x" "claude""#
        )
    ); // (the agent is told what a pane is, whatever its session was made with)
    assert!(Path::new(&d).is_dir());
}

#[test]
fn test_nothing_saved_is_forgotten_when_there_is_none_when_it_runs_or_on_a_deck_to_try_things_on() {
    let tmp = lock();
    let mut m = Made::new(&tmp, "zjmade-none");
    let here = m.d.to_str().unwrap().to_string();
    let start = |m: &Made, g: &str, tab: &str, mk: &str| {
        ZellijTab
            .start(&m.t, g, tab, &here, &[], &sv(&["claude"]), mk)
            .unwrap();
    };
    start(&m, "fresh", "tab", "mk2");
    assert_eq!(
        (
            m.calls(&["delete-session"]).len(),
            m.calls(&["attach", "--create-background"]).len()
        ),
        (0, 1)
    );
    m.saved("fresh"); // (it runs now: a new tab in it, nothing made, nothing forgotten)
    start(&m, "fresh", "tab2", "mk3");
    assert_eq!(
        (
            m.calls(&["delete-session"]).len(),
            m.calls(&["attach", "--create-background"]).len()
        ),
        (0, 1)
    );
    m.saved("tried");
    {
        let mut env = EnvGuard::new();
        env.set("STURNUS_DRY", "1");
        start(&m, "tried", "tab", "mk4");
    }
    assert_eq!(
        (m.calls(&["delete-session"]).len(), m.kept("")),
        (0, vec![])
    );
    m.t.cache = "/dev/null/cannot".into(); // (what cannot be copied is not forgotten)
    m.saved("nocopy");
    assert_eq!(m.t.set_aside_saved("nocopy"), "");
    assert_eq!(m.calls(&["delete-session"]).len(), 0);
}

#[test]
fn test_a_new_tmux_server_has_a_terminal_s_environment() {
    let tmp = lock();
    let d = fresh(&tmp, "zjmade-tmux");
    let procs = Fake::new(vec![]);
    let runs = Runs::new(
        vec![
            Rule::new(&["tmux", "-S", "*", "list-panes"], 0, "%5\tg\n", ""),
            Rule::new(&["tmux"], 0, "%5\n", ""),
            Rule::new(&["defaults"], 0, LOCALE, ""),
        ],
        Some(procs.clone()),
    );
    let t = common::terms(&d, procs, &runs);
    let (ok, _made, _loc) = {
        let mut env = EnvGuard::new();
        env.set("TMUX_TMPDIR", d.join("tm").to_str().unwrap());
        t.tmux()
            .new(
                "g",
                "tab",
                d.to_str().unwrap(),
                &sv(&["AMAIL_NAME=x"]),
                &sv(&["claude"]),
            )
            .unwrap()
    };
    let first = runs
        .calls
        .lock()
        .unwrap()
        .iter()
        .find(|c| c.argv[0] == "tmux")
        .cloned()
        .unwrap();
    let (a, env) = (&first.argv[3..], first.env.unwrap());
    assert_eq!(
        (
            ok,
            a[0].as_str(),
            env["COLORTERM"].as_str(),
            env["TERM"].as_str()
        ),
        (true, "new-session", "truecolor", "xterm-256color")
    );
    let e = a.iter().position(|x| x == "-e").unwrap();
    let dd = a.iter().position(|x| x == "--").unwrap();
    assert_eq!(
        a[e..dd],
        sv(&["-e", "COLORTERM=truecolor", "-e", "AMAIL_NAME=x"])
    ); // (tmux gives its panes their TERM itself)
    // (the group keeps nothing of what this one was given: tmux would give it to every later window of the group. In a
    // group that is there it is the window's own, and nothing is asked)
    let cleared = |sessions: &str, env: &[&str]| -> Vec<Vec<String>> {
        let runs = Runs::new(
            vec![
                Rule::new(&["tmux", "-S", "*", "list-sessions"], 0, sessions, ""),
                Rule::new(&["tmux"], 0, "%5\n", ""),
                Rule::new(&["defaults"], 0, LOCALE, ""),
            ],
            None,
        );
        let t = common::terms(&d, Fake::new(vec![]), &runs);
        let mut at = EnvGuard::new();
        at.set("TMUX_TMPDIR", d.join("tm").to_str().unwrap());
        let made = t.tmux().new("g", "tab", "/w", &sv(env), &sv(&["claude"]));
        assert!(made.unwrap().0);
        let calls = runs.calls.lock().unwrap();
        let of = calls.iter().map(|c| c.argv.clone());
        of.filter(|a| a.iter().any(|w| w == "set-environment"))
            .map(|a| a[a.iter().position(|w| w == "set-environment").unwrap()..].to_vec())
            .collect()
    };
    let off = |k: &str| sv(&["set-environment", "-t", "%5", "-u", k]);
    let both = [off("AMAIL_NAME"), sv(&[";"]), off("STURNUS_NEW")].concat();
    assert_eq!(cleared("", &["AMAIL_NAME=x", "STURNUS_NEW=m=1"]), [both]);
    assert!(cleared("", &[]).is_empty());
}

/// A start folder, a window's name and a pane's title go to tmux with every '#' doubled: tmux reads each as a format,
/// where `#{l:..}` and `#H` become something else and `##` is one '#' (fixed after 0.49.0: a folder named
/// `x/#{l:..}/#{l:y}` opened the pane in x's parent, `x#H` in the home folder). What is no format (the environment, the
/// agent's words after `--`, a target) is given as it is. On a real tmux: `tests/sessions.rs`.
#[test]
fn test_a_folder_a_name_and_a_title_reach_tmux_to_the_letter() {
    let tmp = lock();
    let d = fresh(&tmp, "tmux-hash");
    let procs = Fake::new(vec![]);
    let runs = Runs::new(
        vec![
            Rule::new(&["tmux", "-S", "*", "list-panes"], 0, "%5\tg\n", ""),
            Rule::new(&["tmux"], 0, "%5\n", ""),
            Rule::new(&["defaults"], 0, LOCALE, ""),
        ],
        Some(procs.clone()),
    );
    let t = common::terms(&d, procs, &runs);
    let folder = "/w/alpha/#{l:..}/#{l:beta}/x#H;";
    let (ok, _made, loc) = {
        let mut env = EnvGuard::new();
        env.set("TMUX_TMPDIR", d.join("tm").to_str().unwrap());
        t.tmux()
            .new(
                "g",
                "Review #12 on #H",
                folder,
                &sv(&["AMAIL_NAME=x#H"]),
                &sv(&["claude", "look at #{l:..}"]),
            )
            .unwrap()
    };
    assert!(ok);
    let first = runs
        .calls
        .lock()
        .unwrap()
        .iter()
        .find(|c| c.argv[0] == "tmux" && c.argv.iter().any(|w| w == "new-session"))
        .cloned()
        .unwrap();
    let a = &first.argv;
    let after = |flag: &str| a[a.iter().position(|x| x == flag).unwrap() + 1].clone();
    assert_eq!(after("-c"), r"/w/alpha/##{l:..}/##{l:beta}/x##H\;");
    assert_eq!(after("-n"), "Review ##12 on ##H");
    assert_eq!(after("-s"), "g");
    let e = a.iter().position(|x| x == "-e").unwrap();
    let dd = a.iter().position(|x| x == "--").unwrap();
    assert_eq!(
        a[e..],
        sv(&[
            "-e",
            "COLORTERM=truecolor",
            "-e",
            "AMAIL_NAME=x#H",
            "--",
            "claude",
            "look at #{l:..}"
        ])
    );
    assert!(dd > e);
    // a pane's title (a session's summary is in it)
    assert!(
        t.tmux()
            .title(&loc.unwrap(), "○ rev-1 · fix #3 in #{pane_id}")
    );
    let calls = runs.calls.lock().unwrap();
    let title = calls
        .iter()
        .find(|c| c.argv.iter().any(|w| w == "select-pane"))
        .unwrap();
    assert_eq!(
        title.argv[title.argv.iter().position(|x| x == "-T").unwrap() + 1],
        "○ rev-1 · fix ##3 in ##{pane_id}"
    );
}

// ---------- LeftRunning ----------
//
// A Claude Code session whose turn is over and that left a command or a Monitor running in the background is idle,
// not at work: Claude Code says 'shell' for it, and its own word for work is 'busy' (2026-12-04: a session that had
// started a server seven hours before was listed as working all that time).

#[test]
fn test_what_was_left_running_is_named() {
    let tmp = lock();
    let d = fresh(&tmp, "left");
    let sh = "/bin/zsh -c source /u/.claude/shell-snapshots/snapshot-zsh-1-a.sh 2>/dev/null || true && eval {} < /dev/null && pwd -P >| /tmp/claude-1-cwd";
    let quoted = r"'tail -f log | grep --line-buffered '\''ERR'\'''"; // (a quote inside, as the shell is given it)
    let words = |s: String| s.split_whitespace().map(String::from).collect::<Vec<_>>();
    let p = |pid, comm: &str, ppid, args: Vec<String>| P {
        pid,
        comm: comm.into(),
        ppid,
        args: Some(args),
        ..P::default()
    };
    let procs = Fake::new(vec![
        p(
            11,
            "zsh",
            500,
            words(sh.replace("{}", "'cd ~/p/wb && pnpm start > /tmp/wb.log 2>&1'")),
        ),
        p(12, "zsh", 500, words(sh.replace("{}", quoted))),
        p(
            13,
            "node",
            500,
            sv(&["npm", "exec", "@playwright/mcp@latest"]),
        ), // (an MCP server it runs: not left by a turn)
        p(14, "zsh", 501, words(sh.replace("{}", "'sleep 60'"))), // (another's)
        p(15, "zsh", 500, sv(&["/bin/zsh", "-l"])), // (a shell that is no command of its)
    ]);
    let t = common::terms(&d, procs, &Runs::new(vec![], None));
    assert_eq!(
        t.bg_shells(&[500]),
        vec![(
            500,
            sv(&[
                "cd ~/p/wb && pnpm start > /tmp/wb.log 2>&1",
                "tail -f log | grep --line-buffered 'ERR'"
            ])
        )]
    );
    assert_eq!(t.bg_shells(&[]), vec![]);
}

/// The commands agents run: whole, with their process and their start; Claude Code's own shells and no other, Codex's
/// by the thread it names in their environment, or in that of what the shell runs; an MCP server is neither's.
#[test]
fn the_commands_of_agents_are_known_by_whose_they_are() {
    let tmp = lock();
    let d = fresh(&tmp, "commands");
    let sh = "/bin/zsh -c source /u/.claude/shell-snapshots/snapshot-zsh-1-a.sh 2>/dev/null || true && eval {} < /dev/null && pwd -P >| /tmp/claude-1-cwd";
    let words = |s: String| s.split_whitespace().map(String::from).collect::<Vec<_>>();
    let long = format!("'echo {}'", "x".repeat(400));
    let p = |pid, comm: &str, ppid, args: Vec<String>, thread: &str| P {
        pid,
        comm: comm.into(),
        ppid,
        args: Some(args),
        start: 1000.0 + pid as f64,
        env: match thread {
            "" => HashMap::new(),
            t => HashMap::from([("CODEX_THREAD_ID".to_string(), t.to_string())]),
        },
        ..P::default()
    };
    let procs = Fake::new(vec![
        p(11, "zsh", 500, words(sh.replace("{}", &long)), ""),
        // (in a sandbox: its program stands between)
        p(12, "bwrap", 500, sv(&["bwrap", "--ro-bind"]), ""),
        p(13, "bash", 12, words(sh.replace("{}", "'make'")), ""),
        p(
            14,
            "node",
            500,
            sv(&["npm", "exec", "@playwright/mcp@latest"]),
            "",
        ),
        p(15, "zsh", 11, words(sh.replace("{}", "'inner'")), ""), // (what a command itself runs)
        // Codex, one program for two threads
        p(
            21,
            "zsh",
            600,
            sv(&["/bin/zsh", "-lc", "npm run dev -- --port 5000"]),
            "",
        ),
        p(22, "node", 21, sv(&["node", "npm"]), "t-one"),
        p(23, "node", 600, sv(&["node", "server.js"]), "t-two"), // (the shell gave the command its place)
        p(24, "node", 600, sv(&["node", "mcp.js"]), ""),
        p(25, "zsh", 600, sv(&["/bin/zsh", "-lc", "sleep 5"]), ""), // (whose it is cannot be read)
        p(26, "sleep", 25, sv(&["sleep", "5"]), ""),
    ]);
    let t = common::terms(&d, procs, &Runs::new(vec![], None));
    let got: Vec<(i64, i64, f64, String, String)> = t
        .commands_of(&[500], &[600])
        .into_iter()
        .map(|c| (c.pid, c.agent, c.start, c.cmd, c.thread))
        .collect();
    let want = |pid: i64, agent: i64, cmd: &str, thread: &str| {
        (
            pid,
            agent,
            1000.0 + pid as f64,
            cmd.to_string(),
            thread.to_string(),
        )
    };
    assert_eq!(
        got,
        [
            want(11, 500, &format!("echo {}", "x".repeat(400)), ""),
            want(13, 500, "make", ""),
            want(21, 600, "npm run dev -- --port 5000", "t-one"),
            want(23, 600, "node server.js", "t-two"),
        ]
    );
    assert_eq!(t.commands_of(&[], &[]), vec![]);
}

// ---------- ZellijTyped ----------
//
// Words for a session go into its Zellij pane by the command line, by the pane's id: no terminal needs to be attached
// and nothing needs the person's leave (the plugin needed both; 2026-12-03, a group the deck had made in the background).

struct Typed {
    t: sturnus_terms::Terms,
    runs: Arc<Runs>,
    old: Arc<Mutex<bool>>,
    plugin_ok: Arc<Mutex<bool>>,
    loc: Loc,
}

impl Typed {
    fn new(tmp: &common::Tmp, name: &str) -> Typed {
        let d = fresh(tmp, name);
        let runs = Runs::new(vec![], None);
        let (old, plugin_ok) = (Arc::new(Mutex::new(false)), Arc::new(Mutex::new(true)));
        let (o, p) = (old.clone(), plugin_ok.clone());
        *runs.answer.lock().unwrap() = Some(Box::new(move |argv: &[String]| {
            let a: Vec<&str> = argv.iter().map(String::as_str).collect();
            if a.contains(&"pipe") {
                return Some(if *p.lock().unwrap() {
                    Ran::new(0, "ok", "")
                } else {
                    Ran::new(1, "", "")
                });
            }
            if *o.lock().unwrap() && a.contains(&"--pane-id") {
                // (an older Zellij: its actions take no --pane-id)
                return Some(Ran::new(
                    2,
                    "",
                    "error: Found argument '--pane-id' which wasn't expected",
                ));
            }
            Some(Ran::new(0, "", ""))
        }));
        let t = common::terms(&d, Fake::new(vec![]), &runs);
        Typed {
            t,
            runs,
            old,
            plugin_ok,
            loc: Loc::zellij("grp", "7"),
        }
    }

    /// What the plugin was asked, as the Python's stand-in recorded it: (session, words).
    fn plugin(&self) -> Vec<(String, String)> {
        self.runs
            .argvs()
            .into_iter()
            .filter(|a| a.contains(&"pipe".to_string()))
            .map(|a| (a[2].clone(), a.last().unwrap().clone()))
            .collect()
    }

    /// The calls of `zj` (the session and its words), not the plugin's own nor its asking which clients there are.
    fn zj(&self) -> Vec<Vec<String>> {
        self.runs
            .argvs()
            .into_iter()
            .filter(|a| {
                a[0] == "zellij"
                    && !a.contains(&"pipe".to_string())
                    && !a.contains(&"list-clients".to_string())
            })
            .collect()
    }
}

#[test]
fn test_words_go_in_by_the_command_line_with_nobody_attached() {
    let tmp = lock();
    let m = Typed::new(&tmp, "typed-cli");
    assert_eq!(m.t.type_in(&m.loc, "-h 你好", true, false), (true, ""));
    assert_eq!(
        m.zj(),
        vec![
            sv(&[
                "zellij",
                "--session",
                "grp",
                "action",
                "write-chars",
                "--pane-id",
                "7",
                "--",
                "-h 你好"
            ]), // (after --: words that begin with a dash are words)
            sv(&[
                "zellij",
                "--session",
                "grp",
                "action",
                "write",
                "--pane-id",
                "7",
                "--",
                "13"
            ]),
        ]
    );
    m.runs.clear();
    assert!(m.t.rename_pane(&m.loc, "○ a · b"));
    assert_eq!(
        m.zj(),
        vec![sv(&[
            "zellij",
            "--session",
            "grp",
            "action",
            "rename-pane",
            "--pane-id",
            "7",
            "--",
            "○ a · b"
        ])]
    );
}

#[test]
fn test_an_older_zellij_is_asked_through_the_plugin_as_before() {
    let tmp = lock();
    let m = Typed::new(&tmp, "typed-old");
    *m.old.lock().unwrap() = true;
    assert_eq!(m.t.type_in(&m.loc, "hi", true, true), (true, ""));
    let s = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(
        m.plugin(),
        vec![s("grp", "@1 type 7 hi"), s("grp", "@1 enter 7")]
    );
    m.runs.clear();
    assert!(m.t.rename_pane(&m.loc, "t"));
    assert_eq!(m.plugin().last(), Some(&s("grp", "@1 rename 7 t")));
    *m.plugin_ok.lock().unwrap() = false;
    assert_eq!(
        (
            m.t.type_in(&m.loc, "hi", false, false),
            m.t.type_in(&m.loc, "hi", false, true)
        ),
        ((false, "detached"), (false, "grant"))
    );
    assert!(
        m.runs
            .argvs()
            .iter()
            .any(|a| a.contains(&"launch-or-focus-plugin".to_string()))
    ); // (asked for in their terminal)
}

/// An older Zellij as it is (0.43.1 looked at): the plugin runs once for every client, a pipe goes to each of these
/// instances, the clients that left leave theirs behind, and the one named by its client's number does it alone.
struct Instances {
    /// the clients attached now, and those with an instance
    there: Vec<u32>,
    have: Vec<u32>,
    /// what is done and not answered in time, once for each time it stands here
    late: Vec<&'static str>,
    /// what stands in the pane, as it was typed; Enter is a new line
    pane: String,
}

fn older(
    tmp: &common::Tmp,
    name: &str,
) -> (sturnus_terms::Terms, Arc<Runs>, Arc<Mutex<Instances>>) {
    let d = fresh(tmp, name);
    let runs = Runs::new(vec![], None);
    let world = Arc::new(Mutex::new(Instances {
        there: vec![],
        have: vec![],
        late: vec![],
        pane: String::new(),
    }));
    let w = world.clone();
    *runs.answer.lock().unwrap() = Some(Box::new(move |argv: &[String]| {
        let mut w = w.lock().unwrap();
        let has = |x: &str| argv.iter().any(|a| a == x);
        if has("--pane-id") {
            return Some(Ran::new(
                2,
                "",
                "error: Found argument '--pane-id' which wasn't expected",
            ));
        }
        if has("list-clients") {
            let rows: String = w
                .there
                .iter()
                .map(|c| format!("{c} terminal_7 claude\n"))
                .collect();
            return Some(Ran::new(
                0,
                &format!("CLIENT_ID ZELLIJ_PANE_ID RUNNING_COMMAND\n{rows}"),
                "",
            ));
        }
        if !has("pipe") {
            return Some(Ran::new(0, "", ""));
        }
        if w.have.is_empty() {
            return Some(Ran::new(
                2,
                "",
                "Plugins must have a client id, none was provided and none are connected",
            ));
        }
        let said = argv.last().unwrap().clone();
        let (whom, words) = match said.strip_prefix('@').and_then(|r| r.split_once(' ')) {
            Some((c, words)) => (c.parse::<u32>().ok(), words.to_string()),
            None => (None, said),
        };
        let does = words.split(' ').next().unwrap().to_string();
        let mut out = String::new();
        for c in w.have.clone() {
            if whom.is_some_and(|x| x != c) {
                continue;
            }
            match words.split_once(' ') {
                Some(("type", rest)) => w.pane.push_str(rest.split_once(' ').unwrap().1),
                Some(("enter", _)) => w.pane.push('\n'),
                _ => {}
            }
            out.push_str("ok\n");
        }
        if let Some(i) = w.late.iter().position(|x| *x == does) {
            w.late.remove(i);
            return Some(Ran::new(
                1,
                "",
                "Command 'zellij' timed out after 8 seconds",
            ));
        }
        Some(Ran::new(0, &out, ""))
    }));
    (common::terms(&d, Fake::new(vec![]), &runs), runs, world)
}

#[test]
fn words_go_in_once_however_many_terminals_an_older_zellij_had() {
    let tmp = lock();
    let (t, runs, world) = older(&tmp, "typed-once");
    let loc = Loc::zellij("grp", "7");
    let set = |there: &[u32], have: &[u32], late: &[&'static str]| {
        *world.lock().unwrap() = Instances {
            there: there.to_vec(),
            have: have.to_vec(),
            late: late.to_vec(),
            pane: String::new(),
        };
    };
    let pane = || world.lock().unwrap().pane.clone();
    let typed = |enter: bool| t.type_in(&loc, "say it once", enter, false);
    for (there, have) in [
        (&[][..], &[1][..]),
        (&[], &[1, 2]), // (nobody there, after two at a time)
        (&[], &[1, 2, 3]),
        (&[], &[3, 4]), // (the first of them went with its terminal)
        (&[2], &[1, 2]),
        (&[1, 2], &[1, 2]),
    ] {
        set(there, have, &[]);
        assert_eq!(typed(true), (true, ""), "{there:?} of {have:?}");
        assert_eq!(pane(), "say it once\n", "{there:?} of {have:?}");
    }
    // (none is left: nothing goes in, and that is said, without going through all the numbers)
    set(&[], &[], &[]);
    runs.clear();
    assert_eq!(typed(true), (false, "detached"));
    let pipes = |a: &&Vec<String>| a.contains(&"pipe".to_string());
    assert_eq!(runs.argvs().iter().filter(pipes).count(), 1);
    // (one that typed and did not say so in time is not asked again, nor another in its place)
    for there in [&[][..], &[1]] {
        set(there, &[1, 2], &["type"]);
        assert!(!typed(true).0);
        assert_eq!(pane(), "say it once");
    }
    // (Enter does no harm twice, and what it sent is not said to have failed for one answer that came late)
    set(&[], &[1, 2], &["enter"]);
    assert_eq!(typed(true), (true, ""));
    assert_eq!(pane(), "say it once\n\n");
    // (where nobody pressed it, it is not said to have gone; nor is a name that nobody gave)
    set(&[], &[99], &[]);
    assert_eq!(t.type_in(&loc, "", true, false), (false, "failed"));
    assert!(!t.rename_pane(&loc, "a name"));
    set(&[], &[3], &[]);
    assert!(t.rename_pane(&loc, "a name"));
}

#[test]
fn test_a_terminal_opened_as_the_person_opens_one_counts_as_attached() {
    let tmp = lock();
    let d = fresh(&tmp, "typed-attached");
    let said: Vec<(Vec<&str>, Option<&str>)> = vec![
        (vec!["zellij", "a", "g"], Some("g")),
        (vec!["zellij", "attach", "g"], Some("g")),
        (vec!["zellij", "attach", "-c", "g"], Some("g")),
        (vec!["zellij", "a", "g", "options", "--x", "y"], Some("g")),
        (vec!["zellij", "-s", "software"], Some("software")),
        (vec!["zellij", "--session", "g", "-l", "compact"], Some("g")),
        (vec!["zellij", "-l", "x", "-s", "g"], Some("g")),
        (vec!["zellij", "-s", "web"], Some("web")),
        (vec!["zellij", "attach", "ls"], Some("ls")), // (a session may be named like a command)
        (vec!["zellij", "attach", "--create-background", "g"], None),
        (vec!["zellij", "attach", "-b", "g"], None), // (made with nobody attached)
        (
            vec!["zellij", "--session", "g", "action", "write-chars", "x"],
            None,
        ),
        (vec!["zellij", "-s", "g", "kill-session"], None), // (commands: done and gone)
        (vec!["zellij", "pipe", "-s", "g"], None),
        (vec!["zellij"], None),
        (vec!["zellij", "ls"], None),
        (vec!["zellij", "attach"], None),
    ];
    for (k, v) in &said {
        assert_eq!(client_session(&sv(k)).as_deref(), *v, "{k:?}");
    }
    let mut twelve = P::new(12, "zellij", 0, 6.0, &["zellij", "attach", "software"]);
    twelve.env.insert("STURNUS_TERM".into(), "1".into());
    let procs = Fake::new(vec![P::new(11, "zellij", 0, 5.0, &[]), twelve]);
    let t = common::terms(&d, procs, &Runs::new(vec![], None));
    let pr = |pid, args: &[&str], start| Proc {
        pid,
        comm: "zellij".into(),
        args: sv(args),
        start,
    };
    let ps = vec![
        pr(11, &["zellij", "-s", "software"], 5.0),
        pr(12, &["zellij", "attach", "software"], 6.0), // (the browser's, which the deck runs itself)
        pr(
            13,
            &["zellij", "--session", "software", "action", "list-panes"],
            7.0,
        ),
    ];
    let got: Vec<(i64, String, String)> = t
        .zellij_clients(&ps)
        .into_iter()
        .map(|c| (c.pid, c.session, c.via))
        .collect();
    assert_eq!(got, vec![(11, "software".into(), "local".into())]);
}

#[test]
fn test_a_failed_action_is_not_said_to_have_gone() {
    let tmp = lock();
    let m = Typed::new(&tmp, "typed-failed");
    *m.runs.answer.lock().unwrap() = Some(Box::new(|_: &[String]| {
        Some(Ran::new(1, "", "There is no active session!"))
    }));
    assert_eq!(m.t.type_in(&m.loc, "hi", true, true), (false, "failed"));
    assert!(!m.t.rename_pane(&m.loc, "t"));
}

// ---------- ZellijAsked ----------
//
// The deck asks which Zellij sessions run every two seconds. It reads that from the processes, and starts no client
// of Zellij for it.

#[test]
fn test_the_sessions_are_read_from_the_servers_among_the_processes_and_no_client_is_started() {
    let tmp = lock();
    let d = fresh(&tmp, "asked");
    let mut env = EnvGuard::new();
    let srv = |pid, path: &str, start| Proc {
        pid,
        comm: "zellij".into(),
        args: sv(&["/opt/bin/zellij", "--server", path]),
        start,
    };
    let pr = |pid, comm: &str, args: &[&str], start| Proc {
        pid,
        comm: comm.into(),
        args: sv(args),
        start,
    };
    let ps = vec![
        srv(30, "/tmp/zellij-501/contract_version_1/software", 300.0),
        srv(10, "/tmp/zellij-501/contract_version_1/game", 100.0),
        srv(20, "/trial/zj/contract_version_1/trial-one", 200.0),
        pr(40, "zellij", &["zellij", "attach", "software"], 400.0), // (a terminal attached to one: no server)
        pr(
            41,
            "zellij",
            &["zellij", "--session", "game", "action", "list-panes"],
            401.0,
        ),
        pr(42, "zellij", &["zellij"], 402.0),
        pr(43, "zellij", &["zellij", "--server"], 403.0),
        pr(
            50,
            "claude",
            &[
                "claude",
                "--server",
                "/tmp/zellij-501/contract_version_1/not-one",
            ],
            500.0,
        ),
    ];
    let mut twenty = P::new(20, "zellij", 1, 200.0, &[]);
    twenty
        .env
        .insert("ZELLIJ_SOCKET_DIR".into(), "/trial/zj".into());
    // (S.T.procs = lambda: ps[:2]: the processes there are, when none are given)
    let procs = Fake::new(vec![
        P::new(
            30,
            "zellij",
            1,
            300.0,
            &[
                "/opt/bin/zellij",
                "--server",
                "/tmp/zellij-501/contract_version_1/software",
            ],
        ),
        P::new(
            10,
            "zellij",
            1,
            100.0,
            &[
                "/opt/bin/zellij",
                "--server",
                "/tmp/zellij-501/contract_version_1/game",
            ],
        ),
    ]);
    procs.table.lock().unwrap().push(twenty);
    let runs = Runs::new(vec![], None);
    let t = common::terms(&d, procs.clone(), &runs);
    env.unset("ZELLIJ_SOCKET_DIR");
    let s = |v: &[&str]| sv(v);
    assert_eq!(t.zellij_sessions(Some(&ps)), s(&["game", "software"])); // (the oldest first; a server of another Zellij, started under a socket folder of its own, is not this deck's)
    let mut asked = procs.env_asked.lock().unwrap().clone();
    let again = t.zellij_sessions(Some(&ps));
    asked.sort();
    assert_eq!((again, asked), (s(&["game", "software"]), vec![10, 20, 30])); // (whose it is, is asked of a server once)
    assert_eq!(procs.env_asked.lock().unwrap().len(), 3);
    procs.table.lock().unwrap().truncate(2);
    assert_eq!(t.zellij_sessions(None), s(&["game", "software"])); // (asked with no list of processes: it reads them)
    let mut two = ps[..1].to_vec();
    two.push(srv(
        31,
        "/tmp/zellij-501/contract_version_1/software",
        900.0,
    ));
    assert_eq!(t.zellij_sessions(Some(&two)), s(&["software"])); // (one session, however many servers bear its name)
    assert_eq!(
        (t.zellij_sessions(Some(&[])), runs.argvs()),
        (vec![], vec![])
    ); // (and nothing of Zellij was run for any of it)
    // (a deck that names a socket folder of its own, as one tried out beside the installed one does: only what is under it)
    let t = common::terms(&d, procs.clone(), &runs);
    env.set("ZELLIJ_SOCKET_DIR", "/trial/zj");
    assert_eq!(t.zellij_sessions(Some(&ps)), s(&["trial-one"]));
    env.set("ZELLIJ_SOCKET_DIR", "/trial/z"); // (a folder whose name only begins the same is another)
    let t = common::terms(&d, procs, &runs);
    assert_eq!(t.zellij_sessions(Some(&ps)), Vec::<String>::new());
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs")).unwrap();
    assert!(!src.contains(r#""list-sessions", "-n""#)); // (the query that connected to every server is gone)
}

#[test]
fn test_no_test_starts_the_real_zellij() {
    let tmp = lock();
    let exe = which("zellij").unwrap();
    assert!(exe.starts_with(tmp.standin.to_str().unwrap()), "{exe}"); // (the stand-in is the one found, by the tests and by what they start)
    let r = sturnus_terms::run::run(&sv(&["zellij", "list-sessions"]), 5, None);
    assert_eq!(
        (r.returncode, std::env::var("ZELLIJ_SESSION_NAME").ok()),
        (1, None)
    );
}

// ---------- ListenerMarked: a terminal in the browser ----------

#[test]
fn test_a_terminal_in_the_browser_outlives_the_wait_for_a_request() {
    let tmp = lock();
    let d = fresh(&tmp, "browser");
    const { assert!(TERM_WAIT < 2_147_483) }; // (a limit poll() can be given: milliseconds in an int)
    let t = Arc::new(common::terms(
        &d,
        Fake::new(vec![]),
        &Runs::new(vec![], None),
    ));
    let srv = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = srv.local_addr().unwrap().port();
    let limits = Arc::new(Mutex::new(Vec::new()));
    let (t2, limits2) = (t.clone(), limits.clone());
    // (the web side, as the deck's handler has it: the upgrade answered, the wait for keys set, the bridge run)
    let server = std::thread::spawn(move || {
        let (conn, _) = srv.accept().unwrap();
        let mut rfile = std::io::BufReader::new(conn.try_clone().unwrap());
        let mut head = String::new();
        let mut key = String::new();
        loop {
            let mut l = String::new();
            std::io::BufRead::read_line(&mut rfile, &mut l).unwrap();
            if let Some(k) = l.strip_prefix("Sec-WebSocket-Key: ") {
                key = k.trim().to_string();
            }
            head.push_str(&l);
            if l == "\r\n" {
                break;
            }
        }
        let mut w = conn.try_clone().unwrap();
        write!(w, "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n", accept_key(&key)).unwrap();
        conn.set_read_timeout(Some(Duration::from_secs(TERM_WAIT)))
            .unwrap(); // (a terminal waits for keys as long as it is open; still a limit)
        limits2.lock().unwrap().push(conn.read_timeout().unwrap());
        let loc = Loc {
            mux: "tmux".into(),
            session: "tmux:t".into(),
            pane: String::new(),
            sock: Some("/nowhere".into()),
        };
        // (what the terminal runs, for the test: it says back what it is sent)
        term_bridge_with(&t2, rfile, w, &loc, 80, 24, |_, _| sv(&["/bin/cat"]));
    });
    let mut c = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    c.set_read_timeout(Some(Duration::from_millis(300)))
        .unwrap();
    write!(
        c,
        "GET /api/term?group=tmux:t&cols=80&rows=24 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
    )
    .unwrap();
    let mut head = Vec::new();
    let end = Instant::now() + Duration::from_secs(8);
    while !head.windows(4).any(|w| w == b"\r\n\r\n") && Instant::now() < end {
        let mut b = [0u8; 4096];
        if let Ok(n) = c.read(&mut b) {
            head.extend_from_slice(&b[..n]);
        }
    }
    assert_eq!(head.split(|&x| x == b' ').nth(1), Some(&b"101"[..]));
    std::thread::sleep(Duration::from_millis(1600)); // (nothing typed for a while)
    let (mask, word) = ([7u8, 1, 9, 3], b"sturnus-here\n");
    let mut f = vec![0x82, 0x80 | word.len() as u8];
    f.extend(mask);
    f.extend(word.iter().enumerate().map(|(i, x)| x ^ mask[i % 4]));
    c.write_all(&f).unwrap();
    let at = head.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    let mut got = head[at..].to_vec();
    let end = Instant::now() + Duration::from_secs(6);
    while !got.windows(12).any(|w| w == b"sturnus-here") && Instant::now() < end {
        let mut b = [0u8; 4096];
        match c.read(&mut b) {
            Ok(0) => break,
            Ok(n) => got.extend_from_slice(&b[..n]),
            Err(_) => {}
        }
    }
    assert!(
        got.windows(12).any(|w| w == b"sturnus-here"),
        "{}",
        String::from_utf8_lossy(&got)
    ); // (the terminal was still there, and answered)
    assert_eq!(
        *limits.lock().unwrap(),
        vec![Some(Duration::from_secs(TERM_WAIT))]
    ); // (it waits for keys for days, and still with a limit)
    c.write_all(&[0x88, 0x80, 0, 0, 0, 0]).unwrap(); // (the page goes: a close)
    server.join().unwrap();
}

// ---------- OwnSessions ----------
//
// A pane as it looks now, read only, from a tmux server of its own.

#[test]
fn test_a_pane_is_read_with_its_colours_and_width() {
    let tmp = lock();
    if which("tmux").is_none() {
        return; // (needs tmux)
    }
    let d = fresh(&tmp, "screen");
    let sock = d.join("s").display().to_string();
    let tm = |a: &[&str]| {
        std::process::Command::new("tmux")
            .args(["-S", &sock])
            .args(a)
            .output()
            .unwrap()
    };
    let r = tm(&[
        "new-session",
        "-d",
        "-s",
        "t",
        "-x",
        "70",
        "-y",
        "10",
        r"printf '\033[32mgreen\033[0m plain\n'; sleep 30",
    ]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let pid = String::from_utf8_lossy(&tm(&["display", "-p", "#{pid}"]).stdout)
        .trim()
        .parse::<i32>()
        .unwrap();
    struct Kill(i32);
    impl Drop for Kill {
        fn drop(&mut self) {
            // SAFETY: the tmux server this test started, by its PID.
            unsafe { libc::kill(self.0, libc::SIGTERM) };
        }
    }
    let _kill = Kill(pid);
    let pane = String::from_utf8_lossy(&tm(&["display", "-p", "#{pane_id}"]).stdout)
        .trim()
        .to_string();
    let t = sturnus_terms::setup(
        Arc::new(|| serde_json::json!({})),
        d.join("cache"),
        d.join("w.wasm"),
        "0",
    );
    let loc = Loc {
        mux: "tmux".into(),
        session: "tmux:t".into(),
        pane,
        sock: Some(sock.clone()),
    };
    let (mut ok, mut text, mut cols) = (false, String::new(), 0);
    for _ in 0..40 {
        (ok, text, cols) = t.pane_screen(&loc);
        if text.contains("plain") {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(ok);
    assert!(text.contains("\x1b[32mgreen"), "{text:?}");
    assert_eq!(cols, 70);
}
