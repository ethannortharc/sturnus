//! tmux: a session is a group, a pane (%N) an agent's place; terminals attached are its clients. (The Python's
//! `Tmux` class and its one instance `TMUX`: here `terms.tmux()`, whose state, the sockets met and the panes read a
//! moment ago, the `Terms` keeps.)

use std::collections::HashMap;
use std::path::Path;

use sturnus_base::py::{realpath, strip};
use sturnus_base::{now, py_slice};

use crate::{Env, Loc, Ran, Terms, WEB_TMUX, cut, dirname, env_set, sleep, sv, tx, uid};
use sturnus_base::py;

/// A tmux client: `{'tty', 'session', 'pid', 'sock'}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TmuxClient {
    pub tty: String,
    pub session: String,
    pub pid: i64,
    pub sock: String,
}

/// tmux, as the deck asks it: `TMUX`.
pub struct Tmux<'a>(pub(crate) &'a Terms);

impl Terms {
    /// `TMUX`.
    pub fn tmux(&self) -> Tmux<'_> {
        Tmux(self)
    }
}

/// A word for tmux's command line, as tmux will read it: an argument that ends with ';' ends its command there, and
/// tmux takes that ';' off (a `\;` at the end it makes a ';' that ends nothing). So words that end with ';' are given
/// with `\;` in its place, and arrive as they are. (Put right after 0.48.0: the Python, and the port, typed
/// "let x = 1;" as "let x = 1", and a `\;` at the end as ';'.)
fn word(s: &str) -> String {
    match s.strip_suffix(';') {
        Some(rest) => format!("{rest}\\;"),
        None => s.to_string(),
    }
}

/// A start folder, a window's name or a pane's title as tmux will take it to the letter: tmux reads each of those as a
/// format (tmux 3.6a, measured), where `#{l:..}` and `#H` are made into something else (a folder named
/// `x/#{l:..}/#{l:y}` opened the pane in x's parent, one named `x#H` in the home folder) and `##` is one '#'. So every '#'
/// is given doubled. (`#(…)` ran nothing in any of them. A session's name is given as it is: only names of letters,
/// digits, `_`, `.` and `-` reach `new`. A target, `-t`, is no format: it too is given as it is.)
fn literal(s: &str) -> String {
    s.replace('#', "##")
}

/// Where tmux keeps its default server's socket: `$TMUX_TMPDIR/tmux-<uid>/default`.
fn default_sock() -> String {
    let dir = env_set("TMUX_TMPDIR").unwrap_or_else(|| "/tmp".into());
    let dir = if dir.ends_with('/') {
        dir
    } else {
        format!("{dir}/")
    };
    format!("{dir}tmux-{}/default", uid())
}

impl Tmux<'_> {
    /// `tm(sock, *args, timeout=5, env=None)`.
    ///
    /// With `-u` (fixed in 0.45.2; the Python had `tmux -S sock`): the deck runs as a background service, with no
    /// locale, and tmux writes what it lists for a client that knows no UTF-8: a `_` for every tab and for every
    /// letter beyond ASCII. The deck parts what it reads at the tabs, so it found no pane of any tmux session: a
    /// session started in tmux was "in no Zellij or tmux pane", could not be woken, and had no terminal on the page.
    /// `-u` tells tmux that what reads it takes UTF-8, whatever the locale.
    pub fn tm(&self, sock: &str, args: &[&str], timeout: u64, env: Option<&Env>) -> Ran {
        let mut argv = sv(&["tmux", "-u", "-S", sock]);
        argv.extend(args.iter().map(|s| s.to_string()));
        self.0.run(&argv, timeout, env.filter(|e| !e.is_empty()))
    }

    pub fn sockets(&self) -> Vec<String> {
        let default = realpath(&default_sock());
        let mut all = self.0.tmux_socks.lock().unwrap().clone();
        all.insert(default);
        all.into_iter().filter(|x| Path::new(x).exists()).collect()
    }

    /// (pane -> session, read once every couple of seconds per server)
    pub fn names(&self, sock: &str) -> HashMap<String, String> {
        if let Some(c) = self.0.tmux_cache.lock().unwrap().get(sock)
            && now() - c.0 <= 2.0
        {
            return c.1.clone();
        }
        let r = self.tm(
            sock,
            &["list-panes", "-a", "-F", "#{pane_id}\t#{session_name}"],
            5,
            None,
        );
        let mut names = HashMap::new();
        for l in py::splitlines(&r.stdout) {
            if let Some((pane, name)) = l.split_once('\t')
                && !name.starts_with(WEB_TMUX)
            {
                names.insert(pane.to_string(), name.to_string());
            }
        }
        self.0
            .tmux_cache
            .lock()
            .unwrap()
            .insert(sock.to_string(), (now(), names.clone()));
        names
    }

    pub fn place(&self, sock: &str, pane: &str) -> Option<Loc> {
        if sock.is_empty() || pane.is_empty() {
            return None;
        }
        let sock = realpath(sock); // (/tmp is /private/tmp on macOS: one server, one name)
        self.0.tmux_socks.lock().unwrap().insert(sock.clone());
        let name = self
            .names(&sock)
            .get(pane)
            .cloned()
            .filter(|n| !n.is_empty())?;
        Some(Loc {
            mux: "tmux".into(),
            session: format!("tmux:{name}"),
            pane: pane.into(),
            sock: Some(sock),
        })
    }

    /// (group, socket) of every tmux session there is.
    pub fn sessions(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for sock in self.sockets() {
            let r = self.tm(&sock, &["list-sessions", "-F", "#{session_name}"], 5, None);
            for l in py::splitlines(&r.stdout) {
                if !strip(l).is_empty() && !l.starts_with(WEB_TMUX) {
                    out.push((format!("tmux:{}", strip(l)), sock.clone()));
                }
            }
        }
        out
    }

    pub fn clients(&self) -> Vec<TmuxClient> {
        let mut out = Vec::new();
        for sock in self.sockets() {
            let r = self.tm(
                &sock,
                &[
                    "list-clients",
                    "-F",
                    "#{client_tty}\t#{session_name}\t#{client_pid}",
                ],
                5,
                None,
            );
            for l in py::splitlines(&r.stdout) {
                let mut f = l.split('\t');
                let (tty, name, pid) = (
                    f.next().unwrap_or(""),
                    f.next().unwrap_or(""),
                    f.next().unwrap_or(""),
                );
                let pid_n: i64 = pid.parse().unwrap_or(0);
                if !tty.is_empty()
                    && !name.starts_with(WEB_TMUX)
                    && self
                        .0
                        .environ(pid_n)
                        .get("STURNUS_TERM")
                        .is_none_or(|v| v.is_empty())
                {
                    out.push(TmuxClient {
                        tty: tty.into(),
                        session: format!("tmux:{name}"),
                        pid: pid_n,
                        sock: sock.clone(),
                    });
                }
            }
        }
        out
    }

    pub fn focus(&self, loc: &Loc, via: Option<i64>) -> (bool, String) {
        let (sock, pane) = (loc.sock.as_deref().unwrap_or(""), loc.pane.as_str());
        let name = py_slice(&loc.session, 5, usize::MAX);
        let clients: Vec<TmuxClient> = self
            .clients()
            .into_iter()
            .filter(|c| c.sock == sock)
            .collect();
        if clients.is_empty() {
            return (
                false,
                tx(
                    format!("没有终端连着 tmux。在终端里运行：tmux attach -t {name}"),
                    format!(
                        "No terminal is attached to tmux. Run in a terminal: tmux attach -t {name}"
                    ),
                ),
            );
        }
        let c = clients
            .iter()
            .find(|c| Some(c.pid) == via)
            .or_else(|| clients.iter().find(|c| c.session == loc.session))
            .unwrap_or(&clients[0]);
        for args in [
            vec!["select-window", "-t", pane],
            vec!["select-pane", "-t", pane],
            vec!["switch-client", "-c", &c.tty, "-t", pane],
        ] {
            let r = self.tm(sock, &args, 5, None);
            if r.returncode != 0 {
                let why = cut(r.said(), 200);
                return (
                    false,
                    tx(format!("切换失败：{why}"), format!("Switch failed: {why}")),
                );
            }
        }
        (
            true,
            tx(
                format!("已把 {} 上的 tmux 切到 {name} 的这个窗格", c.tty),
                format!("Switched tmux on {} to this pane of {name}", c.tty),
            ),
        )
    }

    pub fn title(&self, loc: &Loc, text: &str) -> bool {
        let sock = loc.sock.as_deref().unwrap_or("");
        // (the title has a session's summary in it: taken to the letter, see `literal`)
        self.tm(
            sock,
            &["select-pane", "-t", &loc.pane, "-T", &literal(text)],
            5,
            None,
        )
        .returncode
            == 0
    }

    pub fn r#type(&self, loc: &Loc, text: &str, enter: bool) -> bool {
        let sock = loc.sock.as_deref().unwrap_or("");
        let mut ok = text.is_empty()
            || self
                .tm(
                    sock,
                    &["send-keys", "-t", &loc.pane, "-l", "--", &word(text)],
                    5,
                    None,
                )
                .returncode
                == 0;
        if ok && enter {
            sleep(0.15); // (a TUI takes pasted text, then the key)
            ok = self
                .tm(sock, &["send-keys", "-t", &loc.pane, "Enter"], 5, None)
                .returncode
                == 0;
        }
        ok
    }

    /// A window running argv in session name (made when new); returns (ok, what was made or why not, its place). An
    /// error where the folder for a new server's socket cannot be made (the Python raises there). (The Python's name,
    /// though it makes no Tmux.)
    #[allow(clippy::new_ret_no_self)]
    pub fn new(
        &self,
        name: &str,
        tab: &str,
        cwd: &str,
        env: &[String],
        argv: &[String],
    ) -> anyhow::Result<(bool, String, Option<Loc>)> {
        let sock = self
            .sockets()
            .into_iter()
            .next()
            .unwrap_or_else(default_sock);
        let mut envs: Vec<String> = Vec::new();
        for kv in std::iter::once("COLORTERM=truecolor".to_string()).chain(env.iter().cloned()) {
            envs.push("-e".into()); // (tmux gives its panes their TERM itself)
            envs.push(word(&kv));
        }
        // (what is not tmux's own word, as tmux will read it: see `word`; a first prompt among the agent's arguments.
        // The window's name and its folder are also read as formats: see `literal`. Fixed after 0.49.0: a folder or a
        // title with a '#' in it, the page's form's or a session's, opened elsewhere or showed another name)
        let (tab, cwd) = (word(&literal(tab)), word(&literal(cwd)));
        let argv: Vec<String> = argv.iter().map(|a| word(a)).collect();
        // (a group with a dot in its name goes by another in tmux, which reads one as what stands between a window and
        // its pane. Fixed after 0.62.0: a second window of `work.dev` was not opened)
        let name = &name.replace('.', "_");
        let group = format!("tmux:{name}");
        let have = self.sessions().iter().any(|(k, _)| *k == group);
        // (no server yet, and since a restart no folder for its socket either: named outright, tmux does not make the
        // folder, says so, and still exits with 0)
        makedirs_700(dirname(&sock))?;
        let target = format!("={name}:");
        let mut args: Vec<&str> = if have {
            vec!["new-window", "-t", &target]
        } else {
            vec!["new-session", "-d", "-s", name]
        };
        args.extend(["-n", &tab, "-c", &cwd, "-P", "-F", "#{pane_id}"]);
        args.extend(envs.iter().map(String::as_str));
        args.push("--");
        args.extend(argv.iter().map(String::as_str));
        // (a new server: a terminal's environment, see term_env)
        let of_terminal = (!have).then(|| self.0.term_env(&[]));
        let r = self.tm(&sock, &args, 10, of_terminal.as_ref());
        self.0.tmux_cache.lock().unwrap().remove(&sock);
        let pane = strip(&r.stdout);
        if r.returncode != 0 || !pane.starts_with('%') {
            return Ok((false, cut(r.said(), 200), None));
        }
        // (what a new group is made with, tmux gives to every later window of it as well: the mark and the name of this
        // session, and what its sub-agents run on, to one of another project and to a shell the person opens there. This
        // one has it by now; the group, that of the pane just made, keeps none of it. Fixed after 0.62.0)
        let mut off: Vec<&str> = vec![];
        for k in env
            .iter()
            .filter(|_| !have)
            .filter_map(|kv| kv.split_once('='))
        {
            if !off.is_empty() {
                off.push(";");
            }
            off.extend(["set-environment", "-t", pane, "-u", k.0]);
        }
        if !off.is_empty() {
            self.tm(&sock, &off, 5, None);
        }
        let made = if have {
            String::new()
        } else {
            tx(
                format!("新建了 tmux 组 {name}，"),
                format!("Created tmux group {name}. "),
            )
        };
        Ok((true, made, self.place(&sock, pane)))
    }

    /// The pane at LOC, whose program has ended, given ARGV to run at CWD (`Terms::begin_in`, which says what it
    /// returns), and set back to close with its program as it did. tmux refuses it while a program runs there: that is
    /// left to it, and never forced (`-k`).
    pub(crate) fn anew(
        &self,
        loc: &Loc,
        cwd: &str,
        env: &[String],
        argv: &[String],
    ) -> Result<Option<Loc>, String> {
        let cwd = word(&literal(cwd));
        let mut args = vec!["respawn-pane".to_string(), "-c".into(), cwd];
        for kv in std::iter::once("COLORTERM=truecolor").chain(env.iter().map(String::as_str)) {
            args.extend(["-e".to_string(), word(kv)]);
        }
        args.extend(["-t".to_string(), loc.pane.clone(), "--".into()]);
        args.extend(argv.iter().map(|a| word(a)));
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        // (it learns a moment later than others that a program is gone)
        let mut r = self.tm(loc.sock(), &args, 10, None);
        for _ in 0..10 {
            if r.returncode == 0 || !r.stderr.contains("still active") {
                break;
            }
            crate::sleep(0.2);
            r = self.tm(loc.sock(), &args, 10, None);
        }
        self.0.hold(loc, false);
        match r.returncode {
            0 => Ok(Some(loc.clone())),
            _ if r.stderr.contains("timed out after") => Ok(None),
            _ => Err(cut(r.said(), 200)),
        }
    }
}

/// `os.makedirs(d, mode=0o700, exist_ok=True)`: the folders on the way made as usual, the last one with mode 700.
fn makedirs_700(d: &str) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    if d.is_empty() || Path::new(d).is_dir() {
        return Ok(());
    }
    if let Some(parent) = Path::new(d).parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    match std::fs::DirBuilder::new().mode(0o700).create(d) {
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && Path::new(d).is_dir() => Ok(()),
        other => other,
    }
}
