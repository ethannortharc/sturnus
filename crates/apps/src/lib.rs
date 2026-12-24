//! Apps (`docs/design/briefs/44-apps.md`): small programs of this machine as a thing of the deck. An app is a row of
//! the record: either **run by the deck** (a folder, a command, a port: started in a session and process group of its
//! own, what it prints written to a file, seen to live and to answer, started again when it ends, started with the
//! deck when it is wanted running) or **only an address** (something that runs already; the deck looks whether it
//! answers).
//!
//! This crate is a **built-in plugin** of the deck (`sturnus_deck::builtins`): the deck's parts know nothing of it.
//! It needs the record, the web tables and the sessions' line of events, and brings everything else itself: its
//! tables (beginning `ap_`), its route (`GET /api/apps`) and its action (`POST /api/apps`), its loop, its page
//! (`web/apps.js`, `web/apps.css`, carried in the program and given to the page while the plugin is on), and its
//! command (`amail app …`, `cli`). It reads what sessions and programs leave for it in the mail home's `apps/`
//! itself. What an app prints is in a folder beside the record (`apps/<id>/run.log`, `deploy.log`).
//!
//! Switched off by the person, it ends the programs it runs (`Apps::rest`), answers nothing and looks at nothing;
//! which apps were wanted running stays in the record, and they are started again when it is switched on. The deck
//! ending is another thing: the programs run on, each in a session of its own, and the next deck finds them.
//!
//! What a command of an app is: the person's own, or a session's (which could run it itself): the deck runs it as
//! the user it runs as, in the app's folder, with `/bin/sh -c`. Nothing of a name a person or a session gave is ever
//! part of a path the deck writes: the folder of an app's logs is named by its id.
//!
//! An app may offer **tools** to agents (`docs/design/briefs/45-apps-for-agents.md`): the deck keeps a key for each
//! app (`keys`), asks the app's tools' address what it offers and calls a tool there (`agent`), and holds the rules
//! of what a session may call, the limits, and the calls (`tools`). Sessions reach them through `amail app tools`
//! and `amail app call`, which wait for the deck's answer (`sturnus_mail::answered`). Whoever builds or adapts an
//! app has `amail app check` (`check`: the deck tries a running app against the contract), `amail app kit` (`kit`:
//! the kit, carried in the program, written into the app's folder) and `amail app guide` (how, in a page of text).

pub mod agent;
pub mod check;
pub mod cli;
pub mod keys;
pub mod kit;
pub mod mine;
pub mod routes;
pub mod run;
pub mod store;
pub mod tools;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use sturnus_base::py;
use sturnus_store::Book;

pub use routes::{Parts, builtin, plugin};
pub use store::App;

/// The name the plugin is loaded and provided under, and its id among the built-in plugins.
pub const APPS: &str = "apps";

/// Apps at most.
pub const APPS_MOST: usize = 40;
/// Characters of a name.
pub const NAME_MOST: usize = 40;
/// Characters of a command, of a folder, of an address.
pub const CMD_MOST: usize = 2000;
/// Characters of what an app says at a time.
pub const TEXT_MOST: usize = 400;
/// Events kept of an app, and shown.
pub const EVENTS_KEPT: usize = 200;
pub const EVENTS_SHOWN: usize = 60;
/// Bytes of what an app printed that are kept (past them, the last `LOG_KEPT`), and shown.
pub const LOG_MOST: u64 = 8 << 20;
pub const LOG_KEPT: u64 = 1 << 20;
pub const LOG_SHOWN: u64 = 64 << 10;
/// Where the ports the deck gives are taken from. Under 20000: the deck passes a page of this machine on to other
/// devices on a port it picks from 20000 up by the page's own (`pages`), and a port given to an app that does not
/// run just now must not be taken by that.
pub const PORT_BASE: u16 = 14100;
pub const PORT_SPAN: u16 = 800;
/// Hand-ins taken at one pass, and the most one may be to be read.
pub const HANDED_A_PASS: usize = 8;
/// What programs say of themselves (`amail app tell`) that may wait; past them the oldest go unread.
pub const HANDED_WAITING: usize = 64;
/// What was asked for (add, deploy, start, …) that may wait: none of it is let go short of this many.
pub const HANDED_ASKS: usize = 400;
pub const HANDED_BYTES: u64 = 8192;
/// A hand-in that lay this long (seconds) is not carried out: what was asked then is not what is wanted now.
pub const HANDED_OLD: f64 = 600.0;
/// A session is told of an app's alerts no more often than this (seconds).
pub const TELL_EVERY: f64 = 600.0;

// ---------- the tools of an app (`tools`, `agent`, `keys`) ----------

/// Tools of an app kept from one list, and rows of tools kept of an app in all (those no longer listed among them).
pub const TOOLS_MOST: usize = 64;
pub const TOOLS_KEPT: usize = 256;
/// Characters of a tool's name, of its sentence, of its arguments' schema as JSON.
pub const TOOL_NAME_MOST: usize = 64;
pub const TOOL_ABOUT_MOST: usize = 400;
pub const TOOL_ARGS_KEPT: usize = 8192;
/// Calls kept of an app, the page shows, and characters of a call's arguments kept with it.
pub const CALLS_KEPT: usize = 500;
pub const CALLS_SHOWN: usize = 50;
pub const CALL_ARGS_KEPT: usize = 200;
/// The arguments of a call as JSON, an answer read from an app, and what of it reaches a session (bytes).
pub const ARGS_MOST: usize = 64 << 10;
pub const ANSWER_MOST: usize = 1 << 20;
pub const SHOWN_MOST: usize = 64 << 10;
/// Seconds a call is given unless the command says more, and the most it may say.
pub const CALL_WAIT: f64 = 60.0;
pub const CALL_WAIT_MOST: f64 = 300.0;
/// Seconds an app is given to list its tools.
pub const LIST_WAIT: f64 = 20.0;
/// An app with a tools' address is asked for its tools at least this often (seconds) besides when it comes up.
pub const LIST_EVERY: f64 = 600.0;
/// Calls of one app under way at once; calls from one session in a minute.
pub const AT_ONCE: usize = 4;
pub const A_MINUTE: usize = 60;
/// Questions of sessions being answered at once, all apps together: past them a question is told the deck is busy.
pub const WORKERS_MOST: usize = 64;
/// Questions about one app answered at once (its calls, lists and checks together): an app that takes a request and
/// never answers holds no more of the deck's workers than this, and the other apps are still answered.
pub const WORKERS_AN_APP: usize = 8;

/// How long things are waited for (seconds). A test sets them low.
#[derive(Clone, Copy, Debug)]
pub struct Times {
    /// After its first, second … end in a row an app is started again after so long; the last holds from there on.
    pub again: [f64; 6],
    /// An end within this of the start counts as one in a row; as many of them as `again` has, and it is not tried
    /// again by itself.
    pub quick: f64,
    /// Between asking a program to end and ending it.
    pub grace: f64,
    /// A deploy waits this long for the port to answer.
    pub up_wait: f64,
    pub build_wait: f64,
    pub test_wait: f64,
    /// An app that is only an address is looked at this often.
    pub look: f64,
    /// What a folder is at (its commit) is read this often, while somebody looks at the page.
    pub rev: f64,
}

impl Default for Times {
    fn default() -> Times {
        Times {
            again: [1.0, 2.0, 5.0, 15.0, 30.0, 60.0],
            quick: 20.0,
            grace: 5.0,
            up_wait: 30.0,
            build_wait: 900.0,
            test_wait: 600.0,
            look: 30.0,
            rev: 30.0,
        }
    }
}

/// What the deck knows of an app now and keeps nowhere: lost when the deck ends, found again by looking.
#[derive(Default)]
pub struct Live {
    /// The program, when this process started it (its end is taken from here; one started by a deck before this one
    /// is known by its pid and the moment it began).
    pub child: Option<std::process::Child>,
    /// The leader of the app's process group (its pid) has gone, and how when this process started it, while others
    /// of the group run on: they are the app's program still.
    pub left: Option<(i64, Option<std::process::ExitStatus>)>,
    /// The step of a deploy that runs now (the pid its group is led by; 0: none), and whether the person or a
    /// session asked for the deploy to be given up.
    pub step: i64,
    pub cancel: bool,
    /// '' | `build` | `test` | `restart`: a deploy, a test or a restart under way, one at a time an app.
    pub busy: &'static str,
    /// Whether it answered at the last look, and under which name (`127.0.0.1`, or `localhost` when only `::1` does).
    pub up: bool,
    pub host: &'static str,
    pub looked: f64,
    /// Ends in a row, each within `Times::quick` of its start.
    pub quick: usize,
    /// When it is tried again.
    pub next: f64,
    /// When it was asked to end (0: it was not).
    pub stop_at: f64,
    /// Why it does not run: the last end, or what kept a start from going.
    pub why: Option<run::No>,
    /// What the folder is at, and when that was read.
    pub rev_now: String,
    pub rev_at: f64,
    /// When a session was last told of an alert of it.
    pub told: f64,
    /// Whether the pass has looked at it since this deck began: what a deck finds ended at its start is started
    /// again without a word.
    pub known: bool,
    /// A look at an address is under way.
    pub looking: bool,
    /// Its tools are to be asked for once it answers (it was started, or its address, its key or its path changed).
    pub list_due: bool,
    /// When its tools were last asked for, and why that did not go (none: it went, or nothing was asked).
    pub listed_at: f64,
    pub list_why: Option<tools::NotListed>,
    /// Lists of its tools asked for on threads of their own and not yet in (`list_soon`).
    pub lists: u32,
    /// It was said in the log that its old key could not be taken away (said once, not at every pass).
    pub unbound_said: bool,
    /// Calls of its tools under way.
    pub calls: usize,
    /// The person's own last call of one of its tools, from its page, and how many there were.
    pub mine: Option<mine::Mine>,
    pub mine_n: u64,
}

/// Told of what happens, as the page's line of events shows it.
pub type Note = Arc<dyn Fn(&str, bool) + Send + Sync>;
/// Mail from the deck to a session that is there: (to, the text, whether it is a question that wakes it).
pub type Mail = Arc<dyn Fn(&str, &str, bool) + Send + Sync>;
/// The TCP ports this user's programs listen on, on this machine: [(port, pid)].
pub type Listening = Arc<dyn Fn() -> Vec<(i64, i64)> + Send + Sync>;
/// Whether what listens on a port of this machine answers a browser with a page (`run::page_at`).
pub type PageAt = Arc<dyn Fn(u16) -> bool + Send + Sync>;
/// Ports of one program that are asked whether they are a page, and of all that was found at one look.
pub const PAGES_ASKED: usize = 16;
pub const PAGES_ASKED_ALL: usize = 40;
/// Seconds what a port answered is taken for what it is.
pub const PAGE_HOLDS: f64 = 60.0;
/// What each port asked said, by program and port: (when, whether it is a page).
pub type PagesSeen = HashMap<(i64, u16), (f64, bool)>;

/// The apps: the record, the deck's clock, how long things are waited for, the folder of what the apps print, what
/// is known of each now, and the gate one start passes at a time.
#[derive(Clone)]
pub struct Apps {
    pub book: Arc<Book>,
    pub clock: Arc<dyn Fn() -> f64 + Send + Sync>,
    pub times: Times,
    /// `apps/` beside the sessions' record: a folder an app, named by its id.
    pub state: PathBuf,
    pub live: Arc<Mutex<HashMap<String, Live>>>,
    pub note: Note,
    pub send: Mail,
    /// The TCP ports this user's programs listen on: [(port, pid)].
    pub listening: Listening,
    /// Whether a port of this machine answers with a page (a test says so itself), and what each one asked said,
    /// by program and port, with when.
    pub page: PageAt,
    pub pages: Arc<Mutex<PagesSeen>>,
    /// When the page last asked for the apps: what the folders are at is read only while somebody looks.
    pub asked: Arc<Mutex<f64>>,
    /// What was last written to the mail home as `apps.json`.
    pub written: Arc<Mutex<String>>,
    pub gate: Arc<Mutex<()>>,
    /// Set when the plugin is switched off (`rest`): from then on this one starts nothing. The plugin switched on
    /// again is another `Apps`.
    pub off: Arc<std::sync::atomic::AtomicBool>,
    /// What sessions asked that waits for an answer (`tools`): the questions under way, the calls each session made
    /// in the last minute, how many questions are being answered, one list of an app's tools at a time, and when
    /// what nobody came for was last swept.
    pub asking: tools::Asking,
}

impl Apps {
    /// The part over its record: its tables made where they are not yet, its folder beside the record (made when the
    /// first app is started).
    pub fn new(
        book: Arc<Book>,
        clock: Arc<dyn Fn() -> f64 + Send + Sync>,
        times: Times,
        note: Note,
        send: Mail,
        listening: Listening,
    ) -> anyhow::Result<Apps> {
        store::make_tables(&book)?;
        let state = PathBuf::from(py::pjoin(
            &py::dirname(&book.path.to_string_lossy()),
            "apps",
        ));
        Ok(Apps {
            book,
            clock,
            times,
            state,
            live: Arc::default(),
            note,
            send,
            listening,
            page: Arc::new(run::page_at),
            pages: Arc::default(),
            asked: Arc::default(),
            written: Arc::default(),
            gate: Arc::default(),
            off: Arc::default(),
            asking: tools::Asking::default(),
        })
    }

    pub fn now(&self) -> f64 {
        (self.clock)()
    }

    /// Whether the plugin was switched off since this one was made.
    pub fn is_off(&self) -> bool {
        self.off.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// The folder of what APP prints.
    pub fn folder_of(&self, id: &str) -> PathBuf {
        self.state.join(id)
    }

    /// What is known of the app ID now, read or changed under the lock.
    pub fn with<T>(&self, id: &str, f: impl FnOnce(&mut Live) -> T) -> T {
        let mut live = self.live.lock().unwrap_or_else(|e| e.into_inner());
        f(live.entry(id.to_string()).or_default())
    }
}

/// A new app's id: `a-` and ten hex digits.
pub fn new_id() -> String {
    format!("a-{}", &sturnus_mail::uuid4().replace('-', "")[..10])
}

/// Whether S is of the shape of an app's id.
pub fn is_id(s: &str) -> bool {
    s.len() == 12
        && s.starts_with("a-")
        && s[2..]
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// A name as it is compared: whatever its case, its width and its spaces.
pub fn name_key(name: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    py::squash(name)
        .nfkc()
        .collect::<String>()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// A name as it is kept: one line of at most `NAME_MOST` characters, with nothing a page would take for more than
/// text, and nothing a shell would inside double quotes (`$`, a backquote, a backslash, the quote itself): mail
/// from the deck gives a session commands to run with the name in them (`amail app log "NAME"`). None for anything
/// else.
pub fn a_name(name: &str) -> Option<String> {
    let name = py::squash(name);
    let n = name.chars().count();
    ((1..=NAME_MOST).contains(&n)
        && !name
            .chars()
            .any(|c| "<>\"`\\$“”".contains(c) || c.is_control() || agent::unseen(c)))
    .then_some(name)
}

/// A command as it is kept: one line of at most `CMD_MOST` characters (''. no command). None for anything else.
pub fn a_command(cmd: &str) -> Option<String> {
    let cmd = cmd.trim();
    (cmd.chars().count() <= CMD_MOST && !cmd.chars().any(|c| (c as u32) < 0x20 && c != '\t'))
        .then(|| cmd.to_string())
}

/// The path an app's page opens at: `/` and what a path may hold, at most 200 characters. None for anything else.
pub fn a_path(path: &str) -> Option<String> {
    let path = path.trim();
    if path.is_empty() {
        return Some("/".into());
    }
    (path.starts_with('/')
        && !path.starts_with("//")
        && path.len() <= 200
        && path
            .bytes()
            .all(|b| b.is_ascii_graphic() && !b"<>\"`\\'".contains(&b)))
    .then(|| path.to_string())
}

/// A whole http or https address with a host and no name and password in it, as an app that is only an address has
/// it: (the address, its host, its port). None for anything else.
pub fn an_address(url: &str) -> Option<(String, String, u16)> {
    let url = url.trim();
    if url.len() > CMD_MOST
        || url
            .chars()
            .any(|c| c.is_whitespace() || (c as u32) < 0x20 || "<>\"'`\\".contains(c))
    {
        return None;
    }
    let (rest, usual) = match (url.strip_prefix("http://"), url.strip_prefix("https://")) {
        (Some(r), _) => (r, 80),
        (_, Some(r)) => (r, 443),
        _ => return None,
    };
    let netloc = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    if netloc.is_empty() || netloc.contains('@') || !netloc.is_ascii() {
        return None;
    }
    let (host, port): (String, u16) = match netloc.strip_prefix('[') {
        // (an IPv6 address in its brackets)
        Some(v6) => {
            let (h, after) = v6.split_once(']')?;
            let port = match after.strip_prefix(':') {
                Some(p) => p.parse().ok()?,
                None if after.is_empty() => usual,
                None => return None,
            };
            h.parse::<std::net::Ipv6Addr>().ok()?;
            (h.to_string(), port)
        }
        None => {
            let (h, port) = match netloc.rsplit_once(':') {
                Some((h, p)) => (h, p.parse().ok()?),
                None => (netloc, usual),
            };
            if h.is_empty() || h.contains(':') {
                return None;
            }
            (h.to_string(), port)
        }
    };
    (port != 0).then(|| (url.to_string(), host, port))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_one_line_and_compared_whatever_its_case_and_spaces() {
        assert_eq!(a_name("  the   monitor ").as_deref(), Some("the monitor"));
        assert_eq!(a_name(""), None);
        assert_eq!(a_name(&"x".repeat(NAME_MOST + 1)), None);
        assert!(a_name(&"监".repeat(NAME_MOST)).is_some());
        for bad in ["a<b", "a\"b", "a`b", "a\\b", "a\u{1}b"] {
            assert_eq!(a_name(bad), None, "{bad:?}");
        }
        assert_eq!(name_key("The  Monitor"), name_key("the monitor"));
        assert_eq!(name_key("Ｍonitor"), name_key("monitor"));
        assert_ne!(name_key("monitor"), name_key("monitor 2"));
    }

    #[test]
    fn an_id_has_its_shape() {
        let id = new_id();
        assert!(is_id(&id), "{id}");
        for bad in [
            "",
            "a-",
            "a-12345",
            "b-0123456789",
            "a-012345678G",
            "a-0123456789a",
            "../a-01234567",
        ] {
            assert!(!is_id(bad), "{bad:?}");
        }
    }

    #[test]
    fn a_command_is_one_line_and_a_path_begins_at_the_root() {
        assert_eq!(a_command("  npm start ").as_deref(), Some("npm start"));
        assert_eq!(a_command("").as_deref(), Some(""));
        assert_eq!(a_command("a\nb"), None);
        assert_eq!(a_command(&"x".repeat(CMD_MOST + 1)), None);
        assert_eq!(a_path("").as_deref(), Some("/"));
        assert_eq!(a_path("/status?x=1").as_deref(), Some("/status?x=1"));
        for bad in ["status", "//elsewhere", "/a b", "/a<b", "/a\"b"] {
            assert_eq!(a_path(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn an_address_is_whole_and_names_nobody() {
        let a = |u: &str| an_address(u).map(|(_, h, p)| (h, p));
        assert_eq!(
            a("http://127.0.0.1:9090/x"),
            Some(("127.0.0.1".into(), 9090))
        );
        assert_eq!(a("https://nas.example"), Some(("nas.example".into(), 443)));
        assert_eq!(a("http://[::1]:8080/"), Some(("::1".into(), 8080)));
        assert_eq!(a("http://[::1]/"), Some(("::1".into(), 80)));
        for bad in [
            "",
            "ftp://x",
            "http://",
            "http://user:pw@host/",
            "http://host:0/",
            "http://host:99999/",
            "http://ho st/",
            "http://host/<x>",
            "http://[::1/",
            "http://[nothex]/",
        ] {
            assert_eq!(a(bad), None, "{bad:?}");
        }
    }
}
