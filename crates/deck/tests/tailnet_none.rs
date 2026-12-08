//! With `STURNUS_TAILSCALE` set and empty there is no Tailscale at all: asked whose device a tailnet address is, the
//! tailnet runs nothing, though a program named `tailscale` stands first on the PATH.
//!
//! Its own test binary: the environment is set before anything reads it, and this binary has this one test.

use sturnus_deck::tailnet::{Tailnet, Tailscale};

/// Fixed in 0.45.1: the Python ran a bare `tailscale` along the PATH when it had none, and so did this.
#[test]
fn with_no_tailscale_a_device_is_looked_up_by_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = std::fs::canonicalize(tmp.path()).unwrap();
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    // (a stand-in that writes down that it was run, and says the device is the owner's)
    let asked = dir.join("tailscale-asked");
    let ts = dir.join("bin/tailscale");
    std::fs::write(
        &ts,
        format!(
            "#!/bin/sh\necho \"$*\" >> '{}'\necho '{}'\n",
            asked.display(),
            r#"{"UserProfile": {"LoginName": "someone@example.com"}, "Node": {"ComputedName": "their-phone"}}"#
        ),
    )
    .unwrap();
    std::fs::set_permissions(&ts, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    // SAFETY: set before any thread of this test binary reads the environment; this binary has this one test.
    unsafe {
        std::env::set_var("STURNUS_TAILSCALE", "");
        std::env::set_var("PATH", dir.join("bin"));
    }
    let net = Tailscale::default();
    assert_eq!(net.login("100.64.0.7"), Some((None, None)));
    // (asked again: what was answered is remembered, and still nothing is run)
    assert_eq!(net.login("100.64.0.7"), Some((None, None)));
    assert_eq!(net.this(), (None, None));
    assert!(
        !asked.exists(),
        "{}",
        std::fs::read_to_string(&asked).unwrap_or_default()
    );
}
