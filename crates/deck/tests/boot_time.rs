//! When this machine started, as the deck asks it of the system (`util::boot_time`). In a file of its own: what its one
//! test sees is the process's first ask.

#[test]
fn when_the_machine_started_is_asked_of_the_system_once() {
    // (`bind` asks it at every collect, and on macOS that ran `sysctl` every two seconds)
    let dir = tempfile::Builder::new()
        .prefix("sturnus-boot-")
        .tempdir()
        .unwrap();
    let bin = dir.path().join("bin");
    let asked = dir.path().join("sysctl.asked");
    std::fs::create_dir_all(&bin).unwrap();
    let standin = bin.join("sysctl");
    std::fs::write(
        &standin,
        format!(
            "#!/bin/sh\n# a stand-in\necho asked >> '{}'\necho '{{ sec = 1234567890, usec = 5 }} Fri Feb 13 23:31:30 2009'\n",
            asked.display()
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&standin, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut ours = std::ffi::OsString::from(bin.as_os_str());
    ours.push(":");
    ours.push(&path);
    // SAFETY: this file's one test: nothing else in this process reads or writes the environment meanwhile.
    unsafe { std::env::set_var("PATH", &ours) };
    let first = sturnus_deck::util::boot_time();
    let again: Vec<f64> = (0..3)
        .map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(25));
            sturnus_deck::util::boot_time()
        })
        .collect();
    // SAFETY: as above.
    unsafe { std::env::set_var("PATH", &path) };
    assert!(first > 0.0);
    assert_eq!(again, [first; 3]);
    if cfg!(target_os = "macos") {
        assert_eq!(first, 1_234_567_890.0);
        assert_eq!(std::fs::read_to_string(&asked).unwrap(), "asked\n");
    }
}
