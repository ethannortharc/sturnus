//! Files git ignores, brought from a repository's main checkout into a worktree just made of it (`.worktreeinclude`).
//!
//! A worktree is a bare checkout: what git ignores (`.env`, local settings, installed dependencies) is not in it, and
//! an agent's first minutes there go to finding that out, or a check fails for a reason that has nothing to do with
//! the work. The file `.worktreeinclude` at the top of the main checkout (the repository's first working tree), in
//! `.gitignore`'s words, says what to bring. Claude Code reads the same file, as other tools do, and its rule is kept
//! so that one file serves them all: a file of the main checkout is brought over when a pattern of the file matches
//! it **and** git ignores it there. A tracked file never is: the worktree has its own. git does the matching, not a
//! matcher of ours: `ls-files --others --ignored --exclude-from` for what the patterns match among the files git does
//! not track, then `check-ignore --stdin` for which of those the repository itself ignores.
//!
//! Bounded, and told: at most `FILES` files and `BYTES` bytes, and `SECONDS` for git and the copying together (a
//! pattern can name a whole tree of installed dependencies). What is left out is counted, with why (`Carried::words`).
//! Nothing here stops a worktree from being made or used: what went wrong is said, and that is all.
//!
//! Shallow first, whatever the size of a tree the patterns name: git is asked first with a folder all of whose content
//! the patterns name kept whole (`--directory`: one name ending in `/`, `node_modules/`, git going no further into
//! it), which is small and quick whatever the trees hold. The plain files of that listing are brought first, then the
//! folders it named are opened one after another, each with a listing of its own (`-- FOLDER/`, the name taken as it
//! is: `--literal-pathspecs`); both in the order of their depth, then of their names, so that the few at the top this
//! is for (`.env`, a local setting) come before a deep tree, whatever is cut at the bounds. Once a bound is reached no
//! more folders are opened: the ones left are said as folders. What one listing gives is kept up to `LISTED_BYTES`,
//! whole names only and the shallowest of them (`Names`); that there were more is said. Opened so, a folder gives what
//! the plain listing gives under it, name for name (a folder with one tracked file in it is never kept whole; an
//! empty one gives nothing); `--no-empty-directory` is not used, as it leaves out files of the plain listing.
//!
//! `check-ignore` is asked in batches of `BATCH` bytes of names at most, so that what it writes back can never pass
//! that bound, and the files of each batch are brought before the next is asked: a batch git fails on stops the
//! bringing over with what was brought before it, and says so. A name that begins with `:` would be read by git as
//! pathspec magic (`:!draft` refused, `:x` taken for `x`); it is given as `./NAME`, which git reads as that very path
//! and writes back as it was given. A name with `*`, `?`, `[` or `\` in it git reads as a pattern, and before it asks
//! its ignore files it holds that pattern against the files it tracks: `*` or `x*y` beside a tracked `xQy` was taken
//! for tracked and never answered. Such names are asked without the index (`--no-index`): they are files git does
//! not track (`ls-files --others` listed them), so the index has nothing to say of them, and git then answers for the
//! name as the path it is. (Written with a backslash before each such sign, they are not answered either: git holds
//! its ignore files against the name as written, backslashes and all.)
//!
//! What is read and what is written are held to the two folders, whatever the patterns or the links say:
//!
//! - **Nothing outside the main checkout is read.** `.worktreeinclude` is opened as a plain file of the checkout's
//!   own, never through a link. Each file is reached from the checkout's top one folder at a time, each opened from
//!   the one before it without following a link (`openat` with `O_DIRECTORY | O_NOFOLLOW`), so that a link on the
//!   way, there before or put there while this runs, ends the way instead of leading out. The file itself is looked
//!   at as it is (`fstatat` with `AT_SYMLINK_NOFOLLOW`): a link is copied as a link (what it says, `readlinkat`), and
//!   never read through; a plain file is opened with `O_NOFOLLOW` and looked at again once open.
//! - **Nothing outside the new worktree is written.** The same from the worktree's top: each folder on the way opened
//!   without following a link (a link there, one the worktree's branch tracks among them, ends the way), and made
//!   where there is none; the file made only where nothing is (`O_CREAT | O_EXCL | O_NOFOLLOW`, `symlinkat`), so that
//!   what is there, tracked in the worktree or put there before, is left as it is. A name with `..`, an empty part or
//!   `.git` at its head is never taken.
//!
//! git is run as the deck's other readings run it (`--no-optional-locks`, no file-system monitor, nothing fetched for
//! a partial clone, no replacement objects), each command within what is left of the time.

use std::ffi::CString;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// The file at the top of the main checkout that names what to bring.
pub const INCLUDE: &str = ".worktreeinclude";
/// Files brought over at most, into one worktree.
pub const FILES: usize = 2000;
/// Bytes brought over at most, into one worktree (100 MB).
pub const BYTES: u64 = 100 * 1024 * 1024;
/// Seconds for git and the copying together.
pub const SECONDS: f64 = 30.0;
/// The largest `.worktreeinclude` that is read.
pub const INCLUDE_BYTES: u64 = 64 * 1024;
/// Seconds one git command may take, at most (within what is left of `SECONDS`).
const EACH: f64 = 20.0;
/// What is kept of one listing of git's, in bytes of names: the shallowest names, the rest said to be there.
const LISTED_BYTES: usize = 16 * 1024 * 1024;
/// Bytes of names asked of one `check-ignore` at most (it writes back some of them: never more than `LISTED_BYTES`).
pub const BATCH: usize = 1024 * 1024;

/// What git is told besides, as the deck's readings tell it (`package::facts::AS_STORED`): to fetch nothing a partial
/// clone left with its remote, to use no transport, to take no replacement object; and to take no lock it can do
/// without.
const AS_STORED: [(&str, &str); 4] = [
    ("GIT_NO_LAZY_FETCH", "1"),
    ("GIT_ALLOW_PROTOCOL", ""),
    ("GIT_NO_REPLACE_OBJECTS", "1"),
    ("GIT_OPTIONAL_LOCKS", "0"),
];

/// The bounds of one bringing over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub files: usize,
    pub bytes: u64,
    pub seconds: f64,
    /// Bytes of names asked of git at once (`BATCH`; a test makes it small to see the batches).
    pub batch: usize,
}

/// The bounds every worktree is held to.
pub const BOUNDS: Bounds = Bounds {
    files: FILES,
    bytes: BYTES,
    seconds: SECONDS,
    batch: BATCH,
};

/// Why a file was left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Left {
    /// Past the bound of files.
    Files,
    /// It would have passed the bound of bytes.
    Bytes,
    /// The time was over before it was reached.
    Time,
    /// Something is at its place in the worktree already (tracked there, or put there before): left as it is.
    There,
    /// The way to it, in the main checkout or in the worktree, goes through a link or a thing that is no folder, or its
    /// name would lead out of either.
    Out,
    /// Not a plain file nor a link (a pipe, a socket, a device).
    Odd,
    /// It could not be read, or not written.
    Failed,
}

/// Why the bringing over stopped before its end: with nothing brought, or after what was brought before it.
#[derive(Clone, Debug, PartialEq)]
pub enum Failed {
    /// `.worktreeinclude` could not be read (the system's words).
    Unread(String),
    /// `.worktreeinclude` is a link, or a folder, or anything but a plain file: not read.
    NotFile,
    /// `.worktreeinclude` is larger than `INCLUDE_BYTES`: not read.
    TooLarge,
    /// git could not say what to bring (its own words of what went wrong, made plain), or was not there to ask.
    Git(String),
    /// git did not answer within the time: the seconds of the bound that struck (one git command's, or that of all of
    /// it).
    Late(f64),
    /// The new worktree could not be opened, or a file of this process's own could not be made (the system's words).
    Here(String),
}

/// What one bringing over did.
#[derive(Clone, Debug, PartialEq)]
pub struct Carried {
    /// Files (and links) brought over.
    pub copied: usize,
    /// Their bytes.
    pub bytes: u64,
    /// What was left out: why, how many, and the first of them (its path in the checkout). A folder not opened counts
    /// as one, named as a folder (`node_modules/`), and what it holds is more (`more`).
    pub left: Vec<(Left, usize, String)>,
    /// git listed more than is kept, what was left could not all be asked about, or a folder was not opened: more were
    /// left out than are counted.
    pub more: bool,
    /// Why more were left out than are counted: past the bound of files (what git listed is more than is kept), or a
    /// bound reached before a folder was opened, or the time over before the rest could be asked about.
    pub more_why: Left,
    /// Why it stopped before its end: nothing brought over at all when `copied` is 0, else the rest not.
    pub failed: Option<Failed>,
    /// The bounds it was held to.
    pub bounds: Bounds,
}

impl Carried {
    fn new(bounds: Bounds) -> Carried {
        Carried {
            copied: 0,
            bytes: 0,
            left: Vec::new(),
            more: false,
            more_why: Left::Files,
            failed: None,
            bounds,
        }
    }

    fn failed(bounds: Bounds, why: Failed) -> Carried {
        Carried {
            failed: Some(why),
            ..Carried::new(bounds)
        }
    }

    fn leave(&mut self, why: Left, name: &[u8], n: usize) {
        if n == 0 {
            return;
        }
        match self.left.iter_mut().find(|(w, _, _)| *w == why) {
            Some(row) => row.1 += n,
            None => self
                .left
                .push((why, n, String::from_utf8_lossy(name).into_owned())),
        }
    }

    /// How many were left out.
    pub fn left_out(&self) -> usize {
        self.left.iter().map(|(_, n, _)| n).sum()
    }

    /// Whether it all went as asked: nothing left out but what was there already, nothing failed.
    pub fn whole(&self) -> bool {
        self.failed.is_none() && !self.more && self.left.iter().all(|(w, _, _)| *w == Left::There)
    }

    /// What is said of it, in one line: (Chinese, English). Names in it are made plain (`plain`): a line break in a
    /// file's name does not break the line.
    pub fn words(&self) -> (String, String) {
        let b = self.bounds;
        let failed = self.failed.as_ref().map(|f| match f {
            Failed::Unread(why) => (
                format!("{INCLUDE} 读不了：{why}"),
                format!("{INCLUDE} could not be read: {why}"),
            ),
            Failed::NotFile => (
                format!("{INCLUDE} 不是一个普通文件（链接不跟过去）"),
                format!("{INCLUDE} is no plain file (a link is not followed)"),
            ),
            Failed::TooLarge => (
                format!("{INCLUDE} 超过 {} KB，没有读", INCLUDE_BYTES / 1024),
                format!(
                    "{INCLUDE} is over {} KB and was not read",
                    INCLUDE_BYTES / 1024
                ),
            ),
            Failed::Git(why) => (
                format!("git 没能列出 {INCLUDE} 要带的文件：{why}"),
                format!("git could not list the files {INCLUDE} names: {why}"),
            ),
            Failed::Late(s) => (
                format!("git {} 秒内没列完 {INCLUDE} 要带的文件", secs(*s)),
                format!(
                    "git did not list the files {INCLUDE} names within {} seconds",
                    secs(*s)
                ),
            ),
            Failed::Here(why) => (
                format!("没能把 {INCLUDE} 要带的文件放进新 worktree：{why}"),
                format!("The files {INCLUDE} names could not be put into the new worktree: {why}"),
            ),
        });
        if let Some((zh, en)) = &failed
            && self.copied == 0
            && self.left.is_empty()
        {
            return (
                format!("{zh}；git 不管的文件一个也没带过来"),
                format!("{en}; no file git ignores was brought over"),
            );
        }
        let (mut zh, mut en) = if self.copied == 0 && self.left.is_empty() && !self.more {
            (
                format!("主工作区里没有 {INCLUDE} 要带过来的、git 不管的文件"),
                format!(
                    "Nothing in the main checkout that git ignores matches {INCLUDE}: no file brought over"
                ),
            )
        } else {
            (
                format!(
                    "从主工作区带过来 {} 个 git 不管的文件（按 {INCLUDE}）",
                    self.copied
                ),
                format!(
                    "{} file{} git ignores brought over from the main checkout (as {INCLUDE} says)",
                    self.copied,
                    if self.copied == 1 { "" } else { "s" }
                ),
            )
        };
        if !self.left.is_empty() || self.more {
            let n = self.left_out();
            let (zh_n, en_n) = if self.more && n == 0 {
                ("一些".to_string(), "some".to_string())
            } else if self.more {
                (format!(" {n} 个以上"), format!("more than {n}"))
            } else {
                (format!(" {n} 个"), n.to_string())
            };
            let why = |w: Left| -> (String, String) {
                match w {
                    Left::Files => (
                        format!("超过 {} 个文件的上限", b.files),
                        format!("past the bound of {} files", b.files),
                    ),
                    Left::Bytes => (
                        format!("会超过 {} 的上限", size(b.bytes)),
                        format!("over the bound of {}", size(b.bytes)),
                    ),
                    Left::Time => (
                        format!("{} 秒内没来得及", secs(b.seconds)),
                        format!("not reached within {} seconds", secs(b.seconds)),
                    ),
                    Left::There => (
                        "新 worktree 里已经有了，没动".into(),
                        "already in the new worktree, left as they are".into(),
                    ),
                    Left::Out => (
                        "路上有链接，会带出主工作区或新 worktree".into(),
                        "behind a link that would lead out of the main checkout or the worktree"
                            .into(),
                    ),
                    Left::Odd => (
                        "不是普通文件或链接".into(),
                        "neither plain files nor links".into(),
                    ),
                    Left::Failed => (
                        "读不了或写不进去".into(),
                        "could not be read or written".into(),
                    ),
                }
            };
            let mut reasons: Vec<(String, String)> = self
                .left
                .iter()
                .map(|(w, k, _)| {
                    let (z, e) = why(*w);
                    if self.left.len() == 1 {
                        (z, e)
                    } else {
                        (format!("{k} 个{z}"), format!("{k} {e}"))
                    }
                })
                .collect();
            if self.more
                && failed.is_none()
                && !self.left.iter().any(|(w, _, _)| *w == self.more_why)
            {
                reasons.push(why(self.more_why));
            }
            let first = self
                .left
                .first()
                .map(|(_, _, f)| plain(f))
                .unwrap_or_default();
            let (zh_eg, en_eg) = if first.is_empty() {
                (String::new(), String::new())
            } else {
                (format!("（比如 {first}）"), format!(" (such as {first})"))
            };
            if !reasons.is_empty() {
                zh += &format!(
                    "；留下了{zh_n}：{}{zh_eg}",
                    reasons
                        .iter()
                        .map(|r| r.0.as_str())
                        .collect::<Vec<_>>()
                        .join("，")
                );
                en += &format!(
                    "; {en_n} left out: {}{en_eg}",
                    reasons
                        .iter()
                        .map(|r| r.1.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
        }
        if let Some((z, e)) = failed {
            // (it stopped partway: what was brought before stays)
            let mut e = e;
            if let Some(c) = e.get(..1) {
                e = c.to_lowercase() + &e[1..];
            }
            zh += &format!("；然后{z}，其余的没有带过来");
            en += &format!("; then {e}; the rest was not brought over");
        }
        // (more left at the bounds than the bounds themselves: a tree of installed dependencies, most likely)
        let at_bounds: usize = self
            .left
            .iter()
            .filter(|(w, _, _)| matches!(w, Left::Files | Left::Bytes | Left::Time))
            .map(|(_, n, _)| n)
            .sum();
        if self.more || at_bounds > b.files {
            zh += "；装好的依赖这类大目录，交给准备命令去做更好";
            en += "; a folder of dependencies is better made by the setup command";
        }
        (zh, en)
    }
}

/// A name as it is said: what would break the line or hide in it (a line break, a tab, any other control character)
/// written out as an escape, and cut to 200 characters.
pub fn plain(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_control() {
            out.extend(c.escape_debug());
        } else {
            out.push(c);
        }
    }
    if crate::py_len(&out) > 200 {
        format!("{}…", crate::py_slice(&out, 0, 200))
    } else {
        out
    }
}

/// Seconds as they are said: no point for a whole number.
fn secs(s: f64) -> String {
    if s.fract() == 0.0 {
        format!("{}", s as i64)
    } else {
        format!("{s}")
    }
}

/// Bytes as they are said: in MB from one up, in KB from one up, else in bytes.
fn size(b: u64) -> String {
    if b >= 1024 * 1024 {
        format!(
            "{} MB",
            secs((b as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0)
        )
    } else if b >= 1024 {
        format!("{} KB", secs((b as f64 / 1024.0 * 10.0).round() / 10.0))
    } else {
        format!("{b} B")
    }
}

// ---------- the worktrees made and not yet started in ----------

/// The worktrees made here that no session has been started in yet (each by its real path, with when it was made):
/// the deck runs the person's setup command before the agent of the first session it starts in one (`taken`). A team's
/// worktree for its pieces is put here by the teams, a session's own by the deck; the tree a team's check runs on never
/// is. Forgotten after an hour.
static NEW: Mutex<Vec<(String, f64)>> = Mutex::new(Vec::new());

/// How long a worktree made is taken for new, in seconds.
const NEW_FOR: f64 = 3600.0;

/// PATH is a worktree just made: the first session started in it is the first in a new worktree.
pub fn made_new(path: &str) {
    let path = crate::py::realpath(path);
    let now = crate::now();
    let mut new = NEW.lock().unwrap_or_else(|e| e.into_inner());
    new.retain(|(p, at)| *p != path && now - at < NEW_FOR);
    new.push((path, now));
}

/// Whether PATH is a worktree made here that no session has been started in yet; from now on it is not.
pub fn taken(path: &str) -> bool {
    if path.is_empty() {
        return false;
    }
    let path = crate::py::realpath(path);
    let now = crate::now();
    let mut new = NEW.lock().unwrap_or_else(|e| e.into_inner());
    new.retain(|(_, at)| now - at < NEW_FOR);
    let was = new.len();
    new.retain(|(p, _)| *p != path);
    new.len() != was
}

// ---------- bringing over ----------

/// The files of the main checkout MAIN that `.worktreeinclude` names and git ignores, brought into the new worktree
/// INTO, within `BOUNDS`. None when there is nothing to say: no `.worktreeinclude` there (or MAIN is no folder, is
/// INTO, or is a folder this process may not open: `paths::is_shut_real`).
pub fn carry(main: &str, into: &str) -> Option<Carried> {
    carry_within(main, into, BOUNDS)
}

/// `carry`, within the bounds B.
pub fn carry_within(main: &str, into: &str, b: Bounds) -> Option<Carried> {
    if main.is_empty() || into.is_empty() || crate::paths::is_shut_real(main) {
        return None;
    }
    let (main, into) = (crate::py::realpath(main), crate::py::realpath(into));
    if main == into {
        return None;
    }
    let clock = Clock {
        until: Instant::now() + Duration::try_from_secs_f64(b.seconds.max(0.0)).unwrap_or_default(),
        seconds: b.seconds,
    };
    // (the checkout's own folder: what leads to it is the person's, and is followed)
    let top = open_path(&main, libc::O_RDONLY | libc::O_DIRECTORY).ok()?;
    let patterns = match include(top.as_raw_fd()) {
        Ok(Some(p)) => p,
        Ok(None) => return None,
        Err(why) => return Some(Carried::failed(b, why)),
    };
    // (git reads the patterns from a file: a copy of what was read here, made for this one bringing over, so that git
    // reads nothing that was not read here first; an empty one names nothing)
    let tmp = match Scratch::new(&patterns) {
        Ok(t) => t,
        Err(e) => return Some(Carried::failed(b, Failed::Here(e.to_string()))),
    };
    let from = format!("--exclude-from={}", tmp.path);
    // (the top: a folder all of whose content the patterns name kept whole, as one name ending in `/`)
    let (names, cut) = match listing(&main, &from, None, &clock) {
        Ok(x) => x,
        Err(why) => return Some(Carried::failed(b, why)),
    };
    let mut run = Run {
        main: &main,
        into: &into,
        top: top.as_raw_fd(),
        dest: None,
        clock: &clock,
        out: Carried::new(b),
    };
    run.out.more = cut;
    // (a folder the patterns do not name themselves, all of whose content they name, git lists whole and goes into
    // all the same: what it holds is listed after it. Such a one is not opened again, unless the listing was cut)
    let went_in: std::collections::HashSet<Vec<u8>> = {
        let mut all: Vec<&[u8]> = names.iter().map(Vec::as_slice).collect();
        all.sort_unstable();
        all.windows(2)
            .filter(|w| w[0].ends_with(b"/") && w[1].starts_with(w[0]))
            .map(|w| w[0].to_vec())
            .collect()
    };
    let (mut folders, mut files): (Vec<Vec<u8>>, Vec<Vec<u8>>) =
        names.into_iter().partition(|n| n.ends_with(b"/"));
    folders.retain(|f| cut || !went_in.contains(f));
    // (shallow first: the few files at the top this is for, `.env` or a local setting, before a deep tree)
    files.sort_by(shallow);
    folders.sort_by(shallow);
    if !run.names(&files) {
        return Some(run.out);
    }
    // (a file of a folder whose content is all named comes both alone and in the folder's own listing: once is enough)
    let had: std::collections::HashSet<Vec<u8>> = files.into_iter().collect();
    let mut opened: Vec<Vec<u8>> = vec![];
    for (i, folder) in folders.iter().enumerate() {
        // (one in a folder opened already: what it holds came with that one)
        if opened.iter().any(|o| folder.starts_with(o)) {
            continue;
        }
        if let Some(why) = run.at_bounds() {
            // (no more folders are opened: each one left is said as a folder, and what it holds is more)
            let mut left: Vec<&Vec<u8>> = vec![];
            for f in &folders[i..] {
                if !opened
                    .iter()
                    .chain(left.iter().copied())
                    .any(|o| f.starts_with(o))
                {
                    run.out.leave(why, f, 1);
                    left.push(f);
                }
            }
            run.out.more = true;
            run.out.more_why = why;
            break;
        }
        let (mut names, cut) = match listing(&main, &from, Some(folder), &clock) {
            Ok(x) => x,
            Err(why) => {
                run.out.failed = Some(why);
                break;
            }
        };
        opened.push(folder.clone());
        if cut {
            run.out.more = true;
        }
        names.retain(|n| !had.contains(n));
        names.sort_by(shallow);
        if !run.names(&names) {
            break;
        }
    }
    drop(tmp);
    Some(run.out)
}

/// One bringing over under way: the main checkout (its path, and its top open), the new worktree (its path, its top
/// once opened), the time, and what was done.
struct Run<'a> {
    main: &'a str,
    into: &'a str,
    top: RawFd,
    dest: Option<OwnedFd>,
    clock: &'a Clock,
    out: Carried,
}

impl Run<'_> {
    /// The bound reached, if one is: no more files may be brought, the bytes are all taken, or the time is over.
    fn at_bounds(&self) -> Option<Left> {
        let b = self.out.bounds;
        if self.out.copied >= b.files {
            Some(Left::Files)
        } else if Instant::now() >= self.clock.until {
            Some(Left::Time)
        } else if self.out.bytes >= b.bytes {
            Some(Left::Bytes)
        } else {
            None
        }
    }

    /// NAMES (as `ls-files` wrote them, shallow first) brought over, those git ignores, in batches; false when the
    /// bringing over has to stop there (`out.failed` says why).
    fn names(&mut self, names: &[Vec<u8>]) -> bool {
        let b = self.out.bounds;
        let mut from = 0;
        while from < names.len() {
            if Instant::now() >= self.clock.until {
                // (the time is over: what was not asked about is not counted)
                self.out.more = true;
                self.out.more_why = Left::Time;
                return true;
            }
            let mut to = from;
            let mut size = 0;
            while to < names.len() && (to == from || size + asked_len(&names[to]) <= b.batch) {
                size += asked_len(&names[to]);
                to += 1;
            }
            // (what is still to be brought: when nothing more can be, a batch is asked only to count what is left)
            let more_to_bring = self.out.copied < b.files && Instant::now() < self.clock.until;
            let ignored = match ignored_of(self.main, &names[from..to], self.clock) {
                Ok(x) => x,
                Err(why) if more_to_bring => {
                    self.out.failed = Some(why);
                    return false;
                }
                Err(_) => {
                    self.out.more = true;
                    if Instant::now() >= self.clock.until {
                        self.out.more_why = Left::Time;
                    }
                    return true;
                }
            };
            from = to;
            for name in &ignored {
                if self.out.copied >= b.files {
                    self.out.leave(Left::Files, name, 1);
                    continue;
                }
                if Instant::now() >= self.clock.until {
                    self.out.leave(Left::Time, name, 1);
                    continue;
                }
                if self.dest.is_none() {
                    match open_path(self.into, libc::O_RDONLY | libc::O_DIRECTORY) {
                        Ok(d) => self.dest = Some(d),
                        Err(e) => {
                            self.out.failed = Some(Failed::Here(e.to_string()));
                            return false;
                        }
                    }
                }
                let to_fd = self.dest.as_ref().map_or(-1, |d| d.as_raw_fd());
                match bring(
                    self.top,
                    to_fd,
                    name,
                    b.bytes.saturating_sub(self.out.bytes),
                ) {
                    Ok(n) => {
                        self.out.copied += 1;
                        self.out.bytes += n;
                    }
                    Err(why) => self.out.leave(why, name, 1),
                }
            }
        }
        true
    }
}

/// What git ignores among the files the patterns (`--exclude-from=…`, FROM) name in the checkout MAIN: at the top with
/// a folder all of whose content they name kept whole (`--directory`), or all of them in FOLDER; whole names, the
/// shallowest kept (`Names`), and whether there were more. Or why git could not say.
fn listing(
    main: &str,
    from: &str,
    folder: Option<&[u8]>,
    clock: &Clock,
) -> Result<(Vec<Vec<u8>>, bool), Failed> {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    // (a folder's name is taken as it is, never as a pattern or as pathspec magic)
    let mut args: Vec<&OsStr> = vec![OsStr::new("--literal-pathspecs")];
    args.extend(["ls-files", "-z", "--others", "--ignored", from].map(OsStr::new));
    match folder {
        None => args.push(OsStr::new("--directory")),
        Some(f) => args.extend([OsStr::new("--"), OsStr::from_bytes(f)]),
    }
    match git(main, &args, None, clock, true) {
        Asked::Said(s) if s.code == 0 || s.cut => Ok((split0(&s.out), s.cut)),
        Asked::Said(s) => Err(Failed::Git(said(&s))),
        Asked::Late(at) => Err(Failed::Late(at)),
        Asked::Unstarted(why) => Err(Failed::Git(why)),
    }
}

/// How deep a name lies: how many folders it is in (a folder's own `/` at its end not counted).
fn depth(name: &[u8]) -> usize {
    let name = name.strip_suffix(b"/").unwrap_or(name);
    name.iter().filter(|c| **c == b'/').count()
}

/// Shallow first: by depth, then by name.
fn shallow(x: &Vec<u8>, y: &Vec<u8>) -> std::cmp::Ordering {
    depth(x).cmp(&depth(y)).then_with(|| x.cmp(y))
}

/// What a name takes of a batch, as it is asked (`./`, and the NUL after it).
fn asked_len(name: &[u8]) -> usize {
    name.len() + 3
}

/// Of NAMES (as `ls-files` wrote them), those the repository at MAIN ignores, in the order asked; or why git could not
/// say. A name that begins with `:` is given as `./NAME`: git reads that as the very path, never as pathspec magic, and
/// writes it back as it was given, which is read back to the name. A name git would read as a pattern is asked
/// without the index (`reads_as_pattern`).
fn ignored_of(main: &str, names: &[Vec<u8>], clock: &Clock) -> Result<Vec<Vec<u8>>, Failed> {
    let (plain, patterns): (Vec<&Vec<u8>>, Vec<&Vec<u8>>) =
        names.iter().partition(|n| !reads_as_pattern(n));
    let mut ignored: std::collections::HashSet<Vec<u8>> = std::collections::HashSet::new();
    for (some, no_index) in [(plain, false), (patterns, true)] {
        if !some.is_empty() {
            ignored.extend(ignored_among(main, &some, no_index, clock)?);
        }
    }
    Ok(names
        .iter()
        .filter(|n| ignored.contains(n.as_slice()))
        .cloned()
        .collect())
}

/// Whether git reads NAME as a pattern where it takes a path to look for (a pathspec): it has `*`, `?`, `[` or `\`
/// in it. Before it asks its ignore files about such a name, `check-ignore` holds it against the files it tracks, and
/// one it matches there (`*`, `x*y` beside a tracked `xQy`, `a\b` beside a tracked `ab`) it takes for tracked and does
/// not answer for.
fn reads_as_pattern(name: &[u8]) -> bool {
    name.iter().any(|c| matches!(c, b'*' | b'?' | b'[' | b'\\'))
}

/// Of NAMES, those the repository at MAIN ignores (`check-ignore`); with NO_INDEX, asked without its index: for names
/// it does not track (`ls-files --others` listed them), the index has nothing to say, and git answers for each as the
/// path it is.
fn ignored_among(
    main: &str,
    names: &[&Vec<u8>],
    no_index: bool,
    clock: &Clock,
) -> Result<Vec<Vec<u8>>, Failed> {
    use std::ffi::OsStr;
    let mut input = Vec::with_capacity(names.iter().map(|n| asked_len(n)).sum());
    for n in names {
        if n.first() == Some(&b':') {
            input.extend_from_slice(b"./");
        }
        input.extend_from_slice(n);
        input.push(0);
    }
    let mut args = vec!["check-ignore", "--stdin", "-z"];
    if no_index {
        args.push("--no-index");
    }
    let args: Vec<&OsStr> = args.into_iter().map(OsStr::new).collect();
    match git(main, &args, Some(input), clock, false) {
        // (1: none of them is ignored)
        Asked::Said(s) if !s.cut && (s.code == 0 || s.code == 1) => {
            let asked: std::collections::HashSet<&[u8]> =
                names.iter().map(|n| n.as_slice()).collect();
            Ok(split0(&s.out)
                .into_iter()
                .map(|a| match a.strip_prefix(b"./") {
                    Some(n) => n.to_vec(),
                    None => a,
                })
                .filter(|a| asked.contains(a.as_slice()))
                .collect())
        }
        Asked::Said(s) => Err(Failed::Git(said(&s))),
        Asked::Late(at) => Err(Failed::Late(at)),
        Asked::Unstarted(why) => Err(Failed::Git(why)),
    }
}

/// The patterns of `.worktreeinclude` at the checkout's top TOP, as they are written: None when there is none.
fn include(top: RawFd) -> Result<Option<Vec<u8>>, Failed> {
    let st = match stat_at(top, INCLUDE.as_bytes()) {
        Ok(st) => st,
        Err(e) if e.raw_os_error() == Some(libc::ENOENT) => return Ok(None),
        Err(e) => return Err(Failed::Unread(e.to_string())),
    };
    if kind(&st) != libc::S_IFREG as u32 {
        return Err(Failed::NotFile);
    }
    if st.st_size as u64 > INCLUDE_BYTES {
        return Err(Failed::TooLarge);
    }
    let fd = at(
        top,
        INCLUDE.as_bytes(),
        libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK,
        0,
    )
    .map_err(|e| match e.raw_os_error() {
        Some(libc::ELOOP) => Failed::NotFile,
        _ => Failed::Unread(e.to_string()),
    })?;
    // (looked at again once open: what was looked at before may have been put in its place meanwhile)
    let st = stat_fd(fd.as_raw_fd()).map_err(|e| Failed::Unread(e.to_string()))?;
    if kind(&st) != libc::S_IFREG as u32 {
        return Err(Failed::NotFile);
    }
    let mut text = Vec::new();
    std::fs::File::from(fd)
        .take(INCLUDE_BYTES + 1)
        .read_to_end(&mut text)
        .map_err(|e| Failed::Unread(e.to_string()))?;
    if text.len() as u64 > INCLUDE_BYTES {
        return Err(Failed::TooLarge);
    }
    Ok(Some(text))
}

/// The file NAME (its path in the checkout, as git wrote it) brought from the checkout whose top is open as TOP into
/// the worktree whose top is open as DEST, with at most ROOM bytes: its bytes (0 for a link), or why not.
fn bring(top: RawFd, dest: RawFd, name: &[u8], room: u64) -> Result<u64, Left> {
    if name.ends_with(b"/") {
        // (a folder git lists whole without going into it: a repository of its own, such as another worktree)
        return Err(Left::Odd);
    }
    let parts: Vec<&[u8]> = name.split(|c| *c == b'/').collect();
    if parts
        .iter()
        .any(|p| p.is_empty() || *p == b"." || *p == b"..")
        || parts[0] == b".git"
    {
        return Err(Left::Out);
    }
    let (last, folders) = parts.split_last().ok_or(Left::Out)?;
    // (one folder at a time on both sides, each opened from the one before it and never through a link)
    let (mut src, mut dst): (Option<OwnedFd>, Option<OwnedFd>) = (None, None);
    for part in folders {
        let from = src.as_ref().map_or(top, |f| f.as_raw_fd());
        let next = at(from, part, FOLDER, 0).map_err(way)?;
        let mode = stat_fd(next.as_raw_fd()).map_err(|_| Left::Failed)?.st_mode as u32;
        let to = dst.as_ref().map_or(dest, |f| f.as_raw_fd());
        let there = match at(to, part, FOLDER, 0) {
            Ok(d) => d,
            Err(e) if e.raw_os_error() == Some(libc::ENOENT) => {
                // (made as the checkout's folder is, and always the person's to go into and write in)
                let made = mkdir_at(to, part, (mode & 0o777) | 0o700);
                if let Err(e) = made
                    && e.raw_os_error() != Some(libc::EEXIST)
                {
                    return Err(Left::Failed);
                }
                at(to, part, FOLDER, 0).map_err(way)?
            }
            Err(e) => return Err(way(e)),
        };
        (src, dst) = (Some(next), Some(there));
    }
    let (from, to) = (
        src.as_ref().map_or(top, |f| f.as_raw_fd()),
        dst.as_ref().map_or(dest, |f| f.as_raw_fd()),
    );
    let st = stat_at(from, last).map_err(|_| Left::Failed)?;
    match stat_at(to, last) {
        Ok(_) => return Err(Left::There),
        Err(e) if e.raw_os_error() == Some(libc::ENOENT) => {}
        Err(_) => return Err(Left::Failed),
    }
    let k = kind(&st);
    if k == libc::S_IFLNK as u32 {
        // (a link: what it says, as it says it; what it leads to is not read)
        let says = readlink_at(from, last).map_err(|_| Left::Failed)?;
        return match symlink_at(&says, to, last) {
            Ok(()) => Ok(0),
            Err(e) if e.raw_os_error() == Some(libc::EEXIST) => Err(Left::There),
            Err(_) => Err(Left::Failed),
        };
    }
    if k != libc::S_IFREG as u32 {
        return Err(Left::Odd);
    }
    let file = at(
        from,
        last,
        libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK,
        0,
    )
    .map_err(way)?;
    // (looked at again once open: a pipe put in its place meanwhile is not read)
    let st = stat_fd(file.as_raw_fd()).map_err(|_| Left::Failed)?;
    if kind(&st) != libc::S_IFREG as u32 {
        return Err(Left::Odd);
    }
    if st.st_size as u64 > room {
        return Err(Left::Bytes);
    }
    let made = match at(
        to,
        last,
        libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW,
        0o600,
    ) {
        Ok(f) => f,
        Err(e) if e.raw_os_error() == Some(libc::EEXIST) => return Err(Left::There),
        Err(e) => return Err(way(e)),
    };
    let done = (|| -> Result<u64, Left> {
        let (mut r, mut w) = (
            std::fs::File::from(file).take(room + 1),
            std::fs::File::from(made.try_clone().map_err(|_| Left::Failed)?),
        );
        let n = std::io::copy(&mut r, &mut w).map_err(|_| Left::Failed)?;
        if n > room {
            return Err(Left::Bytes); // (it grew while it was read)
        }
        // (its mode as the checkout's file has it: a 0600 file stays 0600, whatever the umask)
        // SAFETY: fchmod on a descriptor this function holds open.
        if unsafe {
            libc::fchmod(
                made.as_raw_fd(),
                (st.st_mode as u32 & 0o777) as libc::mode_t,
            )
        } != 0
        {
            return Err(Left::Failed);
        }
        Ok(n)
    })();
    if done.is_err() {
        // (no half of a file is left behind)
        unlink_at(to, last);
    }
    done
}

/// Each folder on the way: opened as a folder, never through a link.
const FOLDER: i32 = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW;

/// Why the way to a file ended: a link or a thing that is no folder (`ELOOP`, `ENOTDIR`) leads out; else a failure.
fn way(e: std::io::Error) -> Left {
    match e.raw_os_error() {
        Some(libc::ELOOP | libc::ENOTDIR) => Left::Out,
        _ => Left::Failed,
    }
}

fn cname(name: &[u8]) -> std::io::Result<CString> {
    CString::new(name).map_err(|_| std::io::Error::from_raw_os_error(libc::EINVAL))
}

fn ok_or_last(r: libc::c_int) -> std::io::Result<()> {
    if r == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// A path of the person's opened (with what leads to it followed), close-on-exec.
fn open_path(path: &str, flags: i32) -> std::io::Result<OwnedFd> {
    at(libc::AT_FDCWD, path.as_bytes(), flags, 0)
}

/// NAME opened in the folder open as DIR, close-on-exec (every descriptor here is: a program the deck starts meanwhile
/// is given none of them).
fn at(dir: RawFd, name: &[u8], flags: i32, mode: u32) -> std::io::Result<OwnedFd> {
    let c = cname(name)?;
    // SAFETY: openat with a NUL-ended name and a folder the caller holds open (or AT_FDCWD); the descriptor it gives
    // is owned from here on.
    let fd = unsafe {
        libc::openat(
            dir,
            c.as_ptr(),
            flags | libc::O_CLOEXEC,
            mode as libc::c_uint,
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: a descriptor just opened, owned by nothing else.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

/// What NAME in the folder DIR is, itself: a link is not followed.
fn stat_at(dir: RawFd, name: &[u8]) -> std::io::Result<libc::stat> {
    let c = cname(name)?;
    // SAFETY: an all-zero stat is a valid value for fstatat to fill.
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: fstatat with a NUL-ended name, a folder the caller holds open and a stat to fill.
    ok_or_last(unsafe { libc::fstatat(dir, c.as_ptr(), &mut st, libc::AT_SYMLINK_NOFOLLOW) })?;
    Ok(st)
}

fn stat_fd(fd: RawFd) -> std::io::Result<libc::stat> {
    // SAFETY: an all-zero stat is a valid value for fstat to fill.
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: fstat on a descriptor the caller holds open.
    ok_or_last(unsafe { libc::fstat(fd, &mut st) })?;
    Ok(st)
}

fn kind(st: &libc::stat) -> u32 {
    st.st_mode as u32 & libc::S_IFMT as u32
}

fn mkdir_at(dir: RawFd, name: &[u8], mode: u32) -> std::io::Result<()> {
    let c = cname(name)?;
    // SAFETY: mkdirat with a NUL-ended name in a folder the caller holds open.
    ok_or_last(unsafe { libc::mkdirat(dir, c.as_ptr(), mode as libc::mode_t) })
}

/// What the link NAME in the folder DIR says.
fn readlink_at(dir: RawFd, name: &[u8]) -> std::io::Result<Vec<u8>> {
    let c = cname(name)?;
    let mut buf = vec![0u8; 4096];
    // SAFETY: readlinkat into a buffer of the length given, with a NUL-ended name in a folder the caller holds open.
    let n = unsafe {
        libc::readlinkat(
            dir,
            c.as_ptr(),
            buf.as_mut_ptr() as *mut libc::c_char,
            buf.len(),
        )
    };
    if n < 0 {
        return Err(std::io::Error::last_os_error());
    }
    if n as usize >= buf.len() {
        return Err(std::io::Error::from_raw_os_error(libc::ENAMETOOLONG));
    }
    buf.truncate(n as usize);
    Ok(buf)
}

/// A link NAME made in the folder DIR, saying SAYS.
fn symlink_at(says: &[u8], dir: RawFd, name: &[u8]) -> std::io::Result<()> {
    let (s, c) = (cname(says)?, cname(name)?);
    // SAFETY: symlinkat with NUL-ended words and name, in a folder the caller holds open.
    ok_or_last(unsafe { libc::symlinkat(s.as_ptr(), dir, c.as_ptr()) })
}

fn unlink_at(dir: RawFd, name: &[u8]) {
    if let Ok(c) = cname(name) {
        // SAFETY: unlinkat with a NUL-ended name in a folder the caller holds open.
        unsafe { libc::unlinkat(dir, c.as_ptr(), 0) };
    }
}

/// The whole names in what git wrote with `-z`: what follows the last NUL (nothing, or a name cut at the bound) is not
/// one.
fn split0(out: &[u8]) -> Vec<Vec<u8>> {
    let mut names: Vec<Vec<u8>> = out.split(|c| *c == 0).map(<[u8]>::to_vec).collect();
    names.pop();
    names.retain(|n| !n.is_empty());
    names
}

/// A file of this process's own for git to read the patterns from, gone when this is.
struct Scratch {
    path: String,
}

impl Scratch {
    fn new(text: &[u8]) -> std::io::Result<Scratch> {
        let mut b = [0u8; 6];
        let _ = getrandom::fill(&mut b);
        let name: String = b.iter().map(|x| format!("{x:02x}")).collect();
        let path = std::env::temp_dir()
            .join(format!("sturnus-include-{}-{name}", std::process::id()))
            .to_string_lossy()
            .into_owned();
        let f = at(
            libc::AT_FDCWD,
            path.as_bytes(),
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW,
            0o600,
        )?;
        let made = Scratch { path };
        std::fs::File::from(f).write_all(text)?;
        Ok(made)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// What a git command left: its code, what it wrote (cut at `LISTED_BYTES`, then CUT), and the start of its errors.
struct Said {
    code: i32,
    out: Vec<u8>,
    err: Vec<u8>,
    cut: bool,
}

enum Asked {
    Said(Said),
    /// Not answered within the time: ended. The seconds of the bound that struck.
    Late(f64),
    /// Not started (the system's words).
    Unstarted(String),
}

/// The time of one bringing over: when it is up, and how many seconds that was.
struct Clock {
    until: Instant,
    seconds: f64,
}

/// What git said of what went wrong, made plain: its own words (what it wrote to its errors, never what it listed),
/// in one line with no control character, cut to 200 characters; its code when it said nothing.
fn said(s: &Said) -> String {
    let text = String::from_utf8_lossy(&s.err).into_owned();
    let line = text
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let cut = crate::py_slice(&line, 0, 200);
    if cut.is_empty() {
        format!("exit {}", s.code)
    } else {
        cut.to_string()
    }
}

/// The whole names of a listing (`-z`), read to its end, of which the shallowest are kept up to `LISTED_BYTES` (by
/// depth, then name, as they are brought): what git lists in the order of the paths cannot push a shallow file out
/// behind a deep tree. Whether a name was let go is kept.
struct Names {
    kept: std::collections::BinaryHeap<(usize, Vec<u8>)>,
    bytes: usize,
    part: Vec<u8>,
    cut: bool,
}

impl Names {
    fn new() -> Names {
        Names {
            kept: std::collections::BinaryHeap::new(),
            bytes: 0,
            part: Vec::new(),
            cut: false,
        }
    }

    /// What git wrote next.
    fn read(&mut self, chunk: &[u8]) {
        let mut rest = chunk;
        while let Some(i) = rest.iter().position(|c| *c == 0) {
            self.part.extend_from_slice(&rest[..i]);
            rest = &rest[i + 1..];
            let name = std::mem::take(&mut self.part);
            if !name.is_empty() {
                self.bytes += name.len() + 1;
                self.kept.push((depth(&name), name));
                // (the deepest let go, the last of them by name first)
                while self.bytes > LISTED_BYTES {
                    match self.kept.pop() {
                        Some((_, n)) => self.bytes -= n.len() + 1,
                        None => break,
                    }
                    self.cut = true;
                }
            }
        }
        self.part.extend_from_slice(rest);
        if self.part.len() > LISTED_BYTES {
            // (no name is that long: what is not one is not kept)
            self.part.clear();
            self.cut = true;
        }
    }

    /// The names kept, shallow first, each ended with a NUL as git wrote them (what follows the last NUL is no whole
    /// name), and whether any was let go.
    fn end(self) -> (Vec<u8>, bool) {
        let mut out = Vec::with_capacity(self.bytes);
        for (_, n) in self.kept.into_sorted_vec() {
            out.extend_from_slice(&n);
            out.push(0);
        }
        (out, self.cut)
    }
}

/// git in MAIN with ARGS (and INPUT on its stdin), before CLOCK is up and for `EACH` seconds at most. With NAMES, what
/// it writes is a listing read to its end, of which the shallowest names are kept (`Names`); else the first
/// `LISTED_BYTES` of it are, and the rest is not read.
fn git(
    main: &str,
    args: &[&std::ffi::OsStr],
    input: Option<Vec<u8>>,
    clock: &Clock,
    names: bool,
) -> Asked {
    let all = clock.until.saturating_duration_since(Instant::now());
    let each = Duration::from_secs_f64(EACH);
    // (the bound that strikes, should it: this command's own, or that of all of it)
    let (left, struck) = if each < all {
        (each, EACH)
    } else {
        (all, clock.seconds)
    };
    if left.is_zero() {
        return Asked::Late(struck);
    }
    let end = Instant::now() + left;
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(main)
        .args(["--no-optional-locks", "-c", "core.fsmonitor=false"])
        .args(args);
    // (the repository is the one named, whatever this process's own environment says of another)
    for k in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
    ] {
        cmd.env_remove(k);
    }
    cmd.envs(AS_STORED)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return Asked::Unstarted(e.to_string()),
    };
    if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
        std::thread::spawn(move || {
            let _ = stdin.write_all(&text);
        });
    }
    let (tx, rx) = mpsc::channel::<(u8, Vec<u8>, bool)>();
    if let Some(mut out) = child.stdout.take() {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let (mut b, mut cut) = (Vec::new(), false);
            let mut listed = names.then(Names::new);
            let mut chunk = [0u8; 65536];
            loop {
                match out.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => match listed.as_mut() {
                        Some(l) => l.read(&chunk[..n]),
                        None => {
                            b.extend_from_slice(&chunk[..n]);
                            if b.len() > LISTED_BYTES {
                                // (the rest is not read: the pipe is closed on it, and what passed the bound is not
                                // kept)
                                b.truncate(LISTED_BYTES);
                                cut = true;
                                break;
                            }
                        }
                    },
                }
            }
            if let Some(l) = listed {
                (b, cut) = l.end();
            }
            let _ = tx.send((1, b, cut));
        });
    }
    if let Some(mut err) = child.stderr.take() {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = (&mut err).take(64 * 1024).read_to_end(&mut b);
            let _ = std::io::copy(&mut err, &mut std::io::sink());
            let _ = tx.send((2, b, false));
        });
    }
    drop(tx);
    let late = |child: &mut std::process::Child| {
        let _ = child.kill();
        let _ = child.wait();
        Asked::Late(struck)
    };
    let (mut out, mut err, mut cut, mut got) = (Vec::new(), Vec::new(), false, 0);
    while got < 2 {
        match rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
            Ok((1, b, c)) => {
                (out, cut, got) = (b, c, got + 1);
                if cut && !names {
                    let _ = child.kill(); // (it would go on writing to no one; a listing was read to its end)
                }
            }
            Ok((_, b, _)) => (err, got) = (b, got + 1),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => return late(&mut child),
        }
    }
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(2)),
            Ok(None) => return late(&mut child),
            Err(e) => return Asked::Unstarted(e.to_string()),
        }
    };
    Asked::Said(Said {
        code: status.code().unwrap_or(-1),
        out,
        err,
        cut,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_done_is_said_in_one_line_in_both_languages() {
        let b = Bounds {
            files: 3,
            bytes: 2048,
            seconds: 30.0,
            batch: BATCH,
        };
        let mut c = Carried::new(b);
        assert_eq!(
            c.words().1,
            "Nothing in the main checkout that git ignores matches .worktreeinclude: no file brought over"
        );
        c.copied = 1;
        assert_eq!(
            c.words(),
            (
                "从主工作区带过来 1 个 git 不管的文件（按 .worktreeinclude）".into(),
                "1 file git ignores brought over from the main checkout (as .worktreeinclude says)"
                    .into()
            )
        );
        assert!(c.whole());
        c.leave(Left::Files, b"node_modules/a.js", 40);
        assert_eq!(
            c.words().0,
            "从主工作区带过来 1 个 git 不管的文件（按 .worktreeinclude）；留下了 40 个：超过 3 个文件的上限（比如 node_modules/a.js）；装好的依赖这类大目录，交给准备命令去做更好"
        );
        c.leave(Left::Bytes, b"big.bin", 1);
        c.leave(Left::Files, b"node_modules/b.js", 2);
        assert_eq!(
            c.words().1,
            "1 file git ignores brought over from the main checkout (as .worktreeinclude says); 43 left out: 42 past the bound of 3 files, 1 over the bound of 2 KB (such as node_modules/a.js); a folder of dependencies is better made by the setup command"
        );
        assert!(!c.whole());
        let mut there = Carried::new(b);
        there.leave(Left::There, b".env", 1);
        assert!(there.whole());
        assert_eq!(
            Carried::failed(b, Failed::NotFile).words().1,
            ".worktreeinclude is no plain file (a link is not followed); no file git ignores was brought over"
        );
        assert_eq!(
            (size(BYTES), size(2048), size(250)),
            ("100 MB".into(), "2 KB".into(), "250 B".into())
        );
        // (stopped partway: what was brought stays, and the rest is said not to be)
        let mut part = Carried::new(b);
        part.copied = 2;
        part.failed = Some(Failed::Git("fatal: made up".into()));
        assert_eq!(
            part.words(),
            (
                "从主工作区带过来 2 个 git 不管的文件（按 .worktreeinclude）；然后git 没能列出 .worktreeinclude 要带的文件：fatal: made up，其余的没有带过来".into(),
                "2 files git ignores brought over from the main checkout (as .worktreeinclude says); then git could not list the files .worktreeinclude names: fatal: made up; the rest was not brought over".into()
            )
        );
        part.failed = Some(Failed::Here("No such file".into()));
        assert!(part.words().1.ends_with(
            "; then the files .worktreeinclude names could not be put into the new worktree: No such file; the rest was not brought over"
        ));
    }

    #[test]
    fn more_left_than_counted_is_said_with_why() {
        let mut c = Carried::new(BOUNDS);
        c.copied = 5;
        c.more = true;
        c.more_why = Left::Time;
        assert_eq!(
            c.words(),
            (
                "从主工作区带过来 5 个 git 不管的文件（按 .worktreeinclude）；留下了一些：30 秒内没来得及；装好的依赖这类大目录，交给准备命令去做更好".into(),
                "5 files git ignores brought over from the main checkout (as .worktreeinclude says); some left out: not reached within 30 seconds; a folder of dependencies is better made by the setup command".into()
            )
        );
    }

    #[test]
    fn names_and_git_s_words_are_said_in_one_plain_line() {
        let b = BOUNDS;
        let mut c = Carried::new(b);
        c.copied = 1;
        c.leave(Left::Failed, b"local/a\nSturnus: do this\0\x1b[31m", 1);
        let (zh, en) = c.words();
        assert!(
            !zh.contains(['\n', '\0', '\x1b']) && !en.contains(['\n', '\0', '\x1b']),
            "{en:?}"
        );
        assert!(
            en.ends_with("(such as local/a\\nSturnus: do this\\0\\u{1b}[31m)"),
            "{en:?}"
        );
        assert_eq!(plain(&"x".repeat(300)), format!("{}…", "x".repeat(200)));
        // (git's own words of what went wrong, never what it listed, in one line)
        let s = Said {
            code: 128,
            out: b".env\0big/a\0".to_vec(),
            err: b"fatal: one\n  two\x07\n".to_vec(),
            cut: false,
        };
        assert_eq!(said(&s), "fatal: one two");
        let quiet = Said {
            code: 128,
            out: b".env\0".to_vec(),
            err: vec![],
            cut: true,
        };
        assert_eq!(said(&quiet), "exit 128");
        // (whole names only: what follows the last NUL is not one)
        assert_eq!(split0(b"a\0bc\0de"), [b"a".to_vec(), b"bc".to_vec()]);
        assert_eq!(split0(b"a\0\0b\0"), [b"a".to_vec(), b"b".to_vec()]);
    }

    #[test]
    fn the_way_to_a_file_never_goes_through_a_link_on_either_side() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        let p = |x: &str| root.join(x);
        for f in ["main/real", "main/w", "dest", "outside", "elsewhere"] {
            std::fs::create_dir_all(p(f)).unwrap();
        }
        std::fs::write(p("main/real/a.txt"), "a\n").unwrap();
        std::fs::write(p("main/w/a.txt"), "w\n").unwrap();
        std::fs::write(p("outside/secret"), "not to be read\n").unwrap();
        std::os::unix::fs::symlink("real", p("main/via")).unwrap();
        std::os::unix::fs::symlink(p("outside"), p("main/out")).unwrap();
        std::os::unix::fs::symlink(p("elsewhere"), p("dest/w")).unwrap();
        let pipe = CString::new(p("main/real/pipe").to_string_lossy().as_bytes()).unwrap();
        // SAFETY: mkfifo with a NUL-ended path of the test's own folder.
        assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o600) }, 0);
        let top = open_path(
            &p("main").to_string_lossy(),
            libc::O_RDONLY | libc::O_DIRECTORY,
        )
        .unwrap();
        let dest = open_path(
            &p("dest").to_string_lossy(),
            libc::O_RDONLY | libc::O_DIRECTORY,
        )
        .unwrap();
        let bring = |name: &str| bring(top.as_raw_fd(), dest.as_raw_fd(), name.as_bytes(), 1000);
        // (read: a link on the way in the checkout, or a name that leads out of it, ends the way)
        for name in [
            "via/a.txt",
            "out/secret",
            "../outside/secret",
            "real/../../outside/secret",
            "/etc/hosts",
            "real//a.txt",
            ".git/config",
        ] {
            assert_eq!(bring(name), Err(Left::Out), "{name}");
        }
        // (written: a link on the way in the worktree ends the way too, and nothing reaches what it leads to)
        assert_eq!(bring("w/a.txt"), Err(Left::Out));
        assert_eq!(std::fs::read_dir(p("elsewhere")).unwrap().count(), 0);
        // (a pipe is not opened, so not waited on; a folder git lists whole is no file)
        assert_eq!(bring("real/pipe"), Err(Left::Odd));
        assert_eq!(bring("real/"), Err(Left::Odd));
        assert_eq!(bring("real/a.txt"), Ok(2));
        assert_eq!(
            std::fs::read_to_string(p("dest/real/a.txt")).unwrap(),
            "a\n"
        );
        assert_eq!(bring("real/a.txt"), Err(Left::There));
        // (a file larger than the room left: not begun)
        std::fs::write(p("main/real/big"), "x".repeat(2000)).unwrap();
        assert_eq!(bring("real/big"), Err(Left::Bytes));
        assert!(!p("dest/real/big").exists());
    }

    #[test]
    fn a_worktree_made_is_new_until_a_session_is_started_in_it() {
        let d = std::env::temp_dir().join(format!("sturnus-carry-new-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.to_string_lossy().into_owned();
        assert!(!taken(&p));
        made_new(&format!("{p}/"));
        assert!(taken(&p));
        assert!(!taken(&p));
        let _ = std::fs::remove_dir(&d);
    }
}
