//! What the tests of `terms` share: stand-ins for amail's process helpers (a table of processes) and for `run()`
//! (a recorder that answers by rules and starts nothing), and the environment every test runs in.
//!
//! No test starts the real Zellij, nor a real agent: as tests/standin.py does for the Python's tests, a stand-in
//! named `zellij` (and one for each agent) is put first on the PATH, and the environment says nothing of the pane the
//! tests are run from. HOME is a temporary folder (Zellij's cache of saved sessions is looked for under it).

#![allow(dead_code)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use serde_json::{Value, json};
use sturnus_terms::{Env, Procs, Ran, RunFn};

/// One process of the table.
#[derive(Clone, Debug, Default)]
pub struct P {
    pub pid: i64,
    pub comm: String,
    pub ppid: i64,
    pub start: f64,
    pub args: Option<Vec<String>>,
    pub env: HashMap<String, String>,
    pub cwd: Option<String>,
    pub exe: String,
    pub nfiles: Option<i64>,
    pub nofile: Option<i64>,
}

impl P {
    pub fn new(pid: i64, comm: &str, ppid: i64, start: f64, args: &[&str]) -> P {
        P {
            pid,
            comm: comm.into(),
            ppid,
            start,
            args: Some(args.iter().map(|s| s.to_string()).collect()),
            ..P::default()
        }
    }

    /// A process as the cross test's table writes one.
    pub fn from_value(v: &Value) -> P {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let n = |k: &str| v.get(k).and_then(Value::as_i64);
        P {
            pid: n("pid").unwrap_or(0),
            comm: s("comm"),
            ppid: n("ppid").unwrap_or(0),
            start: v.get("start").and_then(Value::as_f64).unwrap_or(0.0),
            args: v.get("args").and_then(Value::as_array).map(|a| {
                a.iter()
                    .map(|x| x.as_str().unwrap_or("").to_string())
                    .collect()
            }),
            env: v
                .get("env")
                .and_then(Value::as_object)
                .map(|o| {
                    o.iter()
                        .map(|(k, x)| (k.clone(), x.as_str().unwrap_or("").to_string()))
                        .collect()
                })
                .unwrap_or_default(),
            cwd: v.get("cwd").and_then(Value::as_str).map(String::from),
            exe: s("exe"),
            nfiles: n("nfiles"),
            nofile: n("nofile"),
        }
    }
}

/// A table of processes in place of the machine's (the Python's tests patch `S.T.A` the same way).
#[derive(Default)]
pub struct Fake {
    pub table: Mutex<Vec<P>>,
    pub mac: bool,
    /// The processes whose environment was asked for, in order.
    pub env_asked: Mutex<Vec<i64>>,
}

impl Fake {
    pub fn new(table: Vec<P>) -> Arc<Fake> {
        Arc::new(Fake {
            table: Mutex::new(table),
            mac: cfg!(target_os = "macos"),
            env_asked: Mutex::new(Vec::new()),
        })
    }

    fn find(&self, pid: i64) -> Option<P> {
        self.table
            .lock()
            .unwrap()
            .iter()
            .find(|p| p.pid == pid)
            .cloned()
    }
}

impl Procs for Fake {
    fn pids(&self) -> Vec<i64> {
        self.table.lock().unwrap().iter().map(|p| p.pid).collect()
    }
    fn proc(&self, pid: i64) -> Option<(String, i64, f64)> {
        self.find(pid).map(|p| (p.comm, p.ppid, p.start))
    }
    fn proc_args(&self, pid: i64) -> Option<Vec<String>> {
        self.find(pid).and_then(|p| p.args)
    }
    fn proc_env(&self, pid: i64) -> HashMap<String, String> {
        self.env_asked.lock().unwrap().push(pid);
        self.find(pid).map(|p| p.env).unwrap_or_default()
    }
    fn proc_cwd(&self, pid: i64) -> Option<String> {
        self.find(pid).and_then(|p| p.cwd)
    }
    fn proc_exe(&self, pid: i64) -> String {
        self.find(pid).map(|p| p.exe).unwrap_or_default()
    }
    fn proc_nfiles(&self, pid: i64) -> Option<i64> {
        self.find(pid).and_then(|p| p.nfiles)
    }
    fn proc_nofile(&self, pid: i64) -> Option<i64> {
        self.find(pid).and_then(|p| p.nofile)
    }
    /// As amail's: up the parents while there are any above 1, at most 30 (none asked of no process).
    fn ancestors(&self, pid: Option<i64>) -> Vec<(i64, String)> {
        let mut pid = pid.unwrap_or(0);
        let mut out = Vec::new();
        while pid > 1 && out.len() < 30 {
            let Some(p) = self.find(pid) else { break };
            out.push((pid, p.comm.clone()));
            pid = p.ppid;
        }
        out
    }
    fn mac(&self) -> bool {
        self.mac
    }
}

/// One call of `run()` as the stand-in saw it.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub argv: Vec<String>,
    pub timeout: u64,
    pub env: Option<Env>,
}

/// An answer of the stand-in `run()`: to a command line that begins with PREFIX ("*" for any word there).
#[derive(Clone, Debug)]
pub struct Rule {
    pub prefix: Vec<String>,
    pub ran: Ran,
    /// Processes that are there once this was run (a server it started).
    pub adds: Vec<P>,
}

impl Rule {
    pub fn new(prefix: &[&str], rc: i32, out: &str, err: &str) -> Rule {
        Rule {
            prefix: prefix.iter().map(|s| s.to_string()).collect(),
            ran: Ran::new(rc, out, err),
            adds: vec![],
        }
    }

    pub fn from_value(v: &Value) -> Rule {
        Rule {
            prefix: v["prefix"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_str().unwrap().to_string())
                .collect(),
            ran: Ran::new(
                v.get("rc").and_then(Value::as_i64).unwrap_or(0) as i32,
                v.get("out").and_then(Value::as_str).unwrap_or(""),
                v.get("err").and_then(Value::as_str).unwrap_or(""),
            ),
            adds: v
                .get("adds")
                .and_then(Value::as_array)
                .map(|a| a.iter().map(P::from_value).collect())
                .unwrap_or_default(),
        }
    }

    fn fits(&self, argv: &[String]) -> bool {
        self.prefix.len() <= argv.len()
            && self
                .prefix
                .iter()
                .zip(argv)
                .all(|(p, a)| p == "*" || p == a)
    }
}

/// A command line as the Python built it, from the one the Rust builds: what the Rust has put right since (and
/// `reference/` has not) is taken out before a call is recorded and answered, so that the cases written to the
/// Python's command lines, and the comparison with terms.py, go on as they were.
///
/// `tmux -u` (fixed in 0.45.2): a deck with no locale read `_` where tmux wrote a tab, and found no pane of any
/// tmux session. tests/sessions.rs tries it for real, on a tmux server of its own with no locale set.
pub fn levelled(argv: &[String]) -> Vec<String> {
    let mut a = argv.to_vec();
    if a.len() > 1 && a[0] == "tmux" && a[1] == "-u" {
        a.remove(1);
    }
    a
}

/// The stand-in `run()`: it records every call and answers by the first rule that fits (else code 1, nothing said);
/// a rule's processes join the table. ANSWER, when given, is asked first.
pub struct Runs {
    pub calls: Mutex<Vec<Call>>,
    pub rules: Mutex<Vec<Rule>>,
    pub procs: Option<Arc<Fake>>,
    #[allow(clippy::type_complexity)]
    pub answer: Mutex<Option<Box<dyn Fn(&[String]) -> Option<Ran> + Send>>>,
}

impl Runs {
    pub fn new(rules: Vec<Rule>, procs: Option<Arc<Fake>>) -> Arc<Runs> {
        Arc::new(Runs {
            calls: Mutex::new(Vec::new()),
            rules: Mutex::new(rules),
            procs,
            answer: Mutex::new(None),
        })
    }

    pub fn func(self: &Arc<Runs>) -> Arc<RunFn> {
        let me = self.clone();
        Arc::new(move |argv: &[String], timeout: u64, env: Option<&Env>| {
            let argv = &levelled(argv)[..];
            me.calls.lock().unwrap().push(Call {
                argv: argv.to_vec(),
                timeout,
                env: env.cloned(),
            });
            if let Some(f) = me.answer.lock().unwrap().as_ref()
                && let Some(r) = f(argv)
            {
                return r;
            }
            let rule = me
                .rules
                .lock()
                .unwrap()
                .iter()
                .find(|r| r.fits(argv))
                .cloned();
            match rule {
                Some(r) => {
                    if let Some(p) = &me.procs {
                        p.table.lock().unwrap().extend(r.adds.iter().cloned());
                    }
                    r.ran
                }
                None => Ran::new(1, "", ""),
            }
        })
    }

    pub fn argvs(&self) -> Vec<Vec<String>> {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .map(|c| c.argv.clone())
            .collect()
    }

    pub fn clear(&self) {
        self.calls.lock().unwrap().clear();
    }
}

pub fn sv(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

/// Every test of a binary holds this while it runs: the environment is changed by some, and read by all.
pub fn lock() -> MutexGuard<'static, Tmp> {
    static LOCK: OnceLock<Mutex<Tmp>> = OnceLock::new();
    let m = LOCK.get_or_init(|| Mutex::new(standin()));
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What a test holds while it runs: the binary's temporary folder, and the lock on the environment.
pub type Tmp_ = MutexGuard<'static, Tmp>;

/// The temporary folder the tests of a binary run in.
pub struct Tmp {
    pub dir: std::path::PathBuf,
    pub standin: std::path::PathBuf,
    _keep: tempfile::TempDir,
}

pub fn set_env(k: &str, v: &str) {
    // SAFETY: every test of the binary holds `lock()` while it runs, and none leaves a thread behind that reads the
    // environment.
    unsafe { std::env::set_var(k, v) }
}

pub fn unset_env(k: &str) {
    // SAFETY: as set_env.
    unsafe { std::env::remove_var(k) }
}

static GONE: OnceLock<std::path::PathBuf> = OnceLock::new();

extern "C" fn remove_tmp() {
    if let Some(d) = GONE.get() {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// The stand-ins first on the PATH, no pane of the person's in the environment, HOME a temporary folder.
fn standin() -> Tmp {
    use std::os::unix::fs::PermissionsExt;
    // (under /tmp: short, as a tmux socket's path has a limit)
    let keep = tempfile::Builder::new()
        .prefix("st-terms-")
        .tempdir_in("/tmp")
        .unwrap();
    let dir = std::fs::canonicalize(keep.path()).unwrap();
    let bin = dir.join("standin");
    std::fs::create_dir_all(&bin).unwrap();
    let put = |name: &str, body: &str| {
        let f = bin.join(name);
        std::fs::write(&f, body).unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    put(
        "zellij",
        "#!/bin/sh\n# a stand-in: the tests reach no real Zellij\nexit 1\n",
    );
    // (nor any agent)
    for name in ["claude", "codex", "pi", "cursor-agent"] {
        put(
            name,
            &format!(
                "#!/bin/sh\necho \"a stand-in {name}: the tests start no real agent\" >&2\nexit 1\n"
            ),
        );
    }
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    set_env("PATH", &path);
    // (nor do they take the pane they are run from for one of their own)
    for k in [
        "ZELLIJ",
        "ZELLIJ_SESSION_NAME",
        "ZELLIJ_PANE_ID",
        "TMUX",
        "TMUX_PANE",
        "STURNUS_DRY",
        "ZELLIJ_SOCKET_DIR",
    ] {
        unset_env(k);
    }
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    set_env("HOME", home.to_str().unwrap());
    set_env("TMUX_TMPDIR", dir.join("tm").to_str().unwrap());
    set_env("XDG_CACHE_HOME", dir.join("xdg").to_str().unwrap());
    // (and the folder goes when the tests do)
    let _ = GONE.set(dir.clone());
    // SAFETY: registers a plain function to run at exit.
    unsafe { libc::atexit(remove_tmp) };
    Tmp {
        dir,
        standin: bin,
        _keep: keep,
    }
}

/// A `Terms` on stand-ins: the table PROCS, `run()` answering by RULES; its cache in DIR.
pub fn terms(dir: &std::path::Path, procs: Arc<Fake>, runs: &Arc<Runs>) -> sturnus_terms::Terms {
    sturnus_terms::setup(
        Arc::new(|| json!({})),
        dir.join("cache"),
        dir.join("zellij-jump.wasm"),
        "0.0.0-test",
    )
    .with_procs(procs)
    .with_run(runs.func())
}

/// The environment changed for a while: what was there is put back when this is dropped.
pub struct EnvGuard(Vec<(String, Option<String>)>);

impl EnvGuard {
    pub fn new() -> EnvGuard {
        EnvGuard(Vec::new())
    }

    fn keep(&mut self, k: &str) {
        if !self.0.iter().any(|(x, _)| x == k) {
            self.0.push((k.to_string(), std::env::var(k).ok()));
        }
    }

    pub fn set(&mut self, k: &str, v: &str) -> &mut EnvGuard {
        self.keep(k);
        set_env(k, v);
        self
    }

    pub fn unset(&mut self, k: &str) -> &mut EnvGuard {
        self.keep(k);
        unset_env(k);
        self
    }
}

impl Default for EnvGuard {
    fn default() -> Self {
        EnvGuard::new()
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        for (k, v) in self.0.drain(..).rev() {
            match v {
                Some(v) => set_env(&k, &v),
                None => unset_env(&k),
            }
        }
    }
}

/// A folder of the test's own under the binary's, made anew.
pub fn fresh(tmp: &Tmp, name: &str) -> std::path::PathBuf {
    let d = tmp.dir.join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A frame as a browser writes it: masked (unless MASK is None), whole or not.
pub fn frame(op: u8, fin: bool, data: &[u8], mask: Option<[u8; 4]>) -> Vec<u8> {
    let mut out = vec![(if fin { 0x80 } else { 0 }) | op];
    let m = if mask.is_some() { 0x80 } else { 0 };
    let n = data.len();
    if n < 126 {
        out.push(m | n as u8);
    } else if n < 65536 {
        out.push(m | 126);
        out.extend((n as u16).to_be_bytes());
    } else {
        out.push(m | 127);
        out.extend((n as u64).to_be_bytes());
    }
    match mask {
        Some(k) => {
            out.extend(k);
            out.extend(data.iter().enumerate().map(|(i, x)| x ^ k[i % 4]));
        }
        None => out.extend(data),
    }
    out
}

/// One frame as the page reads it: (opcode, data), a close too; None at the end of the connection (or after its
/// time limit).
pub fn read_frame<R: std::io::Read>(c: &mut R) -> Option<(u8, Vec<u8>)> {
    let mut h = [0u8; 2];
    c.read_exact(&mut h).ok()?;
    assert_eq!(h[0] & 0x80, 0x80); // (whole)
    assert_eq!(h[1] & 0x80, 0); // (unmasked)
    let mut n = (h[1] & 0x7f) as usize;
    if n == 126 {
        let mut b = [0u8; 2];
        c.read_exact(&mut b).ok()?;
        n = u16::from_be_bytes(b) as usize;
    } else if n == 127 {
        let mut b = [0u8; 8];
        c.read_exact(&mut b).ok()?;
        n = u64::from_be_bytes(b) as usize;
    }
    let mut d = vec![0u8; n];
    c.read_exact(&mut d).ok()?;
    Some((h[0] & 0x0f, d))
}
