//! Where things are kept. Each place can be named by the environment, so that a second deck can run beside the
//! person's own (a trial, a test): the names are those the Python program reads.

use std::path::PathBuf;

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

pub fn home() -> PathBuf {
    PathBuf::from(env("HOME").unwrap_or_else(|| "/".into()))
}

/// `~/…` under the home folder.
pub fn user(rest: &str) -> PathBuf {
    home().join(rest)
}

/// The settings file (`STURNUS_CONF`).
pub fn conf() -> PathBuf {
    env("STURNUS_CONF")
        .map(PathBuf::from)
        .unwrap_or_else(|| user(".config/sturnus/config.json"))
}

/// What may be thrown away and made again (`STURNUS_CACHE`).
pub fn cache() -> PathBuf {
    env("STURNUS_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| user(".cache/sturnus"))
}

/// The tasks' database (`STURNUS_TASKS`); the sessions' record lies beside it unless `STURNUS_SESSIONS` names it.
pub fn tasks_db() -> PathBuf {
    env("STURNUS_TASKS")
        .map(PathBuf::from)
        .unwrap_or_else(|| user(".local/state/sturnus/tasks.db"))
}

pub fn sessions_db() -> PathBuf {
    env("STURNUS_SESSIONS")
        .map(PathBuf::from)
        .unwrap_or_else(|| tasks_db().with_file_name("sessions.db"))
}

/// The mailbox (`AMAIL_HOME`): `/tmp/amail-<uid>` when nothing names another.
pub fn mail_home() -> PathBuf {
    // SAFETY: getuid cannot fail.
    env("AMAIL_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(format!("/tmp/amail-{}", unsafe { libc::getuid() })))
}

/// Claude Code's own list of its sessions (`AMAIL_CLAUDE_SESSIONS`).
pub fn claude_sessions() -> PathBuf {
    env("AMAIL_CLAUDE_SESSIONS")
        .map(PathBuf::from)
        .unwrap_or_else(|| user(".claude/sessions"))
}

/// A deck to try things on (`STURNUS_DRY`): it types into no pane, queues into no Codex thread and ends no process.
pub fn dry() -> bool {
    env("STURNUS_DRY").is_some()
}
