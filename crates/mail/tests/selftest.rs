//! `amail selftest`: the Python program's own asserts, ported one for one, run as the person runs them (in a process
//! of their own, which they need: they change its environment), in a home of the test's own.

mod common;

#[test]
fn amail_selftest_passes() {
    let s = common::Sealed::new();
    let out = s
        .command(env!("CARGO_BIN_EXE_amail"))
        .arg("selftest")
        .current_dir(s.path())
        .output()
        .unwrap();
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert!(
        out.status.success() && stdout == "selftest ok\n",
        "stdout: {stdout}\nstderr: {stderr}"
    );
    // (the one line it writes on stderr is the pre-push hook's refusal, as the Python's selftest writes it)
    assert!(stderr.contains("is locked by lead"), "{stderr}");
    // (it cleans up after itself: nothing is left in the mailbox it was given, as it keeps one of its own)
    assert!(!s.path().join("mail").exists());
}

#[test]
fn the_python_selftest_passes_where_the_rust_one_runs() {
    // (the same place, the same stand-ins: what the Rust's is measured against holds there too)
    if !common::has("python3") {
        return;
    }
    let s = common::Sealed::new();
    let out = s
        .command("python3")
        .arg(common::reference().join("amail"))
        .arg("selftest")
        .current_dir(s.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
