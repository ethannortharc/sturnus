//! What the tests that start amail share: a home of their own, and stand-ins for the agents, Zellij and tmux first on
//! PATH, so that nothing real is reached (Cursor's too, which the Python of the cross tests can start).

use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Sealed {
    pub dir: tempfile::TempDir,
}

impl Sealed {
    pub fn new() -> Sealed {
        let dir = tempfile::tempdir().unwrap();
        let standin = dir.path().join("standin");
        for d in ["home", "sessions", "standin", "tmp"] {
            std::fs::create_dir_all(dir.path().join(d)).unwrap();
        }
        for n in ["claude", "codex", "pi", "cursor-agent", "zellij", "tmux"] {
            let f = standin.join(n);
            std::fs::write(
                &f,
                format!(
                    "#!/bin/sh\necho \"a stand-in {n}: no real agent is started\" >&2\nexit 1\n"
                ),
            )
            .unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        Sealed { dir }
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    /// PROGRAM with the environment pointed into this home.
    pub fn command(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let d = self.path();
        let mut c = Command::new(program);
        for (k, _) in std::env::vars_os() {
            let k = k.to_string_lossy().into_owned();
            if [
                "ZELLIJ", "TMUX", "AMAIL_", "CODEX_", "CURSOR_", "CLAUDE_", "STURNUS_",
            ]
            .iter()
            .any(|p| k.starts_with(p))
            {
                c.env_remove(&k);
            }
        }
        let path = std::env::var("PATH").unwrap_or_default();
        c.env("HOME", d.join("home"))
            .env("AMAIL_HOME", d.join("mail"))
            .env("STURNUS_CONF", d.join("conf.json"))
            .env("STURNUS_CACHE", d.join("cache"))
            .env("STURNUS_TASKS", d.join("state").join("tasks.db"))
            .env("AMAIL_CLAUDE_SESSIONS", d.join("sessions"))
            .env("ZELLIJ_SOCKET_DIR", d.join("zj"))
            .env("TMUX_TMPDIR", d.join("tmux"))
            .env("TMPDIR", d.join("tmp"))
            .env("PATH", format!("{}:{path}", d.join("standin").display()));
        c
    }
}

/// The top of the repository (where `tests/contract` is).
#[allow(dead_code)]
pub fn top() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

/// The folder of the Python program (where the Python `amail` is): `reference/`.
#[allow(dead_code)]
pub fn reference() -> PathBuf {
    top().join("reference")
}

#[allow(dead_code)]
pub fn has(program: &str) -> bool {
    Command::new(program)
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}
