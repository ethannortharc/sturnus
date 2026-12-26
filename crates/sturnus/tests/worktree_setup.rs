//! `sturnus worktree-setup`: what a new session's terminal runs before its agent when the person set a setup command
//! for the repository (`kept::setup`). Run as the program, in a folder of the test's own, with the shell as a stand-in
//! for the agent: nothing of the person's is read, no agent is started.

use std::process::{Command, Stdio};

/// The program started as the terminal starts it, in DIR: (its process's number, its code, what it printed, its errors).
fn setup(dir: &std::path::Path, args: &[&str]) -> (u32, i32, String, String) {
    let child = Command::new(env!("CARGO_BIN_EXE_sturnus"))
        .arg("worktree-setup")
        .args(args)
        .current_dir(dir)
        .env("HOME", dir)
        .env("SHELL", "/bin/sh")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    let out = child.wait_with_output().unwrap();
    (
        pid,
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// The stand-in agent: says its process's number, its argument and its folder.
const AGENT: [&str; 4] = ["/bin/sh", "-c", "echo agent $$ $1 in \"$(pwd -P)\"", "sh"];

#[test]
fn the_setup_runs_in_the_folder_its_end_is_written_and_the_same_process_becomes_the_agent() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().canonicalize().unwrap();
    // (the folder for the code is not there yet: it is made, only the person's)
    let file = dir.join("cache/setups/0a1b2c3d4e5f");
    let mut args = vec!["en", file.to_str().unwrap(), "echo made > made.txt"];
    args.extend(AGENT);
    args.push("first");
    let (pid, code, out, err) = setup(&dir, &args);
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        std::fs::read_to_string(dir.join("made.txt")).unwrap(),
        "made\n"
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "0\n");
    assert_eq!(
        out,
        format!(
            "Sturnus: before the agent starts, this repository's setup command: echo made > made.txt\nagent {pid} first in {}\n",
            dir.display()
        )
    );
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(dir.join("cache/setups"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o700);
}

#[test]
fn a_failed_setup_is_written_and_said_and_the_agent_starts_all_the_same() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().canonicalize().unwrap();
    let file = dir.join("abc123");
    let mut args = vec!["zh", file.to_str().unwrap(), "echo half; exit 3"];
    args.extend(AGENT);
    args.push("second");
    let (pid, code, out, _) = setup(&dir, &args);
    assert_eq!(code, 0);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "3\n");
    assert_eq!(
        out,
        format!(
            "Sturnus：agent 开始前，先跑这个仓库的准备命令：echo half; exit 3\nhalf\nSturnus：准备命令以 3 结束。agent 照样开始。\nagent {pid} second in {}\n",
            dir.display()
        )
    );
    // (one a signal ended: 128 and its number)
    let mut args = vec!["en", file.to_str().unwrap(), "kill -TERM $$"];
    args.extend(AGENT);
    let (_, _, out, _) = setup(&dir, &args);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "143\n");
    assert!(
        out.contains("the setup command ended with 143. The agent starts all the same."),
        "{out}"
    );
}

#[test]
fn an_agent_that_cannot_be_started_is_said_and_one_started_by_hand_is_told_what_this_is() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().canonicalize().unwrap();
    let file = dir.join("abc");
    let (_, code, _, err) = setup(
        &dir,
        &["en", file.to_str().unwrap(), "true", "/nowhere/agent"],
    );
    assert_eq!(
        (code, std::fs::read_to_string(&file).unwrap().as_str()),
        (127, "0\n")
    );
    assert!(err.starts_with("sturnus: /nowhere/agent: "), "{err}");
    let (_, code, _, err) = setup(&dir, &[]);
    assert_eq!(code, 2);
    assert!(err.contains("not by hand"), "{err}");
    let (_, code, _, err) = setup(&dir, &["en", file.to_str().unwrap(), "true"]);
    assert_eq!(code, 2);
    assert!(err.contains("no agent"), "{err}");
}

/// Processes of this test's own: the program and what its command started (by their numbers, as the command wrote
/// them), ended with the test whatever becomes of it.
struct Own {
    child: std::process::Child,
    dir: std::path::PathBuf,
}

impl Drop for Own {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        for f in ["shell.pid", "sleep.pid"] {
            if let Some(pid) = number_in(&self.dir.join(f)) {
                // SAFETY: kill sends a signal to one process of this test's own, by its number.
                unsafe { libc::kill(pid as libc::pid_t, libc::SIGKILL) };
            }
        }
    }
}

/// The number a file holds, once it holds one.
fn number_in(f: &std::path::Path) -> Option<i64> {
    std::fs::read_to_string(f).ok()?.trim().parse().ok()
}

/// Whether the process PID is there (`kill(pid, 0)`).
fn alive(pid: i64) -> bool {
    // SAFETY: signal 0 only asks whether the process is there.
    unsafe { libc::kill(pid as libc::pid_t, 0) == 0 }
}

/// Until F holds, for ten seconds at most.
fn until(f: impl Fn() -> bool) -> bool {
    for _ in 0..1000 {
        if f() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    false
}

/// A mark as the deck makes them: hex, this test's own.
fn mark() -> String {
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .subsec_nanos();
    format!("{:08x}{at:08x}", std::process::id())
}

/// The deck finds the program while its setup command runs (by its word and the terminal's mark), and stopping it ends
/// the program first and then what its command started: none of them is left, and no agent starts after it.
#[test]
fn a_setup_ended_while_it_runs_is_ended_with_what_it_started_and_no_agent_starts() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().canonicalize().unwrap();
    let mark = mark();
    let file = dir.join("cache/setups").join(&mark);
    let child = Command::new(env!("CARGO_BIN_EXE_sturnus"))
        .arg("worktree-setup")
        .args([
            "en",
            file.to_str().unwrap(),
            "echo $$ > shell.pid; sleep 60 & echo $! > sleep.pid; wait",
            "/bin/sh",
            "-c",
            "echo started > agent.txt",
        ])
        .current_dir(&dir)
        .env("HOME", &dir)
        .env("SHELL", "/bin/sh")
        .env("STURNUS_NEW", &mark)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut own = Own {
        child,
        dir: dir.clone(),
    };
    assert!(until(|| number_in(&dir.join("sleep.pid")).is_some()));
    let (shell, sleep) = (
        number_in(&dir.join("shell.pid")).unwrap(),
        number_in(&dir.join("sleep.pid")).unwrap(),
    );
    let a = sturnus_terms::RealProcs;
    let tops = sturnus_deck::kept::setup::wrappers(&a, &[&mark])
        .remove(&mark)
        .unwrap_or_default();
    assert_eq!(tops, [i64::from(own.child.id())]);
    let tops = [(tops[0], sturnus_terms::Procs::proc(&a, tops[0]).unwrap().2)];
    let end = sturnus_deck::sessions::world::end_all;
    let told = end(&a, &sturnus_deck::kept::sigterm, &tops, &|_| true);
    assert_eq!(told, tops);
    use std::os::unix::process::ExitStatusExt;
    let ended = own.child.wait().unwrap();
    assert_eq!(ended.signal(), Some(libc::SIGTERM));
    assert!(
        until(|| !alive(shell) && !alive(sleep)),
        "what it started is left"
    );
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!dir.join("agent.txt").exists(), "an agent started");
    assert!(!file.exists());
    assert!(sturnus_deck::kept::setup::wrappers(&a, &[&mark]).is_empty());
}

/// Ctrl-C from the program's very first moment does not end it: here it comes while the program is held at its first
/// line (longer than the pipe it writes to holds, read only afterwards), before it has started the command. The
/// command runs, and the agent starts.
#[test]
fn ctrl_c_at_the_very_start_does_not_end_it_and_the_agent_starts() {
    use std::os::fd::AsRawFd;
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().canonicalize().unwrap();
    let file = dir.join("abc");
    let cmd = format!("true {}", "x".repeat(256 * 1024));
    let mut args = vec!["en", file.to_str().unwrap(), cmd.as_str()];
    args.extend(AGENT);
    args.push("first");
    let child = Command::new(env!("CARGO_BIN_EXE_sturnus"))
        .arg("worktree-setup")
        .args(&args)
        .current_dir(&dir)
        .env("HOME", &dir)
        .env("SHELL", "/bin/sh")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    // (it has begun to write its first line: it is past its start, and waits for the pipe to be read)
    let out = child.stdout.as_ref().unwrap().as_raw_fd();
    let mut fds = [libc::pollfd {
        fd: out,
        events: libc::POLLIN,
        revents: 0,
    }];
    // SAFETY: poll on a descriptor this test holds open, with a time limit.
    assert_eq!(unsafe { libc::poll(fds.as_mut_ptr(), 1, 10_000) }, 1);
    std::thread::sleep(std::time::Duration::from_millis(100));
    for _ in 0..3 {
        // SAFETY: kill sends SIGINT to the test's own child, by its number.
        unsafe { libc::kill(pid as libc::pid_t, libc::SIGINT) };
    }
    let got = child.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&got.stdout);
    assert_eq!(got.status.code(), Some(0), "{:?}", got.status);
    assert!(
        said.ends_with(&format!("agent {pid} first in {}\n", dir.display())),
        "{}",
        &said[said.len().saturating_sub(200)..]
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "0\n");
}

/// The command takes Ctrl-C as the terminal gave it (this program does not, from its start): one that sends itself an
/// interrupt is ended by it, and the agent starts all the same.
#[test]
fn the_command_is_ended_by_ctrl_c_as_the_terminal_gave_it() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().canonicalize().unwrap();
    let file = dir.join("abc");
    let mut args = vec!["en", file.to_str().unwrap(), "kill -INT $$; echo not ended"];
    args.extend(AGENT);
    let (_, code, out, _) = setup(&dir, &args);
    assert_eq!(
        (code, std::fs::read_to_string(&file).unwrap().as_str()),
        (0, "130\n")
    );
    assert!(!out.lines().any(|l| l == "not ended"), "{out}");
}
