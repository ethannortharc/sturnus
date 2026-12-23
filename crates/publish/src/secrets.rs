//! The small credential layer: a name → where its secret is kept. No password vault (the person has one); a thin
//! layer the deck's own code reads a secret through, general in its words so that other parts can use it later.
//!
//! A secret has a **name** (`[a-z0-9_]{1,40}`) and what is known beside it: when it was set, when it was last used
//! and by what. Where it is kept is behind one trait (`Place`), so that the macOS keychain and Vaultwarden can be
//! other places later. Step 1 has one place, **files** (`Files`): a file each, `secrets/NAME` in a folder beside the
//! deck's settings (the folder 0700, a file 0600), what is known beside it in `secrets/.NAME.about`; written whole to a
//! name of its own and renamed into place, read without following a link and judged by what was opened (`fstat`: a
//! plain file of this user's), as `sturnus_apps::keys` keeps the apps' keys.
//!
//! A secret's value is nowhere else: not in the record, an answer of `/api/publish`, a log line, an error, an event,
//! mail, a session's environment or prompt. It is set by the person (on the page, or `sturnus secret set NAME` at this
//! machine's command line), never by a session (`amail` has no word that sets or reads one), and used only by the
//! deck's own code (step 1: the YouTube fetcher, `look`).

use std::ffi::{CStr, CString};
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::PathBuf;
use std::sync::Mutex;

use serde_json::{Value, json};

/// The most a secret may be (bytes), and the most a file beside it may be.
pub const VALUE_MOST: usize = 4096;
/// The least a secret may be (characters): a shorter one could not be told apart in an error from the words around
/// it, and would be shown there (`fault_kept` hides one of this length and longer).
pub const VALUE_LEAST: usize = 8;
const FILE_MOST: u64 = 8192;
/// Characters of what used one, kept.
const BY_MOST: usize = 80;

/// Whether NAME may name a secret: small letters, digits and `_`, 1 to 40 of them.
pub fn a_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 40
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// A secret's value as it is kept: one line, no control character, its ends trimmed, at most `VALUE_MOST` bytes.
/// None for anything else (or nothing).
pub fn a_value(v: &str) -> Option<String> {
    let v = v.trim();
    (!v.is_empty() && v.len() <= VALUE_MOST && !v.chars().any(|c| c.is_control()))
        .then(|| v.to_string())
}
/// What `Secrets::set` asks of NAME and VALUE before anything is kept: the value as it would be kept, or why not, in
/// the person's language and never with the value in it. For a part that has more to save than the secret, and
/// judges all of it before it keeps any.
pub fn judged(name: &str, value: &str) -> Result<String, String> {
    if !a_name(name) {
        return Err(sturnus_base::tx(
            "名字只能用小写字母、数字和 _，最多 40 个",
            "A name is small letters, digits and _, 40 at most",
        )
        .to_string());
    }
    let Some(v) = a_value(value) else {
        return Err(sturnus_base::tx(
            "密钥是一行字，最多 4096 个字节",
            "A secret is one line of at most 4096 bytes",
        )
        .to_string());
    };
    if v.chars().count() < VALUE_LEAST {
        return Err(sturnus_base::tx(
            "密钥至少 8 个字符：更短的在出错信息里没法和旁边的字分开，就藏不住",
            "A secret is 8 characters at least: a shorter one could not be told apart in an error, and so not hidden",
        )
        .to_string());
    }
    Ok(v)
}

/// The folder of the secrets kept as files: `secrets` beside the deck's settings.
pub fn folder() -> PathBuf {
    sturnus_base::paths::conf()
        .parent()
        .map(|p| p.join("secrets"))
        .unwrap_or_else(|| PathBuf::from("secrets"))
}

/// What is known of a secret beside it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    pub set: f64,
    pub used: f64,
    pub by: String,
}

/// A secret as it is listed: its name and what is known beside it, never its value.
#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    pub name: String,
    pub about: About,
}

/// Where secrets are kept.
pub trait Place: Send + Sync {
    /// Where, in words (shown to the person).
    fn kept_where(&self) -> String;
    fn names(&self) -> std::io::Result<Vec<String>>;
    fn read(&self, name: &str) -> std::io::Result<Option<String>>;
    fn write(&self, name: &str, value: &str) -> std::io::Result<()>;
    /// Whether there was one to take away.
    fn remove(&self, name: &str) -> std::io::Result<bool>;
    fn about(&self, name: &str) -> About;
    fn about_put(&self, name: &str, about: &About) -> std::io::Result<()>;
}

/// The secrets, wherever they are kept.
pub struct Secrets {
    pub place: Box<dyn Place>,
}

impl Secrets {
    /// The secrets kept as files in the folder DIR.
    pub fn files(dir: PathBuf) -> Secrets {
        Secrets {
            place: Box::new(Files { dir }),
        }
    }

    pub fn kept_where(&self) -> String {
        self.place.kept_where()
    }

    /// Every secret kept, by its name: the names and what is known beside them.
    pub fn list(&self) -> Vec<Known> {
        let mut names = self.place.names().unwrap_or_default();
        names.sort();
        names
            .into_iter()
            .filter(|n| a_name(n))
            .map(|name| Known {
                about: self.place.about(&name),
                name,
            })
            .collect()
    }

    pub fn has(&self, name: &str) -> bool {
        a_name(name) && self.place.read(name).ok().flatten().is_some()
    }

    /// VALUE kept as the secret NAME (at NOW). Why not, in the person's language: never with the value in it.
    pub fn set(&self, name: &str, value: &str, now: f64) -> Result<(), String> {
        let v = judged(name, value)?;
        self.place
            .write(name, &v)
            .map_err(|e| said_io(&e, sturnus_base::tx("没能保存", "It could not be kept")))?;
        let _ = self.place.about_put(
            name,
            &About {
                set: now,
                ..About::default()
            },
        );
        Ok(())
    }

    /// The secret NAME, for the deck's own code BY (what uses it, kept beside it with NOW). None when there is none.
    pub fn get(&self, name: &str, by: &str, now: f64) -> Option<String> {
        if !a_name(name) {
            return None;
        }
        let v = self.place.read(name).ok().flatten()?;
        let mut about = self.place.about(name);
        about.used = now;
        about.by = sturnus_base::py_slice(by, 0, BY_MOST).to_string();
        let _ = self.place.about_put(name, &about);
        Some(v)
    }

    /// The secret NAME as it is kept, looked at by the part that keeps it (to tell what it holds, for a page's
    /// view): not a use of it, so nothing is noted.
    pub fn peek(&self, name: &str) -> Option<String> {
        if !a_name(name) {
            return None;
        }
        self.place.read(name).ok().flatten()
    }

    /// The secret NAME taken away: whether there was one. Why not, never with the value in it.
    pub fn drop(&self, name: &str) -> Result<bool, String> {
        if !a_name(name) {
            return Ok(false);
        }
        self.place.remove(name).map_err(|e| {
            said_io(
                &e,
                sturnus_base::tx("没能删掉", "It could not be taken away"),
            )
        })
    }

    /// The secrets as the page is given them: names and what is known, never a value.
    pub fn view(&self) -> Value {
        json!(
            self.list()
                .iter()
                .map(|k| json!({"name": k.name, "set": k.about.set, "used": k.about.used, "by": k.about.by}))
                .collect::<Vec<_>>()
        )
    }
}

/// An error of the system's, said with HEAD: by its kind only (a path or a value is never in it).
fn said_io(e: &std::io::Error, head: &str) -> String {
    let why = match e.raw_os_error() {
        Some(libc::ELOOP) | Some(libc::EMLINK) => sturnus_base::tx(
            "那里是一个链接，不会跟着它走",
            "a link stands there, and a link is not followed",
        ),
        Some(libc::EACCES) | Some(libc::EPERM) | Some(libc::EROFS) => {
            sturnus_base::tx("没有权限写", "it may not be written")
        }
        Some(libc::ENOSPC) => sturnus_base::tx("磁盘满了", "the disk is full"),
        _ => sturnus_base::tx(
            "那里不是这个用户自己的文件或目录",
            "what is there is no file or folder of this user's own",
        ),
    };
    format!("{head}: {why}")
}

// ---------- kept as files ----------

/// Held while a secret's file is written or taken away: a deck answers several windows at one time.
static CHANGING: Mutex<()> = Mutex::new(());

/// Secrets kept as a file each in the folder `dir`.
pub struct Files {
    pub dir: PathBuf,
}

fn me() -> u32 {
    // SAFETY: geteuid cannot fail.
    unsafe { libc::geteuid() }
}

fn c_name(s: &str) -> std::io::Result<CString> {
    CString::new(s).map_err(|_| std::io::Error::other("a name with a NUL in it"))
}

/// NAME under the folder DIR is open at, opened with FLAGS (and MODE where one is made), never through a link.
fn open_in(dir: &File, name: &CStr, flags: i32, mode: libc::c_uint) -> std::io::Result<File> {
    // SAFETY: DIR is open and NAME ends in a NUL; the descriptor given back is owned by the File alone.
    let fd = unsafe {
        libc::openat(
            dir.as_raw_fd(),
            name.as_ptr(),
            flags | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NOCTTY,
            mode,
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: a descriptor just opened, which nothing else holds.
    Ok(unsafe { File::from_raw_fd(fd) })
}

impl Files {
    /// The folder, open: a folder of this user's that no link leads to, made 0700 where it is not yet (when MAKE) and
    /// closed to others where it was open. None where there is none and MAKE is not asked.
    fn open_dir(&self, make: bool) -> std::io::Result<Option<File>> {
        use std::os::unix::fs::DirBuilderExt;
        if make {
            if let Some(p) = self.dir.parent()
                && !p.as_os_str().is_empty()
            {
                std::fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(p)?;
            }
            match std::fs::DirBuilder::new().mode(0o700).create(&self.dir) {
                Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e),
                _ => {}
            }
        }
        let c = CString::new(self.dir.as_os_str().as_bytes())
            .map_err(|_| std::io::Error::other("a folder with a NUL in its name"))?;
        // SAFETY: C ends in a NUL; the descriptor given back is owned by the File alone.
        let fd = unsafe {
            libc::open(
                c.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            let e = std::io::Error::last_os_error();
            if !make && e.kind() == std::io::ErrorKind::NotFound {
                return Ok(None);
            }
            return Err(e);
        }
        // SAFETY: as above.
        let f = unsafe { File::from_raw_fd(fd) };
        let m = f.metadata()?;
        if !m.is_dir() || m.uid() != me() {
            return Err(std::io::Error::from_raw_os_error(libc::EPERM));
        }
        if m.mode() & 0o077 != 0 {
            f.set_permissions(std::fs::Permissions::from_mode(0o700))?;
        }
        Ok(Some(f))
    }

    /// The file NAME of the folder, read when it is a plain file of this user's of at most `FILE_MOST` bytes; None
    /// when there is none. An error for anything else (a link stands there, another's file, too large).
    fn read_raw(&self, name: &str) -> std::io::Result<Option<Vec<u8>>> {
        let Some(dir) = self.open_dir(false)? else {
            return Ok(None);
        };
        let mut f = match open_in(&dir, &c_name(name)?, libc::O_RDONLY | libc::O_NONBLOCK, 0) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let m = f.metadata()?;
        if !m.is_file() || m.uid() != me() || m.len() > FILE_MOST {
            return Err(std::io::Error::from_raw_os_error(libc::EPERM));
        }
        if m.mode() & 0o077 != 0 {
            let _ = f.set_permissions(std::fs::Permissions::from_mode(0o600));
        }
        let mut b = Vec::new();
        (&mut f).take(FILE_MOST + 1).read_to_end(&mut b)?;
        if b.len() as u64 > FILE_MOST {
            return Err(std::io::Error::from_raw_os_error(libc::EFBIG));
        }
        Ok(Some(b))
    }

    /// TEXT written whole as the file NAME of the folder: to a name of its own beside it (never through a link,
    /// never over what is there), then renamed into place. One at a time (`CHANGING`): two at once would write to the
    /// one name beside it, and the first would put the other's half-written file into place.
    fn write_raw(&self, name: &str, text: &str) -> std::io::Result<()> {
        let _one = CHANGING.lock().unwrap_or_else(|e| e.into_inner());
        let dir = self
            .open_dir(true)?
            .ok_or_else(|| std::io::Error::other("no folder for the secrets"))?;
        let to = c_name(name)?;
        // (a link standing in the name's place is not written over by the rename either: it is refused)
        if let Err(e) = open_in(&dir, &to, libc::O_RDONLY | libc::O_NONBLOCK, 0)
            && e.raw_os_error() == Some(libc::ELOOP)
        {
            return Err(e);
        }
        let part = c_name(&format!(".{name}.part"))?;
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
            f.write_all(text.as_bytes())?;
            f.sync_all()?;
            // SAFETY: DIR is open, both names end in a NUL; PART is the file just written.
            if unsafe {
                libc::renameat(dir.as_raw_fd(), part.as_ptr(), dir.as_raw_fd(), to.as_ptr())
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

    fn unlink(&self, name: &str) -> std::io::Result<bool> {
        let Some(dir) = self.open_dir(false)? else {
            return Ok(false);
        };
        let c = c_name(name)?;
        // SAFETY: DIR is open and C ends in a NUL; unlinkat takes away the name itself, a link too, never what it
        // leads to.
        if unsafe { libc::unlinkat(dir.as_raw_fd(), c.as_ptr(), 0) } == 0 {
            return Ok(true);
        }
        let e = std::io::Error::last_os_error();
        if e.kind() == std::io::ErrorKind::NotFound {
            Ok(false)
        } else {
            Err(e)
        }
    }
}

impl Place for Files {
    fn kept_where(&self) -> String {
        format!("{}/NAME", self.dir.display())
    }

    fn names(&self) -> std::io::Result<Vec<String>> {
        if self.open_dir(false)?.is_none() {
            return Ok(vec![]);
        }
        Ok(std::fs::read_dir(&self.dir)?
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| a_name(n))
            .collect())
    }

    fn read(&self, name: &str) -> std::io::Result<Option<String>> {
        if !a_name(name) {
            return Ok(None);
        }
        Ok(self
            .read_raw(name)?
            .and_then(|b| String::from_utf8(b).ok())
            .and_then(|t| a_value(&t)))
    }

    fn write(&self, name: &str, value: &str) -> std::io::Result<()> {
        if !a_name(name) {
            return Err(std::io::Error::other("no secret's name"));
        }
        self.write_raw(name, value)
    }

    fn remove(&self, name: &str) -> std::io::Result<bool> {
        if !a_name(name) {
            return Ok(false);
        }
        let _one = CHANGING.lock().unwrap_or_else(|e| e.into_inner());
        let had = self.unlink(name)?;
        let _ = self.unlink(&format!(".{name}.about"));
        Ok(had)
    }

    fn about(&self, name: &str) -> About {
        let v: Value = self
            .read_raw(&format!(".{name}.about"))
            .ok()
            .flatten()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or(Value::Null);
        About {
            set: v["set"].as_f64().unwrap_or(0.0),
            used: v["used"].as_f64().unwrap_or(0.0),
            by: v["by"].as_str().unwrap_or("").to_string(),
        }
    }

    fn about_put(&self, name: &str, a: &About) -> std::io::Result<()> {
        self.write_raw(
            &format!(".{name}.about"),
            &json!({"set": a.set, "used": a.used, "by": a.by}).to_string(),
        )
    }
}

// ---------- at this machine's command line ----------

const USAGE: &str = "usage: sturnus secret list
       sturnus secret set NAME        (the value read from standard input, or asked for without echo)
       sturnus secret drop NAME
A secret is a named credential the deck's own code uses (an API key a platform's numbers are read with). It is kept in
a file of its own beside the settings, for this user alone; no page, record, log or session ever shows it. A name is
small letters, digits and _.";

/// The value of a secret, read from standard input: asked for without echo where that is a terminal.
fn read_value(name: &str) -> std::io::Result<String> {
    // SAFETY: isatty only asks.
    let tty = unsafe { libc::isatty(0) } == 1;
    let mut line = String::new();
    if !tty {
        std::io::BufRead::read_line(
            &mut std::io::BufReader::new(std::io::stdin().take(VALUE_MOST as u64 + 2)),
            &mut line,
        )?;
        return Ok(line);
    }
    eprint!("the value of {name} (not shown): ");
    let _ = std::io::stderr().flush();
    // SAFETY: a termios read and written back for descriptor 0, which is a terminal.
    let mut t: libc::termios = unsafe { std::mem::zeroed() };
    let had = unsafe { libc::tcgetattr(0, &mut t) } == 0;
    let old = t;
    if had {
        t.c_lflag &= !libc::ECHO;
        // SAFETY: as above.
        unsafe { libc::tcsetattr(0, libc::TCSANOW, &t) };
    }
    let r = std::io::stdin().read_line(&mut line);
    if had {
        // SAFETY: as above.
        unsafe { libc::tcsetattr(0, libc::TCSANOW, &old) };
    }
    eprintln!();
    r.map(|_| line)
}

/// `sturnus secret ARGS` as a program: what it prints, and the code to end with.
pub fn cli(args: &[String]) -> i32 {
    let s = Secrets::files(folder());
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    sturnus_base::with_lang(Some(sturnus_base::Lang::En), || match words.as_slice() {
        ["list"] | [] => {
            let all = s.list();
            if all.is_empty() {
                println!("no secrets kept ({})", s.kept_where());
            }
            for k in all {
                let when = |t: f64| {
                    if t > 0.0 {
                        sturnus_base::py::day_text(t, true)
                    } else {
                        "never".into()
                    }
                };
                println!(
                    "{}\tset {}\tlast used {}{}",
                    k.name,
                    when(k.about.set),
                    when(k.about.used),
                    if k.about.by.is_empty() {
                        String::new()
                    } else {
                        format!(" by {}", k.about.by)
                    }
                );
            }
            0
        }
        ["set", name] => {
            if !a_name(name) {
                eprintln!("sturnus: secret set: a name is small letters, digits and _, 40 at most");
                return 2;
            }
            let v = match read_value(name) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("sturnus: secret set: nothing could be read: {e}");
                    return 1;
                }
            };
            match s.set(name, &v, sturnus_base::now()) {
                Ok(()) => {
                    println!("kept: {name}");
                    0
                }
                Err(why) => {
                    eprintln!("sturnus: secret set: {why}");
                    1
                }
            }
        }
        ["drop", name] => match s.drop(name) {
            Ok(true) => {
                println!("taken away: {name}");
                0
            }
            Ok(false) => {
                println!("no secret {name}");
                1
            }
            Err(why) => {
                eprintln!("sturnus: secret drop: {why}");
                1
            }
        },
        ["help" | "-h" | "--help", ..] => {
            println!("{USAGE}");
            0
        }
        _ => {
            eprintln!("{USAGE}");
            2
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_values_have_their_shape() {
        assert!(a_name("youtube_api_key") && a_name("a1"));
        for bad in ["", "A", "a-b", "a.b", "../x", &"a".repeat(41)] {
            assert!(!a_name(bad), "{bad}");
        }
        assert_eq!(a_value("  k \n").as_deref(), Some("k"));
        assert_eq!(a_value("a\nb"), None);
        assert_eq!(a_value(""), None);
    }
}
