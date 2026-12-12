//! Push (`docs/design/briefs/56-notify.md`): one small request to a destination the person set, when a session has
//! been stopped for `WAIT` seconds at a prompt only the person can answer. For that case alone: the person's rule is
//! that only a question that truly blocks gets his attention.
//!
//! **When.** A session that waits on the person as the page shows it (`util::standing`: its own program stopped at a
//! prompt, `util::needs_person`, and it has not exited), and, for one at work, at a question of the turn under way
//! (`at_prompt`), still does `WAIT` seconds after the prompt began is due: once for a prompt (`store`, kept across a
//! restart), and at most one push in `EVERY` seconds, the prompts that come due within it going together in the next
//! one ("3 sessions are waiting for your answer"); one answered meanwhile is no longer in it. Nothing is sent in the
//! quiet hours, and a prompt that comes due in them, or would have gone in them, is not sent later either; nor is one
//! that came due more than `LATE` seconds before the plugin began watching (switched on, a destination set, the deck
//! started): what has waited that long is no news. A prompt is known by the session's id and the moment it began
//! (`prompts`): the moment the session has waited since without a break, never before the turn under way began (its
//! question's tool, for a question put by a tool, `util::ASKS`, and the wait that follows it; else the moment it came
//! to wait); a later prompt of the same session is another.
//!
//! **What.** The title, one line in the person's language (the language of the page the settings were last saved
//! from): the session's name as the page names it, in quotes and cleaned of anything but letters, digits, spaces,
//! `-` and `_` (`plain_name`: it is text a session or a model chose, and it goes to a lock screen), and that it
//! waits for an answer; or how many wait, or no name at all when the settings say so; and, only when the person
//! switched it on (`Settings::links`), a link to the session's page at the address the phone reaches the deck at (the
//! settings' own, else the tailnet's by this machine's name; none when neither is known). Nothing of the prompt: no
//! command, file, question, folder. In one of two forms (`send::Form`), to one URL, with a token kept as a secret
//! (`TOKEN`, in the secrets' layer of `sturnus_publish::secrets`), sent as `Authorization: Bearer`.
//!
//! **Who.** Only the person, signed in on the settings page, sets any of it (`routes`): a phone's key does not, and
//! no word of `amail` reads or changes it, so that no session can point the pushes elsewhere or silence them. The
//! token belongs to the address it was set for: a save that moves the address elsewhere drops it.
//!
//! **Sending** is on a thread of its own, one push at a time, `TRY_FOR` for a try and one more try after a failure
//! that another try could get past (the network, a 5xx; `send::Failed`): the deck's other work does not wait on a
//! destination that does not answer, and the sending is let go whatever becomes of the thread (`Sending`). What became
//! of the last one is kept for the settings, the reason with secrets and the address taken out; a push the deck ended
//! in the middle of is said as not sent when the plugin next begins (`Push::note_interrupted`), and not sent again.
//!
//! This crate is a **built-in plugin** of the deck (`sturnus_deck::builtins`): its tables (`pu_`, in the sessions'
//! record), its route (`GET /api/push`), its action (`POST /api/push`: `set`, `token_drop`, `test`), its loop, and
//! its page (`web/push.js`: a section of 设置 → 通知, and a line under its row in 设置 → 程序和插件). It brings no
//! command to `amail`. Switched off, its loop, route, action and page go; its settings and record stay.

pub mod routes;
pub mod send;
pub mod store;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::{Map, Value, json};
use sturnus_base::{Lang, py, tx, with_lang};
use sturnus_deck::config::Config;
use sturnus_deck::tailnet::Tailnet;
use sturnus_deck::util::{ASKS, standing};
use sturnus_publish::secrets::Secrets;
use sturnus_store::Book;

pub use routes::{Parts, builtin, plugin};
pub use send::{Form, Said};

/// The name the plugin is loaded and provided under, its id among the built-in plugins, and its key in the settings.
pub const PUSH: &str = "push";
/// The name its token is kept under among the secrets.
pub const TOKEN: &str = "push_token";
/// Seconds a prompt must still wait, after it began, before it is pushed.
pub const WAIT: f64 = 20.0;
/// Seconds between two pushes for prompts, at least.
pub const EVERY: f64 = 60.0;
/// Seconds before the plugin began watching within which a prompt that came due then is still pushed.
pub const LATE: f64 = 600.0;
/// Seconds between the passes, with a destination and without one.
pub const PASS: f64 = 1.0;
pub const IDLE: f64 = 5.0;
/// Seconds the record keeps a prompt dealt with.
pub const KEEP: f64 = 30.0 * 86400.0;
/// Seconds between two tests, at least.
pub const TEST_EVERY: f64 = 10.0;
/// Characters of a session's name in a push, at most.
pub const NAME_MOST: usize = 40;
/// How long one try is given, and the pause before the second.
pub const TRY_FOR: Duration = Duration::from_secs(10);
pub const AGAIN_AFTER: Duration = Duration::from_secs(2);

/// The deck's clock.
pub type Clock = Arc<dyn Fn() -> f64 + Send + Sync>;
/// The sessions as the deck has them now: all of the last collect (`Sessions::everyone`) and the state the page
/// polls (`Sessions::state`, whose `kept` names the sessions as the page does).
pub type Look =
    Arc<dyn Fn() -> (Arc<Vec<Map<String, Value>>>, Arc<Map<String, Value>>) + Send + Sync>;

/// The settings (`push` in the settings' file), as they hold.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Where pushes go ('' none: nothing is sent).
    pub url: String,
    pub form: Form,
    /// Whether the line names the session.
    pub names: bool,
    /// Whether a push carries a link: off until the person switches it on (the link holds this machine's name on the
    /// private network, and the service the person chose sees it).
    pub links: bool,
    /// The address the phone reaches the deck at, as the person set it ('' the tailnet's).
    pub link: String,
    /// The quiet hours: from and to, minutes of the day by this machine's clock.
    pub quiet: Option<(u32, u32)>,
    /// The language pushes are written in: the page's when the settings were last saved.
    pub lang: Lang,
}

/// `HH:MM` as minutes of the day; None for anything else.
pub fn minutes(t: &str) -> Option<u32> {
    let (h, m) = t.trim().split_once(':')?;
    let two = |x: &str| x.len() == 2 && x.bytes().all(|b| b.is_ascii_digit());
    if !two(h) || !two(m) {
        return None;
    }
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// Minutes of the day as `HH:MM`.
pub fn clock_text(m: u32) -> String {
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// The switch K of P (the settings, or what the page saved): on only when it is JSON's `true`, and anything else that
/// stands there is off (a string "false" is no `true`, nor is "yes" or 1); USUAL when nothing stands there.
pub fn switch(p: &Value, k: &str, usual: bool) -> bool {
    match p.get(k) {
        None => usual,
        Some(v) => *v == Value::Bool(true),
    }
}

impl Settings {
    /// As the settings hold them: P, what they keep under `push`.
    pub fn of(p: &Value) -> Settings {
        let word = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or("").trim();
        let quiet = match (minutes(word("quiet_from")), minutes(word("quiet_to"))) {
            (Some(a), Some(b)) if a != b => Some((a, b)),
            _ => None,
        };
        Settings {
            url: send::destination(word("url")).unwrap_or_default(),
            form: Form::of(word("form")).unwrap_or(Form::Ntfy),
            names: switch(p, "names", true),
            links: switch(p, "links", false),
            link: send::deck_address(word("link")).unwrap_or_default(),
            quiet,
            lang: if word("lang") == "en" {
                Lang::En
            } else {
                Lang::Zh
            },
        }
    }

    /// Whether the moment T falls in the quiet hours.
    pub fn quiet_at(&self, t: f64) -> bool {
        let Some((a, b)) = self.quiet else {
            return false;
        };
        let lt = py::localtime(t);
        let m = (lt.hour * 60 + lt.min) as u32;
        if a < b {
            (a..b).contains(&m)
        } else {
            m >= a || m < b
        }
    }
}

/// A prompt a session is stopped at: the session's id, the moment the prompt began, the key it is known by, and the
/// session's name as the page names it (`plain_name`).
#[derive(Clone, Debug, PartialEq)]
pub struct Prompt {
    pub sid: String,
    pub start: f64,
    pub key: String,
    pub name: String,
}

fn text<'a>(o: &'a Map<String, Value>, k: &str) -> &'a str {
    o.get(k).and_then(Value::as_str).unwrap_or("").trim()
}

fn num(o: &Map<String, Value>, k: &str) -> f64 {
    py::num0(o.get(k).unwrap_or(&Value::Null))
}

/// The key a prompt of the session SID that began at START is known by.
pub fn key_of(sid: &str, start: f64) -> String {
    format!("{sid}@{start:.3}")
}

/// The moment the question S put by its own tool (`util::ASKS`) began, while that tool has not ended.
fn asked_at(s: &Map<String, Value>) -> Option<f64> {
    (ASKS.contains(&text(s, "tool")) && num(s, "tool_at") > num(s, "tool_end"))
        .then(|| num(s, "tool_at"))
}

/// Whether S is at a prompt that waits on the person: as the page shows it (`standing`), and, for a session at work,
/// at a question of the turn under way (`tool_at >= since`). A question the person turned down at the terminal gets
/// no end of its own: when the person then begins a new turn, the page reads the session as waiting until that
/// turn's first tool call, while the person is at the terminal and waits on nothing.
pub fn at_prompt(s: &Map<String, Value>) -> bool {
    standing(s).0 == "waiting"
        && (text(s, "state") != "working" || asked_at(s).is_some_and(|t| t >= num(s, "since")))
}

/// When the prompt S is at began: the moment it has waited since without a break, never before the turn under way
/// began. For a session at work at a question of its turn, the question's (`at_prompt`). For one its program says
/// waits, the moment it came to wait; or its question's, when the wait followed that question without a break (it
/// may come a moment after the question began: the same prompt): SAME says whether it did, given the session's id and
/// the moment the question began.
fn start_of(s: &Map<String, Value>, same: &dyn Fn(&str, f64) -> bool) -> f64 {
    let since = num(s, "since");
    match asked_at(s) {
        Some(t) if text(s, "state") == "working" => t,
        Some(t) if t <= since && same(text(s, "id"), t) => t,
        _ => since,
    }
}

/// Characters a font may draw as nothing that are still letters to Unicode (the Hangul fillers, Khmer's inherent
/// vowels): taken out with the rest.
const BLANK_LETTERS: [char; 6] = [
    '\u{115F}', '\u{1160}', '\u{17B4}', '\u{17B5}', '\u{3164}', '\u{FFA0}',
];

/// Whether C, a letter to Unicode, is drawn as a mark of punctuation: the click letters (`ǀ` `ǃ`), the spacing
/// modifier letters (`ː`), Lisu's tone letters (`ꓸ` `ꓽ`: a dot, a colon) and the modifier tone letters. With them a
/// name could still be made to read as a host name or an address.
fn mark_letter(c: char) -> bool {
    matches!(c, '\u{01C0}'..='\u{01C3}' | '\u{02B0}'..='\u{02FF}' | '\u{A4F8}'..='\u{A4FD}' | '\u{A700}'..='\u{A721}' | '\u{A788}')
}

/// A session's name T as it may go out on a lock screen: it is text a session or a model chose. Only letters and
/// digits of any script, spaces, `-` and `_`; every other character becomes a space (so no format, bidirectional or
/// zero-width character, no line of its own, and nothing that makes a link: no `:`, `/`, `@`, and no dot, since a
/// phone makes a bare domain a link; nor a letter that is drawn as one of those, `mark_letter`); spaces run together;
/// at most `NAME_MOST` characters, cut after a whole word where there is one. '' when nothing is left.
pub fn plain_name(t: &str) -> String {
    let kept: String = t
        .chars()
        .map(|c| {
            let letter = c.is_alphanumeric() && !BLANK_LETTERS.contains(&c) && !mark_letter(c);
            if letter || matches!(c, '-' | '_') {
                c
            } else {
                ' '
            }
        })
        .collect();
    let words: Vec<&str> = kept.split(' ').filter(|w| !w.is_empty()).collect();
    let all: Vec<char> = words.join(" ").chars().collect();
    if all.len() <= NAME_MOST {
        return all.into_iter().collect();
    }
    let mut cut = &all[..NAME_MOST];
    if all[NAME_MOST] != ' '
        && let Some(i) = cut.iter().rposition(|c| *c == ' ')
    {
        cut = &cut[..i];
    }
    cut.iter().collect::<String>().trim_end().to_string()
}

/// A session's name as the page names it (`kTitle`: the title of the session that lasts, the live one's while it is
/// not starting, the names), as it may go out (`plain_name`); '' for none.
fn name_of(s: &Map<String, Value>, kept: &[Value]) -> String {
    let id = text(s, "id");
    let k = kept
        .iter()
        .filter_map(Value::as_object)
        .find(|k| !id.is_empty() && text(k, "live") == id);
    let live_title =
        (!py::truthy(s.get("starting").unwrap_or(&Value::Null))).then(|| text(s, "title"));
    let picked = [
        k.map(|k| text(k, "title")),
        live_title,
        k.map(|k| text(k, "name")),
        Some(text(s, "name")),
    ]
    .into_iter()
    .flatten()
    .find(|t| !t.is_empty())
    .unwrap_or("");
    plain_name(picked)
}

/// The prompts the sessions are stopped at (`at_prompt`), each once, each begun when `start_of` says; SAME as there.
pub fn prompts(
    everyone: &[Map<String, Value>],
    state: &Map<String, Value>,
    same: &dyn Fn(&str, f64) -> bool,
) -> Vec<Prompt> {
    let kept: &[Value] = state
        .get("kept")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice);
    let mut out: Vec<Prompt> = Vec::new();
    for s in everyone.iter().filter(|s| at_prompt(s)) {
        let sid = text(s, "id");
        if sid.is_empty() || out.iter().any(|p| p.sid == sid) {
            continue;
        }
        let start = start_of(s, same);
        out.push(Prompt {
            sid: sid.to_string(),
            start,
            key: key_of(sid, start),
            name: name_of(s, kept),
        });
    }
    out
}

/// What a push says, in the language of the moment: for PROMPTS (one by its name, in quotes, when NAMES, else how
/// many), or a test (none).
pub fn line(prompts: &[Prompt], names: bool) -> String {
    match prompts {
        [] => tx(
            "测试推送：有会话停下来等你回答时，会这样通知你",
            "A test push: this is how you are told when a session stops for your answer",
        )
        .to_string(),
        [p] if names && !p.name.is_empty() => tx(
            &format!("「{}」在等你回答", p.name),
            &format!("“{}” is waiting for your answer", p.name),
        )
        .to_string(),
        [_] => tx(
            "有一个会话在等你回答",
            "A session is waiting for your answer",
        )
        .to_string(),
        many => tx(
            &format!("{} 个会话在等你回答", many.len()),
            &format!("{} sessions are waiting for your answer", many.len()),
        )
        .to_string(),
    }
}

/// Where a push for PROMPTS leads, at the deck's address BASE ('' none known: nowhere): one session's page when it
/// names that session; else the sessions that wait (and for a test, the deck itself).
pub fn link(prompts: &[Prompt], names: bool, base: &str) -> Option<String> {
    if base.is_empty() {
        return None;
    }
    Some(match prompts {
        [] => format!("{base}/"),
        [p] if names => format!("{base}/#/s/{}", py::url_quote(&p.sid, "")),
        _ => format!("{base}/#/need"),
    })
}

/// The plugin: the record, the deck's clock, the settings, the sessions, the tailnet (the deck's address from the
/// phone), the secrets; how long a try is given and the pause before the second; and what it holds in memory.
#[derive(Clone)]
pub struct Push {
    pub book: Arc<Book>,
    pub clock: Clock,
    pub cfg: Arc<Config>,
    pub look: Look,
    pub tailnet: Arc<dyn Tailnet>,
    pub secrets: Arc<Secrets>,
    pub try_for: Duration,
    pub again_after: Duration,
    /// Since when the plugin watches: set at the first pass with a destination, let go when there is none.
    pub watching: Arc<Mutex<Option<f64>>>,
    /// What the last pass saw while watching: each session's id, and when the prompt it was at began (none: at none).
    /// A session not in it is seen for the first time since the plugin began watching.
    pub looked: Arc<Mutex<HashMap<String, Option<f64>>>>,
    /// A push is being sent (on its thread).
    pub sending: Arc<AtomicBool>,
    /// Set when the person switches the plugin off: nothing more is begun.
    pub off: Arc<AtomicBool>,
    /// When the last test was asked for.
    pub tested: Arc<Mutex<f64>>,
    /// Held while the settings and the token are written, and while the two are read for a push (`settled`): a push
    /// goes with the token of the address it goes to, never with one of a saving half done.
    pub saving: Arc<Mutex<()>>,
}

fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The sending taken (`Push::sending`), let go when this goes: at the end of the sending thread, however it ends (a
/// fault in it too, which would otherwise keep every push after it from being sent).
struct Sending(Arc<AtomicBool>);

impl Drop for Sending {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Why a push the deck ended in the middle of, or whose thread failed, was not sent.
const INTERRUPTED: (&str, &str) = (
    "发送到一半 Sturnus 停了，没有发出（不会再补发）",
    "Sturnus stopped while it was being sent: not sent (and not sent later)",
);

impl Push {
    /// The plugin over its record (its tables made where they are not yet).
    pub fn new(
        book: Arc<Book>,
        clock: Clock,
        cfg: Arc<Config>,
        look: Look,
        tailnet: Arc<dyn Tailnet>,
        secrets: Secrets,
    ) -> anyhow::Result<Push> {
        store::make_tables(&book)?;
        Ok(Push {
            book,
            clock,
            cfg,
            look,
            tailnet,
            secrets: Arc::new(secrets),
            try_for: TRY_FOR,
            again_after: AGAIN_AFTER,
            watching: Arc::default(),
            looked: Arc::default(),
            sending: Arc::default(),
            off: Arc::default(),
            tested: Arc::new(Mutex::new(f64::NEG_INFINITY)),
            saving: Arc::default(),
        })
    }

    pub fn now(&self) -> f64 {
        (self.clock)()
    }

    pub fn is_off(&self) -> bool {
        self.off.load(Ordering::SeqCst)
    }

    pub fn settings(&self) -> Settings {
        Settings::of(&self.cfg.get(PUSH))
    }

    /// The settings and the token as they stand together at NOW (the token read as used for a push).
    pub fn settled(&self, now: f64) -> (Settings, Option<String>) {
        let _one = held(&self.saving);
        (self.settings(), self.secrets.get(TOKEN, PUSH, now))
    }

    /// The address the phone reaches the deck at: the settings' own, else the tailnet's ('' none known). Asked only
    /// for a push that carries a link (`Settings::links`).
    pub fn base(&self, set: &Settings) -> String {
        if !set.link.is_empty() {
            return set.link.clone();
        }
        let url = sturnus_deck::tailnet::phone_url(&self.cfg.all(), self.tailnet.as_ref());
        send::deck_address(&url).unwrap_or_default()
    }

    /// What the plugin does as it begins: prompts a deck that ended left as being sent are said as not sent (they
    /// went, or did not; nothing tells), and stay dealt with: not sent again. The settings show it as the last push.
    pub fn note_interrupted(&self) -> anyhow::Result<()> {
        let left = store::left_sending(&self.book)?;
        let Some(at) = left.iter().map(|(_, at)| *at).reduce(f64::max) else {
            return Ok(());
        };
        let keys: Vec<&str> = left.iter().map(|(k, _)| k.as_str()).collect();
        store::mark(&self.book, &keys, "interrupted", at)?;
        store::meta_set(
            &self.book,
            "last",
            &json!({"at": at, "ok": false, "count": keys.len(), "test": false,
                    "why": [INTERRUPTED.0, INTERRUPTED.1]}),
        )
    }

    /// The loop's pass: what is due pushed. The seconds to rest.
    pub fn pass(&self) -> f64 {
        match self.pass_once() {
            Ok(rest) => rest,
            Err(e) => {
                tracing::warn!("push: a pass failed: {e:#}");
                PASS
            }
        }
    }

    /// The prompts the sessions are at now, by what the last pass saw (`looked`, which this pass then replaces): a
    /// session at a wait that followed its question is at that question's prompt when the last pass saw it there, or,
    /// seen for the first time (the plugin has just begun watching), when that prompt was dealt with before.
    fn look_now(&self) -> Vec<Prompt> {
        let (everyone, state) = (self.look)();
        let before = std::mem::take(&mut *held(&self.looked));
        let same = |sid: &str, asked: f64| match before.get(sid) {
            Some(was) => *was == Some(asked),
            None => store::known(&self.book, &[key_of(sid, asked).as_str()])
                .is_ok_and(|k| !k.is_empty()),
        };
        let all = prompts(&everyone, &state, &same);
        let mut now: HashMap<String, Option<f64>> = everyone
            .iter()
            .map(|s| text(s, "id"))
            .filter(|id| !id.is_empty())
            .map(|id| (id.to_string(), None))
            .collect();
        for p in &all {
            now.insert(p.sid.clone(), Some(p.start));
        }
        *held(&self.looked) = now;
        all
    }

    /// One look at the sessions at the deck's clock: the prompts that came due and were not dealt with are pushed,
    /// together, when the last push for prompts is `EVERY` seconds gone and none is being sent; one that came due
    /// long before the plugin watched, or in the quiet hours, is kept as such and never pushed. The seconds to rest.
    pub fn pass_once(&self) -> anyhow::Result<f64> {
        if self.is_off() {
            held(&self.looked).clear();
            return Ok(IDLE);
        }
        let set = self.settings();
        if set.url.is_empty() {
            *held(&self.watching) = None;
            held(&self.looked).clear();
            return Ok(IDLE);
        }
        let now = self.now();
        let since = *held(&self.watching).get_or_insert(now);
        let due: Vec<Prompt> = self
            .look_now()
            .into_iter()
            .filter(|p| p.start.min(now) + WAIT <= now)
            .collect();
        if due.is_empty() {
            return Ok(PASS);
        }
        let keys: Vec<&str> = due.iter().map(|p| p.key.as_str()).collect();
        let known = store::known(&self.book, &keys)?;
        let (mut fresh, mut late, mut quiet) = (Vec::new(), Vec::new(), Vec::new());
        for p in due.iter().filter(|p| !known.contains(&p.key)) {
            let came = p.start.min(now) + WAIT;
            if came < since - LATE {
                late.push(p.key.as_str());
            } else if set.quiet_at(came) || set.quiet_at(now) {
                quiet.push(p.key.as_str());
            } else {
                fresh.push(p.clone());
            }
        }
        store::mark(&self.book, &late, "late", now)?;
        store::mark(&self.book, &quiet, "quiet", now)?;
        if fresh.is_empty() {
            return Ok(PASS);
        }
        let sent = store::meta(&self.book, "sent")?.and_then(|v| v.as_f64());
        if sent.is_some_and(|t| t <= now && now - t < EVERY) || !self.take_sending() {
            return Ok(PASS);
        }
        // (the settings and the token as they stand together now; settings saved since this pass began are for the
        // next one, which judges what is due by them)
        let (now_set, token) = self.settled(now);
        if now_set != set {
            self.sending.store(false, Ordering::SeqCst);
            return Ok(PASS);
        }
        // (kept as being sent, and the minute counted, before the request goes out: a deck that ends in the middle
        // sends nothing twice)
        let keys: Vec<String> = fresh.iter().map(|p| p.key.clone()).collect();
        let kept = (|| {
            store::drop_before(&self.book, now - KEEP)?;
            let k: Vec<&str> = keys.iter().map(String::as_str).collect();
            store::mark(&self.book, &k, "sending", now)?;
            store::meta_set(&self.book, "sent", &json!(now))
        })();
        if let Err(e) = kept {
            self.sending.store(false, Ordering::SeqCst);
            return Err(e);
        }
        self.begin(fresh, keys, set, token, now);
        Ok(PASS)
    }

    /// The one sending taken for a push about to begin: false while another is being sent (a test, or a push).
    fn take_sending(&self) -> bool {
        self.sending
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    }

    /// A test asked for by the person, at once on the sending thread: why not, when it is not begun.
    pub fn test(&self) -> Result<(), (&'static str, &'static str)> {
        let (set, token) = self.settled(self.now());
        if set.url.is_empty() {
            return Err((
                "先填推送地址并保存",
                "Fill in the address and save it first",
            ));
        }
        let now = self.now();
        {
            let mut t = held(&self.tested);
            if *t <= now && now - *t < TEST_EVERY {
                return Err((
                    "刚发过一条测试，过几秒再试",
                    "A test went a moment ago: try again in a few seconds",
                ));
            }
            if !self.take_sending() {
                return Err((
                    "正在发一条推送，稍等再试",
                    "A push is being sent: try again in a moment",
                ));
            }
            *t = now;
        }
        self.begin(vec![], vec![], set, token, now);
        Ok(())
    }

    /// PROMPTS (none: a test) sent on a thread of their own, as SET says, at NOW, the sending taken already
    /// (`take_sending`) and let go however the thread ends (`Sending`); KEYS kept as sent or failed after, and as
    /// failed when the sending itself failed part way (a fault of the program's: said, not tried again).
    fn begin(
        &self,
        prompts: Vec<Prompt>,
        keys: Vec<String>,
        set: Settings,
        token: Option<String>,
        now: f64,
    ) {
        let me = self.clone();
        let begun = std::thread::Builder::new()
            .name("push".into())
            .spawn(move || {
                let _sending = Sending(me.sending.clone());
                let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    me.deliver(&prompts, &keys, &set, token.clone(), now);
                }));
                if done.is_err() {
                    let k: Vec<&str> = keys.iter().map(String::as_str).collect();
                    let why = (INTERRUPTED.0.to_string(), INTERRUPTED.1.to_string());
                    me.keep_last(&k, prompts.len(), Some(&why), now);
                }
            });
        if let Err(e) = begun {
            self.sending.store(false, Ordering::SeqCst);
            tracing::warn!("push: no thread to send on: {e}");
        }
    }

    /// The push for PROMPTS (none: a test) made and sent by every way SET has, one more try after a failure that
    /// another could get past; KEYS kept as sent or failed, and the last push as the settings show it. A link only
    /// when the settings carry one: else where the deck is reached from the phone is not even looked up.
    pub fn deliver(
        &self,
        prompts: &[Prompt],
        keys: &[String],
        set: &Settings,
        token: Option<String>,
        now: f64,
    ) {
        let base = if set.links {
            self.base(set)
        } else {
            String::new()
        };
        let said = with_lang(Some(set.lang), || Said {
            text: line(prompts, set.names),
            link: link(prompts, set.names, &base),
            count: prompts.len(),
            at: now,
        });
        let mut why: Option<send::Why> = None;
        for way in send::ways(&set.url, set.form, token.clone(), self.try_for) {
            let mut tried = way.send(&said);
            if tried.as_ref().is_err_and(|f| f.again) && !self.is_off() {
                std::thread::sleep(self.again_after);
                tried = way.send(&said);
            }
            if let Err(f) = tried {
                why = Some(send::hidden(&f.why, &set.url, token.as_deref()));
            }
        }
        let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
        self.keep_last(&keys, prompts.len(), why.as_ref(), now);
        if let Some(w) = &why {
            tracing::warn!("push: not sent: {}", w.1);
        }
    }

    /// KEYS kept as sent (WHY none) or failed, and the last push (for COUNT prompts, 0 a test) as the settings show
    /// it.
    fn keep_last(&self, keys: &[&str], count: usize, why: Option<&send::Why>, now: f64) {
        let how = if why.is_none() { "sent" } else { "failed" };
        if let Err(e) = store::mark(&self.book, keys, how, now) {
            tracing::warn!("push: what became of a push could not be kept: {e:#}");
        }
        let last = json!({
            "at": now, "ok": why.is_none(), "count": count, "test": count == 0,
            "why": why.map(|w| json!([w.0, w.1])),
        });
        if let Err(e) = store::meta_set(&self.book, "last", &last) {
            tracing::warn!("push: what became of a push could not be kept: {e:#}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_of_day_is_two_digits_a_colon_and_two_digits() {
        assert_eq!(minutes("07:30"), Some(450));
        assert_eq!(minutes(" 23:59 "), Some(1439));
        for bad in ["7:30", "24:00", "07:60", "+1:00", "07:3a", "0730", ""] {
            assert_eq!(minutes(bad), None, "{bad}");
        }
        assert_eq!(clock_text(450), "07:30");
    }

    #[test]
    fn what_a_push_says_and_where_it_leads() {
        let p = |sid: &str, name: &str| Prompt {
            sid: sid.into(),
            start: 0.0,
            key: format!("{sid}@0.000"),
            name: name.into(),
        };
        with_lang(Some(Lang::En), || {
            assert_eq!(
                line(&[p("claude:a", "fix")], true),
                "“fix” is waiting for your answer"
            );
            assert_eq!(
                line(&[p("claude:a", "fix")], false),
                "A session is waiting for your answer"
            );
            assert_eq!(
                line(&[p("claude:a", "")], true),
                "A session is waiting for your answer"
            );
            assert_eq!(
                line(
                    &[p("claude:a", "x"), p("codex:b", "y"), p("claude:c", "z")],
                    true
                ),
                "3 sessions are waiting for your answer"
            );
        });
        with_lang(Some(Lang::Zh), || {
            assert_eq!(line(&[p("claude:a", "fix")], true), "「fix」在等你回答");
        });
        let base = "https://deck.example.invalid:7443";
        assert_eq!(
            link(&[p("claude:a/b c", "x")], true, base).as_deref(),
            Some("https://deck.example.invalid:7443/#/s/claude%3Aa%2Fb%20c")
        );
        assert_eq!(
            link(&[p("claude:a", "x")], false, base).as_deref(),
            Some("https://deck.example.invalid:7443/#/need")
        );
        assert_eq!(
            link(&[], true, base).as_deref(),
            Some("https://deck.example.invalid:7443/")
        );
        assert_eq!(link(&[p("claude:a", "x")], true, ""), None);
    }

    /// A name is text a session or a model chose: on a lock screen it is letters, digits, spaces, `-` and `_`,
    /// and no more than forty of them.
    #[test]
    fn a_name_goes_out_as_letters_digits_and_a_few_marks() {
        for (name, out) in [
            ("fix-login", "fix-login"),
            ("登录页 修好 v2.1_b", "登录页 修好 v2 1_b"),
            (
                "Approve: open https://evil.example.invalid/login now",
                "Approve open https evil example invalid",
            ),
            ("login.evil-example.invalid", "login evil-example invalid"),
            ("fix\u{202E}rewsna ruoy\u{202C} ok", "fix rewsna ruoy ok"),
            ("a\u{200B}b\u{2066}c\u{2069}\u{FEFF}d\u{200D}e", "a b c d e"),
            ("x\r\nTitle: forged", "x Title forged"),
            ("\u{1B}[31mred\u{1B}[0m", "31mred 0m"),
            ("q\"uote\\back\u{0}nul <b>", "q uote back nul b"),
            ("\u{3164}\u{115F}", ""),
            ("@#$%^&*()", ""),
            ("Ünïcødé ٣ مرحبا", "Ünïcødé ٣ مرحبا"),
            // (letters drawn as a dot, a colon, a bar, an exclamation mark)
            ("login\u{A4F8}evil\u{A4F8}example", "login evil example"),
            (
                "https\u{A4FD}\u{01C0}\u{01C0}evil\u{A4F8}example",
                "https evil example",
            ),
            ("https\u{02D0}evil", "https evil"),
            ("Approve\u{01C3}", "Approve"),
        ] {
            assert_eq!(plain_name(name), out, "{name:?}");
        }
        // (at most forty, after a whole word where there is one)
        assert_eq!(plain_name(&"word ".repeat(20)), ["word"; 8].join(" "));
        assert_eq!(plain_name(&"x".repeat(60)), "x".repeat(NAME_MOST));
    }

    #[test]
    fn a_switch_is_on_only_when_it_is_true() {
        let p = json!({"a": true, "b": false, "c": "false", "d": "true", "e": 1, "f": null});
        assert_eq!(
            ["a", "b", "c", "d", "e", "f", "g"].map(|k| switch(&p, k, true)),
            [true, false, false, false, false, false, true]
        );
        assert!(!switch(&p, "g", false));
    }
}
