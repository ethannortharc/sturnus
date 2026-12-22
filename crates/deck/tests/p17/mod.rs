//! What the tests of the summaries' part (brief 17) share: one test at a time where the environment is changed, a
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
    let dir = tempfile::Builder::new()
        .prefix(&format!("sturnus-{tag}-"))
        .tempdir_in(env!("CARGO_TARGET_TMPDIR"))
        .unwrap();
    let real = std::fs::canonicalize(dir.path()).unwrap();
    (dir, real)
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

/// Where a step meets a fault of the Python's put right in 0.45.1 (the Python is left as it was), its result on the
/// Python's side is levelled at exactly the places the step names, each with a comment `fixed in 0.45.1: …` beside
/// the step in its plan: `"drop"`, JSON pointers to items of a list the Python's side has and this side has not;
/// `"level"`, JSON pointers whose value is taken from this side's, which must differ there (else the level is not
/// needed). Every other place of the step is compared as ever.
pub fn level(step: &serde_json::Value, py: &mut serde_json::Value, rust: &serde_json::Value) {
    let pointers = |k: &str| -> Vec<String> {
        step.get(k)
            .and_then(serde_json::Value::as_array)
            .map(|a| a.iter().map(|p| p.as_str().unwrap().to_string()).collect())
            .unwrap_or_default()
    };
    for p in pointers("drop") {
        let (list, i) = p.rsplit_once('/').unwrap();
        let list = py
            .pointer_mut(list)
            .and_then(serde_json::Value::as_array_mut)
            .unwrap_or_else(|| panic!("no list at {list} on the Python's side"));
        let i: usize = i.parse().unwrap();
        assert!(i < list.len(), "no item {p} on the Python's side");
        list.remove(i);
    }
    for p in pointers("level") {
        let r = rust
            .pointer(&p)
            .unwrap_or_else(|| panic!("nothing at {p} on this side"));
        let slot = py
            .pointer_mut(&p)
            .unwrap_or_else(|| panic!("nothing at {p} on the Python's side"));
        assert_ne!(&*slot, r, "levelled at {p}, where the two agree");
        *slot = r.clone();
    }
}

/// Where a step shows something the Rust program has and the Python never had: `"new"`, JSON pointers to keys of an
/// object on this side, which the Python's side must not have. Each is left out here, with a comment beside the step.
fn without_new(step: &serde_json::Value, py: &serde_json::Value, rust: &mut serde_json::Value) {
    for p in step["new"].as_array().into_iter().flatten() {
        let p = p.as_str().unwrap();
        assert!(py.pointer(p).is_none(), "{p} is on the Python's side too");
        let (at, key) = p.rsplit_once('/').unwrap();
        let gone = rust
            .pointer_mut(at)
            .and_then(serde_json::Value::as_object_mut)
            .and_then(|o| o.shift_remove(key));
        assert!(gone.is_some(), "nothing at {p} on this side");
    }
}

/// Cursor, an agent this program knows no more after 0.54.0, taken out of what the Python says: its name in the words
/// two prompts begin and end with, and its start command among the settings.
fn without_cursor(v: &mut serde_json::Value) {
    use serde_json::Value;
    match v {
        Value::String(s) if s.contains("ursor") => {
            *s = s
                .replace("（Claude Code、Codex、Cursor）", "（Claude Code、Codex）")
                .replace("\"claude、codex 或 cursor\"", "\"claude 或 codex\"");
        }
        Value::Array(a) => a.iter_mut().for_each(without_cursor),
        Value::Object(o) => {
            if let Some(Value::Object(launch)) = o.get_mut("launch") {
                launch.shift_remove("cursor");
            }
            o.values_mut().for_each(without_cursor);
        }
        _ => {}
    }
}

/// What two sides gave, step by step: each step's result as the JSON the Python writes of it (`json.dumps`), levelled
/// where a step says so (`level`).
pub fn same(plan: &[serde_json::Value], py_side: &str, rust_side: &[serde_json::Value]) {
    // (P17_SHOW=<folder>: both sides written there, to be read by a person)
    if let Some(dir) = std::env::var_os("P17_SHOW") {
        let all = |v: &[serde_json::Value]| sturnus_base::py::dumps(&serde_json::json!(v), true);
        let _ = std::fs::write(Path::new(&dir).join("python.json"), py_side);
        let _ = std::fs::write(Path::new(&dir).join("rust.json"), all(rust_side));
        let _ = std::fs::write(Path::new(&dir).join("plan.json"), all(plan));
    }
    let mut py_side = sturnus_base::py::loads(py_side).unwrap();
    without_cursor(&mut py_side);
    let py_side = py_side.as_array_mut().unwrap();
    assert_eq!(
        py_side.len(),
        plan.len(),
        "the Python went through every step"
    );
    assert_eq!(rust_side.len(), plan.len());
    let mut differ = vec![];
    for (i, step) in plan.iter().enumerate() {
        let mut ours = rust_side[i].clone();
        without_new(step, &py_side[i], &mut ours);
        level(step, &mut py_side[i], &ours);
        let (a, b) = (
            sturnus_base::py::dumps(&py_side[i], false),
            sturnus_base::py::dumps(&ours, false),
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
