//! A file read with care: a file of a matter's own folder, where it is at this moment, only after every guard holds;
//! a copy the deck keeps, by way of no link. What is checked is what is read: the file is opened, then what was
//! opened is asked whether it is a plain file and how large, and read from that same handle.
//!
//! Nothing here is ever answered as something a browser runs: that is the routes' (`super::sent_as`).

use std::io::Read;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use sturnus_base::paths::is_shut_real;

/// Why a file was not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Not there, not a plain file, outside the folder, in a folder that is shut, a path that is not one within the
    /// folder: "no longer in the folder".
    Gone,
    /// More than may be read.
    TooLarge,
}

/// A path within a matter's folder as it is kept: relative, every step a name (no empty step, no `.` or `..`), and no
/// control character. None for anything else.
pub fn within(rel: &str) -> Option<&str> {
    (!rel.is_empty()
        && !rel.starts_with('/')
        && !rel.chars().any(char::is_control)
        && rel
            .split('/')
            .all(|step| !step.is_empty() && step != "." && step != ".."))
    .then_some(rel)
}

/// The real place of REL within the folder FOLDER, at this moment, when every guard holds: REL is a path within
/// (`within`); neither the folder nor the path comes into a folder that is shut (asked before anything is touched);
/// the path made real (links followed) lies inside the folder made real. Whether it is a file is the caller's to ask
/// of what it opens.
pub fn placed(folder: &str, rel: &str) -> Result<PathBuf, Fault> {
    let rel = within(rel).ok_or(Fault::Gone)?;
    if !folder.starts_with('/') {
        return Err(Fault::Gone);
    }
    let written = format!("{}/{rel}", folder.trim_end_matches('/'));
    if is_shut_real(folder) || is_shut_real(&written) {
        return Err(Fault::Gone);
    }
    let top = std::fs::canonicalize(folder).map_err(|_| Fault::Gone)?;
    let real = std::fs::canonicalize(&written).map_err(|_| Fault::Gone)?;
    if real == top || !real.starts_with(&top) || is_shut_real(&real.to_string_lossy()) {
        return Err(Fault::Gone);
    }
    Ok(real)
}

/// A plain file as it is at one moment: its size, when it was last written (seconds since 1970, 0 when the disk does
/// not say), and what tells this state of it from every other one.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub size: u64,
    pub changed: f64,
    /// When it was written, how large it is, which file it is, and when anything of it last changed, which nobody sets
    /// back: another text of the same length whose time was put back is another version all the same. (Another version
    /// need not be another text.)
    pub version: String,
}

impl State {
    fn of(m: &std::fs::Metadata) -> State {
        let at = |s: i64, n: i64| format!("{s}.{n:09}");
        let (written, any) = (at(m.mtime(), m.mtime_nsec()), at(m.ctime(), m.ctime_nsec()));
        State {
            size: m.len(),
            changed: m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0.0, |d| d.as_secs_f64()),
            version: format!("{written}|{}|{any}|{}", m.len(), m.ino()),
        }
    }
}

/// PATH opened for reading as itself: never by way of a link at its last step, never waiting on a pipe; then what was
/// opened asked: a plain file of MOST bytes at most. The open file, and its state.
fn opened(path: &Path, most: u64) -> Result<(std::fs::File, State), Fault> {
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)
        .map_err(|_| Fault::Gone)?;
    let m = f.metadata().map_err(|_| Fault::Gone)?;
    if !m.is_file() {
        return Err(Fault::Gone);
    }
    if m.len() > most {
        return Err(Fault::TooLarge);
    }
    Ok((f, State::of(&m)))
}

/// What an open file holds, MOST bytes at most (one that grew past them while it was read is too large).
fn bytes_of(f: &std::fs::File, most: u64) -> Result<Vec<u8>, Fault> {
    let mut b = Vec::new();
    f.take(most + 1)
        .read_to_end(&mut b)
        .map_err(|_| Fault::Gone)?;
    if b.len() as u64 > most {
        return Err(Fault::TooLarge);
    }
    Ok(b)
}

/// The bytes of REL in the folder FOLDER, read where it is at this moment and only when every guard holds (`placed`,
/// then what is opened is a plain file of MOST bytes at most); and the state of the file they are the bytes of: that of
/// what was opened, the same before and after it was read. One written to meanwhile is read again; None where that
/// did not end.
pub fn read_in(folder: &str, rel: &str, most: u64) -> Result<(Vec<u8>, Option<State>), Fault> {
    let mut bytes = vec![];
    for _ in 0..3 {
        let (f, was) = opened(&placed(folder, rel)?, most)?;
        bytes = bytes_of(&f, most)?;
        let now = State::of(&f.metadata().map_err(|_| Fault::Gone)?);
        if now == was {
            return Ok((bytes, Some(now)));
        }
    }
    Ok((bytes, None))
}

/// The size of REL in the folder FOLDER at this moment, when every guard holds and it is a plain file of MOST bytes
/// at most.
pub fn size_in(folder: &str, rel: &str, most: u64) -> Result<u64, Fault> {
    let real = placed(folder, rel)?;
    opened(&real, most).map(|(_, s)| s.size)
}

/// The bytes of a copy the deck keeps (or one a session left in the mail home): a plain file of its own, MOST bytes
/// at most, opened by way of no link.
pub fn read_copy(path: &Path, most: u64) -> Result<Vec<u8>, Fault> {
    let (f, _) = opened(path, most)?;
    bytes_of(&f, most)
}

/// The state of a file of a matter's folder at this moment, where it is there as it would be read (`placed`: a link
/// that leads out of the folder is not there); `Some(None)` where it is not, or for a path that is no path within. One
/// that comes into a folder that is shut is not asked: None.
pub fn seen(folder: &str, rel: &str) -> Option<Option<State>> {
    let Some(rel) = within(rel) else {
        return Some(None);
    };
    let written = format!("{}/{rel}", folder.trim_end_matches('/'));
    if is_shut_real(folder) || is_shut_real(&written) {
        return None;
    }
    // (there as it would be read: where it really lies, and that inside the folder)
    let real = placed(folder, rel).ok();
    let m = real.and_then(|real| std::fs::symlink_metadata(real).ok());
    Some(m.filter(std::fs::Metadata::is_file).map(|m| State::of(&m)))
}

/// REL, the place of PATH within the folder FOLDER, when PATH made real (links followed) lies inside the folder made
/// real and neither comes into a folder that is shut: what `placed` then holds of it. None for anything else.
///
/// PATH is a session's word: nothing is asked of the disk at it unless, as it is written, it lies inside the folder
/// made real (amail writes a file's real path). What lies elsewhere may be in a folder the deck has no business in,
/// and is not looked at, not even whether it is there.
pub fn rel_of(folder: &str, path: &str) -> Option<String> {
    if !folder.starts_with('/') || !path.starts_with('/') || is_shut_real(folder) {
        return None;
    }
    let top = std::fs::canonicalize(folder).ok()?;
    within(Path::new(path).strip_prefix(&top).ok()?.to_str()?)?;
    if is_shut_real(path) {
        return None;
    }
    let real = std::fs::canonicalize(path).ok()?;
    let rel = real.strip_prefix(&top).ok()?.to_str()?.to_string();
    within(&rel)?;
    Some(rel)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_within_is_relative_and_every_step_a_name() {
        for ok in ["a.md", "docs/a.md", "a b/c d.txt", ".hidden/x"] {
            assert_eq!(within(ok), Some(ok), "{ok}");
        }
        for bad in [
            "", "/etc/x", "../x", "a/../x", "a//b", "a/", "./a", "a/./b", "a\nb", "..", ".",
        ] {
            assert_eq!(within(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_path_a_session_names_is_looked_at_only_when_it_is_written_inside_the_folder() {
        let d = tempfile::tempdir().unwrap();
        let top = std::fs::canonicalize(d.path()).unwrap();
        let (folder, outside) = (top.join("proj"), top.join("outside"));
        std::fs::create_dir_all(folder.join("docs")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(folder.join("docs/a.md"), "a").unwrap();
        std::fs::write(outside.join("x.md"), "x").unwrap();
        std::os::unix::fs::symlink(&folder, top.join("alias")).unwrap();
        std::os::unix::fs::symlink(outside.join("x.md"), folder.join("docs/out.md")).unwrap();
        let f = |p: &Path| p.to_string_lossy().into_owned();
        let inside = Some("docs/a.md".to_string());
        assert_eq!(rel_of(&f(&folder), &f(&folder.join("docs/a.md"))), inside);
        // (the folder named by a link to it: made real first, and the file's real path lies in that)
        assert_eq!(
            rel_of(&f(&top.join("alias")), &f(&folder.join("docs/a.md"))),
            inside
        );
        for p in [
            outside.join("x.md"),
            folder.join("../outside/x.md"),
            folder.join("docs/../../outside/x.md"),
            // (written through the link: not, as written, inside the folder made real)
            top.join("alias/docs/a.md"),
            // (written inside, a link leading out)
            folder.join("docs/out.md"),
            folder.clone(),
        ] {
            assert_eq!(rel_of(&f(&folder), &f(&p)), None, "{p:?}");
        }
        // (and the list says of that link what reading it would: not there)
        assert_eq!(seen(&f(&folder), "docs/out.md"), Some(None));
        let it = seen(&f(&folder), "docs/a.md").unwrap().unwrap();
        assert!(it.size == 1 && it.changed > 0.0);
    }

    /// What is read is named by the very file it was read from: another text of the same length whose time was put back,
    /// and another file put in its place, are other versions.
    #[test]
    fn a_version_names_the_file_that_was_read_whatever_its_time_says() {
        let d = tempfile::tempdir().unwrap();
        let top = std::fs::canonicalize(d.path()).unwrap();
        let (folder, a) = (top.to_string_lossy().into_owned(), top.join("a.md"));
        let now = || seen(&folder, "a.md").unwrap().unwrap();
        let read = || read_in(&folder, "a.md", 100).unwrap();
        let back = |t| {
            let f = std::fs::File::options().write(true).open(&a).unwrap();
            f.set_modified(t).unwrap();
        };
        std::fs::write(&a, "v1").unwrap();
        let time = std::fs::metadata(&a).unwrap().modified().unwrap();
        let (one, was) = (now(), read());
        assert_eq!(was, (b"v1".to_vec(), Some(one.clone())));
        // (read again, it is the same one)
        assert_eq!((now(), read().1), (one.clone(), Some(one.clone())));
        std::fs::write(&a, "v2").unwrap();
        back(time);
        let two = now();
        assert_eq!((two.size, two.changed), (one.size, one.changed));
        assert_ne!(two.version, one.version);
        assert_eq!(read(), (b"v2".to_vec(), Some(two.clone())));
        std::fs::write(top.join("b.md"), "v3").unwrap();
        std::fs::rename(top.join("b.md"), &a).unwrap();
        back(time);
        let three = now();
        assert!(![&one.version, &two.version].contains(&&three.version));
        std::fs::write(&a, "more").unwrap();
        assert_ne!(three.version, now().version);
        assert_eq!(read_in(&folder, "a.md", 3), Err(Fault::TooLarge));
        assert_eq!(read_in(&folder, "none.md", 3), Err(Fault::Gone));
    }
}
