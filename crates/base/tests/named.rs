//! What a process of an agent's is called, whatever file its installer put the program in: a program is really started
//! here, by the link a person starts it by, and the system asked for its name. The program is this test's own binary,
//! copied (a test binary of its own with one test, so that the copy has nothing else to run).

use std::io::Read;
use std::process::{Command, Stdio};

use sturnus_base::procs;

const STANDS_IN: &str = "A_TEST_S_AGENT";

#[test]
fn claude_code_is_known_by_its_name_whoever_installed_it() {
    if std::env::var_os(STANDS_IN).is_some() {
        // (the copy: until who started it ends)
        let _ = std::io::stdin().read_to_end(&mut Vec::new());
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    for (by, file, named) in [
        (
            "npm",
            "npm/lib/node_modules/@made-up/bin/claude.exe",
            "claude",
        ),
        (
            "its own installer",
            "own/share/claude/versions/9.9.99",
            "claude",
        ),
        ("a package", "package/9.9.99/claude", "claude"),
        (
            "nobody: another program",
            "other/lib/another.exe",
            "another",
        ),
    ] {
        let program = dir.path().join(file);
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
        let link = dir.path().join(file.split('/').next().unwrap()).join(named);
        std::os::unix::fs::symlink(&program, &link).unwrap();
        let mut runs = Command::new(&link)
            .env(STANDS_IN, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let called = procs::proc(i64::from(runs.id())).map(|p| p.0);
        drop(runs.stdin.take());
        runs.wait().unwrap();
        let called = called.unwrap_or_default();
        assert_eq!(
            procs::starts_things(&called),
            named == "claude",
            "installed by {by}: {called:?}"
        );
    }
}
