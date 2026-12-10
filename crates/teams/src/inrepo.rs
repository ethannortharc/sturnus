//! A repository's own files (its `.sturnus/teams`), read from the repository's folder down and never through a link.
//!
//! A repository cloned from elsewhere can hold links to anything this person can read, and a process at work in it
//! can put a link in the place of any folder of it at any moment. A path looked at first and opened after is no help:
//! a folder on the way may be a link by the time it is opened. So the repository's folder is opened as the person
//! named it, and every folder under it by its name in the one above, without following a link (`openat` with
//! `O_NOFOLLOW | O_DIRECTORY`); a file the same way, without waiting should it be a pipe, and read only when what was
//! opened is a plain file (`fstat`); a folder is listed from its own descriptor (`fdopendir`). What a link in a
//! repository points to is never opened, however it is swapped in.
//!
//! The person's own folder and what the program ships are not read here: those may be links, as settings often are.

use std::ffi::CString;
use std::fs::File;
use std::io::Read as _;
use std::os::fd::{AsRawFd, FromRawFd};

/// A folder of a repository's, opened from the repository's folder down, none of the folders under it a link.
#[derive(Debug)]
pub struct Dir(File);

/// Why a folder of a repository's was not opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shut {
    /// It is not there (nor anything of its name that is a folder): the repository has none.
    Gone,
    /// It, or a folder on the way to it, is a link.
    Link,
    /// It is there and cannot be read.
    Unread,
}

/// NAME as one name in a folder: never a path, nor `.` or `..`.
fn one_name(name: &str) -> Option<CString> {
    if name.is_empty() || name == "." || name == ".." || name.contains('/') {
        return None;
    }
    CString::new(name).ok()
}

fn errno() -> i32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
}

/// The kind of what NAME is in the folder FD, the name itself (a link is a link): `S_IFDIR`, `S_IFREG`, `S_IFLNK`, …;
/// None when nothing is there by that name, or it cannot be looked at.
// (`mode_t` is 16 bits on macOS and 32 on Linux)
#[allow(clippy::unnecessary_cast)]
fn kind_at(fd: i32, name: &CString) -> Option<u32> {
    // SAFETY: a `stat` of zeroes is a value of its type, which fstatat fills or leaves.
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: FD is an open folder, NAME ends in a NUL, and ST is a `stat` to write into.
    let r = unsafe { libc::fstatat(fd, name.as_ptr(), &mut st, libc::AT_SYMLINK_NOFOLLOW) };
    (r == 0).then_some(st.st_mode as u32 & libc::S_IFMT as u32)
}

/// The bytes of the file F, at most MOST of them (`u64::MAX`: all): `Err(())` when it has more. None when what F is
/// open at is no plain file, or cannot be read.
pub(crate) fn read_open(f: File, most: u64) -> Option<Result<Vec<u8>, ()>> {
    if !f.metadata().ok()?.is_file() {
        return None;
    }
    let mut b = Vec::new();
    f.take(most.saturating_add(1)).read_to_end(&mut b).ok()?;
    Some(if b.len() as u64 > most {
        Err(())
    } else {
        Ok(b)
    })
}

// (`mode_t` is 16 bits on macOS and 32 on Linux)
#[allow(clippy::unnecessary_cast)]
impl Dir {
    /// The folder REPO/PARTS…: REPO opened as the person named it (their path to their repository, links on the way
    /// and all), then each of PARTS by its name in the one above, none of them a link.
    pub fn open(repo: &str, parts: &[&str]) -> Result<Dir, Shut> {
        let Ok(c) = CString::new(repo) else {
            return Err(Shut::Gone);
        };
        if repo.is_empty() {
            return Err(Shut::Gone);
        }
        // SAFETY: C ends in a NUL; the descriptor, when there is one, is owned by the File from here on.
        let fd = unsafe {
            libc::open(
                c.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NONBLOCK | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            return Err(if matches!(errno(), libc::ENOENT | libc::ENOTDIR) {
                Shut::Gone
            } else {
                Shut::Unread
            });
        }
        // SAFETY: a descriptor just opened, which nothing else holds.
        let mut d = Dir(unsafe { File::from_raw_fd(fd) });
        for p in parts {
            d = d.sub(p)?;
        }
        Ok(d)
    }

    /// The folder NAME in this one, not a link.
    pub fn sub(&self, name: &str) -> Result<Dir, Shut> {
        let n = one_name(name).ok_or(Shut::Gone)?;
        // SAFETY: the folder is open and N ends in a NUL.
        let fd = unsafe {
            libc::openat(
                self.0.as_raw_fd(),
                n.as_ptr(),
                libc::O_RDONLY
                    | libc::O_DIRECTORY
                    | libc::O_NOFOLLOW
                    | libc::O_NONBLOCK
                    | libc::O_CLOEXEC,
            )
        };
        if fd >= 0 {
            // SAFETY: as in `open`.
            return Ok(Dir(unsafe { File::from_raw_fd(fd) }));
        }
        let why = errno();
        if why == libc::ELOOP {
            return Err(Shut::Link); // (macOS's word for a link not followed; Linux says ENOTDIR, below)
        }
        // (why not: looked at by its name, as it is now)
        Err(match kind_at(self.0.as_raw_fd(), &n) {
            Some(k) if k == libc::S_IFLNK as u32 => Shut::Link,
            Some(k) if k == libc::S_IFDIR as u32 => Shut::Unread,
            Some(_) => Shut::Gone, // (a file of that name: no folder)
            None if why == libc::ENOENT => Shut::Gone,
            None => Shut::Unread,
        })
    }

    /// The names in this folder that are UTF-8 (other than `.` and `..`), read through a descriptor of its own onto
    /// it; None when it cannot be read. (A fault while reading is taken for the end.)
    pub fn names(&self) -> Option<Vec<String>> {
        // SAFETY: `.` under an open folder is that folder. The stream owns the new descriptor from fdopendir on and
        // closedir closes it; each name is copied before the next is read.
        unsafe {
            let fd = libc::openat(
                self.0.as_raw_fd(),
                c".".as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC,
            );
            if fd < 0 {
                return None;
            }
            let stream = libc::fdopendir(fd);
            if stream.is_null() {
                libc::close(fd);
                return None;
            }
            let mut names = vec![];
            loop {
                let e = libc::readdir(stream);
                if e.is_null() {
                    break;
                }
                let name = std::ffi::CStr::from_ptr((*e).d_name.as_ptr());
                if let Ok(n) = name.to_str()
                    && n != "."
                    && n != ".."
                {
                    names.push(n.to_string());
                }
            }
            libc::closedir(stream);
            Some(names)
        }
    }

    /// Whether NAME in this folder is a plain file itself (not a link to one).
    pub fn has_file(&self, name: &str) -> bool {
        one_name(name)
            .and_then(|n| kind_at(self.0.as_raw_fd(), &n))
            .is_some_and(|k| k == libc::S_IFREG as u32)
    }

    /// Whether NAME in this folder is a link.
    pub fn has_link(&self, name: &str) -> bool {
        one_name(name)
            .and_then(|n| kind_at(self.0.as_raw_fd(), &n))
            .is_some_and(|k| k == libc::S_IFLNK as u32)
    }

    /// The bytes of the file NAME in this folder, at most MOST of them (`u64::MAX`: all): `Err(())` when it has more.
    /// None when it is not there, cannot be read, or is no plain file: a link (never followed), a pipe (never waited
    /// on), a folder. What is read is what was opened.
    pub fn read(&self, name: &str, most: u64) -> Option<Result<Vec<u8>, ()>> {
        let n = one_name(name)?;
        // SAFETY: the folder is open and N ends in a NUL.
        let fd = unsafe {
            libc::openat(
                self.0.as_raw_fd(),
                n.as_ptr(),
                libc::O_RDONLY
                    | libc::O_NOFOLLOW
                    | libc::O_NONBLOCK
                    | libc::O_NOCTTY
                    | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            return None;
        }
        // SAFETY: a descriptor just opened, which nothing else holds.
        let f = unsafe { File::from_raw_fd(fd) };
        // (a hard link to a file outside the repository is that file under another name: a file of more than one
        // name is not read. A checkout makes none; a process of the person's would have to)
        if f.metadata()
            .ok()
            .is_some_and(|m| std::os::unix::fs::MetadataExt::nlink(&m) > 1)
        {
            return None;
        }
        read_open(f, most)
    }

    /// The folder NAME in this one, made when it is not there (for this user, as the umask says), not a link: as
    /// `sub`, which a link in its place refuses (`Shut::Link`).
    pub fn sub_made(&self, name: &str) -> Result<Dir, Shut> {
        let n = one_name(name).ok_or(Shut::Gone)?;
        // SAFETY: the folder is open and N ends in a NUL. (mkdirat makes nothing through a link of that name: one
        // there is EEXIST, and `sub` then refuses it)
        let r = unsafe { libc::mkdirat(self.0.as_raw_fd(), n.as_ptr(), 0o777) };
        if r != 0 && errno() != libc::EEXIST {
            return Err(Shut::Unread);
        }
        self.sub(name)
    }

    /// The plain file NAME of this folder moved into the folder TO, as NEW there: never over what is there by that name
    /// (a file, a link, anything). A link is refused unless LINKS_TOO (then moved as the link it is); one swapped in
    /// after the look is moved as the link it is, never followed. Nothing is copied: the file is renamed, so it is the
    /// same file in its new place.
    pub fn move_new(
        &self,
        name: &str,
        to: &Dir,
        new: &str,
        links_too: bool,
    ) -> std::io::Result<()> {
        let bad =
            |why: &str| std::io::Error::new(std::io::ErrorKind::InvalidInput, why.to_string());
        let (Some(from), Some(dest)) = (one_name(name), one_name(new)) else {
            return Err(bad("a name, not a path"));
        };
        if !(self.has_file(name) || (links_too && self.has_link(name))) {
            return Err(bad("not a plain file of its own"));
        }
        if kind_at(to.0.as_raw_fd(), &dest).is_some() {
            return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists));
        }
        rename_new(self.0.as_raw_fd(), &from, to.0.as_raw_fd(), &dest)
    }
}

/// FROM in the folder FD renamed to TO in the folder TO_FD, only when nothing is there by that name (the system's own
/// test, made as the rename is: `renameatx_np` with `RENAME_EXCL` on macOS, `renameat2` with `RENAME_NOREPLACE` on
/// Linux; where a file system takes neither, a look first and a plain rename).
fn rename_new(fd: i32, from: &CString, to_fd: i32, to: &CString) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    // SAFETY: both folders are open, both names end in a NUL.
    let r = unsafe { libc::renameatx_np(fd, from.as_ptr(), to_fd, to.as_ptr(), libc::RENAME_EXCL) };
    #[cfg(target_os = "linux")]
    // SAFETY: as above. (The system call itself: musl, which the program is built with for Linux, has no `renameat2`
    // of its own, as glibc has)
    let r = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            fd,
            from.as_ptr(),
            to_fd,
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let r = {
        let _ = (fd, from, to_fd, to);
        -1
    };
    if r == 0 {
        return Ok(());
    }
    let e = std::io::Error::last_os_error();
    let unsupported = matches!(
        e.raw_os_error(),
        Some(libc::EINVAL | libc::ENOTSUP | libc::ENOSYS)
    ) || cfg!(not(any(target_os = "macos", target_os = "linux")));
    if !unsupported {
        return Err(e);
    }
    if kind_at(to_fd, to).is_some() {
        return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists));
    }
    // SAFETY: as above.
    if unsafe { libc::renameat(fd, from.as_ptr(), to_fd, to.as_ptr()) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file in the repository that is a hard link of one outside is not read; a file of its own is.
    #[test]
    fn a_hard_link_of_a_file_outside_is_not_read() {
        let tmp = tempfile::tempdir().unwrap();
        let t = std::fs::canonicalize(tmp.path()).unwrap();
        std::fs::create_dir_all(t.join("repo/.sturnus/teams/skills")).unwrap();
        std::fs::write(t.join("secret.txt"), "OUTSIDE").unwrap();
        std::fs::hard_link(
            t.join("secret.txt"),
            t.join("repo/.sturnus/teams/skills/plan.md"),
        )
        .unwrap();
        std::fs::write(t.join("repo/.sturnus/teams/skills/own.md"), "inside").unwrap();
        let repo = t.join("repo").to_string_lossy().into_owned();
        let d = Dir::open(&repo, &[".sturnus", "teams", "skills"]).unwrap();
        assert!(d.read("plan.md", u64::MAX).is_none());
        assert_eq!(d.read("own.md", u64::MAX), Some(Ok(b"inside".to_vec())));
    }

    /// A link at each level under the repository is refused: the folders on the way, and the file.
    #[test]
    fn a_link_at_any_level_under_the_repository_is_not_followed() {
        let tmp = tempfile::tempdir().unwrap();
        let t = std::fs::canonicalize(tmp.path()).unwrap();
        let at = |p: &str| t.join(p).to_string_lossy().into_owned();
        let w = |p: &str, s: &str| {
            let f = t.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        };
        let link = |to: &str, p: &str| {
            std::fs::create_dir_all(t.join(p).parent().unwrap()).unwrap();
            std::os::unix::fs::symlink(t.join(to), t.join(p)).unwrap();
        };
        // (outside every repository: what a link would lead to)
        w("out/.sturnus/teams/skills/x.md", "OUTSIDE");
        w("out/teams/skills/x.md", "OUTSIDE");
        w("out/skills/x.md", "OUTSIDE");
        w("out/x.md", "OUTSIDE");
        // right: every folder and the file its own
        w("ok/.sturnus/teams/skills/x.md", "inside");
        let d = Dir::open(&at("ok"), &[".sturnus", "teams", "skills"]).unwrap();
        assert_eq!(d.read("x.md", 100), Some(Ok(b"inside".to_vec())));
        assert_eq!(d.read("x.md", 3), Some(Err(())));
        assert!(d.has_file("x.md") && !d.has_link("x.md"));
        assert_eq!(d.names(), Some(vec!["x.md".to_string()]));
        // a link at each level: .sturnus, teams, skills, the file
        link("out/.sturnus", "a/.sturnus");
        link("out/teams", "b/.sturnus/teams");
        link("out/skills", "c/.sturnus/teams/skills");
        link("out/x.md", "e/.sturnus/teams/skills/x.md");
        for r in ["a", "b", "c"] {
            assert_eq!(
                Dir::open(&at(r), &[".sturnus", "teams", "skills"]).unwrap_err(),
                Shut::Link,
                "{r}"
            );
        }
        let e = Dir::open(&at("e"), &[".sturnus", "teams", "skills"]).unwrap();
        assert_eq!(e.read("x.md", 100), None);
        assert!(!e.has_file("x.md") && e.has_link("x.md"));
        // (not there; a file where a folder would be; names that are no names)
        assert_eq!(
            Dir::open(&at("none"), &[".sturnus"]).unwrap_err(),
            Shut::Gone
        );
        w("f/.sturnus", "a file");
        assert_eq!(
            Dir::open(&at("f"), &[".sturnus", "teams"]).unwrap_err(),
            Shut::Gone
        );
        for bad in ["..", ".", "a/b", ""] {
            assert_eq!(d.read(bad, 100), None, "{bad}");
            assert!(Dir::open(&at("ok"), &[bad]).is_err(), "{bad}");
        }
        // (a pipe is not waited on; a folder is not read as a file)
        let c = CString::new(at("ok/.sturnus/teams/skills/pipe.md")).unwrap();
        // SAFETY: C ends in a NUL.
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        assert_eq!(d.read("pipe.md", 100), None);
        std::fs::create_dir_all(t.join("ok/.sturnus/teams/skills/dir.md")).unwrap();
        assert_eq!(d.read("dir.md", 100), None);
        // (the repository's own folder, as the person named it, may be reached through a link)
        link("ok", "via");
        assert!(Dir::open(&at("via"), &[".sturnus", "teams", "skills"]).is_ok());
    }

    /// A file is moved into a folder made beside it, never over what is there and never through a link: neither a link
    /// in the folder's place nor a link of the file's name is followed.
    #[test]
    fn a_file_is_moved_only_into_a_folder_of_its_own_and_over_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let t = std::fs::canonicalize(tmp.path()).unwrap();
        let at = |p: &str| t.join(p).to_string_lossy().into_owned();
        std::fs::create_dir_all(t.join("r/w")).unwrap();
        std::fs::create_dir_all(t.join("out")).unwrap();
        std::fs::write(t.join("r/w/a.json"), "A").unwrap();
        std::fs::write(t.join("r/w/b.json"), "B").unwrap();
        std::fs::write(t.join("out/secret.json"), "OUT").unwrap();
        let d = Dir::open(&at("r"), &["w"]).unwrap();
        let kept = d.sub_made(".removed").unwrap();
        // (made once; there the second time)
        assert!(d.sub_made(".removed").is_ok());
        d.move_new("a.json", &kept, "a.1.json", false).unwrap();
        assert_eq!(
            std::fs::read(t.join("r/w/.removed/a.1.json")).unwrap(),
            b"A"
        );
        assert!(!t.join("r/w/a.json").exists());
        // never over what is there
        std::fs::write(t.join("r/w/a.json"), "A2").unwrap();
        let e = d.move_new("a.json", &kept, "a.1.json", false).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(
            std::fs::read(t.join("r/w/.removed/a.1.json")).unwrap(),
            b"A"
        );
        // a link of the file's name is not moved as a file (nor is what it points to touched)
        std::os::unix::fs::symlink(t.join("out/secret.json"), t.join("r/w/l.json")).unwrap();
        assert!(d.move_new("l.json", &kept, "l.1.json", false).is_err());
        assert_eq!(std::fs::read(t.join("out/secret.json")).unwrap(), b"OUT");
        // a link in the place of the folder: refused, nothing made where it points
        std::os::unix::fs::symlink(t.join("out"), t.join("r/w/.gone")).unwrap();
        assert_eq!(d.sub_made(".gone").unwrap_err(), Shut::Link);
        for bad in ["..", "a/b", ""] {
            assert!(d.sub_made(bad).is_err(), "{bad}");
            assert!(d.move_new("b.json", &kept, bad, false).is_err(), "{bad}");
        }
        assert_eq!(std::fs::read(t.join("r/w/b.json")).unwrap(), b"B");
    }

    /// A folder that is there and cannot be read is said so, not taken for one that is not there.
    #[test]
    fn a_folder_that_cannot_be_read_is_said_so() {
        use std::os::unix::fs::PermissionsExt as _;
        let tmp = tempfile::tempdir().unwrap();
        let t = std::fs::canonicalize(tmp.path()).unwrap();
        std::fs::create_dir_all(t.join("r/.sturnus/teams/workflows")).unwrap();
        let shut = t.join("r/.sturnus/teams");
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o000)).unwrap();
        let got = Dir::open(
            &t.join("r").to_string_lossy(),
            &[".sturnus", "teams", "workflows"],
        );
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o700)).unwrap();
        // (root reads whatever it likes: then it is simply read)
        // SAFETY: geteuid has no preconditions.
        if unsafe { libc::geteuid() } != 0 {
            assert_eq!(got.unwrap_err(), Shut::Unread);
        }
    }
}
