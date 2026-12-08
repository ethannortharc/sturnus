//! `amail rename`, run as the person's sessions run it: a program in a home of the test's own.

mod common;

use serde_json::json;

#[test]
fn a_session_renamed_to_the_name_it_has_keeps_its_entry_and_its_mail() {
    // (the Python wrote board/X.json and then removed the same file: the session's entry on the board was gone)
    let s = common::Sealed::new();
    let mail = s.path().join("mail");
    let entry = mail.join("board/wk-one.json");
    let letter = mail.join("mail/wk-one/new/1796400000.000000-aaaaaaaaaaaa.json");
    for (f, v) in [
        (
            &entry,
            json!({"name": "wk-one", "kind": "claude", "state": "idle", "at": 1796400000.0, "cwd": "/r/demo"}),
        ),
        (
            &letter,
            json!({"id": "aaaaaaaaaaaa", "from": "lead", "to": "wk-one", "text": "hi", "at": 1796400000.0, "all": false, "kind": "fyi"}),
        ),
    ] {
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, v.to_string()).unwrap();
    }
    let before = std::fs::read_to_string(&entry).unwrap();
    let out = s
        .command(env!("CARGO_BIN_EXE_amail"))
        .args(["--as", "wk-one", "rename", "wk-one"])
        .current_dir(s.path())
        .output()
        .unwrap();
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert!(
        out.status.success() && stdout == "wk-one is already called wk-one\n",
        "stdout: {stdout}\nstderr: {stderr}"
    );
    assert_eq!(
        std::fs::read_to_string(&entry).ok().as_deref(),
        Some(before.as_str()),
        "its entry as it was"
    );
    assert!(letter.exists(), "its mail where it was");
}
