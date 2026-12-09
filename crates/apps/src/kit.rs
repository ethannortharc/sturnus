//! `amail app kit [--update]`: the kit (`kit/sturnus_app.py`, one file of Python that gives an app its tools'
//! address), carried inside the program and written into the folder the command is run in. An app carries its copy
//! and imports it from there: nothing is installed, and no file is looked for beside the program.
//!
//! The command does it itself, with no deck. What is at the file's name is judged by what was opened (never through a
//! link, `fstat` on the descriptor), never by a look at the name followed by a second open: a new file is made only
//! where there is none; one there is written over (`--update`) only when it is a plain file of this user's, by a new
//! file written whole beside it and renamed over it. Anything else there is left as it is.

use std::ffi::{CStr, CString};
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;

/// The kit, as this program carries it.
pub const KIT: &str = include_str!("../../../kit/sturnus_app.py");
/// The file's name in an app's folder (what `import sturnus_app` finds).
pub const FILE: &str = "sturnus_app.py";

/// NAME in the folder DIR is open at, opened with FLAGS (and MODE where it is made), never through a link.
fn open_in(dir: &File, name: &CStr, flags: i32, mode: libc::c_uint) -> std::io::Result<File> {
    // SAFETY: DIR is open and NAME ends in a NUL; the descriptor given back is owned by the File alone.
    let fd = unsafe {
        libc::openat(
            dir.as_raw_fd(),
            name.as_ptr(),
            flags | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            mode,
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: a descriptor just opened, which nothing else holds.
    Ok(unsafe { File::from_raw_fd(fd) })
}

/// What NAME in DIR stands for now (the entry itself, not where a link leads): its device and inode.
#[allow(clippy::unnecessary_cast)] // (a device's number is an i32 on macOS, a u64 on Linux)
fn entry_of(dir: &File, name: &CStr) -> Option<(u64, u64)> {
    // SAFETY: a stat of the system's, filled by fstatat before it is read.
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: DIR is open, NAME ends in a NUL, ST is a whole stat.
    let r = unsafe {
        libc::fstatat(
            dir.as_raw_fd(),
            name.as_ptr(),
            &mut st,
            libc::AT_SYMLINK_NOFOLLOW,
        )
    };
    (r == 0).then_some((st.st_dev as u64, st.st_ino as u64))
}

/// The kit written whole as NAME in DIR (a name nothing stands for: made, never opened through a link), mode 0644.
fn write_new(dir: &File, name: &CStr) -> std::io::Result<()> {
    let mut f = open_in(
        dir,
        name,
        libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL,
        0o644,
    )?;
    let wrote = (|| {
        f.set_permissions(std::fs::Permissions::from_mode(0o644))?;
        f.write_all(KIT.as_bytes())?;
        f.sync_all()
    })();
    if wrote.is_err() {
        // (what was begun is taken away, when the name still stands for it)
        let mine = f.metadata().ok().map(|m| (m.dev(), m.ino()));
        if mine.is_some() && entry_of(dir, name) == mine {
            // SAFETY: DIR is open and NAME ends in a NUL; unlinkat takes away a name, never what a link leads to.
            unsafe { libc::unlinkat(dir.as_raw_fd(), name.as_ptr(), 0) };
        }
    }
    wrote
}

/// `amail app kit [--update]` in the folder DIR: what to say, and the code to end with (0 written or there already, 1
/// it could not be written, 2 refused: something else is at its name).
pub fn written(dir: &Path, update: bool) -> (String, i32) {
    let at = dir.join(FILE);
    let shown = at.display().to_string();
    let fail = |why: String| (format!("amail: kit: {why}"), 1);
    let refuse = |why: String| (format!("amail: kit: {why}"), 2);
    let Ok(dir_c) = CString::new(dir.as_os_str().as_bytes()) else {
        return fail(format!("{} is no folder's name", dir.display()));
    };
    // SAFETY: DIR_C ends in a NUL; the descriptor given back is owned by the File alone.
    let fd = unsafe {
        libc::open(
            dir_c.as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        return fail(format!(
            "the folder {} cannot be opened: {}",
            dir.display(),
            std::io::Error::last_os_error()
        ));
    }
    // SAFETY: a descriptor just opened, which nothing else holds.
    let dir_f = unsafe { File::from_raw_fd(fd) };
    let name = CString::new(FILE).expect("a name without a NUL");
    let how =
        "`from sturnus_app import Tools` in the app's program; `amail app guide` says how to go on";
    // ---------- none there: made ----------
    match write_new(&dir_f, &name) {
        Ok(()) => return (format!("the kit is written to {shown}: {how}"), 0),
        Err(e) if e.raw_os_error() == Some(libc::EEXIST) => {}
        Err(e) if e.raw_os_error() == Some(libc::ELOOP) => {
            return refuse(format!(
                "{shown} is a link: nothing is written through a link, and it is left as it is"
            ));
        }
        Err(e) => return fail(format!("{shown} could not be written: {e}")),
    }
    // ---------- one there: judged by what was opened ----------
    let there = match open_in(&dir_f, &name, libc::O_RDONLY | libc::O_NONBLOCK, 0) {
        Ok(f) => f,
        Err(e) if e.raw_os_error() == Some(libc::ELOOP) => {
            return refuse(format!(
                "{shown} is a link: nothing is written through a link, and it is left as it is"
            ));
        }
        Err(e) => {
            return refuse(format!(
                "{shown} is there and cannot be read ({e}): it is left as it is"
            ));
        }
    };
    let Ok(m) = there.metadata() else {
        return refuse(format!(
            "{shown} is there and cannot be looked at: it is left as it is"
        ));
    };
    if m.is_dir() {
        return refuse(format!("{shown} is a folder: it is left as it is"));
    }
    if !m.is_file() {
        return refuse(format!("{shown} is not a plain file: it is left as it is"));
    }
    // SAFETY: geteuid cannot fail.
    if m.uid() != unsafe { libc::geteuid() } {
        return refuse(format!(
            "{shown} is another user's file: it is left as it is"
        ));
    }
    let mut had = Vec::new();
    if (&there)
        .take(KIT.len() as u64 + 1)
        .read_to_end(&mut had)
        .is_err()
    {
        return refuse(format!(
            "{shown} is there and cannot be read: it is left as it is"
        ));
    }
    if had == KIT.as_bytes() {
        return (
            format!("{shown} is the kit already (the one this program carries)"),
            0,
        );
    }
    if !update {
        return refuse(format!(
            "{shown} differs from the kit this program carries (an older kit, or one changed by hand), and is left as it is: `amail app kit --update` writes this program's over it"
        ));
    }
    // ---------- --update: a new one written beside it, and renamed over it ----------
    let part =
        CString::new(format!(".{FILE}.{}.part", std::process::id())).expect("a name without a NUL");
    // SAFETY: DIR is open and PART ends in a NUL; unlinkat takes away a name, never what a link leads to.
    unsafe { libc::unlinkat(dir_f.as_raw_fd(), part.as_ptr(), 0) };
    if let Err(e) = write_new(&dir_f, &part) {
        return fail(format!(
            "the new kit could not be written beside {shown}: {e}"
        ));
    }
    let drop_part = || {
        // SAFETY: as above.
        unsafe { libc::unlinkat(dir_f.as_raw_fd(), part.as_ptr(), 0) };
    };
    // (the name must still stand for the file that was judged: what took its place meanwhile is not written over)
    if entry_of(&dir_f, &name) != Some((m.dev(), m.ino())) {
        drop_part();
        return refuse(format!(
            "{shown} changed while the new kit was written: it is left as it is"
        ));
    }
    // SAFETY: DIR is open and both names end in a NUL; renameat puts the new file in the place of the name, never
    // writing through what the name stands for.
    if unsafe {
        libc::renameat(
            dir_f.as_raw_fd(),
            part.as_ptr(),
            dir_f.as_raw_fd(),
            name.as_ptr(),
        )
    } != 0
    {
        let e = std::io::Error::last_os_error();
        drop_part();
        return fail(format!("{shown} could not be replaced: {e}"));
    }
    (
        format!(
            "{shown} is now the kit this program carries, in place of the one that differed: {how}"
        ),
        0,
    )
}
