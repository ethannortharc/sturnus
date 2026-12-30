//! A program run to its end as Python's `subprocess.run(argv, capture_output=True, text=True, timeout=…)` runs one,
//! and what the Python's `run()` helpers (`sturnus` 111, terms.py 38) make of one that cannot be started or takes too
//! long: code 1, with what Python says of it as the result's stderr.

use std::collections::BTreeMap;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::py::repr_str;

/// An environment given to a program in place of this process's own: name to value.
pub type Env = BTreeMap<String, String>;

/// What of an environment is one repository's to git, whatever folder it is asked about (`git rev-parse --local-env-vars`):
/// what git starts, a hook for one, has it, and so has all that is started from there.
pub const GIT_NAMES: [&str; 15] = [
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_CONFIG",
    "GIT_CONFIG_PARAMETERS",
    "GIT_CONFIG_COUNT",
    "GIT_OBJECT_DIRECTORY",
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_GRAFT_FILE",
    "GIT_INDEX_FILE",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_REPLACE_REF_BASE",
    "GIT_PREFIX",
    "GIT_SHALLOW_FILE",
    "GIT_COMMON_DIR",
];

/// What a program run left: `subprocess.CompletedProcess` (its return code, and what it wrote, as text).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ran {
    pub returncode: i32,
    pub stdout: String,
    pub stderr: String,
}

impl Ran {
    pub fn new(returncode: i32, stdout: &str, stderr: &str) -> Ran {
        Ran {
            returncode,
            stdout: stdout.into(),
            stderr: stderr.into(),
        }
    }

    /// `(r.stderr or r.stdout)`.
    pub fn said(&self) -> &str {
        if self.stderr.is_empty() {
            &self.stdout
        } else {
            &self.stderr
        }
    }
}

/// Bytes a program wrote, as text mode reads them: UTF-8 (what cannot be read as one kept as U+FFFD, where Python
/// would raise), and every \r\n and lone \r a \n (universal newlines).
pub fn text_of(b: &[u8]) -> String {
    let s = String::from_utf8_lossy(b);
    if s.contains('\r') {
        s.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        s.into_owned()
    }
}

/// `str(e)` of the OSError Python raises when ARGV0 cannot be started: `[Errno 2] No such file or directory: 'x'`.
pub fn os_error_text(e: &std::io::Error, argv0: &str) -> String {
    match e.raw_os_error() {
        Some(n) => {
            let s = std::io::Error::from_raw_os_error(n).to_string();
            let s = s.strip_suffix(&format!(" (os error {n})")).unwrap_or(&s);
            format!("[Errno {n}] {s}: {}", repr_str(argv0))
        }
        None => e.to_string(),
    }
}

/// `str(e)` of `subprocess.TimeoutExpired`: `Command '['zellij', 'ls']' timed out after 5 seconds`.
pub fn timeout_text(argv: &[String], timeout: f64) -> String {
    let list = argv
        .iter()
        .map(|a| repr_str(a))
        .collect::<Vec<_>>()
        .join(", ");
    // (the limit as it was given: the Python's callers give whole numbers, written without a point)
    let limit = if timeout.fract() == 0.0 && timeout.abs() < 1e15 {
        format!("{}", timeout as i64)
    } else {
        crate::py::float_repr(timeout)
    };
    format!("Command '[{list}]' timed out after {limit} seconds")
}

/// Why a program did not run to its end, in the words of the error Python raises for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failed {
    /// It could not be started (`OSError`: `FileNotFoundError`, `PermissionError`, …).
    Start(String),
    /// It took longer than its limit and was killed (`subprocess.TimeoutExpired`).
    Timeout(String),
}

impl Failed {
    /// `str(e)`.
    pub fn text(&self) -> &str {
        match self {
            Failed::Start(t) | Failed::Timeout(t) => t,
        }
    }
}

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.text())
    }
}

impl std::error::Error for Failed {}

/// A program to run, with what `subprocess.run` is given beside its arguments.
#[derive(Clone, Debug)]
pub struct Run {
    argv: Vec<String>,
    timeout: f64,
    cwd: Option<String>,
    env: Option<Env>,
    input: Option<String>,
    no_stdin: bool,
}

impl Run {
    /// The program and its arguments; ten seconds for it (the usual limit of the Python's `run()`).
    pub fn new<I: IntoIterator<Item = S>, S: Into<String>>(argv: I) -> Run {
        Run {
            argv: argv.into_iter().map(Into::into).collect(),
            timeout: 10.0,
            cwd: None,
            env: None,
            input: None,
            no_stdin: false,
        }
    }

    /// `timeout=`: seconds.
    pub fn timeout(mut self, seconds: f64) -> Run {
        self.timeout = seconds;
        self
    }

    /// `cwd=`.
    pub fn cwd(mut self, dir: &str) -> Run {
        self.cwd = Some(dir.to_string());
        self
    }

    /// `env=`: the whole environment it is given, in place of this process's.
    pub fn env(mut self, env: Env) -> Run {
        self.env = Some(env);
        self
    }

    /// `input=`: what it reads on its stdin, which is then closed.
    pub fn input(mut self, text: &str) -> Run {
        self.input = Some(text.to_string());
        self
    }

    /// `stdin=subprocess.DEVNULL`: nothing to read. (Without this and without `input`, its stdin is this process's,
    /// as with Python's `stdin=None`.)
    pub fn no_stdin(mut self) -> Run {
        self.no_stdin = true;
        self
    }

    /// What it was made with, for a stand-in of `subprocess.run` in a test: the program and its arguments.
    pub fn argv(&self) -> &[String] {
        &self.argv
    }

    /// `timeout=`, as given.
    pub fn timeout_secs(&self) -> f64 {
        self.timeout
    }

    /// `cwd=`, as given.
    pub fn cwd_dir(&self) -> Option<&str> {
        self.cwd.as_deref()
    }

    /// `env=`, as given.
    pub fn env_given(&self) -> Option<&Env> {
        self.env.as_ref()
    }

    /// `input=`, as given.
    pub fn input_text(&self) -> Option<&str> {
        self.input.as_deref()
    }

    /// Whether it was given nothing to read (`stdin=subprocess.DEVNULL`).
    pub fn reads_nothing(&self) -> bool {
        self.no_stdin
    }

    /// As the Python's `run()` helpers: code 1 and the reason as its stderr when it could not be started or took
    /// too long.
    pub fn go(&self) -> Ran {
        self.try_go().unwrap_or_else(|e| Ran::new(1, "", e.text()))
    }

    /// As `subprocess.run` itself: the program's code and what it wrote, or why it did not run to its end. A program
    /// that takes longer than its limit is killed, as Python kills it. Its output is waited for to its end, as
    /// `communicate()` waits, within the same time.
    pub fn try_go(&self) -> Result<Ran, Failed> {
        let Some(first) = self.argv.first() else {
            return Err(Failed::Start("list index out of range".into()));
        };
        let _at = crate::pace::on(format!("run {}", known(&self.argv)));
        let mut cmd = Command::new(first);
        cmd.args(&self.argv[1..]);
        if let Some(env) = &self.env {
            cmd.env_clear().envs(env);
        }
        if let Some(dir) = &self.cwd {
            cmd.current_dir(dir);
        }
        cmd.stdin(if self.input.is_some() {
            Stdio::piped()
        } else if self.no_stdin {
            Stdio::null()
        } else {
            Stdio::inherit()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                // (Python names the folder when it is the folder that is not there)
                let named = match &self.cwd {
                    Some(dir) if !std::path::Path::new(dir).is_dir() => dir,
                    _ => first,
                };
                return Err(Failed::Start(os_error_text(&e, named)));
            }
        };
        if let (Some(text), Some(mut stdin)) = (self.input.clone(), child.stdin.take()) {
            std::thread::spawn(move || {
                use std::io::Write;
                let _ = stdin.write_all(text.as_bytes());
            });
        }
        let (tx, rx) = mpsc::channel::<(u8, Vec<u8>)>();
        let pipes: [(u8, Option<Box<dyn Read + Send>>); 2] = [
            (
                1,
                child
                    .stdout
                    .take()
                    .map(|o| Box::new(o) as Box<dyn Read + Send>),
            ),
            (
                2,
                child
                    .stderr
                    .take()
                    .map(|e| Box::new(e) as Box<dyn Read + Send>),
            ),
        ];
        for (which, pipe) in pipes {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let mut b = Vec::new();
                if let Some(mut p) = pipe {
                    let _ = p.read_to_end(&mut b);
                }
                let _ = tx.send((which, b));
            });
        }
        drop(tx);
        let end =
            Instant::now() + Duration::try_from_secs_f64(self.timeout).unwrap_or(Duration::ZERO);
        let late = |child: &mut std::process::Child| {
            let _ = child.kill();
            let _ = child.wait();
            Failed::Timeout(timeout_text(&self.argv, self.timeout))
        };
        let (mut out, mut err, mut got) = (Vec::new(), Vec::new(), 0);
        while got < 2 {
            let left = end.saturating_duration_since(Instant::now());
            match rx.recv_timeout(left) {
                Ok((1, b)) => (out, got) = (b, got + 1),
                Ok((_, b)) => (err, got) = (b, got + 1),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => return Err(late(&mut child)),
            }
        }
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break s,
                Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(2)),
                Ok(None) => return Err(late(&mut child)),
                Err(e) => return Err(Failed::Start(e.to_string())),
            }
        };
        use std::os::unix::process::ExitStatusExt;
        let code = status
            .code()
            .unwrap_or_else(|| -status.signal().unwrap_or(0));
        Ok(Ran {
            returncode: code,
            stdout: text_of(&out),
            stderr: text_of(&err),
        })
    }
}

/// The programs the deck runs for its own work: a run goes by their names in `pace`.
const KNOWN: [&str; 12] = [
    "git",
    "tmux",
    "zellij",
    "claude",
    "codex",
    "sh",
    "ps",
    "lsof",
    "tailscale",
    "launchctl",
    "systemctl",
    "security",
];

/// What a run goes by in `pace`: the program's name, git's with what it is asked, and `other` for one that is not of
/// the deck's own (its name may be the person's).
fn known(argv: &[String]) -> String {
    let name = argv[0].rsplit('/').next().unwrap_or("");
    if !KNOWN.contains(&name) {
        return "other".into();
    }
    let mut rest = argv[1..].iter();
    while name == "git"
        && let Some(a) = rest.next()
    {
        match a.as_str() {
            "-C" | "-c" | "--git-dir" | "--work-tree" | "--namespace" => _ = rest.next(),
            a if a.starts_with('-') => {}
            a if a.bytes().all(|b| b.is_ascii_lowercase() || b == b'-') => {
                return format!("git {a}");
            }
            _ => break,
        }
    }
    name.into()
}

/// `run(argv, timeout, env=ENV)`: the program's code and output; code 1 and the reason as its stderr when it could not
/// be started or took longer than TIMEOUT seconds. Its stdin is this process's.
pub fn run(argv: &[String], timeout: u64, env: Option<&Env>) -> Ran {
    let mut r = Run::new(argv.iter().cloned()).timeout(timeout as f64);
    if let Some(env) = env {
        r = r.env(env.clone());
    }
    r.go()
}

/// `shutil.which(cmd)`: the first file of that name on the PATH that may be run (not a folder), or None.
pub fn which(cmd: &str) -> Option<String> {
    let ok = |f: &str| {
        let Ok(c) = std::ffi::CString::new(f) else {
            return false;
        };
        // SAFETY: access only reads the path given.
        std::path::Path::new(f).exists()
            && unsafe { libc::access(c.as_ptr(), libc::F_OK | libc::X_OK) } == 0
            && !std::path::Path::new(f).is_dir()
    };
    if cmd.contains('/') {
        return ok(cmd).then(|| cmd.to_string());
    }
    let path = match std::env::var("PATH") {
        Ok(p) => p,
        Err(_) => cs_path(),
    };
    if path.is_empty() {
        return None;
    }
    let mut seen = std::collections::HashSet::new();
    for dir in path.split(':') {
        if !seen.insert(dir) {
            continue;
        }
        let name = if dir.is_empty() {
            cmd.to_string()
        } else if dir.ends_with('/') {
            format!("{dir}{cmd}")
        } else {
            format!("{dir}/{cmd}")
        };
        if ok(&name) {
            return Some(name);
        }
    }
    None
}

/// `os.confstr("CS_PATH")`: the system's own PATH, for a process that has none.
fn cs_path() -> String {
    // SAFETY: confstr writes at most the buffer's length.
    unsafe {
        let mut b = vec![0u8; 1024];
        let n = libc::confstr(libc::_CS_PATH, b.as_mut_ptr() as *mut libc::c_char, b.len());
        if n == 0 || n > b.len() {
            return "/bin:/usr/bin".into();
        }
        b.truncate(n - 1);
        String::from_utf8_lossy(&b).into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sv(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_program_s_words_come_back_as_text_mode_reads_them() {
        let r = run(
            &sv(&[
                "/bin/sh",
                "-c",
                "printf 'a\\r\\nb\\rc'; printf 'e' >&2; exit 3",
            ]),
            10,
            None,
        );
        assert_eq!(r, Ran::new(3, "a\nb\nc", "e"));
    }

    #[test]
    fn what_cannot_be_started_or_takes_too_long_is_said_as_python_says_it() {
        let r = run(&sv(&["/nowhere/zellij-not-here", "x"]), 5, None);
        assert_eq!(
            r,
            Ran::new(
                1,
                "",
                "[Errno 2] No such file or directory: '/nowhere/zellij-not-here'"
            )
        );
        let t = Instant::now();
        let r = run(&sv(&["/bin/sleep", "5"]), 1, None);
        assert_eq!(
            r,
            Ran::new(
                1,
                "",
                "Command '['/bin/sleep', '5']' timed out after 1 seconds"
            )
        );
        assert!(t.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn a_run_goes_by_the_name_of_a_program_of_the_deck_s_and_git_s_by_what_it_is_asked() {
        let of = |a: &[&str]| known(&sv(a));
        let asked = ["git", "-C", "/w/app", "-c", "core.quotepath=off", "status"];
        assert_eq!(of(&asked), "git status");
        let bare = ["/usr/bin/git", "--git-dir=/w/a.git", "rev-list", "main...x"];
        assert_eq!(of(&bare), "git rev-list");
        let apart = ["git", "--git-dir", "secret", "--work-tree", "mine", "log"];
        assert_eq!(of(&apart), "git log");
        assert_eq!(of(&["git", "/w/Secret", "status"]), "git");
        assert_eq!(of(&["/opt/homebrew/bin/tmux", "ls", "-F", "x"]), "tmux");
        assert_eq!(of(&["/w/my-own-tool", "x"]), "other");
        assert_eq!(of(&["my-git"]), "other");
    }

    #[test]
    fn an_environment_given_is_the_whole_of_it() {
        let env = Env::from([("A_B".to_string(), "c d".to_string())]);
        let r = run(&sv(&["/usr/bin/env"]), 5, Some(&env));
        assert_eq!(r.stdout, "A_B=c d\n");
    }

    #[test]
    fn what_it_is_given_beside_its_arguments() {
        assert_eq!(Run::new(["/bin/cat"]).input("一 two").go().stdout, "一 two");
        assert_eq!(Run::new(["/bin/cat"]).no_stdin().go(), Ran::new(0, "", ""));
        let dir = std::env::temp_dir();
        let here = Run::new(["/bin/pwd"]).cwd(&dir.to_string_lossy()).go();
        assert_eq!(
            std::fs::canonicalize(here.stdout.trim_end()).unwrap(),
            std::fs::canonicalize(&dir).unwrap()
        );
        // (the folder that is not there is the one named, as Python names it)
        let nowhere = Run::new(["/bin/pwd"]).cwd("/no/such/folder").try_go();
        assert_eq!(
            nowhere,
            Err(Failed::Start(
                "[Errno 2] No such file or directory: '/no/such/folder'".into()
            ))
        );
        let slow = Run::new(["/bin/sleep", "5"]).timeout(0.2).try_go();
        assert_eq!(
            slow,
            Err(Failed::Timeout(
                "Command '['/bin/sleep', '5']' timed out after 0.2 seconds".into()
            ))
        );
        // (ended by a signal: the code Python gives, the signal's number below zero)
        assert_eq!(
            Run::new(["/bin/sh", "-c", "kill -9 $$"]).go().returncode,
            -9
        );
    }
}
