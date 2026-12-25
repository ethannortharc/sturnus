//! `mind`: waking sessions for their mail. (`sturnus`: the class `Deck`'s `ws_group` 4017, `notify` 4022, `wake` 4027,
//! `wake_how` 4031, `wake_for` 4063, `call_in` 4084, `mind_loop` 4127, `mind` 4136, `watch` 4197, `mail_of` 4235,
//! `route` 4238; in `Deck.act`, `wake` 4587, `mail_read` and `mail_reply` 4653; the prompts `UNTIL` 2809 and `ROUTE`
//! 2814, and `SHOWS_A_LOOK` 1065.)
//!
//! Waking is amail's (`sturnus_mail`: a Codex thread queued into, the mail taken, the channels' posts handed over):
//! this part decides whom and when. Every four seconds it looks at the mailbox: the watches sessions keep on each
//! other, the mail that should not wait, the pages sessions want shown, the notes to all, the channels' calls, the
//! push locks let go.
//!
//! **What it does to the world comes in through `World`.** Waking a session types into its pane or starts its agent
//! (`codex queue`): the struct calls amail's functions and asks whether a pane is on a screen only through what it was
//! made with, so that a test gives a recorder (`Real` is the machine's own). A deck to try things on (`STURNUS_DRY`)
//! wakes nobody besides: it says whom it would have woken.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use regex::Regex;
use serde_json::{Value, json};
use sturnus_base::{now, paths, py, tx};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_terms::{Loc, Terms};

use crate::api::{self, Ask, Done, Obj};
use crate::part;
use crate::sessions::{ME_NAME, at, has, over, text_at};
use crate::util::{repr_of, standing, turn_standing};
use crate::web::{Asked, Reply, Web};

/// How the session of the row S stands, for those who wait for it to stop: by its turn (`turn_standing`), and one that
/// has only been started, its card until it is registered (`starting`), as that: it has not begun yet, whatever its
/// terminal shows. (Fixed after 0.59.0, brief 68: one that asked there whether to trust the folder was told as stopped,
/// and the wait was over before it had begun.)
fn waited_standing(s: &Obj) -> (&'static str, &'static str) {
    if has(s, "starting") {
        ("starting", "starting")
    } else {
        turn_standing(s)
    }
}

/// Whether one that stood as WAS at the last look and stands as ST now (`waited_standing`) has stopped since: it was at
/// work and is not. One that had only been started has not stopped by being registered, which its agent is before its
/// first words: at rest, it has not begun; at a prompt, it has. (After the third review of brief 68: a start counted as
/// work, and the first word of its hook ended the wait for its answer.)
fn stopped_since(was: &str, st: &str) -> bool {
    match was {
        "working" => !matches!(st, "working" | "starting"),
        "starting" => st == "waiting",
        _ => false,
    }
}

/// What the session of the row S is known by from one look to the next: its record's id, where it has one of its own,
/// else its name, which another may have at the next look.
fn known_by(s: &Obj) -> String {
    match text_at(s, "kept") {
        "" => text_at(s, "name").to_string(),
        _ if has(s, "parent_id") => text_at(s, "name").to_string(),
        kept => kept.to_string(),
    }
}

/// Which of the rows of one record tells how its session stands: the least of these. One that runs before one that is
/// over, and one its agent has registered before a terminal alone.
fn tells(s: &Obj) -> (bool, bool) {
    (over(s), has(s, "unknown"))
}

/// The session of the record KEPT among SS (not a run another started, which is listed with that one's id).
fn of_record<'a>(ss: &'a Obj, kept: &str) -> Option<&'a Obj> {
    ss.values()
        .filter_map(Value::as_object)
        .filter(|s| text_at(s, "kept") == kept && !has(s, "parent_id"))
        .min_by_key(|s| tells(s))
}

/// The two sessions of a wait, as they are now (`Minder::both_of`).
struct Both<'a> {
    /// The one it is on, when it is among those there are.
    on: Option<&'a Obj>,
    /// What that one is called.
    called: String,
    /// The name of the one that waits. None: it is not there, and its name is another's now; nobody is told.
    by: Option<String>,
}

// ---------- the prompts, character for character (taken from `sturnus` by a script) ----------

pub const UNTIL: &str = "一个 AI 编码会话（{name}）在做事，另一个会话在等它：「{until}」。根据它现在的情况判断这件事是不是已经成立了。\n它现在：{label}。任务：{title}。进展：{summary}\n{report}它最后说的：{said}\n只输出一个 JSON：{{\"met\": true 或 false, \"why\": \"一句话，具体到版本、MR、提交这类可核对的事\"}}";
pub const ROUTE: &str = "一个 AI 编码会话（{frm}）发了一条给「所有会话」的消息。下面是这台机器上其他在跑的会话。挑出这条消息真正和它有关的会话：\n同一个仓库或目录、在做相关的事、在等发消息的会话、或者消息里点了名的。和它无关的不要选。\n消息：{text}\n会话：\n{sessions}\n只输出一个 JSON：{{\"to\": [\"名字\", ...]}}";

/// (pages sessions asked to have shown, taken up at one look of the loop: the rest wait for the next)
pub const SHOWS_A_LOOK: usize = 20;
/// Packages handed in (`amail pack FILE`) that one look takes in, and the most a file of one may be to be read (amail
/// hands in none over half of it: `sturnus_mail::PACK_BYTES`).
pub const PACKS_A_LOOK: usize = 20;
pub const PACK_FILE_BYTES: u64 = 4 << 20;
/// Holds the mail's guards left word of (`guard/held/`) that one look says: the rest wait for the next.
pub const HOLDS_A_LOOK: usize = 20;
/// Waking for mail is tried no more often than this (seconds).
pub const WAKE_GAP: f64 = 20.0;
/// After a wake that went through, not again for this long (its hook has the mail by then).
pub const WAKE_REST: f64 = 120.0;
/// At most this many wakes that went through in an hour.
pub const WAKE_MAX: usize = 6;

/// The actions this part answers (`api::ACTIONS`).
pub const ACTS: [&str; 3] = ["wake", "mail_read", "mail_reply"];

/// The line typed into an idle session's pane to wake it for its mail: its hook then hands the mail over. It begins
/// with amail's mark (`sturnus_mail::guard::MARK`), so the hook does not take it for the person speaking.
pub fn wake_line() -> String {
    format!("{} 有新消息", sturnus_mail::guard::MARK)
}

/// What the person is told of a hold the mail's guards left word of (R: its file), in Chinese and in English; None
/// when it is not as the guard writes it. Only names and numbers are taken from it: the two names (each one word of
/// letters, digits, `_ . -`, or a session SS has whose name holds nothing a page would read as its own; B `all` when
/// it is one session's broadcasts that were held, said as one writing to all the others), how many messages, why, and
/// for a fast one its numbers.
pub fn hold_said(r: &Value, ss: &Obj) -> Option<(String, String)> {
    let name = |k: &str| -> Option<String> {
        let n = r.get(k)?.as_str()?;
        let shown = n.chars().count() <= 80
            && !n.chars().any(|c| c.is_control() || "<>&\"'`\\".contains(c));
        (sturnus_mail::guard::plain(n) || (ss.contains_key(n) && shown)).then(|| n.to_string())
    };
    let (a, b) = (name("a")?, name("b")?);
    if a == b || a == "all" {
        return None;
    }
    let whole = |k: &str| r.get(k)?.as_u64().filter(|n| (1..=100_000).contains(n));
    let n = whole("n")?;
    // (B `all`: one session writing to all the others)
    let all = b == "all";
    let rest = if all {
        "后面的先不递了：对它说句话就继续。"
    } else {
        "后面的先不递了：对其中一个说句话就继续。"
    };
    let rest_en = if all {
        "what follows is held: say something to it and it goes on."
    } else {
        "what follows is held: say something to either of them and it goes on."
    };
    match r.get("why")?.as_str()? {
        "long" if all => Some((
            format!("{a} 在你没说话的情况下给所有会话发了 {n} 条消息，{rest}"),
            format!(
                "{a} sent {n} messages to all the other sessions with no word from you; {rest_en}"
            ),
        )),
        "long" => Some((
            format!("{a} 和 {b} 在你没说话的情况下来回了 {n} 条消息，{rest}"),
            format!("{a} and {b} sent each other {n} messages with no word from you; {rest_en}"),
        )),
        "fast" => {
            let limit = whole("limit")?;
            let secs = r
                .get("secs")?
                .as_f64()
                .filter(|s| s.is_finite() && *s >= 1.0 && *s <= sturnus_mail::guard::DAY)?;
            let s = secs.round() as u64;
            let zh = if s >= 60 && s.is_multiple_of(60) {
                format!("{} 分钟", s / 60)
            } else {
                format!("{s} 秒")
            };
            Some(if all {
                (
                    format!("{a} 在你没说话的情况下 {zh}内给所有会话发了 {limit} 条消息，{rest}"),
                    format!(
                        "{a} sent {limit} messages to all the other sessions within {} with no word from you; {rest_en}",
                        sturnus_mail::guard::span(secs)
                    ),
                )
            } else {
                (
                    format!("{a} 和 {b} 在你没说话的情况下 {zh}内来回了 {limit} 条消息，{rest}"),
                    format!(
                        "{a} and {b} sent each other {limit} messages within {} with no word from you; {rest_en}",
                        sturnus_mail::guard::span(secs)
                    ),
                )
            })
        }
        _ => None,
    }
}

/// A mail's id, as the page names one (`[0-9a-f]{12}`).
static MID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\A[0-9a-f]{12}\z").unwrap());
/// `re.search(r'\{.*\}', out, re.S)`: a model's answer, from its first brace to its last. It is read with
/// `py::loads_answer`: its first whole value with a key at one of its braces, what follows it let go. (Fixed in
/// 0.45.1: the Python read the whole stretch, and refused good JSON followed by words holding a `}` with "Extra
/// data"; braces in the words before the JSON made it no answer, or `{}`.)
static BRACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)\{.*\}").unwrap());

// ---------- what the part does to the world ----------

/// What this part reaches beyond its own state: amail's functions (`A.…`) and whether a terminal shows a pane
/// (`in_view`). The two that reach out of the mailbox (a Codex thread queued into, Zellij or tmux asked) have no body
/// here: whoever makes the part says what they are (`Real`, or a test's recorder). The rest read and write the mailbox
/// at `AMAIL_HOME`, as amail's own functions unless a test says otherwise.
pub trait World: Send + Sync {
    /// `A.wake_codex(e, text)`: TEXT queued into an idle Codex thread (`codex queue --thread …`): whether it went, and
    /// what codex said.
    fn wake_codex(&self, e: &Obj, text: &str) -> anyhow::Result<(bool, String)>;

    /// `in_view(loc)`: whether a terminal (the person's, or the page's) shows this pane now. LOC: as the session has it.
    fn in_view(&self, loc: &Value) -> bool;

    /// `A.send(frm, to, text, kind, routed)`: the names it went to.
    fn send(
        &self,
        frm: &str,
        to: &str,
        text: &str,
        kind: Option<&str>,
        routed: bool,
    ) -> std::io::Result<Vec<String>> {
        sturnus_mail::send(frm, to, text, kind, routed)
    }

    /// A note to all (R, as amail left it in `route/`) passed on to TO, one of the sessions it concerns: from its
    /// writer, routed, and held as the note was (`sturnus_mail::pass_on`). The names it went to.
    fn pass_on(&self, r: &Value, to: &str) -> anyhow::Result<Vec<String>> {
        let (frm, text) = (py::py_str(item(r, "from")?), py::py_str(item(r, "text")?));
        let kind = dget(r, "kind")?.as_str();
        let marks = r.as_object().and_then(sturnus_mail::guard::Marks::read);
        Ok(sturnus_mail::pass_on(
            &frm,
            to,
            &text,
            kind,
            marks.as_ref(),
        )?)
    }

    /// A watch's word to its keeper WATCHER that WATCHED stopped (or what else the watch came to): from the deck, and
    /// for the mail's guards a mail from WATCHED to WATCHER (`sturnus_mail::send_notice`), with the settings' numbers.
    fn notice(
        &self,
        watched: &str,
        watcher: &str,
        text: &str,
        kind: &str,
    ) -> std::io::Result<sturnus_mail::Sent> {
        sturnus_mail::send_notice(
            watched,
            watcher,
            text,
            Some(kind),
            now(),
            &crate::config::mail_guard(&crate::config::config()),
        )
    }

    /// `A.take(name, peek=…, ids=…)`: NAME's unread mail, oldest first (taken unless PEEK; only IDS when given). Mail
    /// the guards held is left for a turn the person starts (`sturnus_mail::guard`): a wake does not hand it over,
    /// unless the person has released it by speaking to its sender (`sturnus_mail::Release`), when it goes as any.
    fn take(
        &self,
        name: &str,
        peek: bool,
        ids: Option<&HashSet<String>>,
    ) -> std::io::Result<Vec<Obj>> {
        sturnus_mail::take(name, peek, false, ids, sturnus_mail::Held::Leave)
    }

    /// `A.mail_text(me, mails)`: mail as a session reads it.
    fn mail_text(&self, me: &str, mails: &[Obj]) -> String {
        sturnus_mail::mail_text(me, mails)
    }

    /// `A.news(me, take=False)`: what ME's channels have for it, not taken.
    fn news(&self, me: &str) -> std::io::Result<Vec<(Obj, Obj)>> {
        sturnus_mail::news(me, false, false, None)
    }

    /// `A.news_text(me, items)`: posts as a session reads them.
    fn news_text(&self, me: &str, items: &[(Obj, Obj)]) -> std::io::Result<String> {
        sturnus_mail::news_text(me, items, true, true)
    }

    /// `A.news_taken(me, items)`: posts handed over by a wake, marked so.
    fn news_taken(&self, me: &str, items: &[(Obj, Obj)]) -> std::io::Result<()> {
        sturnus_mail::news_taken(me, items)
    }

    /// `A.channels()`: every channel's meta, by its key.
    fn channels(&self) -> std::io::Result<Obj> {
        sturnus_mail::channels()
    }

    /// `A.posts(key, since=since)`: a channel's posts after SINCE, oldest first.
    fn posts(&self, key: &str, since: f64) -> std::io::Result<Vec<Obj>> {
        sturnus_mail::posts(key, since, None, None)
    }

    /// `A.members(key)`: who is on a channel.
    fn members(&self, key: &str) -> std::io::Result<Vec<String>> {
        sturnus_mail::members(key)
    }

    /// `A.topic_get(key, tid)`: a discussion, or None.
    fn topic_get(&self, key: &str, tid: &str) -> Option<Obj> {
        sturnus_mail::topic_get(key, tid)
    }

    /// `A.topics(key)`: a channel's discussions, the newest first.
    fn topics(&self, key: &str) -> std::io::Result<Vec<Obj>> {
        sturnus_mail::topics(key)
    }
}

/// This machine's: Codex's queue run, the terminals asked.
pub struct Real {
    pub terms: Arc<Terms>,
}

impl World for Real {
    fn wake_codex(&self, e: &Obj, text: &str) -> anyhow::Result<(bool, String)> {
        sturnus_mail::wake_codex(e, text)
    }

    fn in_view(&self, loc: &Value) -> bool {
        Loc::from_value(loc).is_some_and(|loc| self.terms.in_view(&loc))
    }
}

// ---------- the part ----------

/// What the part is made with: the parts it calls, the world, when the deck started.
pub struct With {
    pub sessions: Arc<dyn api::Sessions>,
    pub summaries: Arc<dyn api::Summaries>,
    pub kept: Arc<dyn api::Kept>,
    pub matters: Arc<dyn api::Matters>,
    pub packs: Arc<dyn api::Packs>,
    /// A matter's pages and files: what sessions hand in (`amail file`) is theirs to take in.
    pub files: Arc<dyn api::Files>,
    pub model: Arc<dyn api::Model>,
    pub world: Arc<dyn World>,
    /// When this deck started (`STARTED`): a channel made since is read from its start, an older one from now.
    pub started: f64,
}

/// How waking one session for its mail has gone (`self.waking[name]`: `{'try': 0, 'ok': [], 'said': 0}`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Waking {
    /// When it was last tried.
    pub tried: f64,
    /// When it went through, within the last hour.
    pub ok: Vec<f64>,
    /// When the person was last told it is woken no more this hour.
    pub said: f64,
}

/// A keeper's mail as `Minder::mail_since` gives it: the names of all of it, and what was read, each with its file and
/// its name.
pub type Mail = (HashSet<String>, Vec<(String, String, Option<Value>)>);

/// What only the loop reads and writes, from one look to the next.
#[derive(Default)]
struct Own {
    /// (calling sessions in: how far each channel was read, the posts looked at — each by its id, with its channel and
    /// its time —, when each was woken)
    chan_at: HashMap<String, f64>,
    chan_seen: HashMap<String, (String, f64)>,
    woke: HashMap<String, Vec<f64>>,
    /// (each session's standing at the last look, and when each stopped working)
    prev: HashMap<String, String>,
    stopped: HashMap<String, f64>,
    /// (a watch's id -> what was asked of the model last, and when)
    checked: HashMap<String, (Value, f64)>,
    /// (a watch's file -> the names of its keeper's mail read and found to be no answer)
    answers: HashMap<String, HashSet<String>>,
    /// The waits (their files) whose keeper was told that the one they are on stands at a question before it has begun: as
    /// the wait itself says (`stood`), and here, should that not have been written.
    stood: HashSet<String>,
    /// (files in the mailbox not as amail writes them, passed over: each said once while it is there)
    odd: HashSet<String>,
    /// (the push locks at the last look; none before the first)
    lock_seen: Option<Obj>,
    /// (when the channels were last cut to their last posts)
    pruned: f64,
    /// (when the holds said a day ago were last let go)
    held_pruned: f64,
}

/// Waking sessions for their mail.
pub struct Minder {
    sessions: Arc<dyn api::Sessions>,
    summaries: Arc<dyn api::Summaries>,
    kept: Arc<dyn api::Kept>,
    matters: Arc<dyn api::Matters>,
    packs: Arc<dyn api::Packs>,
    files: Arc<dyn api::Files>,
    model: Arc<dyn api::Model>,
    world: Arc<dyn World>,
    started: f64,
    /// `self.waking`: the loop's waking for mail, and the person's from a session's page.
    waking: Mutex<HashMap<String, Waking>>,
    own: Mutex<Own>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// `x[k]` of a value (`py::item`): KeyError or TypeError as Python raises them.
fn item<'a>(x: &'a Value, k: &str) -> anyhow::Result<&'a Value> {
    py::item(x, k)
}

/// `x.get(k)` of what should be a dict: AttributeError for anything else.
fn dget<'a>(x: &'a Value, k: &str) -> anyhow::Result<&'a Value> {
    match x {
        Value::Object(o) => Ok(o.get(k).unwrap_or(&Value::Null)),
        other => Err(py::raise(
            "AttributeError",
            format!("'{}' object has no attribute 'get'", py::py_type(other)),
        )),
    }
}

/// A number, as Python's arithmetic takes one (`now - w['at']`): TypeError for what is none.
fn number(v: &Value, op: &str) -> anyhow::Result<f64> {
    py::num(v).ok_or_else(|| {
        py::raise(
            "TypeError",
            format!(
                "unsupported operand type(s) for {op}: 'float' and '{}'",
                py::py_type(v)
            ),
        )
    })
}

/// `a > b` of two values as Python compares them: numbers, or texts; TypeError for others.
fn greater(a: &Value, b: &Value) -> anyhow::Result<bool> {
    match (py::num(a), py::num(b), a, b) {
        (Some(x), Some(y), ..) => Ok(x > y),
        (_, _, Value::String(x), Value::String(y)) => Ok(x > y),
        _ => Err(py::raise(
            "TypeError",
            format!(
                "'>' not supported between instances of '{}' and '{}'",
                py::py_type(a),
                py::py_type(b)
            ),
        )),
    }
}

fn msg(ok: bool, text: impl Into<String>) -> anyhow::Result<Done> {
    Ok((ok, Reply::Msg(text.into())))
}

/// A path under the mailbox, its folder made (`A.path(…)`), as text for `glob`.
/// Whether a folder of the mail home that sessions leave files in for the deck is a folder of its own. One that is a
/// link to elsewhere is not looked into: what the look finds in such a folder it reads and removes, and led by a
/// link it would do so to another folder's files. (Fixed after 0.45.0 for `shows` and `route`, which the Python and
/// 0.45.0 followed.)
fn own_folder(name: &str) -> bool {
    std::fs::symlink_metadata(sturnus_mail::home().join(name)).is_ok_and(|m| m.is_dir())
}

fn mailbox(p: &[&str]) -> anyhow::Result<String> {
    Ok(sturnus_mail::path(p)?.to_string_lossy().into_owned())
}

/// The names a model's `to` holds: the texts of a list, the keys of a dict (as Python's `set()` takes them), one text
/// as one name; nothing for anything else. (Fixed in 0.45.1: the Python's `set()` took one text for its letters, and
/// nobody got the note.)
fn names_in(to: &Value) -> HashSet<String> {
    match to {
        Value::String(s) => HashSet::from([s.clone()]),
        Value::Array(a) => a
            .iter()
            .filter_map(Value::as_str)
            .map(String::from)
            .collect(),
        Value::Object(o) => o.keys().cloned().collect(),
        _ => HashSet::new(),
    }
}

/// A watch as amail writes one, as far as the look reads it: a dict with whom it is on, whom it is for, since when
/// (a number), and its id when it waits until something holds.
fn watch_ok(w: &Value) -> bool {
    w.as_object().is_some_and(|w| {
        ["on", "by", "at"].iter().all(|k| w.contains_key(*k))
            && py::num(at(w, "at")).is_some()
            && (!py::truthy(at(w, "until")) || w.contains_key("id"))
    })
}

/// A push lock as amail writes one, as far as the look reads it: a dict; with waiters, a list of them and the branch,
/// the repository and the holder they wait on.
fn lock_ok(l: &Value) -> bool {
    l.as_object().is_some_and(|l| {
        !py::truthy(at(l, "waiters"))
            || (at(l, "waiters").is_array()
                && ["branch", "repo", "holder"]
                    .iter()
                    .all(|k| l.contains_key(*k)))
    })
}

impl Minder {
    pub fn new(with: With) -> Minder {
        Minder {
            sessions: with.sessions,
            summaries: with.summaries,
            kept: with.kept,
            matters: with.matters,
            packs: with.packs,
            files: with.files,
            model: with.model,
            world: with.world,
            started: with.started,
            waking: Mutex::new(HashMap::new()),
            own: Mutex::new(Own::default()),
        }
    }

    /// How waking each session for its mail has gone (`self.waking`), by name.
    pub fn waking(&self) -> HashMap<String, Waking> {
        lock(&self.waking).clone()
    }

    /// Every time this part keeps (the waking, the calls in, the stops, the model's last look, the channels read) put
    /// SECS earlier, as if that much time had passed. (For tests: the Python's are given the deck's fields to change.)
    pub fn age(&self, secs: f64) {
        for w in lock(&self.waking).values_mut() {
            w.tried -= secs;
            w.said -= secs;
            w.ok.iter_mut().for_each(|t| *t -= secs);
        }
        let mut own = lock(&self.own);
        own.woke
            .values_mut()
            .for_each(|w| w.iter_mut().for_each(|t| *t -= secs));
        own.stopped.values_mut().for_each(|t| *t -= secs);
        own.checked.values_mut().for_each(|(_, t)| *t -= secs);
        // (the posts looked at keep the posts' own times, measured against how far their channel was read, which is
        // a post's time too: no clock of the deck's)
        own.pruned -= secs;
        own.held_pruned -= secs;
    }

    /// How many channels this part remembers how far it read, and how many posts it remembers it looked at. (For
    /// tests, as `age`.)
    pub fn channels_kept(&self) -> (usize, usize) {
        let own = lock(&self.own);
        (own.chan_at.len(), own.chan_seen.len())
    }

    /// "Where a project's new session goes: the group most of its workspace's sessions are in." (A group that is
    /// none, or no text, is none: the Python's caller goes on to the next way when it is false.)
    pub fn ws_group(&self, proj: Option<&Obj>) -> Option<String> {
        let ws = proj.filter(|p| !p.is_empty())?.get("workspace")?;
        if !py::truthy(ws) {
            return None;
        }
        let key = sturnus_mail::key_of("w", &py::py_str(ws));
        let state = self.sessions.state();
        let w = at(&state, "workspaces")
            .as_array()?
            .iter()
            .filter_map(Value::as_object)
            .find(|w| at(w, "key").as_str() == Some(&key))?;
        // (`(w['groups'] or [None])[0]`)
        let first = match at(w, "groups") {
            Value::Array(g) => g.first().cloned().unwrap_or(Value::Null),
            Value::String(s) => s
                .chars()
                .next()
                .map_or(Value::Null, |c| json!(c.to_string())),
            _ => Value::Null,
        };
        py::truthy(&first).then(|| py::py_str(&first))
    }

    /// A watch's word to its keeper BY that ON stopped (or what else the watch came to): a question from the deck, and
    /// for the mail's guards a mail from ON to BY (`World::notice`). BY is woken for it unless the guards held it: it
    /// then waits for a turn the person starts with BY, as held mail does.
    pub fn watch_notice(&self, on: &str, by: &str, text: &str) -> anyhow::Result<()> {
        self.watch_word(on, by, text, || Ok(()))
    }

    /// The same, with WRITTEN done as soon as the word is in BY's mailbox: what keeps it from being sent again. Before
    /// that nothing was said; after it, that BY could not be woken is no reason to say it twice.
    fn watch_word(
        &self,
        on: &str,
        by: &str,
        text: &str,
        written: impl FnOnce() -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        let sent = self.world.notice(on, by, text, "question")?;
        written()?;
        if !sent.names.is_empty() && sent.said.is_none() {
            self.wake(by, false)?;
        }
        Ok(())
    }

    /// "Mail from the deck itself, and the reader woken if it is idle."
    pub fn notify(&self, to: &str, text: &str, kind: &str) -> anyhow::Result<()> {
        if !self
            .world
            .send("sturnus", to, text, Some(kind), false)?
            .is_empty()
        {
            self.wake(to, false)?;
        }
        Ok(())
    }

    /// "An idle session is told it has mail or a call on a channel; whether it was. See wake_how."
    pub fn wake(&self, name: &str, asked: bool) -> anyhow::Result<bool> {
        Ok(self.wake_how(name, asked)?.0)
    }

    /// "An idle session told it has mail or a call on a channel: a Codex thread by its queue, else a line typed into
    /// its pane (its hook then hands it over). Never one at a prompt of the person's, or at work (its next step brings
    /// it), nor one whose pane is on a screen (someone there may be typing) — unless the person asked for it, from the
    /// page. Returns (whether it was woken, why not: gone, working, prompt, unreachable, in view, failed)."
    pub fn wake_how(&self, name: &str, asked: bool) -> anyhow::Result<(bool, &'static str)> {
        let all = self.sessions.all();
        let s = all
            .iter()
            .find(|x| at(x, "name").as_str() == Some(name) && !has(x, "unknown"));
        let Some(s) = s.filter(|s| !s.is_empty() && !over(s)) else {
            return Ok((false, "gone"));
        };
        if has(s, "prompting") {
            return Ok((false, "prompt"));
        }
        if text_at(s, "state") != "idle" {
            return Ok((false, "working"));
        }
        // (a Codex thread is reached by its queue, any other by its pane. Fixed in 0.45.1: the pane is asked for before
        // the trial switch, which said one that cannot be reached was woken too)
        let by_queue = text_at(s, "kind") == "codex" && has(s, "session");
        let loc = at(s, "loc");
        if !by_queue && !py::truthy(loc) {
            return Ok((false, "unreachable"));
        }
        if paths::dry() {
            self.sessions.note(
                tx(
                    &format!("（试用，没有真的叫醒）{name}"),
                    &format!("(trial, nobody was really woken) {name}"),
                ),
                true,
            );
            return Ok((true, ""));
        }
        if by_queue {
            // (looked at, queued, and only then taken: what a queue that fails did not hand over still waits for it)
            let (mails, items) = (self.world.take(name, true, None)?, self.world.news(name)?);
            let mut text = vec![];
            if !mails.is_empty() {
                text.push(self.world.mail_text(name, &mails));
            }
            if !items.is_empty() {
                text.push(self.world.news_text(name, &items)?);
            }
            let text = text
                .into_iter()
                .filter(|x| !x.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            if !text.is_empty() {
                let mut e = Obj::new();
                e.insert("session".into(), at(s, "session").clone());
                if !self.world.wake_codex(&e, &text)?.0 {
                    return Ok((false, "failed"));
                }
            }
            let ids: HashSet<String> = mails
                .iter()
                .filter_map(|m| m.get("id").and_then(Value::as_str).map(String::from))
                .collect();
            self.world.take(name, false, Some(&ids))?;
            self.world.news_taken(name, &items)?;
            return Ok((true, ""));
        }
        if !asked && self.world.in_view(loc) {
            return Ok((false, "in view"));
        }
        Ok(if self.kept.type_in(Some(s), &wake_line(), true).0 {
            (true, "")
        } else {
            (false, "failed")
        })
    }

    /// "Mail that should not wait is unread: its reader is woken, and woken again while it stays unread — the first
    /// time it may have been at a prompt, on a screen, or in a group with no terminal attached. Tried no more often
    /// than every 20 s; after a wake that went through, not for two minutes (its hook has the mail by then, unless the
    /// line never reached its agent); and at most six that went through in an hour, so nothing is typed on and on."
    pub fn wake_for(&self, name: &str, now: f64) -> anyhow::Result<bool> {
        enum Next {
            Rest,
            Say,
            Try,
        }
        let next = {
            let mut waking = lock(&self.waking);
            let w = waking.entry(name.to_string()).or_default();
            w.ok.retain(|t| now - t < 3600.0);
            if now - w.tried < WAKE_GAP || w.ok.last().is_some_and(|t| now - t < WAKE_REST) {
                Next::Rest
            } else if w.ok.len() >= WAKE_MAX {
                if w.said < w.ok[0] {
                    w.said = now;
                    Next::Say
                } else {
                    Next::Rest
                }
            } else {
                w.tried = now;
                Next::Try
            }
        };
        match next {
            Next::Rest => Ok(false),
            Next::Say => {
                self.sessions.note(
                    tx(
                        &format!(
                            "{name} 这一小时被叫醒了 {WAKE_MAX} 次，信还是没读，先不再叫它了：去它的终端看一眼"
                        ),
                        &format!(
                            "{name} was woken {WAKE_MAX} times this hour and its mail is still unread; not waking it again for now: have a look at its terminal"
                        ),
                    ),
                    false,
                );
                Ok(false)
            }
            Next::Try => {
                if self.wake(name, false)? {
                    lock(&self.waking)
                        .entry(name.to_string())
                        .or_default()
                        .ok
                        .push(now);
                    return Ok(true);
                }
                Ok(false)
            }
        }
    }

    /// "Who a channel's new posts call in: a discussion's members, those named (@NAME, @all: everyone on it) — woken
    /// when idle and something is still waiting for them (a stop may have handed it over already); at most once a
    /// minute and twenty times an hour each, so two sessions calling each other cannot run on and on. The rest of a
    /// channel waits for their next turn."
    pub fn call_in(&self) -> anyhow::Result<()> {
        let now = now();
        for (k, meta) in &self.world.channels()? {
            let since = {
                let mut own = lock(&self.own);
                let started = self.started;
                let at = *own.chan_at.entry(k.clone()).or_insert_with(|| {
                    // (a channel made since the deck started: from its start; an older one: from now)
                    let made = py::num0(&py::or(
                        at(meta.as_object().unwrap_or(&Obj::new()), "at"),
                        0,
                    ));
                    if made > started { made - 0.001 } else { now }
                });
                at - sturnus_mail::LOOK
            };
            for p in self.world.posts(k, since)? {
                let pv = Value::Object(p);
                let id = py::py_str(item(&pv, "id")?);
                let p_at = number(item(&pv, "at")?, "-")?;
                {
                    let mut own = lock(&self.own);
                    if own.chan_seen.contains_key(&id) {
                        continue;
                    }
                    own.chan_seen.insert(id, (k.clone(), p_at));
                    let a = own.chan_at.entry(k.clone()).or_insert(p_at);
                    if p_at > *a {
                        *a = p_at;
                    }
                }
                let p = pv.as_object().unwrap();
                let on: HashSet<String> = self.world.members(k)?.into_iter().collect();
                let mut who: BTreeSet<String> = BTreeSet::new();
                let t = if has(p, "topic") {
                    at(p, "topic")
                        .as_str()
                        .and_then(|tid| self.world.topic_get(k, tid))
                } else {
                    None
                };
                if let Some(t) = t.filter(|t| !t.is_empty() && !has(t, "closed")) {
                    let members = Value::Object(t);
                    who.extend(py::items(item(&members, "members")?).iter().map(py::py_str));
                }
                let to = py::items(at(p, "to"));
                if to.iter().any(|x| x == "all") {
                    // (but those whose call of the same post the mail's guards left out: `held_calls`)
                    let left_out = py::items(at(p, "held_calls"));
                    who.extend(
                        on.iter()
                            .filter(|n| !left_out.iter().any(|x| x.as_str() == Some(n.as_str())))
                            .cloned(),
                    );
                } else {
                    who.extend(
                        to.iter()
                            .filter_map(Value::as_str)
                            .filter(|n| on.contains(*n))
                            .map(String::from),
                    );
                }
                let from = at(p, "from");
                for n in who {
                    if from.as_str() == Some(&n)
                        || [ME_NAME, "sturnus", "amail"].contains(&n.as_str())
                    {
                        continue;
                    }
                    let w: Vec<f64> = lock(&self.own)
                        .woke
                        .get(&n)
                        .map(|w| w.iter().copied().filter(|x| now - x < 3600.0).collect())
                        .unwrap_or_default();
                    if w.last().is_some_and(|l| now - l < 60.0)
                        || w.len() >= 20
                        || self.world.news(&n)?.is_empty()
                    {
                        continue;
                    }
                    if self.wake(&n, false)? {
                        let mut woke = w.clone();
                        woke.push(now);
                        lock(&self.own).woke.insert(n.clone(), woke);
                        if w.len() + 1 == 20 {
                            self.sessions.note(
                                tx(
                                    &format!("{n} 这一小时被讨论区叫醒了 20 次，先不再叫它了"),
                                    &format!(
                                        "{n} was woken 20 times by channels this hour; not waking it again for now"
                                    ),
                                ),
                                false,
                            );
                        }
                    }
                }
            }
        }
        let prune = {
            let mut own = lock(&self.own);
            // (a post is forgotten once its channel's look back can no longer return it: never woken for twice. Fixed
            // in 0.45.1: the Python forgot it an hour after it was written, while a quiet channel's look back still
            // returned it, and who had still not read it was woken again)
            let Own {
                chan_seen, chan_at, ..
            } = &mut *own;
            chan_seen.retain(|_, (k, at)| {
                chan_at
                    .get(k)
                    .is_none_or(|read| *at > read - sturnus_mail::LOOK)
            });
            let due = now - own.pruned > 600.0;
            if due {
                own.pruned = now;
            }
            due
        };
        if prune {
            // (what is kept of a channel amail no longer lists is let go. Fixed in 0.45.1: how far it was read, and
            // the posts looked at within its look back, were kept for good)
            let chans = self.world.channels()?;
            {
                let mut own = lock(&self.own);
                let Own {
                    chan_seen, chan_at, ..
                } = &mut *own;
                chan_at.retain(|k, _| chans.contains_key(k));
                chan_seen.retain(|_, (k, _)| chans.contains_key(k));
            }
            // (a channel keeps its last 3000 posts, and discussions closed in the last three days)
            let home = sturnus_mail::home();
            for k in chans.keys() {
                let d = home.join("channels").join(k).join("posts");
                let mut old: Vec<String> = vec![];
                if d.is_dir() {
                    for e in std::fs::read_dir(&d)? {
                        let name = e?.file_name().to_string_lossy().into_owned();
                        if name.ends_with(".json") {
                            old.push(name);
                        }
                    }
                    old.sort();
                    old.truncate(old.len().saturating_sub(3000));
                }
                for f in old {
                    std::fs::remove_file(d.join(f))?;
                }
                for t in self.world.topics(k)? {
                    let tv = Value::Object(t);
                    if !has(tv.as_object().unwrap(), "closed") {
                        continue;
                    }
                    let closed = py::or_ref(dget(&tv, "closed_at")?, item(&tv, "at")?);
                    if now - number(closed, "-")? > 3.0 * 86400.0 {
                        let id = py::py_str(item(&tv, "id")?);
                        for ext in ["json", "lock"] {
                            let _ = std::fs::remove_file(
                                home.join("channels")
                                    .join(k)
                                    .join("topics")
                                    .join(format!("{id}.{ext}")),
                            );
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// The holds the mail's guards left word of (`guard/held/`, `sturnus_mail::guard`): each said to the person once
    /// (`hold_said`), then kept a day as said (`.said`), so that the guard leaves no second word of the same pair and
    /// hold. Read with the care of the pages above: folders of their own, a small plain file of its own or not opened,
    /// so many at a look; one not as the guard writes it is removed unsaid. A look at a folder that is not there, or
    /// empty, is all it costs when nothing is held.
    fn holds(&self, ss: &Obj, now: f64) {
        let home = sturnus_mail::home();
        let d = home.join("guard").join("held");
        let real = |p: &std::path::Path| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir());
        if !real(&home.join("guard")) || !real(&d) {
            return;
        }
        let Ok(listed) = std::fs::read_dir(&d) else {
            return;
        };
        let mut names: Vec<String> = listed
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        let new: Vec<&String> = names.iter().filter(|n| n.ends_with(".json")).collect();
        for name in new.iter().take(HOLDS_A_LOOK) {
            let f = d.join(name);
            let said = crate::util::read_own(&f, 4096)
                .and_then(|b| String::from_utf8(b).ok())
                .and_then(|text| py::loads(&text).ok())
                .and_then(|r| hold_said(&r, ss));
            match said {
                // (kept as said first: what could not be kept so is not said, and so never said twice)
                Some((zh, en)) => {
                    if std::fs::rename(&f, f.with_extension("said")).is_ok() {
                        self.sessions.note(tx(&zh, &en), false);
                    }
                }
                None => {
                    let _ = std::fs::remove_file(&f);
                }
            }
        }
        // (a day on, what was said is let go, and what was left there half-written: a hold that still stands then is
        // said again)
        let due = {
            let mut own = lock(&self.own);
            let due = now - own.held_pruned > 600.0;
            if due {
                own.held_pruned = now;
            }
            due
        };
        if due {
            for name in &names {
                let f = d.join(name);
                let old = std::fs::symlink_metadata(&f)
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|age| age.as_secs_f64() > sturnus_mail::guard::DAY);
                if old {
                    let _ = std::fs::remove_file(&f);
                }
            }
        }
    }

    /// F, a file in the mailbox that is not as amail writes it (made or changed by hand): passed over, and said on the
    /// page once while it is there. (Fixed in 0.45.1: the Python failed the whole look at such a file — a watch, a
    /// mail, a lock — at every look while it was there, and nothing after it was done.)
    fn passed_over(&self, f: &str) {
        if lock(&self.own).odd.insert(f.to_string()) {
            self.sessions.note(
                tx(
                    &format!("amail 跟进跳过了一个不是 amail 写的样子的文件（别的照做）：{f}"),
                    &format!(
                        "amail follow-up passed over a file not as amail writes it (and did the rest): {f}"
                    ),
                ),
                false,
            );
        }
    }

    /// One pass of `mind_loop`: a look, and what went wrong said on the page; then four seconds of rest.
    pub fn mind_step(&self) -> f64 {
        if let Err(e) = self.mind() {
            let e = repr_of(&e);
            self.sessions.note(
                tx(
                    &format!("amail 跟进出错：{e}"),
                    &format!("amail follow-up failed: {e}"),
                ),
                false,
            );
        }
        4.0
    }

    /// One look at the mailbox: who has just stopped, the watches, the mail that should not wait, the pages sessions
    /// want shown, the notes to all, the channels' calls, the push locks let go.
    pub fn mind(&self) -> anyhow::Result<()> {
        let now = now();
        let mut ss = Obj::new();
        for s in self.sessions.all().iter() {
            ss.insert(py::py_str(at(s, "name")), Value::Object(s.clone()));
        }
        {
            // (who has just stopped)
            let mut looks: HashMap<String, &Obj> = HashMap::new();
            for s in ss.values().filter_map(Value::as_object) {
                let its = looks.entry(known_by(s)).or_insert(s);
                if tells(s) < tells(its) {
                    *its = s;
                }
            }
            let mut own = lock(&self.own);
            for (n, s) in looks {
                // (by its turn: one that left something running has stopped)
                let st = waited_standing(s).0;
                if own.prev.get(&n).is_some_and(|was| stopped_since(was, st)) {
                    own.stopped.insert(n.clone(), now);
                }
                own.prev.insert(n, st.to_string());
            }
            // (an odd file gone or put right is said again if it comes back)
            own.odd.retain(|f| std::path::Path::new(f).exists());
        }
        let watches = py::glob(&mailbox(&["watches", "*.json"])?);
        for f in &watches {
            let Some(w) = sturnus_mail::get(std::path::Path::new(f)) else {
                continue;
            };
            if py::truthy(&w) {
                if !watch_ok(&w) {
                    self.passed_over(f);
                    continue;
                }
                self.watch(f, &w, &self.both_of(&w, &ss), &ss, now)?;
            }
        }
        {
            let mut own = lock(&self.own);
            own.answers.retain(|f, _| watches.contains(f));
            own.stood.retain(|f| watches.contains(f));
        }
        // (mail that should not wait — a question, a block, one sent to wake — wakes an idle reader. What the mail's
        // guards held wakes nobody while it is held; once the person has spoken to its sender it is released
        // (`sturnus_mail::Release`) and is mail as any, a question among it too: else the question would wait with an
        // idle reader for good, and its sender, asking again, be refused the same text. Asked only of held mail, once
        // for each sender in a look)
        let mut release = sturnus_mail::Release::new(sturnus_mail::guard::person_at);
        for bx in py::glob(&mailbox(&["mail", "*", "new"])?) {
            let name = py::basename(&py::dirname(&bx)).to_string();
            if name == ME_NAME {
                continue;
            }
            let mut urgent = false;
            for f in py::glob(&py::pjoin(&bx, "*.json")) {
                let m = sturnus_mail::get(std::path::Path::new(&f))
                    .filter(py::truthy)
                    .unwrap_or_else(|| json!({}));
                let kind = match &m {
                    // (held by the guards, and held still: it waits for the person, and wakes nobody)
                    Value::Object(o) if release.held(o) => continue,
                    Value::Object(o) => o.get("kind").cloned().unwrap_or_else(|| json!("fyi")),
                    _ => {
                        self.passed_over(&f);
                        continue;
                    }
                };
                if !py::eq(&kind, &json!("fyi")) {
                    urgent = true;
                    break;
                }
            }
            if urgent {
                self.wake_for(&name, now)?;
            }
        }
        {
            let mut waking = lock(&self.waking);
            if waking.len() > 400 {
                waking.retain(|_, w| now - w.tried < 3600.0);
            }
        }
        self.holds(&ss, now);
        // (a web page a session wants in front of the person: on their desk, as a card. Written by any session: each
        // file is small or not read, is gone once looked at whatever was in it, and no more than a few are taken at
        // one look)
        let mut todo = vec![];
        let mut shows = py::glob(&mailbox(&["shows", "*.json"])?);
        if !own_folder("shows") {
            shows.clear();
        }
        shows.sort();
        for f in shows {
            let link = std::fs::symlink_metadata(&f).is_ok_and(|m| m.file_type().is_symlink());
            if link || !py::isfile(&f) {
                // (not a file of its own: never opened; taken away where that can be done)
                let _ = std::fs::remove_file(&f);
                continue;
            }
            todo.push(f);
            if todo.len() >= SHOWS_A_LOOK {
                break;
            }
        }
        for f in todo {
            // (not JSON, not text, nested without end, taken by another a moment ago, become something else than the
            // small file it was a moment ago: nothing)
            let r = crate::util::read_own(std::path::Path::new(&f), 8192)
                .and_then(|b| String::from_utf8(b).ok())
                .and_then(|text| py::loads(&text).ok());
            let _ = std::fs::remove_file(&f);
            if let Some(Value::Object(r)) = r
                && let Err(e) = self.matters.show_page(&r, Some(&ss), None)
            {
                let e = repr_of(&e);
                self.sessions.note(
                    tx(
                        &format!("一条会话要放到台面上的页面没有放成：{e}"),
                        &format!("A page a session wanted on the desk was not put there: {e}"),
                    ),
                    false,
                );
            }
        }
        // (a project's package a session hands in (`amail pack FILE`): given to the package part, which puts it on its
        // matter, and the session told what came of it. Read with the care the pages above are: a file of its own or
        // not opened, not read when larger than a package is, gone once looked at, so many at a look. The folder is
        // amail's to make)
        let mut handed = if own_folder("packs") {
            let packs = sturnus_mail::home().join("packs");
            py::glob(&py::pjoin(&packs.to_string_lossy(), "*.json"))
        } else {
            vec![]
        };
        handed.sort();
        let mut todo = vec![];
        for f in handed {
            let link = std::fs::symlink_metadata(&f).is_ok_and(|m| m.file_type().is_symlink());
            if link || !py::isfile(&f) {
                let _ = std::fs::remove_file(&f);
                continue;
            }
            todo.push(f);
            if todo.len() >= PACKS_A_LOOK {
                break;
            }
        }
        for f in todo {
            let r = crate::util::read_own(std::path::Path::new(&f), PACK_FILE_BYTES)
                .and_then(|b| String::from_utf8(b).ok())
                .and_then(|text| py::loads(&text).ok());
            let _ = std::fs::remove_file(&f);
            let Some(Value::Object(r)) = r else {
                continue;
            };
            let told = self.packs.hand_in(&r).and_then(|text: String| {
                // (told to a session there is, and to no other name: the name is the file's own word, and a mailbox
                // is a folder by that name)
                let from = r.get("from").and_then(Value::as_str).unwrap_or("");
                if from != ME_NAME && ss.contains_key(from) {
                    self.world
                        .send("sturnus", from, &text, Some("fyi"), false)?;
                }
                Ok(())
            });
            if let Err(e) = told {
                let e = repr_of(&e);
                self.sessions.note(
                    tx(
                        &format!("一条会话交来的项目档案没有存成：{e}"),
                        &format!("A package a session handed in was not kept: {e}"),
                    ),
                    false,
                );
            }
        }
        // (a file a session hands in (`amail file PATH`): given to the part of a matter's pages and files, which reads
        // the mail home's `files/` with the care the pages above are read with, and takes everything of each hand-in
        // away; what could not be kept is noted, as a page that could not be shown is)
        for (zh, en) in self.files.handed(&ss) {
            self.sessions.note(tx(&zh, &en), false);
        }
        // (a note to all: to the sessions it concerns)
        let mut routes = py::glob(&mailbox(&["route", "*.json"])?);
        if !own_folder("route") {
            routes.clear();
        }
        routes.sort();
        for f in routes {
            let r = sturnus_mail::get(std::path::Path::new(&f)).unwrap_or(Value::Null);
            std::fs::remove_file(&f)?;
            if py::truthy(&r)
                && !r
                    .as_object()
                    .is_some_and(|r| r.contains_key("from") && r.contains_key("text"))
            {
                self.passed_over(&f);
                continue;
            }
            if py::truthy(&r) {
                for n in self.route(&r, &ss)? {
                    // (held as the note was, when the guards held it: the copy waits as held mail does)
                    self.world.pass_on(&r, &n)?;
                }
            }
        }
        self.call_in()?;
        // (a lock let go: those it turned away are told)
        let mut locks = Obj::new();
        for f in py::glob(&mailbox(&["locks", "*.json"])?) {
            let l = sturnus_mail::get(std::path::Path::new(&f))
                .filter(py::truthy)
                .unwrap_or_else(|| json!({}));
            if !lock_ok(&l) {
                // (amail's own reading takes it for no lock: those it turned away are told it is free)
                self.passed_over(&f);
                continue;
            }
            locks.insert(py::basename(&f).to_string(), l);
        }
        let seen = lock(&self.own).lock_seen.clone().unwrap_or_default();
        for (k, old) in &seen {
            if !py::truthy(dget(old, "waiters")?) {
                continue;
            }
            let gone = match locks.get(k) {
                None => true,
                Some(now) => !py::eq(dget(now, "holder")?, dget(old, "holder")?),
            };
            if gone {
                for n in py::iterate(item(old, "waiters")?)? {
                    let text = format!(
                        "{} of {} is free now ({} let go of it)",
                        py::py_str(item(old, "branch")?),
                        py::py_str(item(old, "repo")?),
                        py::py_str(item(old, "holder")?)
                    );
                    self.notify(&py::py_str(&n), &text, "question")?;
                }
            }
        }
        lock(&self.own).lock_seen = Some(locks);
        Ok(())
    }

    /// The two sessions of the wait W among SS, the sessions there are now by their names. By their records' ids where
    /// the wait has them (`sturnus_mail::watch_started`), whatever they go by now; one that has ended, which is tied to
    /// its record no more, by the name the record has for it. Else, and where the record says nothing, by the names the
    /// wait was written with.
    fn both_of<'a>(&self, w: &Value, ss: &'a Obj) -> Both<'a> {
        let of = |k: &str| py::text(py::get(w, k));
        let row = |n: &str| ss.get(n).and_then(Value::as_object);
        let one = |record: &str, first: &str| -> (Option<&'a Obj>, String) {
            let first = of(first);
            if record.is_empty() {
                return (row(&first), first);
            }
            if let Some(s) = of_record(ss, record) {
                return (Some(s), text_at(s, "name").to_string());
            }
            let name = self.kept.kept_of(record);
            let name = name.map(|k| text_at(&k, "name").to_string());
            let name = name.filter(|n| !n.is_empty()).unwrap_or(first);
            (row(&name).filter(|s| !has(s, "kept")), name)
        };
        let (on, called) = one(&of("on_kept"), "on");
        let (its, name) = one(&of("by_kept"), "by");
        let anothers = its.is_none() && row(&name).is_some();
        Both {
            on,
            called,
            by: (!anothers).then_some(name),
        }
    }

    /// "One wait: told when its session stops (once the stop is in its summary), or once its condition holds."
    /// F: its file; W: the wait; BOTH: the two sessions of it; SS: the sessions there are, by their names.
    fn watch(&self, f: &str, w: &Value, both: &Both, ss: &Obj, now: f64) -> anyhow::Result<()> {
        let (t, on, by) = (both.on, &both.called, &both.by);
        let done = |text: &str| -> anyhow::Result<()> {
            let over = || {
                if py::exists(f) {
                    std::fs::remove_file(f)?;
                }
                Ok(())
            };
            match by {
                Some(by) => self.watch_word(on, by, text, over),
                None => over(),
            }
        };
        let w_at = item(w, "at")?;
        let waited = now - number(w_at, "-")?;
        if waited > 86400.0 {
            let until = dget(w, "until")?;
            let until = if py::truthy(until) {
                format!(" ({})", py::py_str(item(w, "until")?))
            } else {
                String::new()
            };
            return done(&format!("stopped watching {on} after a day{until}"));
        }
        let Some(by) = by else {
            return Ok(()); // (nobody to tell just now: whoever waits is not there, and its name is another's)
        };
        let Some(t) = t.filter(|t| !t.is_empty()) else {
            if waited > 3600.0 {
                done(&format!("{on} is nowhere to be seen; stopped watching it"))?;
            }
            return Ok(());
        };
        let (st, label) = waited_standing(t);
        let asked = py::truthy(dget(w, "about")?);
        let about = if asked {
            format!(" (you asked it: {})", py::py_str(item(w, "about")?))
        } else {
            String::new()
        };
        let last = |or: &str| {
            let v = py::or_ref(at(t, "summary"), at(t, "said"));
            if py::truthy(v) {
                py::py_str(v)
            } else {
                or.to_string()
            }
        };
        if st == "gone" || st == "ended" {
            return done(&format!("{on} has exited{about}. Last: {}", last("-")));
        }
        // (its keeper was told whom it is up to: kept with the wait, for a deck begun again. Where it cannot be written
        // there it is known here, and written at a later look: that is no reason to look at nothing else meanwhile)
        let noted = || {
            lock(&self.own).stood.insert(f.to_string());
            let mut w = w.clone();
            if let Some(w) = w.as_object_mut().filter(|_| py::exists(f)) {
                w.insert("stood".into(), now.into());
                let _ = sturnus_mail::put(std::path::Path::new(f), &w.clone().into(), None);
            }
        };
        let kept = py::truthy(dget(w, "stood")?);
        let told = kept || lock(&self.own).stood.contains(f);
        if told && !kept {
            noted();
        }
        if st == "starting" && has(t, "stands") && !told {
            // (not begun, so not stopped either: the wait goes on, and its keeper knows meanwhile. Told once)
            let text = format!(
                "{on} has not begun yet{about}: it stands at a question of its own in its terminal (most often whether to trust the folder), which only the person can answer; their page says so. You are still told once it has stopped"
            );
            self.watch_word(on, by, &text, || {
                noted();
                Ok(())
            })?;
        }
        if asked {
            // (its keeper's mail, each read once: one read and found to be no answer is not read again, and one named
            // at or before the watch's start less amail's look back is never read, as a mail's `at` is no later than
            // its name and the answer's is after the watch's. No clock of the deck's: a look that fails, or a mail
            // moved in late under an older name, loses no answer. Fixed in 0.45.1: the Python read every mail the
            // keeper ever got, the read ones too, at every look)
            // (from the one it asked, by the name it has or had: not by one that is another's now)
            let first = py::py_str(item(w, "on")?);
            let had = ss
                .get(&first)
                .and_then(Value::as_object)
                .is_none_or(|s| std::ptr::eq(s, t));
            let mut known = lock(&self.own).answers.get(f).cloned().unwrap_or_default();
            let since = number(w_at, "-")? - sturnus_mail::LOOK;
            let (names, mail) = Self::mail_since(by, since, &known)?;
            known.retain(|n| names.contains(n));
            for (mf, name, m) in mail {
                match m {
                    Some(Value::Object(m)) => {
                        let from = text_at(&m, "from");
                        if from == on || (from == first && had) {
                            if py::num(at(&m, "at")).is_none() {
                                self.passed_over(&mf);
                                continue;
                            }
                            if greater(at(&m, "at"), w_at)? {
                                // (it answered: nothing more to say)
                                std::fs::remove_file(f)?;
                                return Ok(());
                            }
                        }
                        known.insert(name);
                    }
                    Some(m) if py::truthy(&m) => self.passed_over(&mf),
                    // (one that cannot be read, or an empty one: no answer, and looked at again)
                    _ => {}
                }
            }
            lock(&self.own).answers.insert(f.to_string(), known);
        }
        // (seen to stop here, or, where this deck was not there to see it (it was begun again meanwhile) or looked too
        // seldom, by the end its own hook noted of its turn. Fixed after 0.59.0, brief 68: it was never told then, and
        // the one that waits for a session it started waited for a day)
        let seen = lock(&self.own)
            .stopped
            .get(&known_by(t))
            .copied()
            .unwrap_or(0.0);
        let stop = seen.max(py::num0(at(t, "replied")));
        if matches!(st, "working" | "starting") || (asked && stop <= number(w_at, "-")?) {
            return Ok(()); // (an asked one: told once it has worked on it and stopped)
        }
        if py::num0(&py::or(at(t, "summary_at"), 0)) < stop && now - stop < 90.0 {
            return Ok(()); // (stopped just now: its summary catches up first)
        }
        let until = dget(w, "until")?;
        if !py::truthy(until) {
            let title = py::text(at(t, "title"));
            return done(&format!(
                "{on} has stopped: {label}. {title} — {}{about}",
                last("")
            ));
        }
        let id = item(w, "id")?;
        let key = json!([id, at(t, "summary_at"), st]);
        let id = py::py_repr(id);
        {
            let mut own = lock(&self.own);
            let (was, when) = own.checked.get(&id).cloned().unwrap_or((Value::Null, 0.0));
            if py::eq(&was, &key) || now - when < 60.0 {
                return Ok(());
            }
            own.checked.insert(id, (key, now));
        }
        let tid = py::py_str(item(&Value::Object(t.clone()), "id")?);
        let rep = self
            .summaries
            .reports()
            .get(&tid)
            .map(Value::Object)
            .unwrap_or(Value::Null);
        let rep = if py::truthy(&rep) {
            dget(&rep, "r")?.clone()
        } else {
            Value::Null
        };
        let rep = if py::truthy(&rep) { rep } else { json!({}) };
        let asked_model = || -> Option<Value> {
            let report = if py::truthy(&rep) {
                let now_ = match dget(&rep, "now").ok()? {
                    Value::Null if !rep.as_object()?.contains_key("now") => String::new(),
                    v => py::py_str(v),
                };
                let done_ = dget(&rep, "done").ok()?;
                let done_: Vec<String> = if py::truthy(done_) {
                    // (`"；".join(…)`: what is no text fails the whole look)
                    let all = py::iterate(done_).ok()?;
                    all.iter()
                        .map(|d| d.as_str().map(String::from))
                        .collect::<Option<_>>()?
                } else {
                    vec![]
                };
                format!("它的报告：现在 {now_}；做成了 {}\n", done_.join("；"))
            } else {
                String::new()
            };
            let said = py::text(at(t, "said"));
            let prompt = py::format(
                UNTIL,
                &[
                    ("name", on),
                    ("until", &py::py_str(until)),
                    ("label", label),
                    ("title", &py::text(at(t, "title"))),
                    ("summary", &py::text(at(t, "summary"))),
                    ("report", &report),
                    ("said", sturnus_base::py_slice(&said, 0, 600)),
                ],
            );
            let out = self.model.ask(&prompt, "assist", &Ask::default()).ok()?;
            py::loads_answer(BRACES.find(&out)?.as_str()).ok()
        };
        let Some(r) = asked_model() else {
            return Ok(());
        };
        if py::truthy(dget(&r, "met")?) {
            let why = py::text(dget(&r, "why")?);
            done(&format!("{on}: {} — yes: {why}", py::py_str(until)))?;
        }
        Ok(())
    }

    /// Every mail NAME was sent, the unread and the read: each as amail wrote it (`{}` for one that cannot be read).
    pub fn mail_of(name: &str) -> anyhow::Result<Vec<Value>> {
        let mut out = vec![];
        for bx in ["new", "cur"] {
            for f in py::glob(&mailbox(&["mail", name, bx, "*.json"])?) {
                out.push(
                    sturnus_mail::get(std::path::Path::new(&f))
                        .filter(py::truthy)
                        .unwrap_or_else(|| json!({})),
                );
            }
        }
        Ok(out)
    }

    /// The mail NAME was sent, the unread and the read, but for one named at or before SINCE (amail names each mail
    /// by the moment it came; one whose name says no time is read) and one whose name is in KNOWN: each with its file
    /// and its name, as amail wrote it (`None` for one that cannot be read). And the names of all the mail NAME has.
    pub fn mail_since(name: &str, since: f64, known: &HashSet<String>) -> anyhow::Result<Mail> {
        let (mut names, mut out) = (HashSet::new(), vec![]);
        for bx in ["new", "cur"] {
            for f in py::glob(&mailbox(&["mail", name, bx, "*.json"])?) {
                let n = py::basename(&f).to_string();
                let named = py::float_of(n.split('-').next().unwrap_or(""));
                if !known.contains(&n) && !named.is_some_and(|t| t <= since) {
                    let m = sturnus_mail::get(std::path::Path::new(&f));
                    out.push((f, n.clone(), m));
                }
                names.insert(n);
            }
        }
        Ok((names, out))
    }

    /// The sessions a note to all concerns: with two at most besides its writer, those; else the ones a model picks
    /// (in doubt, or when it names only what is none of them: everyone; when it names nobody: nobody). R: the note;
    /// SS: the sessions by name.
    pub fn route(&self, r: &Value, ss: &Obj) -> anyhow::Result<Vec<String>> {
        let mut live: Vec<&Obj> = vec![];
        for s in ss.values().filter_map(Value::as_object) {
            if !py::eq(at(s, "name"), item(r, "from")?)
                && !["gone", "ended", "quiet"].contains(&standing(s).0)
                && !has(s, "unknown")
            {
                live.push(s);
            }
        }
        let names = |live: &[&Obj]| live.iter().map(|s| py::py_str(at(s, "name"))).collect();
        if live.len() <= 2 {
            return Ok(names(&live));
        }
        let home = py::expanduser("~");
        let mut lines = vec![];
        for s in &live {
            let sv = Value::Object((*s).clone());
            let cwd = py::or(at(s, "cwd"), "?");
            lines.push(format!(
                "- {}（{}，目录 {}）：{} — {}",
                py::py_str(item(&sv, "name")?),
                py::py_str(item(&sv, "kind")?),
                py::py_str(&cwd).replace(&home, "~"),
                py::text(at(s, "title")),
                py::text(at(s, "summary"))
            ));
        }
        let said = (|| -> Option<Value> {
            let prompt = py::format(
                ROUTE,
                &[
                    ("frm", &py::py_str(item(r, "from").ok()?)),
                    ("text", &py::py_str(item(r, "text").ok()?)),
                    ("sessions", &lines.join("\n")),
                ],
            );
            let out = self.model.ask(&prompt, "assist", &Ask::default()).ok()?;
            let said = py::loads_answer(BRACES.find(&out)?.as_str()).ok()?;
            // (an answer that does not say whom to is no answer to the question. Fixed in 0.45.1, found by the second
            // look at the fix round: the Python took what is missing for nobody, and nobody got the note)
            said.as_object()?.get("to").cloned()
        })();
        let Some(to) = said else {
            return Ok(names(&live)); // (in doubt: everyone, as before)
        };
        if !py::truthy(&to) {
            // (the model named nobody: the note concerns none of them, and none gets it, as before)
            return Ok(vec![]);
        }
        let picked = names_in(&to);
        let picked: Vec<String> = live
            .iter()
            .filter(|s| at(s, "name").as_str().is_some_and(|n| picked.contains(n)))
            .map(|s| py::py_str(at(s, "name")))
            .collect();
        // (fixed in 0.45.1: an answer that names someone and none of the live sessions is in doubt too, where the
        // Python sent the note to nobody)
        Ok(if picked.is_empty() {
            names(&live)
        } else {
            picked
        })
    }

    /// One of this part's actions (`Deck.act`, by the lines `api::ACTIONS` gives).
    pub fn act(&self, what: &str, b: &Obj) -> anyhow::Result<Done> {
        let s = at(b, "id")
            .as_str()
            .filter(|id| !id.is_empty())
            .and_then(|id| self.sessions.find(id));
        match what {
            // (the person's word, from the session's page: its unread mail is not to wait for its next turn)
            "wake" => {
                let Some(s) = s else {
                    return msg(false, tx("找不到这个会话", "Session not found"));
                };
                let name = py::py_str(at(&s, "name"));
                let (ok, why) = self.wake_how(&name, true)?;
                if ok {
                    // (the deck's own waking rests after it too)
                    lock(&self.waking)
                        .entry(name.clone())
                        .or_default()
                        .ok
                        .push(now());
                    return msg(
                        true,
                        tx(
                            &format!("已叫醒 {name}：它这就读信"),
                            &format!("Woke {name}: it reads its mail now"),
                        ),
                    );
                }
                let why = match why {
                    "gone" => tx(&format!("{name} 已经退出了"), &format!("{name} has exited")).to_string(),
                    "working" => tx(
                        &format!("{name} 正在工作：要它马上处理的信下一步就读到，普通通知等它这一轮结束"),
                        &format!(
                            "{name} is at work: mail for it to act on now reaches it at its next step, a note when its turn ends"
                        ),
                    )
                    .to_string(),
                    "prompt" => tx(
                        &format!(
                            "{name} 停在一个授权或选择提示上，这时往终端里打字会被当成回答：先去终端处理它"
                        ),
                        &format!(
                            "{name} is stopped at a permission or choice prompt, and typed text would answer it: handle that in its terminal first"
                        ),
                    )
                    .to_string(),
                    "unreachable" => tx(
                        &format!("{name} 不在 Zellij 或 tmux 里，这里够不着它的终端：它下一次工作时读到"),
                        &format!(
                            "{name} is not in Zellij or tmux, so its terminal cannot be reached from here: it reads its mail when it next works"
                        ),
                    )
                    .to_string(),
                    _ => tx(
                        &format!("没能写进 {name} 的终端（它的组可能没有终端连着）"),
                        &format!(
                            "Could not type into the terminal of {name} (its group may have no terminal attached)"
                        ),
                    )
                    .to_string(),
                };
                msg(false, why)
            }
            // (mail to the person: read, or answered, which wakes the writer)
            "mail_read" | "mail_reply" => {
                let mid = py::text(at(b, "mid"));
                // (a mail gone since the page showed it, as when it was handled in another browser: the Python's
                // `next(iter(glob(…)))` raises StopIteration there; it is said as handled)
                let f = if MID.is_match(&mid) {
                    let pattern = mailbox(&["mail", ME_NAME, "new", &format!("*-{mid}.json")])?;
                    py::glob(&pattern).into_iter().next()
                } else {
                    None
                };
                let m = f
                    .as_ref()
                    .and_then(|f| sturnus_mail::get(std::path::Path::new(f)))
                    .filter(py::truthy);
                let (Some(f), Some(m)) = (f, m) else {
                    return msg(false, tx("这封已经处理过了", "This one is already handled"));
                };
                let text = py::strip(&py::text(at(b, "text"))).to_string();
                let mut from = String::new();
                if what == "mail_reply" {
                    if text.is_empty() {
                        return msg(false, tx("先写回复", "Write a reply first"));
                    }
                    from = py::py_str(item(&m, "from")?);
                    if self
                        .world
                        .send(ME_NAME, &from, &text, Some("question"), false)?
                        .is_empty()
                    {
                        return msg(false, tx("发不出去", "Could not send"));
                    }
                    self.wake(&from, false)?;
                }
                let cur = sturnus_mail::path(&["mail", ME_NAME, "cur", &py::basename(&f)])?;
                std::fs::rename(&f, cur)?;
                if what == "mail_reply" {
                    return msg(
                        true,
                        tx(&format!("已回复 {from}"), &format!("Replied to {from}")),
                    );
                }
                Ok((true, Reply::Data(Obj::new())))
            }
            other => Err(py::raise("KeyError", py::repr_str(other))),
        }
    }
}

impl api::Mind for Minder {
    fn wake(&self, name: &str, asked: bool) -> anyhow::Result<bool> {
        Minder::wake(self, name, asked)
    }

    fn ws_group(&self, proj: Option<&Obj>) -> Option<String> {
        Minder::ws_group(self, proj)
    }
}

// ---------- the part as a plugin ----------

/// What the part is made with, beside what the kernel gives it.
pub struct Parts {
    pub world: Arc<dyn World>,
}

impl Parts {
    /// On this machine: amail's own functions, Codex's queue, the terminals the sessions' part has too.
    pub fn real(terms: Arc<Terms>) -> Parts {
        Parts {
            world: Arc::new(Real { terms }),
        }
    }
}

/// Waking sessions for their mail, provided as `mind` (`Arc<dyn api::Mind>`), with its three actions and its loop
/// (`mind_loop`: a look every four seconds, the first at once).
pub fn plugin(parts: Parts) -> Rc<dyn Plugin> {
    plugin_fn(
        api::MIND,
        Inject::new(api::needs(api::MIND).iter().copied()),
        move |ctx, _| {
            let web = ctx.get::<Web>(api::WEB)?;
            let sessions = ctx.get::<Arc<dyn api::Sessions>>(api::SESSIONS)?;
            let summaries = ctx.get::<Arc<dyn api::Summaries>>(api::SUMMARIES)?;
            let kept = ctx.get::<Arc<dyn api::Kept>>(api::KEPT)?;
            let matters = ctx.get::<Arc<dyn api::Matters>>(api::MATTERS)?;
            let packs = ctx.get::<Arc<dyn api::Packs>>(api::PACKAGE)?;
            let files = ctx.get::<Arc<dyn api::Files>>(api::FILES)?;
            let model = ctx.get::<Arc<dyn api::Model>>(api::MODELS)?;
            let mind = Arc::new(Minder::new(With {
                sessions: (*sessions).clone(),
                summaries: (*summaries).clone(),
                kept: (*kept).clone(),
                matters: (*matters).clone(),
                packs: (*packs).clone(),
                files: (*files).clone(),
                model: (*model).clone(),
                world: parts.world.clone(),
                started: now(),
            }));
            ctx.provide(api::MIND, Arc::new(mind.clone() as Arc<dyn api::Mind>))?;
            for what in ACTS {
                let m = mind.clone();
                let act =
                    move |a: &Asked| m.act(what, &a.body.as_object().cloned().unwrap_or_default());
                part::action(ctx, &web, what, Arc::new(act))?;
            }
            let m = mind.clone();
            part::looping(ctx, "mind", move || m.mind_step())?;
            Ok(())
        },
    )
}
