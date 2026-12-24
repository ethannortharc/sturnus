//! What the tests of the matters' part (brief 21) share: one test at a time where the environment is changed, a
//! folder of the test's own, and the Python program run on the same made-up input. (A copy of `p13`'s, so that the
//! two briefs share no file.)

#![allow(dead_code)] // (each test binary uses its part)

pub mod side;
pub mod stand;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, MutexGuard};

static SERIAL: Mutex<()> = Mutex::new(());

/// Held by every test of the binary while it runs: they change the process's environment.
pub fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

/// Environment variables set for a test and put back as they were when it ends.
pub struct EnvGuard(Vec<(String, Option<std::ffi::OsString>)>);

impl EnvGuard {
    pub fn new() -> EnvGuard {
        EnvGuard(vec![])
    }

    pub fn set(&mut self, k: &str, v: impl AsRef<std::ffi::OsStr>) -> &mut EnvGuard {
        if !self.0.iter().any(|(x, _)| x == k) {
            self.0.push((k.to_string(), std::env::var_os(k)));
        }
        // SAFETY: every test of the binary holds `serial()` while it runs, and none leaves a thread behind that reads
        // the environment.
        unsafe { std::env::set_var(k, v) };
        self
    }

    pub fn unset(&mut self, k: &str) -> &mut EnvGuard {
        if !self.0.iter().any(|(x, _)| x == k) {
            self.0.push((k.to_string(), std::env::var_os(k)));
        }
        // SAFETY: as in `set`.
        unsafe { std::env::remove_var(k) };
        self
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        for (k, v) in self.0.drain(..).rev() {
            // SAFETY: as in `set`.
            unsafe {
                match v {
                    Some(v) => std::env::set_var(&k, v),
                    None => std::env::remove_var(&k),
                }
            }
        }
    }
}

/// A file of this tree (its top: where the page and the teams' files are).
pub fn here(name: &str) -> PathBuf {
    std::fs::canonicalize(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(name),
    )
    .unwrap()
}

/// A file of the Python program (its `sturnus`, its modules, its tests): under `reference/`.
pub fn reference(name: &str) -> PathBuf {
    here("reference").join(name)
}

/// A folder of the test's own under the build's (no temporary folder of the system: a workspace under one is not
/// lasting), as the system names it. Taken away when the guard goes.
pub fn root(tag: &str) -> (tempfile::TempDir, PathBuf) {
    root_in(Path::new(env!("CARGO_TARGET_TMPDIR")), tag)
}

/// One in the folder PARENT: for what must not lie in this repository, as the build's folder does.
pub fn root_in(parent: &Path, tag: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix(&format!("sturnus-{tag}-"))
        .tempdir_in(parent)
        .unwrap();
    let real = std::fs::canonicalize(dir.path()).unwrap();
    (dir, real)
}

/// The test a stand-in amail runs in its copy of the test binary (`amail_at`): every test binary that uses `Agent` or
/// `amail_runs` has one by this name, which calls `as_amail`.
pub const AS_AMAIL: &str = "p21_as_amail";

/// A stand-in for amail: this test binary, copied into DIR as `amail`. The deck takes a question only from a process
/// whose program is amail's, by the name of the file it runs as the system gives it; a link would not do (on macOS a
/// process started through a link, or a hard link, is known by the file it leads to), so it is a copy (on APFS one
/// that shares the file's blocks). Run, it runs only its test `AS_AMAIL`, which does what `as_amail` is told.
pub fn amail_at(dir: &Path) -> PathBuf {
    let to = dir.join("amail");
    if !to.exists() {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::copy(std::env::current_exe().unwrap(), &to).unwrap();
    }
    to
}

/// What a stand-in amail does, in its test `AS_AMAIL`, as `P21_AMAIL` tells it; in a test run (no `P21_AMAIL`),
/// nothing. `wait`: it waits until it is ended, as a session's amail waits for its answer. `run`: RUN is given the
/// folder it runs in and the words of `P21_AMAIL_ARGS` (JSON), and what it said and its code go to the file
/// `P21_AMAIL_OUT`.
pub fn as_amail(run: impl Fn(&str, &[String]) -> (String, i32)) {
    match std::env::var("P21_AMAIL").as_deref() {
        Ok("wait") => std::thread::sleep(std::time::Duration::from_secs(600)),
        Ok("run") => {
            let args: Vec<String> =
                serde_json::from_str(&std::env::var("P21_AMAIL_ARGS").unwrap()).unwrap();
            let cwd = std::env::current_dir()
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let (said, code) = run(&cwd, &args);
            std::fs::write(
                std::env::var("P21_AMAIL_OUT").unwrap(),
                serde_json::json!({"said": said, "code": code}).to_string(),
            )
            .unwrap();
        }
        _ => {}
    }
}

/// The stand-in AMAIL (`amail_at`) run as a child of this process in the folder CWD with ARGS (`as_amail`'s `run`):
/// what it said, and its code. This process is the agent it runs under.
pub fn amail_runs(amail: &Path, cwd: &str, args: &[&str]) -> (String, i32) {
    let out = amail.with_file_name("said.json");
    let _ = std::fs::remove_file(&out);
    let done = Command::new(amail)
        .args([AS_AMAIL, "--exact", "--test-threads=1", "-q"])
        .current_dir(cwd)
        .env("P21_AMAIL", "run")
        .env("P21_AMAIL_ARGS", serde_json::json!(args).to_string())
        .env("P21_AMAIL_OUT", &out)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(done.success(), "the stand-in amail failed: {done}");
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    (
        v["said"].as_str().unwrap().to_string(),
        v["code"].as_i64().unwrap() as i32,
    )
}

/// A stand-in for an agent's process, with processes under it as a session's run under its agent: `/bin/sh` with a
/// stand-in amail (`amail_at`) waiting under it, which asks, and a `sleep`, another program of the session's (nothing
/// else is run). All are ended by their numbers when it goes.
pub struct Agent {
    sh: std::process::Child,
    /// The stand-in amail under it, which asks.
    pub asker: i64,
    /// A process under it that is not amail (`sleep`): a long-lived child of the session, as its MCP server is.
    pub other: i64,
}

impl Agent {
    /// One whose amail is the stand-in AMAIL (`amail_at`).
    pub fn new(amail: &Path) -> Agent {
        use std::io::BufRead;
        let mut sh = Command::new("/bin/sh")
            .args([
                "-c",
                "\"$0\" p21_as_amail --exact --test-threads=1 -q >/dev/null 2>&1 & echo $!; sleep 600 & echo $!; wait",
            ])
            .arg(amail)
            .env("P21_AMAIL", "wait")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let mut out = std::io::BufReader::new(sh.stdout.take().unwrap());
        let mut pid = || {
            let mut line = String::new();
            out.read_line(&mut line).unwrap();
            line.trim().parse::<i64>().unwrap()
        };
        let (asker, other) = (pid(), pid());
        amail_up(asker);
        Agent { sh, asker, other }
    }

    /// The agent's process.
    pub fn pid(&self) -> i64 {
        self.sh.id() as i64
    }

    /// When it started, as the deck reads it.
    pub fn started(&self) -> f64 {
        sturnus_base::procs::proc(self.pid()).map_or(0.0, |p| p.2)
    }
}

impl Drop for Agent {
    fn drop(&mut self) {
        for p in [self.asker, self.other] {
            // SAFETY: a signal to a process of the test's own, by its number.
            unsafe { libc::kill(p as libc::pid_t, libc::SIGKILL) };
        }
        let _ = self.sh.kill();
        let _ = self.sh.wait();
    }
}

/// Waits until the stand-in amail PID is known as amail: once it runs its program, not while it is still the shell that
/// started it.
fn amail_up(pid: i64) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while sturnus_deck::matters::asker::program_name(pid) != "amail" {
        assert!(
            std::time::Instant::now() < end,
            "the stand-in amail did not start"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// A stand-in for Codex's shared service, which runs the threads of every window and the commands of each: a `/bin/sh`
/// with the word `app-server` on its command line and, for each of THREADS, a stand-in amail (`amail_at`) under it that
/// has the thread in its environment, as the service gives it to each command it runs (`CODEX_THREAD_ID`; '': one that
/// has none). All are ended by their numbers when it goes.
pub struct Service {
    sh: std::process::Child,
    /// The stand-in amails under it, in the order of the threads.
    pub askers: Vec<i64>,
}

impl Service {
    pub fn new(amail: &Path, threads: &[&str]) -> Service {
        use std::io::BufRead;
        let mut sh = Command::new("/bin/sh")
            .args([
                "-c",
                "shift; for t in \"$@\"; do if [ -n \"$t\" ]; then export CODEX_THREAD_ID=\"$t\"; \
                 else unset CODEX_THREAD_ID; fi; \
                 \"$0\" p21_as_amail --exact --test-threads=1 -q >/dev/null 2>&1 & echo $!; done; wait",
            ])
            .arg(amail)
            .arg("app-server")
            .args(threads)
            .env("P21_AMAIL", "wait")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let mut out = std::io::BufReader::new(sh.stdout.take().unwrap());
        let askers: Vec<i64> = threads
            .iter()
            .map(|_| {
                let mut line = String::new();
                out.read_line(&mut line).unwrap();
                line.trim().parse().unwrap()
            })
            .collect();
        for p in &askers {
            amail_up(*p);
        }
        Service { sh, askers }
    }

    /// The service's process.
    pub fn pid(&self) -> i64 {
        self.sh.id() as i64
    }

    /// When it started, as the deck reads it.
    pub fn started(&self) -> f64 {
        sturnus_base::procs::proc(self.pid()).map_or(0.0, |p| p.2)
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        for p in &self.askers {
            // SAFETY: a signal to a process of the test's own, by its number.
            unsafe { libc::kill(*p as libc::pid_t, libc::SIGKILL) };
        }
        let _ = self.sh.kill();
        let _ = self.sh.wait();
    }
}

/// The Python's SCRIPT run in DIR with ARGS, by python3 (3.9, as the person's machine has it) with only ENV for its
/// environment; what it printed. It loads `reference/sturnus` (its path is in `STURNUS_PY`).
pub fn python(dir: &Path, script: &str, args: &[&str], env: &[(&str, String)]) -> String {
    let file = dir.join("side.py");
    std::fs::write(&file, script).unwrap();
    let exe = if Path::new("/usr/bin/python3").exists() {
        "/usr/bin/python3"
    } else {
        "python3"
    };
    let mut cmd = Command::new(exe);
    cmd.args([
        "-I",
        "-c",
        "import sys; p = sys.argv[1]; exec(compile(open(p, encoding='utf-8').read(), p, 'exec'))",
    ])
    .arg(&file)
    .args(args)
    .env_clear()
    .env("STURNUS_PY", reference("sturnus"))
    .env("LANG", "en_US.UTF-8");
    for (k, v) in env {
        cmd.env(k, v);
    }
    if let Some(tz) = std::env::var_os("TZ") {
        cmd.env("TZ", tz);
    }
    // (under a heavy load macOS now and then ends a program as it is started: the kernel's log says "killed, exiting
    // with signal 9" of it, and it has written nothing. That is the machine, not the measure: it is started again)
    let mut tries = 0;
    let got = loop {
        let got = cmd
            .output()
            .expect("python3 is needed: the Python program is the measure");
        use std::os::unix::process::ExitStatusExt;
        let ended_at_start =
            got.status.signal() == Some(9) && got.stdout.is_empty() && got.stderr.is_empty();
        if !ended_at_start || tries == 2 {
            break got;
        }
        tries += 1;
        eprintln!("python3 was ended by the system as it started (signal 9): started again");
    };
    assert!(
        got.status.success(),
        "python3 failed ({:?}):\n{}\n{}",
        got.status,
        String::from_utf8_lossy(&got.stderr),
        String::from_utf8_lossy(&got.stdout)
    );
    String::from_utf8(got.stdout).unwrap()
}

/// What two sides gave, step by step: each step's result as the JSON the Python writes of it (`json.dumps`).
pub fn same(plan: &[serde_json::Value], py_side: &str, rust_side: &[serde_json::Value]) {
    // (P21_SHOW=<folder>: both sides written there, to be read by a person)
    if let Some(dir) = std::env::var_os("P21_SHOW") {
        let all = |v: &[serde_json::Value]| sturnus_base::py::dumps(&serde_json::json!(v), true);
        let _ = std::fs::write(Path::new(&dir).join("python.json"), py_side);
        let _ = std::fs::write(Path::new(&dir).join("rust.json"), all(rust_side));
        let _ = std::fs::write(Path::new(&dir).join("plan.json"), all(plan));
    }
    let py_side = sturnus_base::py::loads(py_side).unwrap();
    let py_side = py_side.as_array().unwrap();
    assert_eq!(
        py_side.len(),
        plan.len(),
        "the Python went through every step"
    );
    assert_eq!(rust_side.len(), plan.len());
    let mut differ = vec![];
    for (i, step) in plan.iter().enumerate() {
        let (a, b) = (
            sturnus_base::py::dumps(&py_side[i], false),
            sturnus_base::py::dumps(&rust_side[i], false),
        );
        if a != b {
            // (where they part, with a little on either side: a whole step can be long)
            let at = a
                .char_indices()
                .zip(b.chars())
                .find(|((_, x), y)| x != y)
                .map_or(a.len().min(b.len()), |((i, _), _)| i);
            let from = a[..at].char_indices().rev().nth(150).map_or(0, |(i, _)| i);
            let cut = |s: &str| {
                s.get(from..)
                    .unwrap_or("")
                    .chars()
                    .take(500)
                    .collect::<String>()
            };
            let step = sturnus_base::py::dumps(step, true);
            differ.push(format!(
                "step {i} {}:\n  python: …{}\n  rust:   …{}",
                step.chars().take(300).collect::<String>(),
                cut(&a),
                cut(&b)
            ));
        }
    }
    assert!(
        differ.is_empty(),
        "{} steps differ:\n{}",
        differ.len(),
        differ.join("\n")
    );
}
