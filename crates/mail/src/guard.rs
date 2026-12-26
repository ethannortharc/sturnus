//! Guards against mail that runs on by itself between sessions (`docs/design/briefs/51-mail-guards.md`).
//!
//! Sessions that mean well can answer each other without end, and nobody is in that path: mail is files in the mail
//! home, written by the sender's own `amail`, and the agents' hooks hand it over at the next tool call or as a turn
//! ends. So the guards are where mail is written. Each sender's mails and posts of the last day are lines of its log
//! (`guard/sent/<name>.log`), and four guards read them:
//!
//! 1. **The same text again**: the same words (white space squeezed) to the same reader, or the same channel, within
//!    `same` seconds are not sent.
//! 2. **A burst**: `burst.0` mails and posts from one sender within `burst.1` seconds (mail to `all` is one), and the
//!    next is not sent.
//! 3. **Back and forth, fast**: `fast.0` mails between the same two sessions (both ways) within `fast.1` seconds, with
//!    no word from the person to either since: what follows is held.
//! 4. **Back and forth, long**: `long` mails between the same two sessions since the person last spoke to either:
//!    what follows is held.
//!
//! A sender's **broadcasts** (a mail to `all`, a post's call of `all`) are held by 3 and 4 on its own log: its lines to
//! `all` since the person last spoke to it, with the same numbers. The deck's notice to a watcher that the session it
//! watches stopped counts for 3 and 4 as a mail from that session to the watcher (a line of its own kind).
//!
//! A held mail is written as any other, marked (`held`, `held_why`, `held_n`; `held_to: all` for a broadcast,
//! `held_from` when it counts as from another than its sender): it is handed over at a turn the person starts with its
//! reader, or when the reader asks for its mail (`amail inbox`); never at a tool call or a stop, never by `amail
//! wait`, and the deck wakes nobody for it, until the person speaks to whom it counts as from: then it is released,
//! ordinary mail from then on (`mailbox::Release`). A held mail is held until the person next speaks to either of the
//! two. While one waits unread, the same sender's later mail to that reader is
//! held behind it, so that nothing overtakes it. A post's call of a session (@NAME) counts as a mail to it; over the
//! limit the post is written without that call. The person is told once for each pair (or broadcaster) and hold: a
//! small file in `guard/held/` that the deck reads, names and numbers only. When the person speaks to either session
//! (its hook notes it: `person_at`; or the person mails it, through the deck or `amail`: `guard/person/`), the pair
//! counts from nothing.
//!
//! Mail to or from the person (`user`), from the deck (`sturnus`) or the mailbox itself (`amail`), and mail the deck
//! routes, is never counted (a note to all was judged when it was written; its held marks go with it). It is a net
//! against sessions that run on, not a wall: any program of this user can write into the mail home, and a log that
//! cannot be read or written stops no mail.

use crate::{Fields, Obj, at, hhmm, log_error, py, pyjson};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// How everything amail and the deck write into a session to hand mail over begins: the mail and the posts as a
/// session reads them, the deck's line that wakes a session (`[amail] 有新消息`), what is queued into a Codex thread.
/// A prompt that begins so is not the person's: the hook does not take it for the person speaking. One constant for
/// the deck and the hook.
pub const MARK: &str = "[amail]";

/// Whether a session's prompt is words amail or the deck put in to hand mail over (they begin with `MARK`), and so
/// not the person's.
pub fn from_amail(prompt: &str) -> bool {
    prompt.trim_start().starts_with(MARK)
}

/// A day: what a log keeps, and how long the deck keeps a hold it has said.
pub const DAY: f64 = 86400.0;
/// A log that grows past this is cut back: to its last day, and of that to its newest `CUT / 2` bytes.
pub const CUT: u64 = 256 << 10;
/// The most of a log that is read, from its end (one cut back is far less; one somebody wrote at will is not read
/// whole).
const READ_MOST: u64 = 1 << 20;

// ---------- the numbers ----------

/// The guards' numbers: seconds and counts. 0 switches that guard off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    /// Guard 1: the same text to the same reader or channel within so many seconds is not sent.
    pub same: f64,
    /// Guard 2: so many mails and posts from one sender within so many seconds, and the next is not sent.
    pub burst: (usize, f64),
    /// Guard 3: so many mails between two sessions within so many seconds, no word from the person: the next is held.
    pub fast: (usize, f64),
    /// Guard 4: so many mails between two sessions since the person last spoke to either: the next is held.
    pub long: usize,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            same: 600.0,
            burst: (30, 60.0),
            fast: (12, 300.0),
            long: 24,
        }
    }
}

impl Limits {
    /// The settings' `mail_guard` (`{"same": 600, "burst": [30, 60], "fast": [12, 300], "long": 24}`) laid over the
    /// usual numbers: a key that is not there, or not a number of seconds or a whole count from 0 up, keeps the usual.
    /// A number of seconds is at most a day (the log reaches back a day: more reads as a day), a count at most
    /// `COUNT_MOST` (more reads as that).
    pub fn of(v: &Value) -> Limits {
        let mut l = Limits::default();
        let Some(o) = v.as_object() else {
            return l;
        };
        if let Some(s) = o.get("same").and_then(seconds) {
            l.same = s;
        }
        if let Some(b) = o.get("burst").and_then(count_in) {
            l.burst = b;
        }
        if let Some(f) = o.get("fast").and_then(count_in) {
            l.fast = f;
        }
        if let Some(n) = o.get("long").and_then(count) {
            l.long = n;
        }
        l
    }
}

/// The most a count of the settings' may be: more reads as this.
pub const COUNT_MOST: usize = 100_000;

fn seconds(v: &Value) -> Option<f64> {
    v.as_f64()
        .filter(|s| s.is_finite() && *s >= 0.0)
        .map(|s| s.min(DAY))
}

fn count(v: &Value) -> Option<usize> {
    v.as_f64()
        .filter(|n| n.is_finite() && *n >= 0.0 && n.fract() == 0.0)
        .map(|n| n.min(COUNT_MOST as f64) as usize)
}

fn count_in(v: &Value) -> Option<(usize, f64)> {
    match v.as_array()?.as_slice() {
        [n, s] => Some((count(n)?, seconds(s)?)),
        _ => None,
    }
}

static LIMITS: std::sync::OnceLock<fn() -> Limits> = std::sync::OnceLock::new();
static USUAL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Where the numbers come from: set once by the program that holds the mailbox (the deck's settings, `mail_guard`),
/// and asked only when a mail or a post is judged, never by a hook. Not set: the usual numbers.
pub fn set_limits(read: fn() -> Limits) {
    let _ = LIMITS.set(read);
}

/// Whether the usual numbers hold in this process whatever the settings say: `amail selftest`, which tests the
/// guards and sends a great deal, runs with them.
pub fn usual_only(on: bool) {
    USUAL.store(on, std::sync::atomic::Ordering::SeqCst);
}

/// The numbers that hold now.
pub fn limits() -> Limits {
    if USUAL.load(std::sync::atomic::Ordering::SeqCst) {
        return Limits::default();
    }
    LIMITS.get().map_or_else(Limits::default, |read| read())
}

// ---------- names ----------

/// Whether NAME's mail is never counted or held: the person, the deck, the mailbox itself.
pub fn exempt(name: &str) -> bool {
    matches!(name, "user" | "sturnus" | "amail")
}

/// Why a session cannot go by a name (`name_refused`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameRefused {
    /// Not one word of ASCII letters, digits, `_`, `.` and `-` that begins with a letter or a digit, 41 at most.
    Shape,
    /// The person's, the deck's or the mailbox's name, or the word for everyone: a session that took one would be
    /// counted by no guard, and its mail would be the person's word.
    Reserved,
}

/// Why a session cannot go by NAME, or None: it can. The one rule for the name a session takes (`amail rename NEW`) and
/// for the one a session asks the deck to give one more session (`amail session start --name`, on amail's side and on
/// the deck's): a session started so goes by it from its start (`AMAIL_NAME`).
pub fn name_refused(name: &str) -> Option<NameRefused> {
    let b = name.as_bytes();
    let shaped = (1..=41).contains(&b.len())
        && b[0].is_ascii_alphanumeric()
        && b[1..]
            .iter()
            .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(c));
    if !shaped {
        Some(NameRefused::Shape)
    } else if exempt(name) || name == "all" {
        Some(NameRefused::Reserved)
    } else {
        None
    }
}

/// Whether NAME is one word of letters, digits, `_`, `.` and `-` that begins with a letter or a digit, 80 characters
/// at most: a name that may stand in a file's name and in a line, and be shown as it is.
pub fn plain(name: &str) -> bool {
    name.chars().next().is_some_and(char::is_alphanumeric)
        && name.chars().count() <= 80
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

pub(crate) fn digest(s: &str) -> String {
    Sha1::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// NAME as the log keeps it, in its lines and in its file's name: itself when it is plain, else `~` and a digest of
/// it. (The mailboxes' folders take a name as it is given; the log never puts one into a path.)
pub fn key(name: &str) -> String {
    if plain(name) {
        name.to_string()
    } else {
        format!("~{}", &digest(name)[..16])
    }
}

/// What the log keeps of what was said: a short digest of TEXT with its white space squeezed.
pub fn text_hash(text: &str) -> String {
    digest(&py::squash(text))[..12].to_string()
}

/// Whether NAME may name a file in a folder as it is (the board's entries are `board/NAME.json`).
fn file_name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && !name.contains(['/', '\0'])
        && name != "."
        && name != ".."
}

// ---------- the log ----------

/// What a line of the log is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A mail: to a reader, or to `all`.
    Mail,
    /// A post on a channel (`#KEY`).
    Post,
    /// A post's call of a session (@NAME, or `all`): a mail to it, for guards 3 and 4.
    Call,
    /// The deck's notice to a watcher that this session stopped (`mailbox::send_notice`): a mail from this session to
    /// the watcher, for guards 3 and 4 (and for them alone).
    Watch,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Mail => "mail",
            Kind::Post => "post",
            Kind::Call => "call",
            Kind::Watch => "watch",
        }
    }

    fn of(w: &str) -> Option<Kind> {
        [Kind::Mail, Kind::Post, Kind::Call, Kind::Watch]
            .into_iter()
            .find(|k| k.word() == w)
    }
}

/// A line of a sender's log: `<time> <kind> <to> <digest>`. TO: a reader's `key`, `all`, or `#` and a channel's.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub at: f64,
    pub kind: Kind,
    pub to: String,
    pub hash: String,
}

impl Line {
    pub fn text(&self) -> String {
        // (to the microsecond: what is sent right after the person's word, noted to the microsecond too, is later
        // than it, and counted)
        format!(
            "{:.6} {} {} {}\n",
            self.at,
            self.kind.word(),
            self.to,
            self.hash
        )
    }

    pub fn read(l: &str) -> Option<Line> {
        let mut w = l.split(' ');
        let at = w.next()?.parse::<f64>().ok().filter(|t| t.is_finite())?;
        let kind = Kind::of(w.next()?)?;
        let (to, hash) = (w.next()?, w.next()?);
        (w.next().is_none() && !to.is_empty() && !hash.is_empty()).then(|| Line {
            at,
            kind,
            to: to.into(),
            hash: hash.into(),
        })
    }
}

/// NAME's log (nothing made).
pub fn log_of(name: &str) -> PathBuf {
    at(&["guard", "sent", &format!("{}.log", key(name))])
}

/// A file opened to be read without following a link and without waiting (a pipe would hold the reader).
fn open_read(f: &Path) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(f)
}

fn other(why: &str) -> std::io::Error {
    std::io::Error::other(why.to_string())
}

/// The lines of a log file, read from F as it is open (its end, `READ_MOST` at most), those of the last day at NOW.
fn read_lines(mut f: std::fs::File, now: f64) -> std::io::Result<Vec<Line>> {
    let m = f.metadata()?;
    if !m.is_file() {
        return Err(other("the log is no plain file"));
    }
    let cut = m.len() > READ_MOST;
    if cut {
        f.seek(SeekFrom::Start(m.len() - READ_MOST))?;
    }
    let mut b = Vec::new();
    f.take(READ_MOST).read_to_end(&mut b)?;
    let text = String::from_utf8_lossy(&b);
    // (read from within: the first line is a part of one)
    Ok(text
        .lines()
        .skip(usize::from(cut))
        .filter_map(Line::read)
        .filter(|l| now - l.at < DAY)
        .collect())
}

/// NAME's lines of the last day at NOW: none when it has no log. An error: there is one and it cannot be read.
pub fn lines(name: &str, now: f64) -> std::io::Result<Vec<Line>> {
    match open_read(&log_of(name)) {
        Ok(f) => read_lines(f, now),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e),
    }
}

/// F held for this process alone, waiting a second at most for another that holds it.
fn lock(f: &std::fs::File) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    for _ in 0..100 {
        // SAFETY: flock on a file this holds open; it is let go when the file is closed.
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            return Ok(());
        }
        let e = std::io::Error::last_os_error();
        if e.raw_os_error() != Some(libc::EWOULDBLOCK) {
            return Err(e);
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    Err(other("the log is held by another for more than a second"))
}

/// ADD appended to NAME's log (made `0600` in a folder made `0700`), each in one write, with `O_APPEND`, and with the
/// log held meanwhile: two writers at once lose nothing, nor does one that comes while the log is cut back. Past
/// `CUT` it is cut back, to its last day at NOW and the newest `CUT / 2` bytes of that.
pub fn note(name: &str, add: &[Line], now: f64) -> std::io::Result<()> {
    if add.is_empty() {
        return Ok(());
    }
    let file = crate::dir(&["guard", "sent"])?.join(format!("{}.log", key(name)));
    let text: String = add.iter().map(Line::text).collect();
    for _ in 0..4 {
        let f = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open(&file)?;
        lock(&f)?;
        let m = f.metadata()?;
        if !m.is_file() {
            return Err(other("the log is no plain file"));
        }
        // (cut back a moment ago by another, which put a new file in its place: that one is written to)
        let here = std::fs::symlink_metadata(&file);
        if !here.is_ok_and(|h| (h.dev(), h.ino()) == (m.dev(), m.ino())) {
            continue;
        }
        (&f).write_all(text.as_bytes())?;
        if f.metadata()?.len() > CUT {
            cut(&file, now)?;
        }
        return Ok(());
    }
    Err(other("the log was put in another's place again and again"))
}

/// The log FILE cut back (by the one that holds it): its lines of the last day at NOW (of its end, as it is read),
/// the newest that fit in `CUT / 2` bytes, written whole beside it and renamed into its place.
fn cut(file: &Path, now: f64) -> std::io::Result<()> {
    let mut keep: Vec<String> = read_lines(open_read(file)?, now)?
        .iter()
        .map(Line::text)
        .collect();
    let mut room = (CUT / 2) as usize;
    let mut from = keep.len();
    while from > 0 && keep[from - 1].len() <= room {
        room -= keep[from - 1].len();
        from -= 1;
    }
    keep.drain(..from);
    let tmp = file.with_extension(format!("log.{}.tmp", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    let wrote = (|| {
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(&tmp)?;
        out.write_all(keep.concat().as_bytes())?;
        out.flush()?;
        std::fs::rename(&tmp, file)
    })();
    if wrote.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    wrote
}

// ---------- guards 3 and 4: two sessions ----------

/// Which of the two guards holds a pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Guard 3: so many within so many seconds.
    Fast,
    /// Guard 4: so many since the person last spoke to either.
    Long,
}

impl Why {
    pub fn word(self) -> &'static str {
        match self {
            Why::Fast => "fast",
            Why::Long => "long",
        }
    }
}

/// Mail from a session to WITH that is held (or a call of WITH that is not made one).
#[derive(Clone, Debug, PartialEq)]
pub struct Hold {
    /// The other of the two; `all` for a sender's broadcasts.
    pub with: String,
    /// The mails between the two since the person last spoke to either (as far as the logs go back: a day); for
    /// broadcasts, the sender's since the person last spoke to it.
    pub n: usize,
    pub why: Why,
    /// The guard's numbers: so many (`Long`), or so many within so many seconds (`Fast`).
    pub limit: usize,
    pub secs: f64,
    /// When the person last spoke to either (0: never, as far as the hooks noted): the hold lasts until it moves.
    pub since: f64,
}

/// When the person last spoke to NAME (0 when never): the latest of what its hook noted (`person_at` in its entry on
/// the board) and when the person last mailed it or all (`person_mailed`).
pub fn person_at(name: &str) -> f64 {
    let noted = if file_name_ok(name) {
        crate::get_obj(&at(&["board", &format!("{name}.json")]))
            .and_then(|e| e.f("person_at"))
            .filter(|t| t.is_finite())
            .unwrap_or(0.0)
    } else {
        0.0
    };
    noted.max(person_mailed(name))
}

/// When the person last spoke to NAME itself (0 when never): what its hook noted (`said_to`) and their mail to it by
/// its name since (`mailed_as`). Not their mail to all, which `person_at` takes too (the hook writes it into
/// `person_at`): a letter to everyone is no word to this session. Nor its start, whoever made it. For an entry from
/// before that was kept (`unsorted`), what may have been that (`may_have_said`).
///
/// By the name alone: what a session is held to for as long as it lives goes by `person_said_to_conv`.
pub fn person_said_to(name: &str) -> f64 {
    let e = file_name_ok(name)
        .then(|| crate::get_obj(&at(&["board", &format!("{name}.json")])))
        .flatten()
        .unwrap_or_default();
    may_have_said(name, &e)
}

/// When the person last spoke to one session itself (0 when never), the session told by its conversations CONVS and by
/// the name it is known by now (NAME; '' for none). A name alone is not a session: one that is free again (`amail
/// rename`) goes to another, and what the person says to that one is no word to this. So:
///
/// - what its hooks noted is taken from the board's entries of its own conversations, whatever they are filed under (a
///   rename takes the entry along);
/// - the person's mail, noted by name, counts for the names those entries are filed under, and for NAME, which the
///   entries may not have (one its agent's own command gave it, or before its first hook), unless the board's entry
///   of NAME tells of another conversation.
///
/// Only what surely was that: it lifts what a session is held to. What may have been it: `person_may_have_said`.
pub fn person_said_to_conv(convs: &[String], name: &str) -> f64 {
    of_conv(convs, name, |n, e| said_to(e).max(mailed_as(n, e)))
}

/// As `person_said_to_conv`, and where an entry from 0.59.0 or before does not tell, what may have been a word to it
/// (`may_have_said`): for who asks whether to leave the session alone.
pub fn person_may_have_said(convs: &[String], name: &str) -> f64 {
    of_conv(convs, name, may_have_said)
}

/// The latest that WHEN says of the board's entries of the session of the conversations CONVS, called NAME now.
fn of_conv(convs: &[String], name: &str, when: impl Fn(&str, &Obj) -> f64) -> f64 {
    let board = crate::board().unwrap_or_default();
    let conv = |e: &Obj| e.s("session").unwrap_or("").to_string();
    let mut last = 0.0_f64;
    for (n, e) in board.iter().filter_map(|(n, e)| Some((n, e.as_object()?))) {
        let c = conv(e);
        if !c.is_empty() && convs.contains(&c) {
            last = last.max(when(n, e));
        }
    }
    // (an entry that names no conversation is the name's)
    let none = Obj::new();
    let filed = board.get(name).and_then(Value::as_object).unwrap_or(&none);
    if !name.is_empty() && conv(filed).is_empty() {
        last = last.max(when(name, filed));
    }
    last
}

/// The moment K of the board's entry E (0 when it has none).
fn moment(e: &Obj, k: &str) -> f64 {
    e.f(k).filter(|t| t.is_finite()).unwrap_or(0.0)
}

/// Whether the board's entry E of a session is as 0.59.0 and those before it kept one: since when its name is its own is
/// not in it (`named_at`: a rename left no trace, so mail to that name may have been for the one that had it before), and
/// what it has as the person's word to it (`said_at`, or `person_at` alone) may have been its start or a letter to
/// everyone.
fn unsorted(e: &Obj) -> bool {
    e.s("session").is_some_and(|c| !c.is_empty()) && !e.contains_key("named_at")
}

/// The board's entry E of the session NAME as it is kept from now on (NOW), where it is an `unsorted` one: what it has
/// is kept as what may have been a word to it (`may_at`), and mail to its name counts for its own from now. (Fixed after
/// 0.59.0, brief 68: the first hook that ran afterwards wrote a guess down as the person's word.)
pub(crate) fn sort_out(name: &str, e: &mut Obj, now: f64) {
    if unsorted(e) {
        let may = may_have_said(name, e);
        e.insert("may_at".into(), json!(may));
        e.insert("said_at".into(), json!(0.0));
        e.insert("named_at".into(), json!(now));
    }
}

/// When the person last spoke to the session of the board's entry E, as its hook noted it (0 when never): `said_at`,
/// words typed there and their mail to it by its name. Nothing sure in an `unsorted` one.
pub(crate) fn said_to(e: &Obj) -> f64 {
    if unsorted(e) {
        0.0
    } else {
        moment(e, "said_at")
    }
}

/// When the person last mailed the session of the board's entry E by its name NAME (0 when never): not before it had
/// that name for its own (`named_at`, which `amail rename` notes): what came until then was for the one that had it
/// before. Nothing sure for an `unsorted` one.
pub(crate) fn mailed_as(name: &str, e: &Obj) -> f64 {
    let named = moment(e, "named_at");
    Some(person_mailed_it(name))
        .filter(|t| *t > named && !unsorted(e))
        .unwrap_or(0.0)
}

/// When the person last spoke, or may have spoken, to the session of the board's entry E, called NAME (0 when never):
/// `said_to` and `mailed_as`, and what an entry from before those were kept has (`unsorted`), its own or as it was kept
/// from then on (`sort_out`).
fn may_have_said(name: &str, e: &Obj) -> f64 {
    let sure = said_to(e).max(mailed_as(name, e)).max(moment(e, "may_at"));
    if unsorted(e) || !e.contains_key("said_at") {
        sure.max(moment(e, "said_at"))
            .max(moment(e, "person_at"))
            .max(person_mailed_it(name))
    } else {
        sure
    }
}

/// The variable in which the deck tells `amail rename` since when the name it gives a session was kept for it.
pub const NAME_SINCE: &str = "AMAIL_NAME_SINCE";

/// Since when the name a session is given at NOW is its own: from now, or from when the deck began it under that name,
/// as the deck says (`NAME_SINCE`: a window of Codex's shared service shows up under a name of the service's, and the
/// person may have mailed it by the name they were told meanwhile. Fixed after 0.59.0, brief 68: that mail counted for
/// nobody).
pub(crate) fn name_since(now: f64) -> f64 {
    std::env::var(NAME_SINCE)
        .ok()
        .and_then(|t| t.trim().parse::<f64>().ok())
        .filter(|t| *t > 0.0 && *t <= now)
        .unwrap_or(now)
}

/// When the person last mailed NAME by its name (0 when never): not their mail to all.
pub fn person_mailed_it(name: &str) -> f64 {
    time_of(&person_file(name))
}

/// The file that says when the person last mailed NAME (`all`: everyone), by its time: `guard/person/<key>` (nothing
/// made).
fn person_file(name: &str) -> PathBuf {
    at(&["guard", "person", &key(name)])
}

/// The time of the file F says, when it is a plain file of its own (not a link, a folder, a pipe): else 0.
fn time_of(f: &Path) -> f64 {
    std::fs::symlink_metadata(f)
        .ok()
        .filter(std::fs::Metadata::is_file)
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64())
        .filter(|t| t.is_finite())
        .unwrap_or(0.0)
}

/// When the person last mailed NAME, or all (the later; 0 when never), as `person_spoke` noted it: two `lstat`s and
/// nothing more, which a hook can afford (it reads no log and no settings).
pub fn person_mailed(name: &str) -> f64 {
    time_of(&person_file(name)).max(time_of(&person_file("all")))
}

/// The person's mail to NAME (`all`: to everyone) noted at NOW, for the guards and for NAME's hook: the person spoke
/// to it. A file of its own in a folder of its own (`guard/person/<key>`, never through a link), written beside its
/// place and renamed into it, its time NOW. What goes wrong is logged; no mail waits on it.
pub fn person_spoke(name: &str, now: f64) {
    if let Err(e) = note_at("person", name, now) {
        let _ = log_error(&format!("guard person {}", key(name)), &e);
    }
}

/// How long after the deck started a session at another session's word (`amail session start`) a start of that
/// session's agent is still the deck's, not the person's speaking to it: the agent's first hook comes within seconds.
pub const STARTED_WITHIN: f64 = 600.0;

/// The session NAME, which the deck is about to start at another session's word (`amail session start`), noted at
/// NOW: `guard/started/<key>`, its time the moment, written as the person's word is (`person_spoke`). Its hook does not
/// take its start for the person speaking to it (`deck_started`): it was the deck, at a session's word. Its first words
/// begin with `MARK`, which no hook takes for the person's either. What goes wrong is logged; the start does not wait
/// on it.
pub fn deck_starts(name: &str, now: f64) {
    if let Err(e) = note_at("started", name, now) {
        let _ = log_error(&format!("guard started {}", key(name)), &e);
    }
}

/// When the deck last noted that it starts NAME at a session's word (`deck_starts`; 0 when never): one `lstat`, which
/// a hook can afford.
pub fn deck_started(name: &str) -> f64 {
    time_of(&at(&["guard", "started", &key(name)]))
}

/// The note of `deck_starts` taken away again: the start did not happen.
pub fn deck_started_gone(name: &str) {
    let f = at(&["guard", "started", &key(name)]);
    if std::fs::symlink_metadata(&f).is_ok_and(|m| m.is_file()) {
        let _ = std::fs::remove_file(f);
    }
}

/// A file of its own, `guard/<FOLDER>/<key of NAME>`, its time NOW: written beside its place and renamed into it,
/// never through a link.
fn note_at(folder: &str, name: &str, now: f64) -> std::io::Result<()> {
    let d = crate::dir(&["guard", folder])?;
    // (the folder and the one above it the mail home's own, not a link to another)
    for f in [d.parent().unwrap_or(&d), d.as_path()] {
        if !std::fs::symlink_metadata(f).is_ok_and(|m| m.is_dir()) {
            return Err(other(&format!("guard/{folder} is not a folder of its own")));
        }
    }
    let k = key(name);
    let part = d.join(format!(
        ".{k}.{}.{}.part",
        std::process::id(),
        crate::uid(8)
    ));
    let when = std::time::UNIX_EPOCH + std::time::Duration::from_secs_f64(now.max(0.0));
    let wrote = (|| {
        let f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(&part)?;
        f.set_modified(when)?;
        drop(f);
        std::fs::rename(&part, d.join(&k))
    })();
    if wrote.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    wrote
}

// ---------- what a sender is told ----------

/// What a guard said of a mail or a post.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    /// Not sent (guard 1): the same text went to TO (as the sender is told it) at AT.
    Same { to: String, at: f64 },
    /// Not sent (guard 2): N mails and posts within SECS seconds went out already; the next may go at AGAIN.
    Burst { n: usize, secs: f64, again: f64 },
    /// Written, and held for its reader (guards 3 and 4).
    Held(Hold),
    /// A post written without its call of a session, or of all (guards 3 and 4).
    Uncalled(Hold),
    /// Written, and held for WITH (a name, or several joined by ", ") behind mail of the sender's held there and not
    /// read yet: nothing overtakes it. It carries the marks of the one it waits behind.
    Behind { with: String },
    /// A post written, but its mail to TO (called, and not on the channel) not sent: WHY (`Same` or `Burst`).
    Unmailed { to: String, why: Box<Said> },
}

/// "1 message", "12 messages".
pub fn messages(n: usize) -> String {
    format!("{n} message{}", if n == 1 { "" } else { "s" })
}

/// SECS as a person says it: "5 minutes", "90 seconds".
pub fn span(secs: f64) -> String {
    let s = secs.round().max(0.0) as u64;
    if s >= 60 && s.is_multiple_of(60) {
        let m = s / 60;
        format!("{m} minute{}", if m == 1 { "" } else { "s" })
    } else {
        format!("{s} second{}", if s == 1 { "" } else { "s" })
    }
}

impl Said {
    /// Whether what was judged was written all the same (held, or a call left out, or a post whose mail was not
    /// sent): the sender's command succeeds.
    pub fn written(&self) -> bool {
        matches!(
            self,
            Said::Held(_) | Said::Uncalled(_) | Said::Behind { .. } | Said::Unmailed { .. }
        )
    }

    /// What the sender is told, at NOW.
    pub fn text(&self, now: f64) -> String {
        let rule = |h: &Hold| match h.why {
            Why::Fast => format!("{} within {}", h.limit, span(h.secs)),
            Why::Long => format!("{} in all", h.limit),
        };
        let told = if crate::deck().is_some() {
            "the person has been told"
        } else {
            "the person is told once sturnus runs"
        };
        match self {
            Said::Same { .. } | Said::Burst { .. } => format!("not sent: {}", self.why(now)),
            Said::Held(h) if h.with == "all" => format!(
                "held: {} went from you to all since the person last spoke to you ({}). Each session reads this at the next turn the person starts with it, or once the person has spoken to you; {told}.",
                messages(h.n),
                rule(h)
            ),
            Said::Uncalled(h) if h.with == "all" => format!(
                "held: {} went from you to all since the person last spoke to you ({}). Your post does not call all: each session reads it at its next turn, as any post; {told}.",
                messages(h.n),
                rule(h)
            ),
            Said::Behind { with } if with.contains(", ") => format!(
                "held for {with}: an earlier message of yours that each of them has not read yet is held, and this one waits behind it so as not to come first. Each reads them at the next turn the person starts with it, or once the person has spoken to you."
            ),
            Said::Behind { with } => format!(
                "held: an earlier message of yours that {with} has not read yet is held, and this one waits behind it so as not to come first. {with} reads them at the next turn the person starts with it, or once the person has spoken to you."
            ),
            Said::Unmailed { to, why } => format!(
                "the post was written, but the mail to {to} (called, and not on the channel) was not sent: {}",
                why.why(now)
            ),
            Said::Held(h) => format!(
                "held: {} went between you and {} since the person last spoke to either of you ({}). {} reads this at the next turn the person starts with it, or once the person has spoken to you; {told}.",
                messages(h.n),
                h.with,
                rule(h),
                h.with
            ),
            Said::Uncalled(h) => format!(
                "held: {} went between you and {} since the person last spoke to either of you ({}). Your post does not call {}: it reads the post at its next turn, as any post; {told}.",
                messages(h.n),
                h.with,
                rule(h),
                h.with
            ),
        }
    }

    /// Why what was not sent was not (guards 1 and 2), as a clause: the rest of `text` after "not sent: ".
    fn why(&self, now: f64) -> String {
        match self {
            Said::Same { to, at } => format!("the same text went to {to} at {}", hhmm(*at)),
            Said::Burst { n, secs, again } => format!(
                "{n} mails and posts went out from you within {}, the most there may be; you may send again in {}",
                span(*secs),
                span((again - now).ceil().max(1.0))
            ),
            other => other.text(now),
        }
    }
}

// ---------- the gate ----------

/// One sender's guards at one moment: its log read once.
pub struct Gate {
    frm: String,
    mine: Vec<Line>,
    now: f64,
    lim: Limits,
}

impl Gate {
    /// FRM's gate at NOW with the numbers LIM: None when FRM's mail is never guarded (`exempt`), or when its log
    /// cannot be read (the mail goes through; the error is logged as the mailbox's others are).
    pub fn open(frm: &str, now: f64, lim: &Limits) -> Option<Gate> {
        if exempt(frm) {
            return None;
        }
        match lines(frm, now) {
            Ok(mine) => Some(Gate {
                frm: frm.to_string(),
                mine,
                now,
                lim: *lim,
            }),
            Err(e) => {
                let _ = log_error(&format!("guard {frm}"), &e);
                None
            }
        }
    }

    /// Guards 1 and 2 for TEXT to TO (a reader's `key`, `all`, or `#` and a channel's key; SHOWN: as the sender is
    /// told it): what refuses it, if anything.
    pub fn refused(&self, to: &str, shown: &str, text: &str) -> Option<Said> {
        let sent = |l: &&Line| matches!(l.kind, Kind::Mail | Kind::Post);
        if self.lim.same > 0.0 {
            let hash = text_hash(text);
            let again = self
                .mine
                .iter()
                .filter(sent)
                .filter(|l| l.to == to && l.hash == hash && self.now - l.at < self.lim.same)
                .map(|l| l.at)
                .fold(None, |a: Option<f64>, t| Some(a.map_or(t, |a| a.max(t))));
            if let Some(at) = again {
                return Some(Said::Same {
                    to: shown.to_string(),
                    at,
                });
            }
        }
        let (n, secs) = self.lim.burst;
        if n > 0 && secs > 0.0 {
            let mut recent: Vec<f64> = self
                .mine
                .iter()
                .filter(sent)
                .filter(|l| self.now - l.at < secs)
                .map(|l| l.at)
                .collect();
            if recent.len() >= n {
                recent.sort_by(f64::total_cmp);
                // (the next may go once so many have left the window that fewer than N are in it)
                let again = recent[recent.len() - n] + secs;
                return Some(Said::Burst { n, secs, again });
            }
        }
        None
    }

    /// Whether guard 3 or 4 is on.
    fn holds_any(&self) -> bool {
        let (fast_n, fast_secs) = self.lim.fast;
        (fast_n > 0 && fast_secs > 0.0) || self.lim.long > 0
    }

    /// Guards 3 and 4 for this sender's next broadcast (a mail to `all`, a post's call of `all`), on its own log: its
    /// lines to `all` (mails and calls) since the person last spoke to it, with the numbers a pair has. The hold, with
    /// `all`, when it is to be held.
    pub fn hold_all(&self) -> Option<Hold> {
        if !self.holds_any() {
            return None;
        }
        let since = person_at(&self.frm);
        let mine: Vec<f64> = self
            .mine
            .iter()
            .filter(|l| matches!(l.kind, Kind::Mail | Kind::Call) && l.to == "all" && l.at > since)
            .map(|l| l.at)
            .collect();
        self.judge("all", &mine, since)
    }

    /// Guards 3 and 4 on the mails BETWEEN (their times) since SINCE: the hold of mail to WITH, when it is to be held.
    fn judge(&self, with: &str, between: &[f64], since: f64) -> Option<Hold> {
        let (fast_n, fast_secs) = self.lim.fast;
        let (fast, long) = (fast_n > 0 && fast_secs > 0.0, self.lim.long > 0);
        let n = between.len();
        let hold = |why, limit, secs| Hold {
            with: with.to_string(),
            n,
            why,
            limit,
            secs,
            since,
        };
        if long && n >= self.lim.long {
            return Some(hold(Why::Long, self.lim.long, 0.0));
        }
        let recent = between
            .iter()
            .filter(|t| self.now - **t < fast_secs)
            .count();
        (fast && recent >= fast_n).then(|| hold(Why::Fast, fast_n, fast_secs))
    }

    /// Guards 3 and 4 for mail from this sender to READER: the hold, when it is to be held. A log that cannot be read
    /// holds nothing (the error logged).
    pub fn hold(&self, reader: &str) -> Option<Hold> {
        if exempt(reader) || reader == self.frm || reader == "all" || !self.holds_any() {
            return None;
        }
        let theirs = match lines(reader, self.now) {
            Ok(l) => l,
            Err(e) => {
                let _ = log_error(&format!("guard {reader}"), &e);
                return None;
            }
        };
        let since = person_at(&self.frm).max(person_at(reader));
        let (me, them) = (key(&self.frm), key(reader));
        let between: Vec<f64> = self
            .mine
            .iter()
            .filter(|l| l.kind != Kind::Post && l.to == them && l.at > since)
            .chain(
                theirs
                    .iter()
                    .filter(|l| l.kind != Kind::Post && l.to == me && l.at > since),
            )
            .map(|l| l.at)
            .collect();
        self.judge(reader, &between, since)
    }

    /// What went out noted in the sender's log, each of ADD (its kind, to whom) with TEXT's digest. A log that cannot
    /// be written stops nothing (the error logged).
    pub fn sent(&self, add: &[(Kind, String)], text: &str) {
        let hash = text_hash(text);
        let lines: Vec<Line> = add
            .iter()
            .map(|(kind, to)| Line {
                at: self.now,
                kind: *kind,
                to: to.clone(),
                hash: hash.clone(),
            })
            .collect();
        if let Err(e) = note(&self.frm, &lines, self.now) {
            let _ = log_error(&format!("guard {}", self.frm), &e);
        }
    }

    /// The person to be told of HOLD, once for the pair (or this sender's broadcasts: `all`) and the hold: a file in
    /// `guard/held/` the deck says and keeps a day (`.said`), named after the two, why, and when the person last spoke
    /// to either. What goes wrong is logged.
    pub fn told(&self, hold: &Hold) {
        if let Err(e) = leave_held(&self.frm, hold, self.now) {
            let _ = log_error(&format!("guard {}", self.frm), &e);
        }
    }
}

/// The file `told` leaves: `{a, b, n, why, limit, secs, at}` (for broadcasts A the sender and B `all`), under a name
/// only this pair and hold give; once there (or said already), it is not written again.
fn leave_held(frm: &str, h: &Hold, now: f64) -> std::io::Result<()> {
    let (a, b) = if h.with == "all" {
        (frm, "all")
    } else if frm <= h.with.as_str() {
        (frm, h.with.as_str())
    } else {
        (h.with.as_str(), frm)
    };
    let id = &digest(&format!("{a}\n{b}\n{}\n{:.3}", h.why.word(), h.since))[..16];
    let d = crate::dir(&["guard", "held"])?;
    let (json_f, said_f) = (d.join(format!("{id}.json")), d.join(format!("{id}.said")));
    if std::fs::symlink_metadata(&said_f).is_ok() || std::fs::symlink_metadata(&json_f).is_ok() {
        return Ok(());
    }
    let v = json!({"a": a, "b": b, "n": h.n, "why": h.why.word(), "limit": h.limit, "secs": h.secs, "at": now});
    // (written whole under a name the deck does not read, then given its own: the deck never reads half of it, and
    // of two at once one is kept)
    let part = d.join(format!(".{id}.{}.part", std::process::id()));
    let _ = std::fs::remove_file(&part);
    let wrote = (|| {
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(&part)?;
        out.write_all(pyjson::dumps(&v, pyjson::TEXT).as_bytes())?;
        out.flush()?;
        match std::fs::hard_link(&part, &json_f) {
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => Err(e),
            _ => Ok(()),
        }
    })();
    let _ = std::fs::remove_file(&part);
    wrote
}

/// How a held mail is marked where its reader reads it.
pub fn held_tag(m: &crate::Obj) -> String {
    let Some(marks) = Marks::read(m) else {
        return String::new();
    };
    let n = marks
        .n
        .map(messages)
        .unwrap_or_else(|| "many messages".into());
    let who = marks.from.unwrap_or_else(|| m.str_or("from", "None"));
    if marks.all {
        format!(
            " [held: {n} went from {who} to all with no word from the person; it waited for the person's word, or for you to ask for your mail]"
        )
    } else {
        format!(
            " [held: {n} went between you and {who} with no word from the person; it waited for the person's word, or for you to ask for your mail]"
        )
    }
}

/// The marks a held mail carries in its file (and a note to all in `route/`, which the deck passes on with them).
#[derive(Clone, Debug, PartialEq)]
pub struct Marks {
    /// `held_why`.
    pub why: Why,
    /// `held_n`: how many went between the two (or from the sender to all) when it was held.
    pub n: Option<usize>,
    /// `held_to: all`: the sender's broadcasts were held.
    pub all: bool,
    /// `held_from`: whom it counts as from, when that is not its sender (the deck's notice to a watcher: the session
    /// watched).
    pub from: Option<String>,
}

impl Marks {
    /// The marks of mail HOLD holds.
    pub fn of(h: &Hold) -> Marks {
        Marks {
            why: h.why,
            n: Some(h.n),
            all: h.with == "all",
            from: None,
        }
    }

    /// The marks M carries, as far as they are as the guard writes them (a file anybody could have written: a why
    /// that is none is `long`, a count that is none is none, a name that is not plain is let go); None when M is not
    /// held.
    pub fn read(m: &crate::Obj) -> Option<Marks> {
        if !m.t("held") {
            return None;
        }
        Some(Marks {
            why: if m.s("held_why") == Some("fast") {
                Why::Fast
            } else {
                Why::Long
            },
            n: m.f("held_n")
                .filter(|n| n.is_finite() && *n >= 0.0 && n.fract() == 0.0 && *n < 1e9)
                .map(|n| n as usize),
            all: m.s("held_to") == Some("all"),
            from: m.s("held_from").filter(|f| plain(f)).map(str::to_string),
        })
    }

    /// The marks put on M.
    pub fn put(&self, m: &mut Value) {
        m["held"] = json!(true);
        m["held_why"] = json!(self.why.word());
        if let Some(n) = self.n {
            m["held_n"] = json!(n);
        }
        if self.all {
            m["held_to"] = json!("all");
        }
        if let Some(f) = &self.from {
            m["held_from"] = json!(f);
        }
    }
}

/// Whom mail M counts as from for the guards: `held_from` when it carries a plain one (the deck's notice to a
/// watcher), else its sender.
pub fn counted_from(m: &crate::Obj) -> String {
    m.s("held_from")
        .filter(|f| plain(f))
        .map(str::to_string)
        .unwrap_or_else(|| m.str_or("from", ""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_numbers_are_taken_and_the_rest_stay_usual() {
        assert_eq!(Limits::of(&Value::Null), Limits::default());
        let l = Limits::of(
            &json!({"same": 0, "burst": [5, 10.5], "fast": [0, 300], "long": 3, "other": 1}),
        );
        assert_eq!(
            l,
            Limits {
                same: 0.0,
                burst: (5, 10.5),
                fast: (0, 300.0),
                long: 3
            }
        );
        // (not as it should be: the usual)
        let l = Limits::of(&json!({"same": -1, "burst": [5], "fast": [1.5, 300], "long": true}));
        assert_eq!(l, Limits::default());
        let l = Limits::of(&json!({"same": "600", "burst": "30", "long": 1e300}));
        assert_eq!(
            l,
            Limits {
                long: COUNT_MOST,
                ..Limits::default()
            }
        );
        // (very large: the most there may be, a day of seconds and `COUNT_MOST`)
        let l = Limits::of(
            &json!({"same": 1e9, "burst": [7, 1e9], "fast": [1e9, 90000], "long": 100001}),
        );
        assert_eq!(
            l,
            Limits {
                same: DAY,
                burst: (7, DAY),
                fast: (COUNT_MOST, DAY),
                long: COUNT_MOST
            }
        );
    }

    #[test]
    fn a_line_is_read_back_as_it_was_written_and_nothing_else_is_one() {
        let l = Line {
            at: 1765432100.25,
            kind: Kind::Call,
            to: "beta-2".into(),
            hash: "0123456789ab".into(),
        };
        assert_eq!(Line::read(l.text().trim_end()), Some(l));
        for bad in [
            "",
            "x mail a b",
            "1.0 nope a b",
            "1.0 mail a",
            "1.0 mail a b c",
            "inf mail a b",
            "1.0 mail  b",
        ] {
            assert_eq!(Line::read(bad), None, "{bad}");
        }
    }

    #[test]
    fn names_that_are_not_plain_are_kept_by_a_digest() {
        assert_eq!(key("alpha-1"), "alpha-1");
        assert_eq!(key("会话-1"), "会话-1");
        for odd in [
            "../x",
            "a b",
            ".hidden",
            "",
            "<b>x</b>",
            "a/b",
            "x\n1.0 mail y z",
        ] {
            let k = key(odd);
            assert!(k.starts_with('~') && k.len() == 17, "{odd:?}: {k}");
        }
        assert_ne!(key("a b"), key("a  b"));
        assert_eq!(text_hash("a  b\n c"), text_hash(" a b c "));
        assert_ne!(text_hash("a b c"), text_hash("a b d"));
    }

    #[test]
    fn a_span_is_said_as_a_person_says_it() {
        assert_eq!(span(300.0), "5 minutes");
        assert_eq!(span(60.0), "1 minute");
        assert_eq!(span(90.0), "90 seconds");
        assert_eq!(span(1.0), "1 second");
    }

    #[test]
    fn a_prompt_is_amail_s_by_its_beginning() {
        assert!(from_amail("[amail] 有新消息"));
        assert!(from_amail("  [amail] 1 new message for you (a):"));
        assert!(!from_amail("please look at [amail] mail"));
        assert!(!from_amail(""));
    }
}
