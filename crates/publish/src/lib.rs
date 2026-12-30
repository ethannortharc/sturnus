//! Publish (`docs/design/briefs/47-publish.md`): a project's words to the platforms, as a part of the deck. Step 1.
//!
//! The things: a **platform** is a file (`platforms`: six shipped in the program, the person's own beside the
//! settings, which win by id); a **secret** is a named credential a platform's file asks for, kept apart (`secrets`);
//! a **piece** is one thing to say about one project (a matter); a **version** is the piece as written for one
//! platform; a **post** is a version that was sent, with its link and its numbers over time (`store`).
//!
//! A version's life: `draft` → `ready` (the person said it is final; refused while anything is over a limit or
//! missing) → `filling` (a session fills the compose page; optional) → `posted` (with its link) or back to `ready`;
//! `dropped`. Only the person moves one to `ready` and to `posted`; nothing is ever sent by the deck itself.
//!
//! This crate is a **built-in plugin** of the deck (`sturnus_deck::builtins`), as apps are: the deck's parts know
//! nothing of it. It brings its tables (beginning `pb_`), its route (`GET /api/publish`) and its action
//! (`POST /api/publish`), its loops (the numbers read back once a day: `look`; the sessions' questions: `asked`),
//! its page (`web/publish.js`, `web/publish.css`), and its command (`amail publish …`, `cli`; `sturnus secret …`).
//! What it needs of the deck beside the record is behind one trait (`Around`): the matters, a matter's package and
//! files, the settings, a session started, the model's readiness; a test gives a stand-in.
//!
//! Drafting asks the deck's model (`draft`); the numbers come from fetchers fixed in code (`look`), each a function
//! of (the post's id there, a secret) to numbers, whose addresses no file can name.

pub mod asked;
pub mod cli;
pub mod draft;
pub mod fill;
pub mod look;
pub mod platforms;
pub mod routes;
pub mod secrets;
pub mod store;

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Map, Value};
use sturnus_deck::api::Model;
use sturnus_store::Book;

pub use routes::{Parts, builtin, plugin};

/// The name the plugin is loaded and provided under, and its id among the built-in plugins.
pub const PUBLISH: &str = "publish";

/// Pieces kept in all; pieces and versions all sessions together write in a day.
pub const PIECES_MOST: i64 = 4000;
pub const PIECES_A_DAY: i64 = 10;
pub const VERSIONS_A_DAY: i64 = 60;
/// Characters of a piece's title and what it says; of a version's title, text, summary, place and each tag; tags and
/// files at most; characters of a link, of an account's line and its note.
pub const TITLE_MOST: usize = 300;
pub const SAY_MOST: usize = 8000;
pub const TEXT_MOST: usize = 40_000;
pub const SUMMARY_MOST: usize = 1000;
pub const WHERE_MOST: usize = 100;
pub const TAGS_MOST: usize = 50;
pub const TAG_MOST: usize = 100;
pub const FILES_MOST: usize = 20;
pub const LINK_MOST: usize = 2000;
pub const ACCOUNT_MOST: usize = 100;
pub const NOTE_MOST: usize = 300;
/// Platforms a click drafts for at most (one model call each).
pub const DRAFT_MOST: usize = 8;
/// Characters of a fault kept, and of what of a package the model is given.
pub const FAULT_MOST: usize = 300;
pub const PACKAGE_MOST: usize = 6000;
/// The most `GET /api/publish` answers (bytes of JSON).
pub const ANSWER_MOST: usize = 2 << 20;
/// Days of numbers a post's curve is given.
pub const CURVE_DAYS: i64 = 30;
/// Questions all sessions together ask in a minute, at most.
pub const ASKS_A_MINUTE_ALL: usize = 120;

/// The deck's clock.
pub type Clock = Arc<dyn Fn() -> f64 + Send + Sync>;

/// A matter as publish names it: its id (the one it stands for, merges followed), its title, and its folder ('' when
/// it has none).
#[derive(Clone, Debug, PartialEq)]
pub struct Matter {
    pub id: String,
    pub title: String,
    pub folder: String,
}

/// A file of a matter's 「页面和文件」 as a piece may use it: its id there, its name, its kind (`image`, `video` or
/// `other`, by the name's ending), where it lies on this machine ('' when that is not known) and its size; and which
/// of its versions this is ('' when that is not known): another one once the file was given again, or changed.
#[derive(Clone, Debug, PartialEq)]
pub struct FileOf {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub path: String,
    pub size: u64,
    pub version: String,
}

/// What publish needs of the deck beside the record: the deck's own (`routes::Real`), or a test's stand-in.
pub trait Around: Send + Sync {
    /// Every matter that is not put away nor merged into another, in the desk's order.
    fn matters(&self) -> Vec<Matter>;
    /// The matter an id names (merges followed); None for none.
    fn matter(&self, id: &str) -> Option<Matter>;
    /// The matter of the repository the folder FOLDER is in, as `amail find` finds it; None for none.
    fn matter_of_folder(&self, folder: &str) -> Option<Matter>;
    /// The matter's package as kept (`docs/package.md`); None when it has none.
    fn package(&self, mid: &str) -> Option<Value>;
    /// The files of the matter's 「页面和文件」.
    fn files(&self, mid: &str) -> Vec<FileOf>;
    /// A session of AGENT (`claude` | `codex`) started in the folder CWD with PROMPT as its first words, as a
    /// workflow's step is started (HOW: the model, effort and mode it is started with, `sturnus_deck::matters::how_words`),
    /// and those words written down as the deck's (`deck_said`): the kept id of the session, or None.
    fn start(
        &self,
        agent: &str,
        cwd: &str,
        prompt: &str,
        title: &str,
        how: &Map<String, Value>,
    ) -> anyhow::Result<Option<String>>;
    /// Publish's own settings (`plugins.publish` of the deck's settings).
    fn settings(&self) -> Value;
    /// Publish's own settings changed and saved: CHANGE is given them as they stand, under the lock they are written
    /// under, so that what another change saved a moment before is not put back by a copy read earlier.
    fn settings_change(
        &self,
        change: &mut dyn FnMut(&mut Map<String, Value>),
    ) -> anyhow::Result<()>;
    /// A line for the page's events.
    fn note(&self, text: &str, ok: bool);
    /// Whether the model drafting is asked of may be given the person's words: one that runs with no tools (Claude
    /// Code as the deck calls it, or a plain model address).
    fn model_reads(&self) -> bool;
}

/// What publish knows now and keeps nowhere.
#[derive(Default)]
pub struct Live {
    /// The versions being drafted by the model just now: (piece, platform) → since when.
    pub drafting: HashMap<(String, String), f64>,
    /// The posts (and pieces) whose numbers are being read just now.
    pub looking: HashSet<String>,
    /// The versions being handed to a session just now: a session is started before its version says so, and asked
    /// twice meanwhile, a second one would be started (`version_fill`).
    pub handing: HashSet<String>,
    /// When the sessions' last questions were asked (`ASKS_A_MINUTE_ALL`).
    pub asks: VecDeque<f64>,
}

/// Publish: its record, the deck's clock, what it needs of the deck, the model, the secrets, where the person's own
/// platform files are, where numbers are read from, what is known now, and whether it was switched off.
#[derive(Clone)]
pub struct Publish {
    pub book: Arc<Book>,
    pub clock: Clock,
    pub around: Arc<dyn Around>,
    pub model: Arc<dyn Model>,
    pub secrets: Arc<secrets::Secrets>,
    /// The person's own platform files (`~/.config/sturnus/publish/platforms`, beside the deck's settings).
    pub own: PathBuf,
    pub bases: look::Bases,
    /// How long a model is given for one answer (seconds).
    pub model_wait: f64,
    pub live: Arc<Mutex<Live>>,
    pub off: Arc<AtomicBool>,
}

impl Publish {
    /// Publish over its record: its tables made where they are not yet.
    pub fn new(
        book: Arc<Book>,
        clock: Clock,
        around: Arc<dyn Around>,
        model: Arc<dyn Model>,
    ) -> anyhow::Result<Publish> {
        store::make_tables(&book)?;
        Ok(Publish {
            book,
            clock,
            around,
            model,
            secrets: Arc::new(secrets::Secrets::files(secrets::folder())),
            own: platforms::own_folder(),
            bases: look::Bases::real(),
            model_wait: 180.0,
            live: Arc::default(),
            off: Arc::default(),
        })
    }

    pub fn now(&self) -> f64 {
        (self.clock)()
    }

    /// Whether the plugin was switched off since this one was made.
    pub fn is_off(&self) -> bool {
        self.off.load(Ordering::SeqCst)
    }

    /// What is known now, read or changed under the lock.
    pub fn with<T>(&self, f: impl FnOnce(&mut Live) -> T) -> T {
        let mut live = self.live.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut live)
    }
}

// ---------- ids and texts ----------

fn hex(n: usize) -> String {
    sturnus_mail::uuid4().replace('-', "")[..n].to_string()
}

/// A new piece's id: `p-` and ten hex digits.
pub fn new_piece_id() -> String {
    format!("p-{}", hex(10))
}

/// A new version's id: `v-` and ten hex digits.
pub fn new_version_id() -> String {
    format!("v-{}", hex(10))
}

fn id_of(s: &str, head: &str) -> bool {
    s.len() == 12
        && s.starts_with(head)
        && s[2..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Whether S is of the shape of a piece's id.
pub fn is_piece_id(s: &str) -> bool {
    id_of(s, "p-")
}

/// Whether S is of the shape of a version's id.
pub fn is_version_id(s: &str) -> bool {
    id_of(s, "v-")
}

/// A text as it is counted against a platform's limits and the record's: its characters after NFC, as the person
/// reads them (not its bytes, not halves of a character). The page counts the same way (`String.normalize('NFC')`,
/// then its code points).
pub fn count(s: &str) -> usize {
    use unicode_normalization::UnicodeNormalization;
    s.nfc().count()
}

/// How X counts a text against its limit (twitter-text's configuration v3, as a platform file's `"count": "x"` asks):
/// after NFC, an address (`http://` or `https://`, its letters of either case, up to the first character that cannot
/// be in one: white space, or any character outside ASCII, such as a Chinese one or the `，。、；：！？）】」』` that
/// Chinese text puts right after an address) is 23 whatever its length; any other character weighs 1 when its code
/// point is in 0–4351, 8192–8205, 8208–8223 or 8242–8247, and 2 otherwise. (X counts an emoji sequence as 2; here each
/// of its code points is weighed by the rule above, which never counts less.) The page counts the same way
/// (`pbCountX`).
pub fn count_x(s: &str) -> usize {
    use unicode_normalization::UnicodeNormalization;
    let t: Vec<char> = s.nfc().collect();
    let starts = |i: usize, head: &[u8]| -> bool {
        t.len() >= i + head.len()
            && t[i..i + head.len()]
                .iter()
                .zip(head)
                .all(|(a, b)| a.to_ascii_lowercase() == char::from(*b))
    };
    let mut n = 0;
    let mut i = 0;
    while i < t.len() {
        if starts(i, b"http://") || starts(i, b"https://") {
            while i < t.len() && in_address(t[i]) {
                i += 1;
            }
            n += X_LINK;
            continue;
        }
        n += x_weight(t[i]);
        i += 1;
    }
    n
}

/// What X counts an address as.
pub const X_LINK: usize = 23;

/// Whether C can be in an address as `count_x` reads one: a character of ASCII that is not white space.
pub fn in_address(c: char) -> bool {
    c.is_ascii() && !c.is_whitespace()
}

/// What one character weighs as X counts.
pub fn x_weight(c: char) -> usize {
    match c as u32 {
        0..=4351 | 8192..=8205 | 8208..=8223 | 8242..=8247 => 1,
        _ => 2,
    }
}

/// A text counted as a platform file's field says (`count`: `x`, or the characters as the person reads them).
pub fn count_as(how: &str, s: &str) -> usize {
    if how == "x" { count_x(s) } else { count(s) }
}

/// When a version changed, as it is kept: NOW, or a moment after the last change when the clock has not moved since,
/// so that what a page drew (`at`) is never taken for what is there after a change.
pub fn stamp(last: f64, now: f64) -> f64 {
    if now > last { now } else { last + 0.001 }
}

/// TEXT as it is kept: NFC, without a control character but a new line and a tab, its ends trimmed, cut to MOST
/// characters.
pub fn kept(text: &str, most: usize) -> String {
    use unicode_normalization::UnicodeNormalization;
    let t: String = text
        .nfc()
        .filter(|c| *c == '\n' || *c == '\t' || !c.is_control())
        .collect();
    let t = t.replace("\r\n", "\n");
    sturnus_base::py_slice(t.trim(), 0, most).to_string()
}

/// One line as it is kept: white space run together, nothing that shows nothing or turns the reading order, at most
/// MOST characters. None when it is longer.
pub fn one_line(text: &str, most: usize) -> Option<String> {
    let t: String = sturnus_base::py::squash(text)
        .chars()
        .filter(|c| !c.is_control() && !sturnus_base::text::unseen(*c))
        .collect();
    (count(&t) <= most).then(|| t.trim().to_string())
}

/// A whole http or https address of at most `LINK_MOST` characters, with a host, no white space, no control
/// character and nothing a page or a shell would take for more than text. None for anything else.
pub fn a_link(url: &str) -> Option<String> {
    let url = url.trim();
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let host = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    (url.len() <= LINK_MOST
        && !host.is_empty()
        && !host.contains('@')
        && !url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "<>\"'`\\".contains(c)))
    .then(|| url.to_string())
}

/// What a fault from outside is kept as: the secret given (when there is one) and anything that looks like one
/// taken out (`sturnus_base::text::hide_secrets`), one line, at most `FAULT_MOST` characters.
pub fn fault_kept(text: &str, secret: &str) -> String {
    let t = if secret.len() >= 8 {
        text.replace(secret, "[the key]")
    } else {
        text.to_string()
    };
    let t = sturnus_base::text::hide_secrets(&t);
    let t = sturnus_base::py::squash(&t);
    sturnus_base::py_slice(&t, 0, FAULT_MOST).to_string()
}

/// The day a moment falls on, as the numbers are kept by: days since 1970-01-01 (UTC).
pub fn day_of(t: f64) -> i64 {
    (t / 86400.0).floor() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_have_their_shape() {
        assert!(is_piece_id(&new_piece_id()));
        assert!(is_version_id(&new_version_id()));
        assert!(!is_piece_id(&new_version_id()));
        for bad in ["", "p-", "p-0123456789a", "p-012345678G", "../p-0123456"] {
            assert!(!is_piece_id(bad), "{bad}");
        }
    }

    #[test]
    fn a_text_is_counted_as_it_is_read() {
        assert_eq!(count("abc"), 3);
        assert_eq!(count("小红书"), 3);
        // (an e and its accent apart are one letter once put together)
        assert_eq!(count("e\u{301}"), 1);
        assert_eq!(kept("  a\u{1}b\r\nc  ", 10), "ab\nc");
        assert_eq!(kept("abcdef", 3), "abc");
        assert_eq!(one_line(" a \n b ", 10).as_deref(), Some("a b"));
        assert_eq!(one_line("abcdef", 3), None);
    }

    #[test]
    fn a_link_is_whole_and_plain() {
        assert!(a_link("https://example.invalid/x?y=1").is_some());
        for bad in [
            "",
            "example.invalid",
            "ftp://x",
            "https://",
            "https://a b",
            "https://u:p@host/",
            "https://h/<x>",
            "javascript:alert(1)",
        ] {
            assert!(a_link(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn a_fault_keeps_no_secret() {
        let key = concat!("AIza", "SyFAKEFAKEFAKEFAKEFAKEFAKEFAKE12");
        let f = fault_kept(&format!("bad request to /v3/videos?key={key}: 400"), key);
        assert!(!f.contains(key), "{f}");
        assert!(fault_kept(&"x".repeat(1000), "").chars().count() <= FAULT_MOST);
    }
}
