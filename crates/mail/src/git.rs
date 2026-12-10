//! The git repository a folder is in, by its common dir (the same for all its worktrees): what
//! `git -C P rev-parse --path-format=absolute --git-common-dir` says.
//!
//! The Python asks git. The hooks ask at every session's start and every prompt, and a hook should start no process,
//! so here the plain case is read from the files as git reads them: from the folder (as the system names it) upwards
//! to the first `.git` that is a repository (a folder) or names one (a file, as a worktree's or a submodule's does),
//! on one file system, owned by this user; its `commondir` file, if it has one, says where the common dir is. Anything
//! else (git's variables set, a bare repository, a `.git` file git would refuse, a folder another user owns: what
//! git's settings decide) is asked of git itself, as the Python did.

use crate::py;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

enum Found {
    Common(PathBuf),
    Nothing,
    AskGit,
}

/// The git common dir of the repository P is in (the same for all its worktrees), or None.
pub fn git_common(p: &str) -> Option<String> {
    match discover(Path::new(p)) {
        Found::Common(c) => Some(py::realpath(&c.to_string_lossy())),
        Found::Nothing => None,
        Found::AskGit => git_common_by_git(p),
    }
}

/// The git common dir of the repository P is in, as the files say it, and None wherever git itself would be asked
/// (`git_common` asks it): for a caller that must start no process.
pub fn git_common_read(p: &str) -> Option<String> {
    match discover(Path::new(p)) {
        Found::Common(c) => Some(py::realpath(&c.to_string_lossy())),
        Found::Nothing | Found::AskGit => None,
    }
}

/// What git itself says (the Python's way).
pub fn git_common_by_git(p: &str) -> Option<String> {
    let mut cmd = std::process::Command::new("git");
    cmd.args([
        "-C",
        p,
        "rev-parse",
        "--path-format=absolute",
        "--git-common-dir",
    ]);
    let out = run(cmd, None, Duration::from_secs(5)).ok()?;
    let c = py::strip(&String::from_utf8_lossy(&out.stdout)).to_string();
    (out.status.success() && !c.is_empty()).then(|| py::realpath(&c))
}

fn discover(p: &Path) -> Found {
    for v in [
        "GIT_DIR",
        "GIT_COMMON_DIR",
        "GIT_CEILING_DIRECTORIES",
        "GIT_DISCOVERY_ACROSS_FILESYSTEM",
        "GIT_OBJECT_DIRECTORY",
        "GIT_TEST_ASSUME_DIFFERENT_OWNER",
    ] {
        if std::env::var_os(v).is_some() {
            return Found::AskGit;
        }
    }
    // (git works from the folder as the system names it, after changing into it)
    let Ok(start) = std::fs::canonicalize(p) else {
        return Found::AskGit;
    };
    let Ok(m) = std::fs::metadata(&start) else {
        return Found::AskGit;
    };
    if !m.is_dir() {
        return Found::Nothing; // (git cannot change into it)
    }
    let dev = m.dev();
    // SAFETY: geteuid cannot fail.
    let euid = unsafe { libc::geteuid() };
    if euid == 0 {
        return Found::AskGit; // (root: git looks at SUDO_UID)
    }
    let mine = |q: &Path| std::fs::symlink_metadata(q).is_ok_and(|m| m.uid() == euid);
    let mut dir = start;
    loop {
        let dotgit = dir.join(".git");
        match std::fs::metadata(&dotgit) {
            Ok(m) if m.is_file() => {
                let Some(gitdir) = gitfile(&dotgit) else {
                    return Found::AskGit;
                };
                if !(mine(&dotgit) && mine(&dir) && mine(&gitdir)) {
                    return Found::AskGit;
                }
                return common_dir(&gitdir)
                    .map(Found::Common)
                    .unwrap_or(Found::AskGit);
            }
            Ok(_) if is_git_directory(&dotgit) => {
                if !(mine(&dir) && mine(&dotgit)) {
                    return Found::AskGit;
                }
                return common_dir(&dotgit)
                    .map(Found::Common)
                    .unwrap_or(Found::AskGit);
            }
            _ => {}
        }
        if is_git_directory(&dir) {
            return Found::AskGit; // (a bare repository, or inside a .git folder: git's settings may forbid it)
        }
        let Some(parent) = dir.parent().map(Path::to_path_buf) else {
            return Found::Nothing;
        };
        match std::fs::metadata(&parent) {
            Ok(m) if m.dev() == dev => dir = parent,
            Ok(_) => return Found::Nothing, // (git stops at the file system's edge)
            Err(_) => return Found::AskGit,
        }
    }
}

/// The repository a `.git` file names ("gitdir: PATH", relative to the file's folder), when it is one.
fn gitfile(f: &Path) -> Option<PathBuf> {
    let buf = std::fs::read(f).ok()?;
    let rest = buf.strip_prefix(b"gitdir: ")?;
    let mut len = rest.len();
    while len > 0 && (rest[len - 1] == b'\n' || rest[len - 1] == b'\r') {
        len -= 1;
    }
    if len == 0 {
        return None;
    }
    let d = PathBuf::from(String::from_utf8(rest[..len].to_vec()).ok()?);
    let d = if d.is_absolute() {
        d
    } else {
        f.parent()?.join(d)
    };
    is_git_directory(&d).then_some(d)
}

fn executable(p: &Path) -> bool {
    let Ok(c) = std::ffi::CString::new(p.as_os_str().as_encoded_bytes()) else {
        return false;
    };
    // SAFETY: access only reads the path.
    unsafe { libc::access(c.as_ptr(), libc::X_OK) == 0 }
}

/// git's `validate_headref`: HEAD is a link into refs/, or says "ref: refs/…", or holds an object id.
fn head_ok(p: &Path) -> bool {
    let Ok(m) = std::fs::symlink_metadata(p) else {
        return false;
    };
    if m.file_type().is_symlink() {
        return std::fs::read_link(p)
            .is_ok_and(|t| t.as_os_str().as_encoded_bytes().starts_with(b"refs/"));
    }
    let Ok(b) = std::fs::read(p) else {
        return false;
    };
    let b = &b[..b.len().min(255)];
    if let Some(r) = b.strip_prefix(b"ref:") {
        let r = &r[r
            .iter()
            .position(|c| !c.is_ascii_whitespace())
            .unwrap_or(r.len())..];
        if r.starts_with(b"refs/") {
            return true;
        }
    }
    let hex = b.iter().take_while(|c| c.is_ascii_hexdigit()).count();
    hex >= 40
}

/// git's `is_git_directory`: a HEAD, and the common dir's objects and refs.
fn is_git_directory(d: &Path) -> bool {
    if !head_ok(&d.join("HEAD")) {
        return false;
    }
    let Some(c) = common_dir(d) else { return false };
    executable(&c.join("objects")) && executable(&c.join("refs"))
}

/// git's `get_common_dir_noenv`: what GITDIR's `commondir` file names (relative to GITDIR), else GITDIR.
fn common_dir(gitdir: &Path) -> Option<PathBuf> {
    let f = gitdir.join("commondir");
    if std::fs::metadata(&f).is_err() {
        return Some(gitdir.to_path_buf());
    }
    let mut data = std::fs::read(&f).ok()?;
    while data.last().is_some_and(|c| *c == b'\n' || *c == b'\r') {
        data.pop();
    }
    let d = PathBuf::from(String::from_utf8(data).ok()?);
    Some(if d.is_absolute() { d } else { gitdir.join(d) })
}

/// A program run with nothing on its stdin (or INPUT), its output kept, killed when it takes longer than LIMIT.
pub fn run(
    mut cmd: std::process::Command,
    input: Option<&[u8]>,
    limit: Duration,
) -> std::io::Result<std::process::Output> {
    use std::io::{Read, Write};
    use std::process::Stdio;
    cmd.stdin(if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn()?;
    if let (Some(data), Some(mut w)) = (input, child.stdin.take()) {
        let data = data.to_vec();
        std::thread::spawn(move || {
            let _ = w.write_all(&data);
        });
    }
    let (mut out, mut err) = (child.stdout.take(), child.stderr.take());
    let o = std::thread::spawn(move || {
        let mut b = Vec::new();
        if let Some(o) = out.as_mut() {
            let _ = o.read_to_end(&mut b);
        }
        b
    });
    let e = std::thread::spawn(move || {
        let mut b = Vec::new();
        if let Some(e) = err.as_mut() {
            let _ = e.read_to_end(&mut b);
        }
        b
    });
    let end = std::time::Instant::now() + limit;
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if std::time::Instant::now() >= end {
            let _ = child.kill();
            let _ = child.wait();
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "timed out",
            ));
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    Ok(std::process::Output {
        status,
        stdout: o.join().unwrap_or_default(),
        stderr: e.join().unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn git(args: &[&str], at: &Path) {
        let ok = Command::new("git")
            .args(args)
            .current_dir(at)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output();
        assert!(ok.is_ok_and(|o| o.status.success()), "git {args:?}");
    }

    #[test]
    fn it_finds_what_git_finds() {
        if Command::new("git").arg("--version").output().is_err() {
            return; // (no git here)
        }
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        let s = |p: &Path| p.to_string_lossy().into_owned();
        git(&["init", "-q", "main"], r);
        git(
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.invalid",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "x",
            ],
            &r.join("main"),
        );
        git(&["worktree", "add", "-q", "../wt"], &r.join("main"));
        git(
            &["init", "-q", "--separate-git-dir", "../sep.git", "split"],
            r,
        );
        git(&["init", "-q", "--bare", "bare.git"], r);
        std::fs::create_dir_all(r.join("main/sub/deeper")).unwrap();
        std::fs::create_dir_all(r.join("main/empty/.git")).unwrap(); // (no repository: git looks further up)
        std::fs::create_dir_all(r.join("plain")).unwrap();
        std::fs::write(r.join("main/sub/odd"), "").unwrap();
        std::fs::create_dir_all(r.join("broken")).unwrap();
        std::fs::write(r.join("broken/.git"), "gitdir: nowhere\n").unwrap();
        std::os::unix::fs::symlink(r.join("main/sub"), r.join("link")).unwrap();
        for p in [
            "main",
            "main/sub/deeper",
            "main/empty",
            "main/.git",
            "main/.git/refs",
            "wt",
            "split",
            "bare.git",
            "plain",
            "broken",
            "link",
            "nowhere",
            "main/sub/odd",
        ] {
            let p = s(&r.join(p));
            assert_eq!(git_common(&p), git_common_by_git(&p), "{p}");
        }
        assert!(git_common(&s(&r.join("wt"))).is_some_and(|c| c.ends_with("/main/.git")));
        assert_eq!(git_common(&s(&r.join("plain"))), None);
    }
}
