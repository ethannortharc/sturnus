//! What the tests of the projects and the accounts (brief 13) share: one test at a time where the environment is
//! changed, a folder of the test's own outside every temporary folder, stand-in programs for the agents, and the Python
//! program run on the same made-up input.

#![allow(dead_code)] // (each test binary uses its part)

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
    let dir = tempfile::Builder::new()
        .prefix(&format!("sturnus-{tag}-"))
        .tempdir_in(env!("CARGO_TARGET_TMPDIR"))
        .unwrap();
    let real = std::fs::canonicalize(dir.path()).unwrap();
    (dir, real)
}

/// Stand-ins for the agents' programs (and Zellij's, Tailscale's) in DIR: each says a version, or nothing of one, and
/// does nothing else. No test reaches a real one.
pub fn standins(dir: &Path) -> PathBuf {
    let bin = dir.join("standin-bin");
    std::fs::create_dir_all(&bin).unwrap();
    for (name, said) in [
        ("claude", "echo '2.1.330 (Claude Code)'"),
        ("codex", "echo 'codex-cli 0.169.1'"),
        ("pi", "printf 'pi version\\n0.9.2\\n'"),
        ("cursor-agent", "echo 'a stand-in: no version' >&2; exit 3"),
        ("zellij", "exit 1"),
        ("tailscale", "exit 1"),
    ] {
        let f = bin.join(name);
        std::fs::write(
            &f,
            format!("#!/bin/sh\n# a stand-in: the tests reach no real program\n{said}\n"),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    bin
}

/// The PATH of a test: the stand-ins first, then the system's own folders (where git and python3 are), and no other.
pub fn test_path(bin: &Path) -> String {
    format!("{}:/usr/bin:/bin", bin.display())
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
    // (P13_SHOW=<folder>: both sides written there, to be read by a person)
    if let Some(dir) = std::env::var_os("P13_SHOW") {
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
            sturnus_base::py::dumps(&py_side[i], true),
            sturnus_base::py::dumps(&rust_side[i], true),
        );
        if a != b {
            differ.push(format!(
                "step {i} {}:\n  python: {a}\n  rust:   {b}",
                sturnus_base::py::dumps(step, true)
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

/// A command run to its end in DIR, with ENV laid over the process's own; it must succeed.
pub fn sh(dir: &Path, argv: &[&str], env: &[(&str, &str)]) -> String {
    let out = Command::new(argv[0])
        .args(&argv[1..])
        .current_dir(dir)
        .envs(env.iter().copied())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{argv:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}
