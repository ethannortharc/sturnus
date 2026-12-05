//! Files as `open`, `os` and `shutil` handle them: a file read as text (universal newlines, UTF-8 strictly or with
//! bad bytes replaced, 8 KiB at a time as `TextIOWrapper` decodes it), a line of bytes, `os.makedirs`, `os.walk`,
//! `shutil.copytree` with `copy2` and `copystat`, `shutil.rmtree(ignore_errors=True)`, `os.chmod`, a file's
//! `st_mtime`, and `tempfile.TemporaryFile`.

use std::ffi::CString;
use std::fs::{self, File};
use std::io::{self, BufRead, Read};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use anyhow::Result;

use super::errors::{decode_error, os_error, raise, strerror};
use super::paths::pjoin;
use super::repr::repr_str;
use super::text::head;

/// The folder made with its parents, as `os.makedirs(d, mode, exist_ok=True)` makes it: MODE for the last folder only.
pub fn makedirs(d: &Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    if d.as_os_str().is_empty() || d.is_dir() {
        return Ok(());
    }
    if let Some(parent) = d.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    match std::fs::DirBuilder::new().mode(mode).create(d) {
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && d.is_dir() => Ok(()),
        other => other,
    }
}

// ---------- files read as text ----------

/// What a file opened as text gives: `\r\n` and a lone `\r` read as `\n` (universal newlines).
pub fn newlines(s: &str) -> String {
    if s.contains('\r') {
        s.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        s.to_string()
    }
}

/// `open(p, encoding='utf-8').read()`: what is not UTF-8 raises UnicodeDecodeError; what cannot be opened, OSError.
pub fn read_text(path: &str) -> Result<String> {
    let bytes = std::fs::read(path).map_err(|e| raise("OSError", os_error(&e, Some(path))))?;
    match std::str::from_utf8(&bytes) {
        Ok(s) => Ok(newlines(s)),
        Err(e) => Err(decode_error(&bytes, &e)),
    }
}

/// What `open(path, encoding='utf-8', errors='replace').read(limit)` gives: the first LIMIT characters, bad bytes
/// each a U+FFFD, and every line end (\r\n, \r) a \n.
pub fn read_replace(path: &str, limit: usize) -> std::io::Result<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut b = Vec::new();
    f.by_ref()
        .take((limit as u64) * 4 + 1)
        .read_to_end(&mut b)?;
    let text = String::from_utf8_lossy(&b);
    let mut out = String::new();
    let mut n = 0;
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        if n == limit {
            break;
        }
        if c == '\r' {
            if it.peek() == Some(&'\n') {
                it.next();
            }
            out.push('\n');
        } else {
            out.push(c);
        }
        n += 1;
    }
    Ok(out)
}

/// `f.readline(limit)` of a file opened as bytes: through the next newline, or LIMIT bytes, or to the end.
pub fn readline(r: &mut impl BufRead, limit: usize) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    while out.len() < limit {
        let buf = r.fill_buf()?;
        if buf.is_empty() {
            break;
        }
        let take = &buf[..buf.len().min(limit - out.len())];
        if let Some(i) = take.iter().position(|b| *b == b'\n') {
            out.extend_from_slice(&take[..=i]);
            r.consume(i + 1);
            return Ok(out);
        }
        let n = take.len();
        out.extend_from_slice(take);
        r.consume(n);
    }
    Ok(out)
}

/// A file opened as text, read as Python's `TextIOWrapper` reads it: 8 KiB at a time, each piece decoded as UTF-8 as
/// it comes (a byte that is no UTF-8 is an error as soon as its piece is read, though the words asked for lie before
/// it; a character cut short at the end of the file, once more is wanted), line ends (`\r\n`, `\r`) made `\n`. An
/// error of decoding is `InvalidData`; any other is the file's.
pub struct TextFile {
    f: File,
    text: String,
    at: usize,
    raw: Vec<u8>,
    cr: bool,
}

fn undecodable() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "no UTF-8")
}

impl TextFile {
    pub fn open(path: &str) -> io::Result<Self> {
        Ok(TextFile {
            f: File::open(path)?,
            text: String::new(),
            at: 0,
            raw: vec![],
            cr: false,
        })
    }

    /// One piece read and decoded; false at the end of the file.
    fn more(&mut self) -> io::Result<bool> {
        let mut buf = [0u8; 8192];
        let n = loop {
            match self.f.read(&mut buf) {
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                r => break r?,
            }
        };
        if n == 0 {
            if !self.raw.is_empty() {
                return Err(undecodable());
            }
            if self.cr {
                self.text.push('\n');
                self.cr = false;
            }
            return Ok(false);
        }
        self.raw.extend_from_slice(&buf[..n]);
        let ok = match std::str::from_utf8(&self.raw) {
            Ok(t) => t.len(),
            Err(e) if e.error_len().is_none() => e.valid_up_to(),
            Err(_) => return Err(undecodable()),
        };
        let mut t = String::with_capacity(ok + 1);
        if self.cr && ok > 0 {
            t.push('\r');
            self.cr = false;
        }
        t.push_str(std::str::from_utf8(&self.raw[..ok]).map_err(|_| undecodable())?);
        if t.ends_with('\r') {
            t.pop();
            self.cr = true;
        }
        self.text
            .push_str(&t.replace("\r\n", "\n").replace('\r', "\n"));
        self.raw.drain(..ok);
        Ok(true)
    }

    /// `f.readline()`: one line with its `\n`, None at the end.
    pub fn readline(&mut self) -> io::Result<Option<String>> {
        loop {
            if let Some(i) = self.text[self.at..].find('\n') {
                let line = self.text[self.at..self.at + i + 1].to_owned();
                self.at += i + 1;
                return Ok(Some(line));
            }
            if !self.more()? && !self.text[self.at..].contains('\n') {
                let rest = self.text[self.at..].to_owned();
                self.at = self.text.len();
                return Ok((!rest.is_empty()).then_some(rest));
            }
        }
    }

    /// `f.read(n)`: up to N characters.
    pub fn read(&mut self, n: usize) -> io::Result<String> {
        while crate::py_len(&self.text[self.at..]) < n && self.more()? {}
        let out = head(&self.text[self.at..], n).to_owned();
        self.at += out.len();
        Ok(out)
    }
}

// ---------- os and shutil ----------

fn cstr(p: &str) -> io::Result<CString> {
    CString::new(p).map_err(|_| io::Error::from_raw_os_error(libc::EINVAL))
}

fn errno() -> io::Error {
    io::Error::last_os_error()
}

// ---------- os.walk(top) (top-down, links not followed, what cannot be read passed over) ----------

/// One folder of a walk: its path, the names in it that are folders (a link to a folder among them, as `os.walk` has
/// it), and the rest.
pub struct Walked {
    pub dir: String,
    pub dirs: Vec<String>,
    pub names: Vec<String>,
}

/// `os.walk(top)`: each folder before those inside it, in the order the system lists them; a link to a folder is
/// listed among the folders but not gone into.
pub fn walk(top: &str) -> Vec<Walked> {
    let mut out = Vec::new();
    walk_into(top, &mut out);
    out
}

fn walk_into(top: &str, out: &mut Vec<Walked>) {
    let Ok(rd) = fs::read_dir(top) else {
        return;
    };
    let (mut dirs, mut names) = (Vec::new(), Vec::new());
    for e in rd.flatten() {
        let name = String::from_utf8_lossy(e.file_name().as_bytes()).into_owned();
        let is_dir = match e.file_type() {
            Ok(t) if t.is_symlink() => fs::metadata(e.path()).is_ok_and(|m| m.is_dir()),
            Ok(t) => t.is_dir(),
            Err(_) => false,
        };
        if is_dir {
            dirs.push(name)
        } else {
            names.push(name)
        }
    }
    out.push(Walked {
        dir: top.to_string(),
        dirs: dirs.clone(),
        names,
    });
    for d in dirs {
        let p = pjoin(top, &d);
        if !fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_symlink()) {
            walk_into(&p, out);
        }
    }
}

// ---------- shutil.rmtree(path, ignore_errors=True) ----------

/// `shutil.rmtree(path, ignore_errors=True)`: a folder and all in it, as far as each can be removed; a link (to a
/// folder or not) is not followed, and one given as PATH is left as it is.
pub fn rmtree(p: &Path) {
    let Ok(m) = fs::symlink_metadata(p) else {
        return;
    };
    if !m.is_dir() {
        return;
    }
    if let Ok(rd) = fs::read_dir(p) {
        for e in rd.flatten() {
            let q = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                rmtree(&q);
            } else {
                let _ = fs::remove_file(&q);
            }
        }
    }
    let _ = fs::remove_dir(p);
}

// ---------- shutil.copytree(src, dst, symlinks=True, ignore=…), copy2, copystat ----------

/// What a copy gives when it fails, as shutil raises it: one `OSError`, or `shutil.Error` with each (source,
/// destination, why) that failed.
#[derive(Debug)]
pub enum CopyError {
    Os(String),
    Many(Vec<(String, String, String)>),
}

impl std::fmt::Display for CopyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CopyError::Os(s) => f.write_str(s),
            CopyError::Many(v) => write!(
                f,
                "[{}]",
                v.iter()
                    .map(|(a, b, c)| format!("({}, {}, {})", repr_str(a), repr_str(b), repr_str(c)))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }
}

/// The stat of a path, followed through links or not.
fn stat_of(p: &str, follow: bool) -> io::Result<libc::stat> {
    let c = cstr(p)?;
    // SAFETY: stat / lstat write into the struct given.
    unsafe {
        let mut st: libc::stat = std::mem::zeroed();
        let rc = if follow {
            libc::stat(c.as_ptr(), &mut st)
        } else {
            libc::lstat(c.as_ptr(), &mut st)
        };
        if rc == 0 { Ok(st) } else { Err(errno()) }
    }
}

/// `os.utime(dst, ns=(atime_ns, mtime_ns), follow_symlinks=FOLLOW)`.
fn utime(dst: &str, st: &libc::stat, follow: bool) -> io::Result<()> {
    let c = cstr(dst)?;
    let times = [
        libc::timespec {
            tv_sec: st.st_atime,
            tv_nsec: st.st_atime_nsec as _,
        },
        libc::timespec {
            tv_sec: st.st_mtime,
            tv_nsec: st.st_mtime_nsec as _,
        },
    ];
    let flags = if follow { 0 } else { libc::AT_SYMLINK_NOFOLLOW };
    // SAFETY: utimensat reads the two times given.
    if unsafe { libc::utimensat(libc::AT_FDCWD, c.as_ptr(), times.as_ptr(), flags) } == 0 {
        Ok(())
    } else {
        Err(errno())
    }
}

/// `_copyxattr(src, dst)`: Linux's extended attributes, as Python copies them (what the file system does not hold,
/// or may not be set, passed over).
#[cfg(target_os = "linux")]
fn copyxattr(src: &str, dst: &str) -> Result<(), String> {
    let (s, d) = (
        cstr(src).map_err(|e| os_error(&e, Some(src)))?,
        cstr(dst).map_err(|e| os_error(&e, Some(dst)))?,
    );
    let passable = |e: &io::Error, also_perm: bool| {
        matches!(
            e.raw_os_error(),
            Some(libc::ENOTSUP | libc::ENODATA | libc::EINVAL)
        ) || (also_perm && e.raw_os_error() == Some(libc::EPERM))
    };
    // SAFETY: each call reads the strings given and writes at most the length given into the buffers given.
    unsafe {
        let n = libc::listxattr(s.as_ptr(), std::ptr::null_mut(), 0);
        if n < 0 {
            let e = errno();
            return if passable(&e, false) {
                Ok(())
            } else {
                Err(os_error(&e, Some(src)))
            };
        }
        let mut list = vec![0u8; n as usize];
        let n = libc::listxattr(s.as_ptr(), list.as_mut_ptr().cast(), list.len());
        if n < 0 {
            let e = errno();
            return if passable(&e, false) {
                Ok(())
            } else {
                Err(os_error(&e, Some(src)))
            };
        }
        list.truncate(n as usize);
        for name in list.split(|b| *b == 0).filter(|x| !x.is_empty()) {
            let Ok(name) = CString::new(name) else {
                continue;
            };
            let size = libc::getxattr(s.as_ptr(), name.as_ptr(), std::ptr::null_mut(), 0);
            let got = if size < 0 {
                Err(errno())
            } else {
                let mut v = vec![0u8; size as usize];
                let n = libc::getxattr(s.as_ptr(), name.as_ptr(), v.as_mut_ptr().cast(), v.len());
                if n < 0 {
                    Err(errno())
                } else {
                    v.truncate(n as usize);
                    Ok(v)
                }
            };
            let v = match got {
                Ok(v) => v,
                Err(e) if passable(&e, true) => continue,
                Err(e) => return Err(os_error(&e, Some(src))),
            };
            if libc::setxattr(d.as_ptr(), name.as_ptr(), v.as_ptr().cast(), v.len(), 0) != 0 {
                let e = errno();
                if !passable(&e, true) {
                    return Err(os_error(&e, Some(dst)));
                }
            }
        }
    }
    Ok(())
}

/// `shutil.copystat(src, dst)`: times, extended attributes (Linux), mode bits and (macOS) flags, from SRC to DST.
fn copystat(src: &str, dst: &str) -> Result<(), String> {
    let st = stat_of(src, true).map_err(|e| os_error(&e, Some(src)))?;
    utime(dst, &st, true).map_err(|e| os_error(&e, Some(dst)))?;
    #[cfg(target_os = "linux")]
    copyxattr(src, dst)?;
    fs::set_permissions(
        dst,
        std::os::unix::fs::PermissionsExt::from_mode(st.st_mode as u32 & 0o7777),
    )
    .map_err(|e| os_error(&e, Some(dst)))?;
    #[cfg(target_os = "macos")]
    {
        let c = cstr(dst).map_err(|e| os_error(&e, Some(dst)))?;
        // SAFETY: chflags reads the path given.
        if unsafe { libc::chflags(c.as_ptr(), st.st_flags as _) } != 0 {
            let e = errno();
            if !matches!(e.raw_os_error(), Some(libc::EOPNOTSUPP | libc::ENOTSUP)) {
                return Err(os_error(&e, Some(dst)));
            }
        }
    }
    Ok(())
}

/// `shutil.copy2(src, dst)`: the bytes (never from a named pipe, which would wait for a writer), then `copystat`.
fn copy2(src: &str, dst: &str) -> Result<(), String> {
    for f in [src, dst] {
        if let Ok(st) = stat_of(f, true)
            && st.st_mode & libc::S_IFMT == libc::S_IFIFO
        {
            return Err(format!("`{f}` is a named pipe"));
        }
    }
    let mut from = File::open(src).map_err(|e| os_error(&e, Some(src)))?;
    let mut to = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o666)
        .open(dst)
        .map_err(|e| os_error(&e, Some(dst)))?;
    io::copy(&mut from, &mut to).map_err(|e| os_error(&e, Some(src)))?;
    drop(to);
    copystat(src, dst)
}

/// `os.makedirs(dst)` (it must not be there yet).
fn makedirs_new(dst: &str) -> Result<(), String> {
    if let Some(parent) = Path::new(dst)
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(|e| os_error(&e, Some(&parent.to_string_lossy())))?;
    }
    fs::create_dir(dst).map_err(|e| os_error(&e, Some(dst)))
}

/// `shutil.copytree(src, dst, symlinks=True, ignore=…)`: DST made, everything in SRC copied into it (a link as a
/// link) but the names IGNORE leaves out, what failed gathered and given at the end.
pub fn copytree(src: &str, dst: &str, ignore: &dyn Fn(&str) -> bool) -> Result<(), CopyError> {
    let entries: Vec<fs::DirEntry> = fs::read_dir(src)
        .map_err(|e| CopyError::Os(os_error(&e, Some(src))))?
        .filter_map(|e| e.ok())
        .collect();
    makedirs_new(dst).map_err(CopyError::Os)?;
    let mut errors = Vec::new();
    for e in entries {
        let name = String::from_utf8_lossy(e.file_name().as_bytes()).into_owned();
        if ignore(&name) {
            continue;
        }
        let (from, to) = (pjoin(src, &name), pjoin(dst, &name));
        let kind = e.file_type();
        let got = if kind.as_ref().is_ok_and(|t| t.is_symlink()) {
            copy_link(&from, &to).map_err(CopyError::Os)
        } else if kind.as_ref().is_ok_and(|t| t.is_dir()) {
            copytree(&from, &to, ignore)
        } else {
            copy2(&from, &to).map_err(CopyError::Os)
        };
        match got {
            Ok(()) => {}
            Err(CopyError::Many(v)) => errors.extend(v),
            Err(CopyError::Os(why)) => errors.push((from, to, why)),
        }
    }
    if let Err(why) = copystat(src, dst) {
        errors.push((src.to_string(), dst.to_string(), why));
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(CopyError::Many(errors))
    }
}

/// A link copied as a link, with its own times.
fn copy_link(from: &str, to: &str) -> Result<(), String> {
    let target = fs::read_link(from).map_err(|e| os_error(&e, Some(from)))?;
    std::os::unix::fs::symlink(&target, to).map_err(|e| match e.raw_os_error() {
        Some(n) => format!(
            "[Errno {n}] {}: {} -> {}",
            strerror(n),
            repr_str(&target.to_string_lossy()),
            repr_str(to)
        ),
        None => e.to_string(),
    })?;
    let st = stat_of(from, false).map_err(|e| os_error(&e, Some(from)))?;
    utime(to, &st, false).map_err(|e| os_error(&e, Some(to)))
}

/// `os.chmod(path, mode)`.
pub fn chmod(p: &str, mode: u32) -> io::Result<()> {
    fs::set_permissions(p, std::os::unix::fs::PermissionsExt::from_mode(mode))
}

/// `os.stat(p).st_mtime_ns`.
pub fn mtime_ns(m: &fs::Metadata) -> i64 {
    m.mtime()
        .saturating_mul(1_000_000_000)
        .saturating_add(m.mtime_nsec())
}

// ---------- tempfile.TemporaryFile() ----------

/// `tempfile.TemporaryFile()`: a file of this process's alone, in the folder for such files, with no name left on
/// the disk.
pub fn temporary_file() -> io::Result<File> {
    let dir: PathBuf = std::env::temp_dir();
    for _ in 0..100 {
        let mut b = [0u8; 8];
        getrandom::fill(&mut b).map_err(|e| io::Error::other(e.to_string()))?;
        let name = dir.join(format!(
            "tmp{}",
            b.iter().map(|x| format!("{x:02x}")).collect::<String>()
        ));
        match fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&name)
        {
            Ok(f) => {
                fs::remove_file(&name)?;
                return Ok(f);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::from_raw_os_error(libc::EEXIST))
}

/// A file's time of change as Python's `st_mtime` has it: seconds plus nanoseconds times 1e-9.
pub fn mtime(m: &fs::Metadata) -> f64 {
    m.mtime() as f64 + m.mtime_nsec() as f64 * 1e-9
}

#[cfg(test)]
mod tests {
    use crate::py::*;
    use std::fs;
    use std::os::unix::fs::MetadataExt;
    use std::path::Path;

    /// What `ignore_patterns('__pycache__', '.git', '.DS_Store', '*.pyc')` leaves out (as the add-ons copy theirs).
    fn ignored(name: &str) -> bool {
        matches!(name, "__pycache__" | ".git" | ".DS_Store") || name.ends_with(".pyc")
    }

    #[test]
    fn a_text_file_as_python_reads_one() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("t").to_str().unwrap().to_owned();
        let mut big = "x".repeat(8191).into_bytes();
        big.extend_from_slice(b"\r\nnext\rlast");
        fs::write(&p, &big).unwrap();
        let mut f = TextFile::open(&p).unwrap();
        assert_eq!(f.readline().unwrap().unwrap().len(), 8192); // (a \r at the end of a piece waits for the next)
        assert_eq!(f.readline().unwrap().as_deref(), Some("next\n"));
        assert_eq!(f.readline().unwrap().as_deref(), Some("last"));
        assert_eq!(f.readline().unwrap(), None);
        // a byte that is no UTF-8 fails the first line already, when it is in the same piece
        fs::write(&p, b"{\"a\": 1}\n\xff\n").unwrap();
        assert!(TextFile::open(&p).unwrap().readline().is_err());
        let mut late = b"{\"a\": 1}\n".to_vec();
        late.extend(std::iter::repeat_n(b'y', 9000));
        late.push(0xff);
        fs::write(&p, &late).unwrap();
        let mut f = TextFile::open(&p).unwrap();
        assert_eq!(f.readline().unwrap().as_deref(), Some("{\"a\": 1}\n"));
        assert!(f.readline().is_err());
        fs::write(&p, "一二三\r\n四").unwrap();
        assert_eq!(TextFile::open(&p).unwrap().read(4).unwrap(), "一二三\n");
    }

    #[test]
    fn a_text_file_reads_its_line_ends_as_one() {
        assert_eq!(newlines("a\r\nb\rc\r\r\nd\n"), "a\nb\nc\n\nd\n");
        assert_eq!(tail("一二三四", 2), "三四");
        assert_eq!(tail("ab", 5), "ab");
        assert_eq!(split(" a\u{3000}b\x1c c "), vec!["a", "b", "c"]);
    }

    #[test]
    fn a_temporary_file_leaves_no_name() {
        use std::io::{Read, Seek, Write};
        let mut f = temporary_file().unwrap();
        f.write_all(b"abc").unwrap();
        f.rewind().unwrap();
        let mut s = String::new();
        f.read_to_string(&mut s).unwrap();
        assert_eq!(s, "abc");
    }

    #[test]
    fn a_tree_is_copied_with_its_modes_and_times_and_removed() {
        let t = tempfile::tempdir().unwrap();
        let src = t.path().join("src");
        fs::create_dir_all(src.join("sub/__pycache__")).unwrap();
        fs::write(src.join("run.py"), "x").unwrap();
        fs::write(src.join("a.pyc"), "x").unwrap();
        fs::write(src.join("sub/b"), "yy").unwrap();
        chmod(&src.join("run.py").to_string_lossy(), 0o751).unwrap();
        let dst = t.path().join("dst");
        copytree(&src.to_string_lossy(), &dst.to_string_lossy(), &ignored).unwrap();
        let m = |p: &Path| fs::metadata(p).unwrap();
        assert_eq!(m(&dst.join("run.py")).mode() & 0o7777, 0o751);
        assert_eq!(
            mtime_ns(&m(&dst.join("sub/b"))),
            mtime_ns(&m(&src.join("sub/b")))
        );
        assert!(!dst.join("a.pyc").exists() && !dst.join("sub/__pycache__").exists());
        assert_eq!(fs::read_to_string(dst.join("sub/b")).unwrap(), "yy");
        std::os::unix::fs::symlink(&src, dst.join("sub/link")).unwrap();
        rmtree(&dst);
        assert!(!dst.exists());
        assert!(src.join("run.py").exists()); // (a link is not followed)
    }
}
