//! The key of each app: what the deck puts on every request to the app's tools, and what the app refuses every
//! request without.
//!
//! A key is 32 bytes of the system's random source, in URL-safe base64. It is kept as a file of its own for each
//! app, `app-keys/ID.env` in a folder beside the deck's settings (that folder 0700, a key file 0600), holding the one
//! line `STURNUS_APP_KEY=KEY`: the same file is what an app the deck runs reads (it is given the file's path as
//! `STURNUS_APP_KEY_FILE`, never the key, since the system shows the environment a program was started with to every
//! program of the same user). The key is nowhere else of the deck's: not in the record, `apps.json`, an event, a call
//! kept, a log line, an answer of `/api/apps`, mail, an error, a hand-in, or the environment of a program.
//!
//! For an app that is only an address, the key reaches it by a file too, which a session names by its path (`amail
//! app key NAME --write PATH` / `--read PATH`) and the deck writes or reads. Such a path is a session's word: a file
//! is judged by what was opened (without following a link, `fstat` on the descriptor: a plain file, this user's) and
//! read and written through that descriptor, never by a look at its name followed by a second open; and the deck
//! writes over a file only when the whole of it is one such line, and reads one only when it is, so that it can be
//! made neither to spoil a file of the person's nor to carry one away to an address a session named. The deck's own
//! folder and files are handled with the same care.

use std::ffi::{CStr, CString};
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{FileExt, MetadataExt, PermissionsExt};
use std::path::PathBuf;

use base64::Engine;

use super::run::{No, no};

/// The name the key goes by in its file (and in an app's environment, where whoever deploys it puts it there).
pub const NAME: &str = "STURNUS_APP_KEY";
/// The most a key file may be (bytes): one line.
pub const FILE_MOST: u64 = 4096;

/// The folder of the keys: `app-keys` beside the deck's settings.
pub fn folder() -> PathBuf {
    sturnus_deck::config::secrets_path()
        .parent()
        .map(|p| p.join("app-keys"))
        .unwrap_or_else(|| PathBuf::from("app-keys"))
}

/// Where the key of the app ID is kept.
pub fn path_of(id: &str) -> PathBuf {
    folder().join(format!("{id}.env"))
}

/// A new key: 32 bytes of the system's random source.
pub fn made() -> std::io::Result<String> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b))
}

/// Whether K is of a key's form: 32 to 512 characters of `A-Z a-z 0-9 - _ . ~ + / =`.
pub fn a_key(k: &str) -> bool {
    (32..=512).contains(&k.len())
        && k.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.~+/=".contains(&b))
}

/// The line a key file holds.
pub fn line(key: &str) -> String {
    format!("{NAME}={key}\n")
}

/// The key in TEXT, when the whole of TEXT is the one line `STURNUS_APP_KEY=KEY` (its end of line or none): a bare
/// key, a second line, a comment or anything else is no key file.
pub fn in_line(text: &[u8]) -> Option<String> {
    let t = std::str::from_utf8(text).ok()?;
    let t = match t.strip_suffix('\n') {
        Some(t) => t.strip_suffix('\r').unwrap_or(t),
        None => t,
    };
    let key = t.strip_prefix(NAME)?.strip_prefix('=')?;
    a_key(key).then(|| key.to_string())
}

fn me() -> u32 {
    // SAFETY: geteuid cannot fail.
    unsafe { libc::geteuid() }
}

/// NAME under the folder DIR is open at, opened with FLAGS (and MODE where one is made), never through a link.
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

/// PATH opened with FLAGS (and MODE where one is made), not through a link at its last part.
fn open_path(path: &CStr, flags: i32, mode: libc::c_uint) -> std::io::Result<File> {
    // SAFETY: PATH ends in a NUL; the descriptor given back is owned by the File alone.
    let fd = unsafe {
        libc::open(
            path.as_ptr(),
            flags | libc::O_NOFOLLOW | libc::O_NOCTTY | libc::O_CLOEXEC,
            mode,
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: as above.
    Ok(unsafe { File::from_raw_fd(fd) })
}

fn c_name(s: &str) -> std::io::Result<CString> {
    CString::new(s).map_err(|_| std::io::Error::other("a name with a NUL in it"))
}

/// The folder of the keys, open: a folder of this user's that no link leads to, made 0700 where it is not yet (when
/// MAKE) and closed to others where it was open. None where there is none and MAKE is not asked.
fn keys_dir(make: bool) -> std::io::Result<Option<File>> {
    use std::os::unix::fs::DirBuilderExt;
    let d = folder();
    if make {
        // (the settings' folder too, where a deck that never wrote its settings has none: the person's alone)
        if let Some(p) = d.parent()
            && !p.as_os_str().is_empty()
        {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(p)?;
        }
        match std::fs::DirBuilder::new().mode(0o700).create(&d) {
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e),
            _ => {}
        }
    }
    let c = CString::new(d.as_os_str().as_bytes())
        .map_err(|_| std::io::Error::other("a folder with a NUL in its name"))?;
    let f = match open_path(&c, libc::O_RDONLY | libc::O_DIRECTORY, 0) {
        Ok(f) => f,
        Err(e) if !make && e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let m = f.metadata()?;
    if !m.is_dir() || m.uid() != me() {
        return Err(std::io::Error::other(format!(
            "{} is not a folder of this user's own",
            d.display()
        )));
    }
    if m.mode() & 0o077 != 0 {
        f.set_permissions(std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(Some(f))
}

/// What an open file is, judged by itself: a plain file of this user's of at most `FILE_MOST` bytes, read whole.
fn read_judged(f: &mut File) -> Result<Vec<u8>, &'static str> {
    let m = f.metadata().map_err(|_| "it cannot be looked at")?;
    if !m.is_file() {
        return Err("it is not a plain file");
    }
    if m.uid() != me() {
        return Err("it is another user's file");
    }
    if m.len() > FILE_MOST {
        return Err("it is larger than a key file is");
    }
    let mut b = Vec::new();
    f.take(FILE_MOST + 1)
        .read_to_end(&mut b)
        .map_err(|_| "it cannot be read")?;
    if b.len() as u64 > FILE_MOST {
        return Err("it is larger than a key file is");
    }
    Ok(b)
}

// ---------- the deck's own copy ----------

/// The key of the app ID, as the deck keeps it; none where there is none (or its file is not what the deck wrote).
pub fn get(id: &str) -> Option<String> {
    if !super::is_id(id) {
        return None;
    }
    let dir = keys_dir(false).ok()??;
    let mut f = open_in(
        &dir,
        &c_name(&format!("{id}.env")).ok()?,
        libc::O_RDONLY | libc::O_NONBLOCK,
        0,
    )
    .ok()?;
    let b = read_judged(&mut f).ok()?;
    // (closed to others where somebody opened it)
    if f.metadata().is_ok_and(|m| m.mode() & 0o077 != 0) {
        let _ = f.set_permissions(std::fs::Permissions::from_mode(0o600));
    }
    in_line(&b)
}

/// Whether the deck keeps a key for the app ID.
pub fn has(id: &str) -> bool {
    get(id).is_some()
}

/// KEY kept as the key of the app ID: written whole to a name of its own (never through a link, never over what is
/// there), then renamed into place.
pub fn put(id: &str, key: &str) -> std::io::Result<()> {
    if !super::is_id(id) || !a_key(key) {
        return Err(std::io::Error::other("no app's id, or no key"));
    }
    let dir = keys_dir(true)?.ok_or_else(|| std::io::Error::other("no folder for the keys"))?;
    let name = c_name(&format!("{id}.env"))?;
    let part = c_name(&format!(".{id}.env.part"))?;
    // SAFETY: DIR is open and PART ends in a NUL; unlinkat takes away a name, never what a link leads to.
    unsafe { libc::unlinkat(dir.as_raw_fd(), part.as_ptr(), 0) };
    let wrote = (|| {
        let mut f = open_in(
            &dir,
            &part,
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL,
            0o600,
        )?;
        f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        f.write_all(line(key).as_bytes())?;
        f.sync_all()?;
        // SAFETY: DIR is open, both names end in a NUL; the name PART stands for is the file just written.
        if unsafe {
            libc::renameat(
                dir.as_raw_fd(),
                part.as_ptr(),
                dir.as_raw_fd(),
                name.as_ptr(),
            )
        } != 0
        {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    })();
    if wrote.is_err() {
        // SAFETY: as above.
        unsafe { libc::unlinkat(dir.as_raw_fd(), part.as_ptr(), 0) };
    }
    wrote
}

/// A key made and kept for the app ID where it has none yet. Whether one was made.
pub fn ensure(id: &str) -> std::io::Result<bool> {
    if has(id) {
        return Ok(false);
    }
    put(id, &made()?)?;
    Ok(true)
}

/// The key file of the app ID taken away (the app is removed).
pub fn drop(id: &str) {
    if !super::is_id(id) {
        return;
    }
    let Ok(Some(dir)) = keys_dir(false) else {
        return;
    };
    for n in [format!("{id}.env"), format!(".{id}.env.part")] {
        if let Ok(c) = c_name(&n) {
            // SAFETY: DIR is open and the name ends in a NUL.
            unsafe { libc::unlinkat(dir.as_raw_fd(), c.as_ptr(), 0) };
        }
    }
}

// ---------- a file a session named ----------

/// A path a session named, as the deck takes it: whole (from the root), one line, with no NUL.
fn a_path(path: &str) -> Result<CString, No> {
    if !path.starts_with('/') || path.len() > 4096 || path.chars().any(|c| (c as u32) < 0x20) {
        return Err(no(
            "文件要写完整的路径（从 / 开始）",
            "The file is given by its whole path (beginning at /)",
        ));
    }
    CString::new(path).map_err(|_| no("路径里不能有 NUL", "A path holds no NUL"))
}

/// Why a file a session named was refused, from the system's error.
fn refused_by(e: &std::io::Error, path: &str) -> No {
    match e.raw_os_error() {
        Some(libc::ELOOP) | Some(libc::EMLINK) => no(
            format!("{path} 是一个链接，不会跟着它走"),
            format!("{path} is a link, and a link is not followed"),
        ),
        Some(libc::ENOENT) | Some(libc::ENOTDIR) => no(
            format!("{path} 所在的目录不存在"),
            format!("The folder of {path} does not exist"),
        ),
        Some(libc::EACCES) | Some(libc::EPERM) | Some(libc::EROFS) => no(
            format!("{path} 不能写"),
            format!("{path} cannot be written"),
        ),
        _ => no(
            format!("{path} 用不了：{e}"),
            format!("{path} cannot be used: {e}"),
        ),
    }
}

/// Whether the name PATH stands for a plain file now, looked at without following a link: a first sift, so that
/// nothing else (a device, a pipe) is opened at all. What is decided is decided by what was opened.
fn plain_or_absent(path: &str) -> Result<bool, No> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() => Err(no(
            format!("{path} 是一个链接，不会跟着它走"),
            format!("{path} is a link, and a link is not followed"),
        )),
        Ok(m) if !m.is_file() => Err(no(
            format!("{path} 不是普通文件"),
            format!("{path} is not a plain file"),
        )),
        Ok(_) => Ok(true),
        Err(_) => Ok(false),
    }
}

/// KEY written to the file a session named, PATH, as the one line `STURNUS_APP_KEY=KEY`, mode 0600. A new file is
/// made there (never through a link); a file that is there is written over only when it is a plain file of this
/// user's whose whole content is one such line, through the descriptor it was judged by (so that a unit's
/// `EnvironmentFile=` or a file given into a container keeps being the same file). Its folder must be there.
/// Refused otherwise, with the reason; the file is then left as it was. A file that holds a key THEIRS says is
/// another app's is left as it is too: one session's app must not be given the key of another.
pub fn write_to(path: &str, key: &str, theirs: &dyn Fn(&str) -> bool) -> Result<(), No> {
    let c = a_path(path)?;
    if !a_key(key) {
        return Err(no("没有钥匙", "There is no key"));
    }
    let failed = |e: std::io::Error| {
        no(
            format!("{path} 写不进去：{e}"),
            format!("{path} could not be written: {e}"),
        )
    };
    let there = plain_or_absent(path)?;
    if !there {
        // (O_EXCL with O_CREAT makes a file of its own and follows no link: a name that stands for one is "there")
        match open_path(&c, libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL, 0o600) {
            Ok(mut f) => {
                f.set_permissions(std::fs::Permissions::from_mode(0o600))
                    .map_err(failed)?;
                f.write_all(line(key).as_bytes()).map_err(failed)?;
                f.sync_all().map_err(failed)?;
                return Ok(());
            }
            Err(e) if e.raw_os_error() == Some(libc::EEXIST) => {}
            Err(e) => return Err(refused_by(&e, path)),
        }
    }
    let mut f =
        open_path(&c, libc::O_RDWR | libc::O_NONBLOCK, 0).map_err(|e| refused_by(&e, path))?;
    let b = read_judged(&mut f).map_err(|why| {
        no(
            format!("{path} 没有改：{}", zh_of(why)),
            format!("{path} was left as it is: {why}"),
        )
    })?;
    if in_line(&b).is_some_and(|old| theirs(&old)) {
        return Err(another_s(path));
    }
    if in_line(&b).is_none() {
        return Err(no(
            format!("{path} 已经存在，里面不只是一行 {NAME}=…，所以没有改它"),
            format!(
                "{path} is there and holds more than one line {NAME}=…, so it was left as it is"
            ),
        ));
    }
    // (the new line over the old one, then the file cut to it: one that fails on the way leaves no empty file)
    let new = line(key);
    f.set_permissions(std::fs::Permissions::from_mode(0o600))
        .map_err(failed)?;
    f.write_all_at(new.as_bytes(), 0).map_err(failed)?;
    f.set_len(new.len() as u64).map_err(failed)?;
    f.sync_all().map_err(failed)?;
    Ok(())
}

/// The key in the file a session named, PATH: a plain file of this user's of at most `FILE_MOST` bytes whose whole
/// content is the one line `STURNUS_APP_KEY=KEY`. Nothing else is taken (not a bare key: the deck is not to be made
/// to carry any one-line file of the person's to an address a session named); what a refused file holds is never
/// said. Whether others than its owner may read it is said beside the key.
pub fn read_from(path: &str) -> Result<(String, bool), No> {
    let c = a_path(path)?;
    if !plain_or_absent(path)? {
        return Err(no(
            format!("{path} 不存在"),
            format!("{path} does not exist"),
        ));
    }
    let mut f =
        open_path(&c, libc::O_RDONLY | libc::O_NONBLOCK, 0).map_err(|e| refused_by(&e, path))?;
    let b = read_judged(&mut f).map_err(|why| {
        no(
            format!("{path} 没有读：{}", zh_of(why)),
            format!("{path} was not read: {why}"),
        )
    })?;
    let key = in_line(&b).ok_or_else(|| {
        no(
            format!("{path} 里不是一行 {NAME}=钥匙（32 到 512 个字符）"),
            format!("{path} does not hold one line {NAME}=KEY (32 to 512 characters)"),
        )
    })?;
    let open = f.metadata().is_ok_and(|m| m.mode() & 0o077 != 0);
    Ok((key, open))
}

/// Why a file that holds another app's key is not used.
pub fn another_s(path: &str) -> No {
    no(
        format!("{path} 里是 Sturnus 给另一个应用的钥匙，不会拿来用"),
        format!("{path} holds the key Sturnus keeps for another app, and is not used for this one"),
    )
}

/// Whether the folder PATH names a file in is the deck's own folder of keys (by what the folders are, whatever
/// names lead to them): what a session names there is never read or written for it. A first sift; a file that holds
/// another app's key is refused by its content wherever it lies.
pub fn in_keys_folder(path: &str) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Some(parent) = std::path::Path::new(path).parent() else {
        return false;
    };
    match (std::fs::metadata(parent), std::fs::metadata(folder())) {
        (Ok(a), Ok(b)) => (a.dev(), a.ino()) == (b.dev(), b.ino()),
        _ => false,
    }
}

/// The Chinese of what `read_judged` says.
fn zh_of(why: &str) -> &'static str {
    match why {
        "it is not a plain file" => "它不是普通文件",
        "it is another user's file" => "它是别的用户的文件",
        "it is larger than a key file is" => "它比钥匙文件大",
        "it cannot be read" => "它读不了",
        _ => "它看不了",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_random_of_its_form_and_its_file_one_line() {
        let (a, b) = (made().unwrap(), made().unwrap());
        assert_ne!(a, b);
        assert!(a_key(&a) && a.len() == 43, "{a}");
        assert_eq!(in_line(line(&a).as_bytes()), Some(a.clone()));
        assert_eq!(in_line(format!("{NAME}={a}").as_bytes()), Some(a.clone()));
        assert_eq!(
            in_line(format!("{NAME}={a}\r\n").as_bytes()),
            Some(a.clone())
        );
        let short = "x".repeat(31);
        for bad in [
            a.clone(),                        // (a bare key)
            format!("{NAME}={a}\n\n"),        // (a second line)
            format!("{NAME}={a}\nOTHER=1\n"), // (more)
            format!("# k\n{NAME}={a}\n"),     // (a comment)
            format!("export {NAME}={a}\n"),   // (a shell's way)
            format!("{NAME}=\"{a}\"\n"),      // (quoted)
            format!("{NAME}= {a}\n"),         // (a space)
            format!("{NAME}={short}\n"),      // (too short)
            format!("{NAME}={}\n", "x".repeat(513)),
            format!("{NAME}={a}!\n"), // (not of its letters)
            "OTHER_KEY=abc".into(),
        ] {
            assert_eq!(in_line(bad.as_bytes()), None, "{bad:?}");
        }
        assert!(a_key("Az09-_.~+/=Az09-_.~+/=Az09-_.~+/="));
    }

    /// The layers under the look by name, each on its own: what a name stands for may change between that look and
    /// the open, and then what was opened is what is judged.
    #[test]
    fn a_file_is_judged_by_what_was_opened() {
        let d = tempfile::tempdir().unwrap();
        let p = |n: &str| d.path().join(n);
        let c = |n: &str| CString::new(p(n).to_str().unwrap()).unwrap();
        std::fs::write(p("target"), line(&made().unwrap())).unwrap();
        std::os::unix::fs::symlink(p("target"), p("link")).unwrap();
        // (a link at the last part of the path is never opened through: not to read, not to write, not to make)
        for flags in [libc::O_RDONLY, libc::O_RDWR] {
            let e = open_path(&c("link"), flags | libc::O_NONBLOCK, 0).unwrap_err();
            assert_eq!(e.raw_os_error(), Some(libc::ELOOP), "{flags}");
        }
        let e = open_path(
            &c("link"),
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL,
            0o600,
        )
        .unwrap_err();
        assert_eq!(e.raw_os_error(), Some(libc::EEXIST));
        // (a pipe is opened without waiting, and is judged no plain file)
        // SAFETY: the path is the test's own.
        assert_eq!(unsafe { libc::mkfifo(c("fifo").as_ptr(), 0o600) }, 0);
        let mut f = open_path(&c("fifo"), libc::O_RDONLY | libc::O_NONBLOCK, 0).unwrap();
        assert_eq!(read_judged(&mut f), Err("it is not a plain file"));
        // (a file larger than a key file is not read whole)
        std::fs::write(p("big"), "x".repeat(FILE_MOST as usize + 1)).unwrap();
        let mut f = open_path(&c("big"), libc::O_RDONLY, 0).unwrap();
        assert_eq!(read_judged(&mut f), Err("it is larger than a key file is"));
        let mut f = open_path(&c("target"), libc::O_RDONLY, 0).unwrap();
        assert!(in_line(&read_judged(&mut f).unwrap()).is_some());
    }
}
