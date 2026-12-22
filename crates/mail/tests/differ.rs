//! The Python `amail` and this one on the same steps: hooks of whole turns of Claude Code, Codex (with a sub-agent's
//! thread) and another Codex session; mail (send, inbox, wake, wait, ask); channels and a discussion; tasks; the push lock; a page
//! shown; sturnus's view; a rename; the status line. Each alone, and the two taking turns on one home: what they
//! print and what they leave must be the same (tests/contract/amail_differ.py says how it is compared).

mod common;

#[test]
fn python_and_rust_print_and_leave_the_same() {
    if !common::has("python3") || !common::has("git") {
        eprintln!("no python3 or git here: nothing to compare with");
        return;
    }
    let s = common::Sealed::new();
    let driver = common::top().join("tests/contract/amail_differ.py");
    let out = s
        .command("python3")
        .arg(&driver)
        .args(["--rust", env!("CARGO_BIN_EXE_amail")])
        .current_dir(common::top())
        .output()
        .unwrap();
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert!(
        out.status.success() && stdout.contains("amail differ: the same"),
        "stdout:\n{stdout}\nstderr:\n{stderr}"
    );
}
