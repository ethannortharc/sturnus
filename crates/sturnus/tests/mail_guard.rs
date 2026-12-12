//! The guards against mail that runs on between sessions take their numbers from the deck's settings (`mail_guard`),
//! which the program reads and hands to amail (`sturnus_mail::guard::set_limits`). Run as the program under the name
//! `amail`, in a home of the test's own; nothing else is reached.

use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};

/// A home of the test's own, its settings CFG.
fn home(cfg: Value) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    for x in ["home", "conf", "mail", "reg", "links", "tmp"] {
        std::fs::create_dir_all(d.path().join(x)).unwrap();
    }
    std::fs::write(d.path().join("conf/config.json"), cfg.to_string()).unwrap();
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_sturnus"), d.path().join("links/amail"))
        .unwrap();
    d
}

/// `amail ARGS` in ROOT's home: (exit code, stdout, stderr).
fn amail(root: &Path, args: &[&str]) -> (i32, String, String) {
    let got = Command::new(root.join("links/amail"))
        .args(args)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", root.join("home"))
        .env("TMPDIR", root.join("tmp"))
        .env("STURNUS_CONF", root.join("conf/config.json"))
        .env("STURNUS_CACHE", root.join("cache"))
        .env("STURNUS_TASKS", root.join("state/tasks.db"))
        .env("AMAIL_HOME", root.join("mail"))
        .env("AMAIL_CLAUDE_SESSIONS", root.join("reg"))
        .env("ZELLIJ_SOCKET_DIR", root.join("zj"))
        .env("TMUX_TMPDIR", root.join("tm"))
        .env("STURNUS_DRY", "1")
        .current_dir(root)
        .output()
        .unwrap();
    (
        got.status.code().unwrap_or(-1),
        String::from_utf8(got.stdout).unwrap(),
        String::from_utf8(got.stderr).unwrap(),
    )
}

#[test]
fn the_guards_take_their_numbers_from_the_settings() {
    // (the usual numbers: the same text again is not sent)
    let d = home(json!({}));
    let r = d.path();
    assert_eq!(amail(r, &["--as", "ga", "send", "gb", "the same"]).0, 0);
    let (code, out, err) = amail(r, &["--as", "ga", "send", "gb", "the same"]);
    assert!(
        code == 1
            && out.is_empty()
            && err.starts_with("amail: not sent: the same text went to gb at "),
        "{code} {out} {err}"
    );
    // (0 switches that guard off; another's number is taken: one between them holds the next)
    let d = home(json!({"mail_guard": {"same": 0, "long": 1}}));
    let r = d.path();
    assert_eq!(amail(r, &["--as", "ga", "send", "gb", "the same"]).0, 0);
    let (code, out, err) = amail(r, &["--as", "ga", "send", "gb", "the same"]);
    assert!(
        code == 0
            && out.starts_with("held: 1 message went between you and gb since the person last spoke to either of you (1 in all)."),
        "{code} {out} {err}"
    );
    // (settings that are not as they should be: the usual numbers)
    let d = home(json!({"mail_guard": {"same": "never", "long": -3}}));
    let r = d.path();
    assert_eq!(amail(r, &["--as", "ga", "send", "gb", "the same"]).0, 0);
    assert_eq!(amail(r, &["--as", "ga", "send", "gb", "the same"]).0, 1);
}

/// `amail selftest` runs with the guards' usual numbers whatever the settings say: it sends a great deal, and tests
/// the guards by those numbers. Settings that tighten every guard hold for a session's mail, and the self-test passes.
#[test]
fn the_self_test_runs_with_the_usual_numbers_whatever_the_settings_say() {
    let d = home(
        json!({"mail_guard": {"same": 86400, "burst": [1, 86400], "fast": [1, 86400], "long": 1}}),
    );
    let r = d.path();
    assert_eq!(amail(r, &["--as", "ga", "send", "gb", "one"]).0, 0);
    let (code, out, err) = amail(r, &["--as", "ga", "send", "gb", "two"]);
    assert!(
        code == 1 && err.starts_with("amail: not sent: 1 mails and posts went out from you"),
        "{code} {out} {err}"
    );
    let (code, out, err) = amail(r, &["selftest"]);
    assert!(code == 0 && out == "selftest ok\n", "{code} {out} {err}");
}
