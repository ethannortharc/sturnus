//! Why a session's turn ended, where its standing is shown; and the session going on once its usage limit starts
//! anew. (New in the Rust program: `docs/design/briefs/55-stop-reason.md`; how it works for the person:
//! `docs/operations.md`, "When a turn ends on an error".)
//!
//! **Why.** The board keeps why a Claude Code turn ended on an error (amail's `stops`, from its `StopFailure` hook,
//! taken only from that session's own Claude Code); a Codex thread says it in its conversation file, read here at
//! each collect when the file has grown (`mark`), and a Codex turn ended so is at rest whatever its hook said. A
//! board's stop is taken for Claude Code alone: for any other agent only its own file says it. Each such session's
//! row gets `stop`: what was kept, when the limit starts anew (the error's own words, the account's limits), who has
//! it go on, whether it still waits for that, and one line in each language (`view`). It is no "needs you": that
//! stays what the agent's own prompt says.
//!
//! **Going on.** Only after a usage limit (`limit`), and only for a session that is still there. The time is when the
//! used-up window starts anew (the error's words where they say one, the account's limits otherwise, the later of the
//! two; a time that cannot be one is not known: `stops::believable`), and `MARGIN` after it. A Claude Code that goes
//! on by itself (`stops::AUTO_FROM` and later, by the version its conversation names) is left to it and the deck
//! types nothing; at `quota_auto_resume_disabled` nothing either. Where an agent has no such thing (Codex, an older
//! Claude Code), and where Claude Code's notice `quota_auto_resume_stale` says its own wait ended asleep, the deck
//! types the settings' words (`config::go_on_words`); a Claude Code whose version cannot be told is given `GRACE`
//! more to go on by itself first.
//!
//! **Every wait ends.** One that goes on by itself is waited for until `AGENT_AFTER` past the reset (or, no reset
//! known, `NO_RESET` past the stop); then, if it began no turn, it did not, and it is an ordinary stopped session.
//! One the deck has go on with no reset known is let be `NO_RESET` after the stop; with one known, `LATE` after its
//! time. While a stop waits its row says `waits` (a team's piece is paused then: `matters::teams`).
//!
//! **Bounds.** The deck types only into a pane found now as the session's own (`pane_live`: for Claude Code, the
//! pane its process runs in now, `loc_live`, as the phone's typing goes by; for Codex, the pane of the window that
//! shows it now), never into one a hook once recorded; and only where its own look says the session is idle now:
//! Claude Code's own list of its sessions says idle, a Codex window shows it and nothing says it works or asks; not at
//! a prompt or a menu, not at work, not when it cannot be told (it waits, and is looked at again). Never: more than
//! `MOST` times for a session in a `DAY`, nor for the pane typed into, nor more than `MOST_ALL` on the machine; after
//! the person spoke to it since the stop (their words to it, not mail to all); for one that has ended; while the
//! overview's master switch is off or its project is held (it waits; a day's count used up there is of what the deck
//! spends on packages, and does not hold this); while it is in no pane found now as its own (it waits, and its line
//! says the person continues it); once the person said no beside its line; with the settings' `go_on` off (it
//! waits); in a trial (`STURNUS_DRY`: said, and nothing typed; a trial's rows count for nothing outside a trial).
//!
//! **In this order, or nothing, for each session in turn.** The row that says the deck is about to type is written
//! to the record first: it is the claim, one a stop in the table itself (`go_on_claim`: two decks on one record type
//! once), and it counts for the day's counts whatever comes after. Then the session is looked at again (its own list
//! or its window, its board entry and file, its pane found now: `go_on_look_again`; not idle now, the claim is taken
//! back and it waits). Then the note that tells the session's hooks the words are the deck's (`stops::deck_typing`,
//! so that they are not the person speaking: held mail stays held). Then the words, with the loop's lock let go (the
//! person's no never waits on a terminal), and Enter only once the deck has read them back standing alone on a line
//! of the pane (`Kept::type_seen`: not after a draft, not into a menu or a search field; where they went in beside
//! something else they are taken out again). Then the outcome. No look and no note is older than its own typing by
//! more than that takes. A row or a note that cannot be written means nothing is typed, said once on the page for that
//! stop; words not sent are one attempt for the stop, and the row says the person continues it.
//!
//! **The record.** What the deck did for a stop, or why it did not, rows of `go_on`: the person's no among them;
//! kept `KEEP_DAYS` days. The loop that acts runs every `EVERY` seconds after a collect, on the sessions it made;
//! nothing here is on a request's path but the person's no. The same loop takes amail's `StopFailure` hook out of
//! Claude Code's settings again where the Claude Code here is older than the first that has it (`go_on_hooks`).

use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};
use sturnus_base::{py, tx};
use sturnus_mail::Fields;
use sturnus_mail::stops;
use sturnus_terms::Typed;

use super::{Hub, Own, at, has, over, text_at};
use crate::api::{Done, Obj, Sessions};
use crate::config::{go_on, go_on_words};
use crate::util::{at_menu, say_how, transcript_of};
use crate::web::Reply;

/// Seconds after a limit starts anew before the deck has a session go on (the service's clock and ours differ).
pub const MARGIN: f64 = 120.0;
/// More seconds given to a Claude Code whose version is not known, to go on by itself first.
pub const GRACE: f64 = 300.0;
/// At most so many times in a `DAY` for one session (counted by its kept id, else its id), and as many for one pane.
pub const MOST: usize = 3;
/// At most so many times in a `DAY` on the whole machine.
pub const MOST_ALL: usize = 20;
pub const DAY: f64 = 86400.0;
/// A stop whose time to go on passed this long ago, and that did not go on, is let be.
pub const LATE: f64 = 86400.0;
/// How long after the reset a session that goes on by itself is waited for (and after its notice that it did).
pub const AGENT_AFTER: f64 = 900.0;
/// How long after the stop a session is waited for when no time to start anew is known.
pub const NO_RESET: f64 = 6.0 * 3600.0;
/// How often the loop looks, in seconds.
pub const EVERY: f64 = 10.0;
/// How often the loop looks at Claude Code's version and its settings' `StopFailure` hook, in seconds.
pub const HOOKS_EVERY: f64 = 600.0;
/// A window used this much (per cent) is used up.
pub const USED_UP: f64 = 99.5;
/// How long the record keeps its rows.
pub const KEEP_DAYS: f64 = 90.0;

/// The record's table: what the deck did for a stop (`did`: `typing`, written before its words go in; `typed` once
/// they did; `trial` in a trial, nothing typed; `no` with `why`; `cancelled` by the person), for the session
/// `session` (its id) kept as `kept` (its kept id, '' when not kept), the stop known by its time `stop`, the pane
/// typed into `place` ('' where none); `claim` is 1 on a `typing` row, and the key `go_on_claim` holds one such a
/// stop (rows written before it had the key have none, and keep what they say).
pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS go_on (id INTEGER PRIMARY KEY, session TEXT NOT NULL, kept TEXT NOT NULL DEFAULT '',
    stop REAL NOT NULL, at REAL NOT NULL, did TEXT NOT NULL, why TEXT NOT NULL DEFAULT '', words TEXT NOT NULL DEFAULT '',
    place TEXT NOT NULL DEFAULT '', claim INTEGER);
CREATE INDEX IF NOT EXISTS go_on_at ON go_on (at);
";

/// The table made; `place` and `claim` added to one made before it had them, and the key that holds one claim a stop
/// (a row with no claim, as every older one is, is under no key: none is lost or changed).
fn schema(c: &rusqlite::Connection) -> rusqlite::Result<()> {
    c.execute_batch(SCHEMA)?;
    for (col, how) in [("place", "TEXT NOT NULL DEFAULT ''"), ("claim", "INTEGER")] {
        let has = c
            .prepare("SELECT 1 FROM pragma_table_info('go_on') WHERE name = ?")?
            .exists([col])?;
        if !has {
            c.execute_batch(&format!("ALTER TABLE go_on ADD COLUMN {col} {how}"))?;
        }
    }
    c.execute_batch("CREATE UNIQUE INDEX IF NOT EXISTS go_on_claim ON go_on (session, stop, claim)")
}

/// Why the deck does not have a session go on (a word of `Plan::not`): the person said no on its row; the settings
/// switch it off; the agent ended its own wait; the person spoke to it since; `MOST` in a day already for it, for its
/// pane, `MOST_ALL` on the machine; it ended; its time passed long ago (`LATE`); no time to start anew came to be
/// known (`NO_RESET`); it did not go on by itself; its words could not be typed; what the deck would type could not
/// be noted as its own; its input line was not free (the words went in beside something else and were taken out
/// again: no Enter); the words did not show alone and may stand there still (`left`: they did not show at all, or
/// could not be taken out again); they stand alone on its line and Enter could not be pressed (`unsent`); Claude Code
/// waits for Enter in its terminal (its own wait ended asleep, and a notice took the keys).
pub const NOTS: [&str; 17] = [
    "cancelled",
    "setting",
    "disabled",
    "person",
    "most",
    "most_pane",
    "most_all",
    "ended",
    "late",
    "no_reset",
    "itself",
    "failed",
    "mark",
    "line",
    "left",
    "unsent",
    "enter",
];
/// Those the loop says once in the record, when it sees them.
const FINAL: [&str; 10] = [
    "disabled",
    "person",
    "most",
    "most_pane",
    "most_all",
    "ended",
    "late",
    "no_reset",
    "itself",
    "failed",
];

/// Why a session whose time to go on has come waits still (the loop's last look; none of it final): the overview's
/// master switch is off (`off`), its project is held (`held`), the switches cannot be asked (`unknown`), it is in no
/// pane found now as its own (`pane`: `pane_live`), it stands at a prompt or a menu (`prompt`), it is at work
/// (`busy`), whether it is idle cannot be told (`unsure`), its screen cannot be read (`screen`: nothing was typed).
pub const WAITS: [&str; 8] = [
    "off", "held", "unknown", "pane", "prompt", "busy", "unsure", "screen",
];
/// How many times running a session's screen may be unreadable at its time to go on before it is looked at less
/// often (and the page says so, once), and how often then (seconds).
pub const UNSEEN_TRIES: usize = 3;
pub const UNSEEN_EVERY: f64 = 600.0;

/// What the deck did for one stop, as the record keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct Did {
    pub session: String,
    pub kept: String,
    pub stop: f64,
    pub at: f64,
    pub did: String,
    pub why: String,
    /// The pane typed into ('' where none).
    pub place: String,
}

/// Who has a session go on after a usage limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// The agent itself (a Claude Code that does).
    Agent,
    /// The deck, by typing its words.
    Deck,
    /// The agent if it does, else the deck after `GRACE` (a Claude Code whose version is not known).
    Either,
    /// Nobody: not a usage limit, or it will not.
    Nobody,
}

impl By {
    pub fn word(self) -> &'static str {
        match self {
            By::Agent => "agent",
            By::Deck => "deck",
            By::Either => "either",
            By::Nobody => "",
        }
    }
}

/// What is known of a stop at a moment, for `judge`.
pub struct Seen<'a> {
    pub now: f64,
    /// The settings' `go_on`.
    pub on: bool,
    /// The account's windows (`[{k, mins, pct, resets}]`, as `accounts_view` gives them).
    pub limits: &'a [Value],
    /// When the limit starts anew as it was known at an earlier look (the account's limits leave a window out once
    /// its time has come).
    pub known: Option<f64>,
    /// The version of the agent that runs it, as its conversation names it (Claude Code).
    pub version: Option<&'a str>,
    /// When the person last spoke to it, by its own name (`guard::person_said_to`: not their mail to all).
    pub person_at: f64,
    /// What the deck did for this stop already, as the record says.
    pub done: Option<&'a Did>,
    /// How many times in the last day the deck set about having it go on: this session, its pane, the machine.
    pub count: usize,
    pub pane_count: usize,
    pub all_count: usize,
}

/// What becomes of a stop.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// When the used-up limit starts anew, as far as is known.
    pub resets: Option<f64>,
    pub by: By,
    /// When the deck types its words, where it is to.
    pub due: Option<f64>,
    /// Why it will not go on (one of `NOTS`; '' when it will, or when the stop is no usage limit).
    pub not: &'static str,
    /// What the deck did for it already.
    pub did: Option<Did>,
    /// Whether it waits to go on (by itself or by the deck's hand): nothing done yet, nothing against it, and its
    /// wait not over.
    pub waits: bool,
    /// When its wait ends at the latest.
    pub until: Option<f64>,
}

/// The latest time a window used up starts anew (`USED_UP`), of those still to come and no further off than a window
/// runs (`stops::RESET_AHEAD`).
pub fn used_up(limits: &[Value], now: f64) -> Option<f64> {
    limits
        .iter()
        .filter(|w| py::num0(py::get(w, "pct")) >= USED_UP)
        .map(|w| py::num0(py::get(w, "resets")))
        .filter(|r| *r > now && *r <= now + stops::RESET_AHEAD)
        .reduce(f64::max)
}

/// What becomes of the stop STOP (the board's `stop`, or a Codex thread's) of the session S, by what is known (W).
pub fn judge(s: &Obj, stop: &Obj, w: &Seen) -> Plan {
    let mut plan = Plan {
        resets: None,
        by: By::Nobody,
        due: None,
        not: "",
        did: None,
        waits: false,
        until: None,
    };
    if stop.s("kind") != Some("limit") {
        return plan;
    }
    let at = stop.f("at").unwrap_or(0.0);
    // (the later of what the error said, what the limits say now and what they said before: still used up, it waits)
    let limits = used_up(w.limits, w.now);
    plan.resets = [stops::stop_reset(stop), limits, w.known]
        .into_iter()
        .flatten()
        .reduce(f64::max);
    if let Some(d) = w.done {
        plan.did = Some(d.clone());
        match d.did.as_str() {
            "typing" | "typed" | "trial" => plan.by = By::Deck,
            "cancelled" => plan.not = "cancelled",
            _ => {
                plan.not = NOTS
                    .iter()
                    .find(|n| **n == d.why)
                    .copied()
                    .unwrap_or("failed")
            }
        }
        return plan;
    }
    if over(s) {
        plan.not = "ended";
        return plan;
    }
    // (a session at work began a turn: its wait is not over while it works)
    let working = text_at(s, "state") == "working";
    let ends = |until: f64| w.now > until && !working;
    match stop.s("agent") {
        Some("disabled") => {
            plan.not = "disabled";
            return plan;
        }
        Some("fired") => {
            // (it went on: waited for while its new turn shows itself)
            plan.by = By::Agent;
            let until = stop.f("agent_at").unwrap_or(at) + AGENT_AFTER;
            plan.until = Some(until);
            plan.waits = !ends(until);
            return plan;
        }
        _ => {}
    }
    // (Claude Code says its own wait ended while the computer slept and it waits for the person: the deck's, as for
    // one that has no wait of its own)
    let stale = stop.s("agent") == Some("stale");
    let who = if stale {
        By::Deck
    } else if text_at(s, "kind") == "claude" {
        match w.version.and_then(|v| stops::at_least(v, stops::AUTO_FROM)) {
            Some(true) => By::Agent,
            Some(false) => By::Deck,
            None => By::Either,
        }
    } else {
        By::Deck
    };
    if who == By::Agent {
        plan.by = By::Agent;
        let until = plan.resets.map_or(at + NO_RESET, |r| r + AGENT_AFTER);
        plan.until = Some(until);
        if ends(until) {
            plan.not = "itself";
        } else {
            plan.waits = true;
        }
        return plan;
    }
    // (the deck's hand, within its bounds)
    if w.person_at > at + 1.0 {
        plan.not = "person";
    } else if w.count >= MOST {
        plan.not = "most";
    } else if w.pane_count >= MOST {
        plan.not = "most_pane";
    } else if w.all_count >= MOST_ALL {
        plan.not = "most_all";
    } else if !w.on {
        plan.not = "setting";
    }
    if !plan.not.is_empty() {
        return plan;
    }
    plan.by = who;
    if stale {
        // (the limit has started anew, Claude Code says: now, unless the limits still say used up)
        plan.due = Some(limits.map_or(stop.f("agent_at").unwrap_or(at), |r| r + MARGIN));
    } else {
        let grace = if who == By::Either { GRACE } else { 0.0 };
        plan.due = plan.resets.map(|r| r + MARGIN + grace);
    }
    let until = plan.due.map_or(at + NO_RESET, |d| d + LATE);
    plan.until = Some(until);
    if ends(until) {
        plan.not = if plan.due.is_some() {
            "late"
        } else {
            "no_reset"
        };
    } else {
        plan.waits = true;
    }
    plan
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// A time as the line says it: the hour and minute on the same day as NOW, with the day otherwise (Chinese,
/// English).
pub fn when_text(t: f64, now: f64) -> (String, String) {
    let (a, b) = (py::localtime(t), py::localtime(now));
    let hm = format!("{:02}:{:02}", a.hour, a.min);
    if (a.year, a.yday) == (b.year, b.yday) {
        (hm.clone(), hm)
    } else {
        (
            format!("{}月{}日 {hm}", a.mon, a.mday),
            format!(
                "{} {} {hm}",
                MONTHS[(a.mon - 1).clamp(0, 11) as usize],
                a.mday
            ),
        )
    }
}

/// The one line said of a stop where the session's standing is shown (Chinese, English); HELD: why its time to go on
/// has come and it waits still (`WAITS`, '' none).
pub fn line(stop: &Obj, plan: &Plan, held: &str, now: f64) -> (String, String) {
    let (zh, en): (&str, &str) = match stop.s("kind").unwrap_or("unknown") {
        "limit" => {
            let (z, e) = limit_line(stop, plan, now);
            let (hz, he) = match held {
                "off" if plan.waits => (
                    "总开关关着，先不接着做",
                    "the overview's master switch is off: not going on for now",
                ),
                "held" if plan.waits => (
                    "这个项目暂停着，先不接着做",
                    "this project is held: not going on for now",
                ),
                "pane" if plan.waits => (
                    "现在找不到它所在的 Zellij 或 tmux 窗格，Sturnus 没法替它输入，请你自己让它接着做",
                    "Sturnus finds it in no Zellij or tmux pane now and cannot type into it: continue it yourself",
                ),
                "busy" if plan.waits => (
                    "它正在干活，先不输入",
                    "it is at work: nothing is typed now",
                ),
                "unsure" if plan.waits => (
                    "看不出它现在是否空闲，先不输入",
                    "whether it is idle cannot be told now: nothing is typed",
                ),
                "screen" if plan.waits => (
                    "读不到它的屏幕，Sturnus 没有输入；请你自己让它接着做（Sturnus 过一会儿再看）",
                    "its screen cannot be read: Sturnus typed nothing; continue it yourself (Sturnus looks again later)",
                ),
                _ => return (z, e),
            };
            return (format!("{z}；{hz}"), format!("{e}; {he}"));
        }
        "service" => (
            "服务出错，这一轮没做完",
            "the service failed; this turn did not finish",
        ),
        "login" if matches!(stop.s("word"), Some("billing_error" | "account_on_hold")) => (
            "账号或账单有问题，这一轮没做完",
            "a problem with the account or its billing; this turn did not finish",
        ),
        "login" => ("需要重新登录", "needs signing in again"),
        "refused" => (
            "请求被拒，这一轮没做完",
            "the request was refused; this turn did not finish",
        ),
        "model" => (
            "模型用不了，这一轮没做完",
            "the model is not available; this turn did not finish",
        ),
        "cut" => (
            "回答太长被截断，这一轮没做完",
            "the answer was cut at its length; this turn did not finish",
        ),
        _ => (
            "出错停下，这一轮没做完",
            "stopped on an error; this turn did not finish",
        ),
    };
    (zh.into(), en.into())
}

fn limit_line(stop: &Obj, plan: &Plan, now: f64) -> (String, String) {
    let when = plan.resets.map(|r| when_text(r, now));
    if stop.s("agent") == Some("fired") {
        return (
            "额度重置后，它自己接着做了".into(),
            "it went on by itself after the reset".into(),
        );
    }
    if let Some(d) = &plan.did {
        let (zt, et) = when_text(d.at, now);
        match d.did.as_str() {
            "typed" => {
                return (
                    format!("额度重置后，Sturnus 让它接着做了（{zt}）"),
                    format!("Sturnus had it go on after the reset ({et})"),
                );
            }
            "typing" => {
                // (begun, and no outcome written: the deck ended before it typed, or the outcome could not be written)
                return (
                    format!("额度重置后，Sturnus 在 {zt} 开始让它接着做，没有记下话是否输进去了"),
                    format!(
                        "Sturnus began to have it go on at {et}; whether the words went in is not recorded"
                    ),
                );
            }
            "trial" => {
                return (
                    "（试用）额度重置后会让它接着做，没有真的输入".into(),
                    "(trial) it would be had to go on after the reset; nothing was typed".into(),
                );
            }
            _ => {}
        }
    }
    let (base_zh, base_en) = match &when {
        Some((z, e)) => (
            format!("额度用完，{z} 重置"),
            format!("usage limit reached, resets {e}"),
        ),
        None => ("额度用完".to_string(), "usage limit reached".to_string()),
    };
    if !plan.not.is_empty() {
        let (z, e) = match plan.not {
            "cancelled" => ("这次不接着做", "not going on this time"),
            "setting" => ("重置后接着做已关", "going on after a reset is switched off"),
            "disabled" => ("它不会自己接着做", "it will not go on by itself"),
            "itself" if plan.resets.is_some() => (
                "重置后它没有自己接着做",
                "it did not go on by itself after the reset",
            ),
            "itself" => (
                "6 小时里它没有自己接着做",
                "it did not go on by itself within 6 hours",
            ),
            "person" => (
                "你之后跟它说过话，不替它接着做",
                "you spoke to it since: not going on for it",
            ),
            "most" => (
                "一天里已经替它接着做了 3 次，不再接着做",
                "it was had to go on 3 times in a day already: not again",
            ),
            "most_pane" => (
                "它的窗格一天里已经接着做了 3 次，不再接着做",
                "its pane was had to go on 3 times in a day already: not again",
            ),
            "most_all" => (
                "这台机器一天里已经替会话接着做了 20 次，不再接着做",
                "sessions on this machine were had to go on 20 times in a day already: not again",
            ),
            "late" => (
                "重置已过去一天多，不再接着做",
                "the reset was over a day ago: not going on",
            ),
            "no_reset" => (
                "6 小时里没得知什么时候重置，不再等",
                "when it resets did not come to be known within 6 hours: no longer waiting",
            ),
            "failed" => (
                "没能在它的终端里输入，没有接着做",
                "the words could not be typed into its terminal: it did not go on",
            ),
            "mark" => (
                "没能记下这是 Sturnus 要输入的话，没有输入",
                "what Sturnus would type could not be noted as its own: nothing was typed",
            ),
            "line" => (
                "它的输入行不空，Sturnus 输入的话已经删掉、没有发出，请你自己让它接着做",
                "its input line was not free: what Sturnus typed was taken out again, unsent; continue it yourself",
            ),
            "left" => (
                "Sturnus 输入的话没有单独显示在它的输入行上，没有按 Enter；这些字可能还留在那里，请你自己看一下",
                "what Sturnus typed did not show alone on its input line, and no Enter was pressed: the words may stand there still; look at it yourself",
            ),
            "unsent" => (
                "Sturnus 输入的话停在它的输入行上，没能按下 Enter；请你在它的终端里按 Enter，或把这些字删掉",
                "what Sturnus typed stands on its input line, and Enter could not be pressed: press Enter in its terminal yourself, or take the words out",
            ),
            "enter" => (
                "Claude Code 在它的终端里等你按 Enter",
                "Claude Code waits for Enter in its terminal",
            ),
            _ => ("", ""),
        };
        if z.is_empty() {
            return (base_zh, base_en);
        }
        return (format!("{base_zh}；{z}"), format!("{base_en}; {e}"));
    }
    match plan.by {
        // (and how the person stops that: Claude Code's own way, in its terminal)
        By::Agent => match &when {
            Some((z, e)) => (
                format!("额度用完，{z} 重置后自己接着做（不想让它接着做：在它的终端里按 Esc）"),
                format!(
                    "usage limit reached; goes on by itself after the reset at {e} (to stop that: Esc in its terminal)"
                ),
            ),
            None => (
                "额度用完，重置后自己接着做（不想让它接着做：在它的终端里按 Esc）".into(),
                "usage limit reached; goes on by itself after the reset (to stop that: Esc in its terminal)"
                    .into(),
            ),
        },
        By::Deck | By::Either => match &when {
            Some((z, e)) if plan.by == By::Deck => (
                format!("额度用完，{z} 重置后 Sturnus 让它接着做"),
                format!("usage limit reached; Sturnus has it go on after the reset at {e}"),
            ),
            Some((z, e)) => (
                format!("额度用完，{z} 重置后接着做"),
                format!("usage limit reached; goes on after the reset at {e}"),
            ),
            None if stop.s("agent") == Some("stale") => (
                "额度已重置，Sturnus 让它接着做".into(),
                "the limit has reset; Sturnus has it go on".into(),
            ),
            None => (
                "额度用完，重置时间还不知道".into(),
                "usage limit reached; when it resets is not known yet".into(),
            ),
        },
        By::Nobody => (base_zh, base_en),
    }
}

/// What a row's stop says where it is shown: STOP and, over it, PLAN (`resets`, `by`, `due`, `not`, `did`), HELD
/// (why its time has come and it waits still: `WAITS`), `waits` (it waits to go on: a team's piece is paused while
/// it does), `cancel` (the person may say no to it: only where the deck itself would have it go on, before it did),
/// and its `line` (`line`) at NOW.
pub fn shown(stop: &Obj, plan: &Plan, held: &str, now: f64) -> Obj {
    let (zh, en) = line(stop, plan, held, now);
    let mut v = stop.clone();
    for (k, x) in [
        ("resets", plan.resets.map_or(Value::Null, Value::from)),
        ("by", json!(plan.by.word())),
        ("due", plan.due.map_or(Value::Null, Value::from)),
        ("not", json!(plan.not)),
        (
            "did",
            json!(plan.did.as_ref().map_or("", |d| d.did.as_str())),
        ),
        ("held", json!(held)),
        ("waits", json!(plan.waits)),
        ("cancel", json!(cancels(plan))),
        ("line", json!({"zh": zh, "en": en})),
    ] {
        v.insert(k.into(), x);
    }
    v
}

/// Whether the person's no means anything for a stop of PLAN: the deck itself would have it go on, and has not.
pub fn cancels(plan: &Plan) -> bool {
    plan.waits && matches!(plan.by, By::Deck | By::Either)
}

/// The key of a stop: its session and its time.
fn key(sid: &str, stop: f64) -> String {
    format!("{sid}\u{0}{stop:.3}")
}

/// Whom the record counts a session by: its kept id, else its id.
fn who(s: &Obj) -> String {
    let kept = text_at(s, "kept");
    if kept.is_empty() {
        py::py_str(at(s, "id"))
    } else {
        kept.to_string()
    }
}

/// The pane S is typed into, as the record counts it ('' where it is in none).
fn place(s: &Obj) -> String {
    super::world::loc_of(s).map_or(String::new(), |l| {
        format!(
            "{}\u{0}{}\u{0}{}\u{0}{}",
            l.mux,
            l.sock.as_deref().unwrap_or(""),
            l.session,
            l.pane
        )
    })
}

/// Whether S's pane is found now as its own: for Claude Code, the pane the process its own list of sessions holds for
/// it runs in now (`loc_live`, what the phone's typing goes by); for Codex, the pane of the window that shows it now (a
/// Codex row has a pane only so: the collect takes it from that window's process at each look). Not where only a hook
/// once recorded one: a session left in a pane and taken up again elsewhere keeps the old place on the board, and that
/// pane may hold a shell, an editor or another agent at a prompt by now.
pub fn pane_live(s: &Obj) -> bool {
    say_how(s) == "type"
        && match text_at(s, "kind") {
            "claude" => at(s, "loc_live").as_bool() == Some(true),
            "codex" => has(s, "window_pid"),
            _ => false,
        }
}

/// Whether the deck's own look says S is idle now, its words landing on the agent's own line of input: None when it
/// is; else why it waits (`WAITS`): at a prompt or a menu, at work, or not to be told. For Claude Code, its own list
/// of its sessions decides (`cc_status`: idle, or idle with a command it left running); for Codex, a window of its
/// own showing it and its hooks and file saying it is at rest.
fn idle_now(s: &Obj) -> Option<&'static str> {
    if at_menu(s) || text_at(s, "state") == "waiting" {
        return Some("prompt");
    }
    match text_at(s, "kind") {
        "claude" => match text_at(s, "cc_status") {
            "idle" | "shell" => (text_at(s, "state") != "idle").then_some("unsure"),
            "waiting" | "permission" => Some("prompt"),
            "" => Some("unsure"),
            _ => Some("busy"),
        },
        "codex" => match text_at(s, "state") {
            _ if !has(s, "window_pid") => Some("unsure"),
            "idle" => None,
            "working" => Some("busy"),
            _ => Some("unsure"),
        },
        _ => Some("unsure"),
    }
}

/// What the loop and the views keep in memory: the record's rows of the last days, the versions the stopped sessions'
/// conversations name, why a stop whose time has come waits still (`WAITS`) at the loop's last look, what was said
/// once on the page.
#[derive(Default)]
pub struct Memo {
    loaded: bool,
    rows: Vec<Did>,
    versions: HashMap<String, Option<String>>,
    held: HashMap<String, &'static str>,
    /// (a stop's key -> how many times running its screen could not be read, and when last)
    unseen: HashMap<String, (usize, f64)>,
    /// (a stop's key -> when its limit starts anew, as last known)
    resets: HashMap<String, f64>,
    /// (what was said once on the page: a stop's key and what of it)
    told: HashSet<String>,
    pass_at: f64,
    hooks_at: f64,
}

impl Memo {
    /// What was done for the stop of SID at STOP, the last row of it; a trial's rows only in a trial (a trial types
    /// nothing, and has no say over what a deck that is no trial does).
    fn done(&self, sid: &str, stop: f64) -> Option<&Did> {
        let trial = sturnus_base::paths::dry();
        self.rows.iter().rev().find(|d| {
            d.session == sid && (d.stop - stop).abs() < 0.001 && (trial || d.did != "trial")
        })
    }

    /// How many times in the last day the deck set about having one go on (a row written before typing; a trial's
    /// are none): for WHO, for the pane PLACE, on the machine.
    fn counts(&self, who: &str, place: &str, now: f64) -> (usize, usize, usize) {
        let tried = || {
            self.rows
                .iter()
                .filter(move |d| d.did == "typing" && now - d.at < DAY)
        };
        (
            tried()
                .filter(|d| d.kept == who || (d.kept.is_empty() && d.session == who))
                .count(),
            tried()
                .filter(|d| !place.is_empty() && d.place == place)
                .count(),
            tried().count(),
        )
    }

    /// Whether WHAT was said of the stop K already; noted as said now.
    fn once(&mut self, k: &str, what: &str) -> bool {
        !self.told.insert(format!("{k}\u{0}{what}"))
    }
}

/// A session the loop's look found due to go on, with nothing against it in what the collect saw: the session S as
/// the collect made it, its STOP, the part that types (KEPT). What becomes of it is `go_on_one`'s.
struct Due {
    s: Obj,
    stop: Obj,
    kept: std::sync::Arc<dyn crate::api::Kept>,
}

impl Hub {
    /// The record's rows of the last three days, read once.
    fn go_on_load(&self, m: &mut Memo, now: f64) {
        if m.loaded {
            return;
        }
        let got = self.book.tx(|c| {
            schema(c)?;
            let mut st = c.prepare(
                "SELECT session, kept, stop, at, did, why, place FROM go_on WHERE at > ? ORDER BY id",
            )?;
            let rows = st
                .query_map([now - 3.0 * DAY], |r| {
                    Ok(Did {
                        session: r.get(0)?,
                        kept: r.get(1)?,
                        stop: r.get(2)?,
                        at: r.get(3)?,
                        did: r.get(4)?,
                        why: r.get(5)?,
                        place: r.get(6)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        });
        if let Ok(rows) = got {
            m.rows = rows;
            m.loaded = true;
        }
    }

    /// What the deck did for a stop, written in the record (and kept in memory once it is).
    fn go_on_put(&self, m: &mut Memo, d: Did, words: &str) -> anyhow::Result<()> {
        self.book.tx(|c| {
            schema(c)?;
            c.execute(
                "INSERT INTO go_on (session, kept, stop, at, did, why, words, place) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                rusqlite::params![d.session, d.kept, d.stop, d.at, d.did, d.why, py::head(words, 200), d.place],
            )?;
            c.execute(
                "DELETE FROM go_on WHERE at < ?",
                [d.at - KEEP_DAYS * DAY],
            )?;
            Ok(())
        })?;
        m.rows.push(d);
        Ok(())
    }

    /// `go_on_put`, and where the record cannot be written, said once on the page for the stop K (NAME's). Whether it
    /// was written.
    fn go_on_put_or_say(&self, m: &mut Memo, d: Did, words: &str, k: &str, name: &str) -> bool {
        match self.go_on_put(m, d, words) {
            Ok(()) => true,
            Err(e) => {
                if !m.once(k, "record") {
                    self.go_on_say_record(name, &e);
                }
                false
            }
        }
    }

    /// Said on the page: NAME's limit has reset, and the record could not be written (E), so it was not had to go on.
    fn go_on_say_record(&self, name: &str, e: &anyhow::Error) {
        let e = crate::util::repr_of(e);
        self.note(
            tx(
                &format!("{name} 的额度重置了，但记录写不进去，没有让它接着做：{e}"),
                &format!("{name}'s usage limit has reset, but the record could not be written: it was not had to go on: {e}"),
            ),
            false,
        );
    }

    /// The version of the Claude Code a stopped session runs: what its conversation names (each answer says it), else
    /// what its status line noted last here; asked once a stop.
    fn go_on_version(m: &mut Memo, s: &Obj, k: &str) -> Option<String> {
        if let Some(v) = m.versions.get(k) {
            return v.clone();
        }
        let v = transcript_of(s)
            .filter(|p| !p.is_empty())
            .and_then(|p| {
                sturnus_transcripts::conv_meta(&p, "claude")
                    .get("ver")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .or_else(stops::claude_noted_version);
        m.versions.insert(k.to_string(), v.clone());
        v
    }

    /// The plan for the stop of S, from what the memory and the world say now.
    fn go_on_plan(
        &self,
        m: &mut Memo,
        s: &Obj,
        stop: &Obj,
        cfg: &Value,
        accts: &Obj,
        now: f64,
    ) -> Plan {
        let sid = py::py_str(at(s, "id"));
        let at_ = stop.f("at").unwrap_or(0.0);
        let k = key(&sid, at_);
        let version =
            if text_at(s, "kind") == "claude" && stop.s("kind") == Some("limit") && !over(s) {
                Self::go_on_version(m, s, &k)
            } else {
                None
            };
        let acct = match at(s, "acct").as_str().filter(|a| !a.is_empty()) {
            Some(a) => a.to_string(),
            None => text_at(s, "kind").to_string(),
        };
        let limits: Vec<Value> = accts
            .get(&acct)
            .and_then(|a| a.get("limits"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let name = py::py_str(at(s, "name"));
        let (count, pane_count, all_count) = m.counts(&who(s), &place(s), now);
        let seen = Seen {
            now,
            on: go_on(cfg),
            limits: &limits,
            known: m.resets.get(&k).copied(),
            version: version.as_deref(),
            person_at: sturnus_mail::guard::person_said_to(&name),
            done: m.done(&sid, at_),
            count,
            pane_count,
            all_count,
        };
        let plan = judge(s, stop, &seen);
        if let Some(r) = plan.resets {
            m.resets.insert(k, r);
        }
        plan
    }

    /// (early in the collect) Each session's stop on its row: the board's for Claude Code (its hook took it from that
    /// session's own Claude Code), or what a Codex thread's file says (read when it has grown); a Codex turn ended on
    /// an error is at rest, and its turn's end is that time. A stop the board holds for any other agent is none.
    pub(crate) fn go_on_mark(&self, own: &mut Own, sessions: &mut [Obj], raw: &Obj) {
        let mut looked: Vec<String> = Vec::new();
        for s in sessions.iter_mut() {
            if has(s, "unknown") {
                continue;
            }
            // (an ended one's too: the loop says once that it does not go on)
            let name = py::py_str(at(s, "name"));
            if text_at(s, "kind") == "claude" {
                if let Some(Value::Object(stop)) = raw.get(&name).and_then(|e| e.get("stop")) {
                    s.insert("stop".into(), Value::Object(stop.clone()));
                }
                continue;
            }
            if text_at(s, "kind") != "codex" || over(s) {
                continue;
            }
            let Some(path) = transcript_of(s).filter(|p| !p.is_empty()) else {
                continue;
            };
            let sig = std::fs::metadata(&path)
                .ok()
                .map(|m| (m.len(), m.modified().ok()));
            let Some(sig) = sig else { continue };
            looked.push(path.clone());
            let said = match own.errors.get(&path) {
                Some((was, said)) if *was == sig => said.clone(),
                _ => {
                    let said = sturnus_transcripts::codex_error(&path);
                    own.errors.insert(path.clone(), (sig, said.clone()));
                    said
                }
            };
            let Some((when, payload)) = said else {
                continue;
            };
            // (a hook heard since the error is of a newer turn, whose words the file has not got yet)
            if py::num0(at(s, "at")) > when + 2.0 {
                continue;
            }
            s.insert("stop".into(), stops::of_codex(&payload, when));
            if text_at(s, "state") == "working" {
                s.insert("state".into(), json!("idle"));
                s.insert("since".into(), json!(when));
            }
            if py::num0(at(s, "replied")) < when {
                s.insert("replied".into(), json!(when));
            }
        }
        own.errors.retain(|p, _| looked.contains(p));
    }

    /// (late in the collect, its sessions bound to their accounts and kept) The stop of each row, as it is shown: when
    /// the limit starts anew, who has it go on, whether it waits, whether the person may say no to it, and its line.
    pub(crate) fn go_on_view(&self, sessions: &mut [Obj], now: f64) {
        if !sessions.iter().any(|s| at(s, "stop").is_object()) {
            return;
        }
        let cfg = self.cfg.all();
        let accts = self.accounts.accounts_view(now);
        let mut m = self.go_on.lock().unwrap_or_else(|e| e.into_inner());
        self.go_on_load(&mut m, now);
        for s in sessions.iter_mut() {
            let Some(Value::Object(stop)) = s.get("stop").cloned() else {
                continue;
            };
            let plan = self.go_on_plan(&mut m, s, &stop, &cfg, &accts, now);
            let k = key(&py::py_str(at(s, "id")), stop.f("at").unwrap_or(0.0));
            let held = m.held.get(&k).copied().unwrap_or("");
            s.insert("stop".into(), Value::Object(shown(&stop, &plan, held, now)));
        }
    }

    /// The overview's switches over what the deck does by itself, for the project S works in: `off` (the master
    /// switch), `held` (the project held), `unknown` (they cannot be asked); None when they let it. A day's count used
    /// up (`spent`) is of what the deck spends on packages, and does not hold this.
    fn go_on_switch(&self, s: &Obj) -> Option<&'static str> {
        let Some(packs) = self.packs.get() else {
            return Some("unknown");
        };
        let folder = py::text(&py::or(at(s, "home"), at(s, "cwd").clone()));
        let mid = self
            .matters
            .get()
            .and_then(|m| m.record().roots.project(&folder))
            .filter(|r| !r.is_empty())
            .map(|root| sturnus_matters::Matters::mid("repo", &root))
            .unwrap_or_default();
        match packs.spend_why(&mid) {
            Ok(None) | Ok(Some("spent")) => None,
            Ok(Some(w @ ("off" | "held"))) => Some(w),
            _ => Some("unknown"),
        }
    }

    /// Just before typing, S looked at again where its agent says how it stands: Claude Code's own list of its
    /// sessions read now, and the pane its process runs in now still the row's; a Codex thread's window still in the
    /// row's pane, its entry on the board read now, and its file still ending on the same error. None when it is idle
    /// still, in its own pane; else why it waits.
    fn go_on_look_again(&self, s: &Obj, stop: &Obj) -> Option<&'static str> {
        let in_its_pane = |pid: Option<i64>| {
            let here = pid.filter(|p| *p > 1).and_then(|p| self.terms.place_of(p));
            here.is_some() && here == super::world::loc_of(s)
        };
        match text_at(s, "kind") {
            "claude" => {
                let session = text_at(s, "session");
                let Some(c) = sturnus_mail::claude_sessions()
                    .into_iter()
                    .find(|c| !session.is_empty() && c.s("sessionId") == Some(session))
                else {
                    return Some("unsure");
                };
                // (its own process, not another given its number since the line was written)
                if !sturnus_mail::claude_own(&c)
                    || !in_its_pane(c.get("pid").and_then(py::num).map(|p| p as i64))
                {
                    return Some("pane");
                }
                match c.s("status").unwrap_or("") {
                    "idle" | "shell" => None,
                    "waiting" | "permission" => Some("prompt"),
                    "" => Some("unsure"),
                    _ => Some("busy"),
                }
            }
            "codex" => {
                if !in_its_pane(py::int_of(at(s, "window_pid"))) {
                    return Some("pane");
                }
                let name = py::py_str(at(s, "name"));
                let e = sturnus_mail::board_file(&name)
                    .ok()
                    .and_then(|f| sturnus_mail::get_obj(&f))
                    .unwrap_or_default();
                if e.s("state") == Some("waiting") || e.t("asking") {
                    return Some("prompt");
                }
                let same = transcript_of(s)
                    .filter(|p| !p.is_empty())
                    .and_then(|p| sturnus_transcripts::codex_error(&p))
                    .is_some_and(|(when, _)| (when - stop.f("at").unwrap_or(0.0)).abs() < 0.001);
                (!same).then_some("busy")
            }
            _ => Some("unsure"),
        }
    }

    /// (every `HOOKS_EVERY` seconds) amail's `StopFailure` hook taken out of Claude Code's settings again where the
    /// Claude Code here is older than the first that has the event, and said so: the older of the version the program
    /// on the PATH says (`agents_view`, asked every half hour off this thread) and the one its status line noted last.
    fn go_on_hooks(&self, m: &mut Memo, now: f64) {
        // (a trial changes nothing of Claude Code's)
        if now - m.hooks_at < HOOKS_EVERY || sturnus_base::paths::dry() {
            return;
        }
        m.hooks_at = now;
        let said = self
            .accounts
            .agents_view()
            .iter()
            .find(|a| text_at(a, "kind") == "claude")
            .map(|a| py::text(at(a, "version")))
            .filter(|v| stops::version_of(v).is_some());
        let Some(v) = stops::older_of(said, stops::claude_noted_version()) else {
            return;
        };
        let f = sturnus_base::paths::user(".claude/settings.json");
        match sturnus_mail::stop_failure_out(&f, &v) {
            Ok(true) => self.note(
                tx(
                    &format!("这里的 Claude Code 是 {v}，比 2.1.78 旧：已把 StopFailure 钩子从它的设置里拿掉（旧版本遇到不认识的钩子会忽略整个设置文件）。升级后重新安装会再加上"),
                    &format!("The Claude Code here is {v}, older than 2.1.78: the StopFailure hook was taken out of its settings (an older one ignores the whole settings file for a hook it does not know). An install after an upgrade puts it back"),
                ),
                true,
            ),
            Ok(false) => {}
            Err(e) => {
                if !m.once("", "hooks") {
                    let e = crate::util::repr_of(&e);
                    self.note(
                        tx(
                            &format!("Claude Code 是 {v}，StopFailure 钩子没能从它的设置里拿掉：{e}"),
                            &format!("Claude Code is {v}, and the StopFailure hook could not be taken out of its settings: {e}"),
                        ),
                        false,
                    );
                }
            }
        }
    }

    /// (after a collect, every `EVERY` seconds) Each session whose turn ended on a usage limit and whose time to go on
    /// has come is had to go on, within the bounds; what the deck did, or why it did not where that is final, is
    /// written once in the record.
    pub(crate) fn go_on_pass(&self) -> anyhow::Result<()> {
        self.go_on_pass_at(sturnus_base::now())
    }

    /// `go_on_pass` with the clock at NOW (a test's).
    pub fn go_on_pass_at(&self, now: f64) -> anyhow::Result<()> {
        let due = {
            let mut m = self.go_on.lock().unwrap_or_else(|e| e.into_inner());
            // (the clock set back: the last pass is not waited for until the clock catches up with it)
            m.pass_at = m.pass_at.min(now);
            m.hooks_at = m.hooks_at.min(now);
            if now - m.pass_at < EVERY {
                return Ok(());
            }
            m.pass_at = now;
            self.go_on_hooks(&mut m, now);
            self.go_on_decide(&mut m, now)
        };
        // (each in turn, the whole of it: judged again, the claim, a look again, the note for its hooks, the words, the
        // outcome)
        for d in due {
            self.go_on_one(d, now);
        }
        Ok(())
    }

    /// The loop's look under its lock: each stop's plan; what is final said once in the record; the sessions whose
    /// time has come and that nothing the collect saw holds (a prompt, the overview's switches, no pane found now as
    /// their own, not idle): those to have go on, each in turn (`go_on_one`).
    fn go_on_decide(&self, m: &mut Memo, now: f64) -> Vec<Due> {
        let all = self.all();
        // (what is kept of stops no session has any more goes)
        let live: Vec<String> = all
            .iter()
            .filter_map(|s| {
                let at_ = at(s, "stop").get("at").and_then(Value::as_f64)?;
                Some(key(text_at(s, "id"), at_))
            })
            .collect();
        m.held.retain(|k, _| live.contains(k));
        m.unseen.retain(|k, _| live.contains(k));
        m.versions.retain(|k, _| live.contains(k));
        m.resets.retain(|k, _| live.contains(k));
        m.told.retain(|t| {
            t.split('\u{0}').next().is_none_or(str::is_empty)
                || live.iter().any(|k| t.starts_with(k.as_str()))
        });
        m.rows.retain(|d| now - d.at < 3.0 * DAY);
        if live.is_empty() {
            return Vec::new();
        }
        self.go_on_load(m, now);
        if m.loaded {
            m.told.remove("\u{0}load");
        } else {
            // (what was done before is not known: nothing is done that might be done twice)
            if !m.once("", "load") {
                self.note(
                    tx(
                        "读不出「额度重置后接着做」的记录，这次先不替任何会话接着做",
                        "The record of going on after a usage limit cannot be read: no session is had to go on for now",
                    ),
                    false,
                );
            }
            return Vec::new();
        }
        let cfg = self.cfg.all();
        let accts = self.accounts.accounts_view(now);
        let mut out = Vec::new();
        for s in all.iter() {
            let Some(Value::Object(stop)) = s.get("stop") else {
                continue;
            };
            let plan = self.go_on_plan(m, s, stop, &cfg, &accts, now);
            let sid = py::py_str(at(s, "id"));
            let stop_at = stop.f("at").unwrap_or(0.0);
            let k = key(&sid, stop_at);
            let name = py::py_str(at(s, "name"));
            if plan.did.is_some() {
                continue;
            }
            if FINAL.contains(&plan.not) {
                let row = Did {
                    session: sid.clone(),
                    kept: text_at(s, "kept").to_string(),
                    stop: stop_at,
                    at: now,
                    did: "no".into(),
                    why: plan.not.into(),
                    place: place(s),
                };
                self.go_on_put_or_say(m, row, "", &k, &name);
                continue;
            }
            if !matches!(plan.by, By::Deck | By::Either) || !plan.waits {
                continue;
            }
            let Some(_) = plan.due.filter(|d| *d <= now) else {
                continue;
            };
            // (it waits: at a prompt, held by the overview's switches, in no pane found now as its own, not idle now)
            let held = if at_menu(s) || text_at(s, "state") == "waiting" {
                Some("prompt")
            } else if let Some(w) = self.go_on_switch(s) {
                Some(w)
            } else if !pane_live(s) {
                Some("pane")
            } else {
                idle_now(s)
            };
            if let Some(w) = held {
                m.held.insert(k, w);
                continue;
            }
            // (its screen could not be read the last few times: looked at again less often)
            if m.unseen.get(&k).is_some_and(|(n, last)| {
                *n >= UNSEEN_TRIES && (0.0..UNSEEN_EVERY).contains(&(now - *last))
            }) {
                m.held.insert(k, "screen");
                continue;
            }
            let Some(kept) = self.kept.get() else {
                continue; // (the part that types is not loaded: the next look)
            };
            out.push(Due {
                s: s.clone(),
                stop: stop.clone(),
                kept,
            });
        }
        out
    }

    /// One session had to go on (at the pass's NOW), the whole of it in this order, or nothing: judged again (what
    /// was done for it meanwhile, the person's no among it; the bounds, with the others had go on before it in this
    /// pass; the settings and the overview's switches as they are now); the claim (`go_on_claim`); a look again
    /// (`go_on_look_again`: not idle now, in no pane of its own now, the claim is taken back and it waits); the note
    /// for its hooks (`stops::deck_typing`); the words, with the lock let go, and Enter only once they stand alone on
    /// a line of its pane (`Kept::type_seen`); the outcome. In a trial, after the look, a `trial` row and nothing
    /// typed. A row or a note that cannot be written: nothing typed, said once.
    fn go_on_one(&self, d: Due, now: f64) {
        let (s, stop) = (&d.s, &d.stop);
        let sid = py::py_str(at(s, "id"));
        let stop_at = stop.f("at").unwrap_or(0.0);
        let k = key(&sid, stop_at);
        let name = py::py_str(at(s, "name"));
        let row = |did: &str, why: &str, at: f64| Did {
            session: sid.clone(),
            kept: text_at(s, "kept").to_string(),
            stop: stop_at,
            at,
            did: did.into(),
            why: why.into(),
            place: place(s),
        };
        let cfg = self.cfg.all();
        let accts = self.accounts.accounts_view(now);
        let mut m = self.go_on.lock().unwrap_or_else(|e| e.into_inner());
        let plan = self.go_on_plan(&mut m, s, stop, &cfg, &accts, now);
        if plan.did.is_some() {
            return;
        }
        if FINAL.contains(&plan.not) {
            self.go_on_put_or_say(&mut m, row("no", plan.not, now), "", &k, &name);
            return;
        }
        if !cancels(&plan) || plan.due.is_none_or(|t| t > now) {
            return;
        }
        if let Some(w) = self.go_on_switch(s) {
            m.held.insert(k, w);
            return;
        }
        let words = go_on_words(&cfg);
        let words = words.as_str();
        let trial = sturnus_base::paths::dry();
        // (the claim first: it counts, whatever becomes of the words; another deck's means nothing here)
        let claim = if trial {
            None
        } else {
            match self.go_on_claim(&mut m, row("typing", "", now), words) {
                Ok(Some(id)) => Some(id),
                Ok(None) => return,
                Err(e) => {
                    if !m.once(&k, "record") {
                        self.go_on_say_record(&name, &e);
                    }
                    return;
                }
            }
        };
        // (looked at again, right before: as it stands now, not as the collect saw it)
        if let Some(w) = self.go_on_look_again(s, stop) {
            if let Some(id) = claim {
                self.go_on_unclaim(&mut m, id, &sid, stop_at);
            }
            m.held.insert(k, w);
            return;
        }
        m.held.remove(&k);
        let Some(id) = claim else {
            // (a trial: said, written as a trial, and nothing typed, noted or put down as Sturnus's words)
            if self.go_on_put_or_say(&mut m, row("trial", "", now), words, &k, &name) {
                self.note(
                    tx(
                        &format!("（试用）{name} 的额度重置了：会在它的终端里输入「{words}」让它接着做，没有真的输入"),
                        &format!("(trial) {name}'s usage limit has reset: “{words}” would be typed in its terminal for it to go on; nothing was typed"),
                    ),
                    true,
                );
            }
            return;
        };
        // (then the note for its hooks, that the words are not the person's: without it, nothing is typed)
        if let Err(e) = stops::deck_typing(&name, words, sturnus_base::now()) {
            let _ = self.go_on_put(&mut m, row("no", "mark", now), words);
            if !m.once(&k, "mark") {
                let e = crate::util::repr_of(&anyhow::Error::from(e));
                self.note(
                    tx(
                        &format!("{name} 的额度重置了，但没能记下要输入的话是 Sturnus 的，没有输入：{e}"),
                        &format!("{name}'s usage limit has reset, but what Sturnus would type could not be noted as its own: nothing was typed: {e}"),
                    ),
                    false,
                );
            }
            return;
        }
        drop(m);
        // (the words go in with the lock let go: the person's no, and the views, never wait on a terminal)
        let typed = d.kept.type_seen(s, words);
        if typed != Typed::Sent {
            stops::deck_untyping(&name);
        }
        let mut m = self.go_on.lock().unwrap_or_else(|e| e.into_inner());
        let (did, why) = match typed {
            Typed::Unseen => {
                // (nothing was typed: its screen could not be read. It waits, and is looked at again: at the next
                // passes, and after `UNSEEN_TRIES` of them running every `UNSEEN_EVERY` seconds, said once)
                self.go_on_unclaim(&mut m, id, &sid, stop_at);
                let e = m.unseen.entry(k.clone()).or_insert((0, now));
                *e = (e.0 + 1, now);
                let often = e.0 >= UNSEEN_TRIES;
                m.held.insert(k.clone(), "screen");
                if often && !m.once(&k, "screen") {
                    self.note(
                        tx(
                            &format!("{name} 的额度重置了，但读不到它的屏幕，Sturnus 没有输入；请你自己让它接着做（Sturnus 每 10 分钟再看一次）"),
                            &format!("{name}'s usage limit has reset, but its screen cannot be read: Sturnus typed nothing; continue it yourself (Sturnus looks again every 10 minutes)"),
                        ),
                        false,
                    );
                }
                return;
            }
            Typed::Sent => ("typed", ""),
            Typed::Failed => ("no", "failed"),
            Typed::Unsent => ("no", "unsent"),
            // (Claude Code's own wait ended asleep, and what it shows took the keys: it waits for Enter there)
            Typed::NotShown if stop.s("agent") == Some("stale") => ("no", "enter"),
            Typed::Mixed(true) => ("no", "line"),
            // (they did not show, or could not be taken out again: they may stand there still)
            Typed::NotShown | Typed::Mixed(false) => ("no", "left"),
        };
        // (the claim says it was begun, whatever becomes of this one: then its line says so, and not how it ended)
        if let Err(e) = self.go_on_put(&mut m, row(did, why, sturnus_base::now()), words) {
            tracing::warn!(
                "going on after a usage limit: the outcome for {k:?} could not be written: {e:#}"
            );
        }
        drop(m);
        let (zh, en) = match typed {
            Typed::Sent => {
                crate::deck_said::record(
                    &self.book,
                    crate::deck_said::Kind::GoOn,
                    &crate::deck_said::kept_of(s),
                    words,
                    sturnus_base::now(),
                );
                self.note(
                    tx(
                        &format!("{name} 的额度重置了，已让它接着做"),
                        &format!("{name}'s usage limit has reset: it was had to go on"),
                    ),
                    true,
                );
                return;
            }
            Typed::Failed => (
                "没能在它的终端里输入，没有接着做".to_string(),
                "the words could not be typed into its terminal: it did not go on".to_string(),
            ),
            Typed::NotShown if why == "enter" => (
                "Claude Code 在它的终端里等你按 Enter".to_string(),
                "Claude Code waits for Enter in its terminal".to_string(),
            ),
            Typed::Unsent => (
                format!(
                    "Sturnus 输入的「{words}」停在它的输入行上，没能按下 Enter；请你在它的终端里按 Enter，或把这些字删掉"
                ),
                format!(
                    "“{words}” Sturnus typed stands on its input line, and Enter could not be pressed: press Enter in its terminal yourself, or take the words out"
                ),
            ),
            Typed::Mixed(true) => (
                format!(
                    "它的输入行不空，Sturnus 输入的「{words}」已经删掉，没有按 Enter；请你自己让它接着做"
                ),
                format!(
                    "its input line was not free: “{words}” Sturnus typed was taken out again, and no Enter pressed; continue it yourself"
                ),
            ),
            Typed::Mixed(false) => (
                format!(
                    "它的输入行不空，Sturnus 输入的「{words}」没能删掉，或没能看到已经删掉，可能还留在那里；没有按 Enter，请你自己看一下"
                ),
                format!(
                    "its input line was not free, and “{words}” Sturnus typed could not be taken out again, or not seen to be: it may stand there still, unsent; look at it yourself"
                ),
            ),
            _ => (
                format!(
                    "Sturnus 输入的「{words}」没有显示在它的屏幕上，没有按 Enter；这些字可能还留在它的输入行或菜单里，请你自己看一下"
                ),
                format!(
                    "“{words}” Sturnus typed did not show on its screen, and no Enter was pressed: the words may still stand on its input line or in a menu; look at it yourself"
                ),
            ),
        };
        self.note(
            tx(
                &format!("{name} 的额度重置了，但{zh}"),
                &format!("{name}'s usage limit has reset, but {en}"),
            ),
            false,
        );
    }

    /// The claim on a stop, written in the record (and kept in memory once it is): the `typing` row D, with `claim`
    /// set, under the key that holds one a stop. Its row's id; None where another deck on this record has the claim
    /// already (its rows of the stop are read into memory then: nothing is typed, nothing said).
    fn go_on_claim(&self, m: &mut Memo, d: Did, words: &str) -> anyhow::Result<Option<i64>> {
        let id = self.book.tx(|c| {
            schema(c)?;
            let n = c.execute(
                "INSERT INTO go_on (session, kept, stop, at, did, why, words, place, claim) VALUES (?, ?, ?, ?, ?, ?, ?, ?, 1)
                 ON CONFLICT DO NOTHING",
                rusqlite::params![d.session, d.kept, d.stop, d.at, d.did, d.why, py::head(words, 200), d.place],
            )?;
            Ok((n == 1).then(|| c.last_insert_rowid()))
        })?;
        match id {
            Some(_) => m.rows.push(d),
            None => {
                let theirs = self.book.read(|c| {
                    let mut st = c.prepare(
                        "SELECT session, kept, stop, at, did, why, place FROM go_on WHERE session = ? AND stop = ? ORDER BY id",
                    )?;
                    let rows = st
                        .query_map(rusqlite::params![d.session, d.stop], |r| {
                            Ok(Did {
                                session: r.get(0)?,
                                kept: r.get(1)?,
                                stop: r.get(2)?,
                                at: r.get(3)?,
                                did: r.get(4)?,
                                why: r.get(5)?,
                                place: r.get(6)?,
                            })
                        })?
                        .collect::<Result<Vec<_>, _>>()?;
                    Ok(rows)
                });
                if let Ok(theirs) = theirs {
                    m.rows
                        .retain(|x| !(x.session == d.session && (x.stop - d.stop).abs() < 0.001));
                    m.rows.extend(theirs);
                }
            }
        }
        Ok(id)
    }

    /// The claim ID on the stop of SID at STOP taken back (nothing was typed: it waits, and may be claimed again).
    fn go_on_unclaim(&self, m: &mut Memo, id: i64, sid: &str, stop: f64) {
        match self
            .book
            .tx(|c| Ok(c.execute("DELETE FROM go_on WHERE id = ?", [id])?))
        {
            Ok(_) => {
                if let Some(i) = m.rows.iter().rposition(|d| {
                    d.session == sid && (d.stop - stop).abs() < 0.001 && d.did == "typing"
                }) {
                    m.rows.remove(i);
                }
            }
            Err(e) => tracing::warn!(
                "going on after a usage limit: a claim for {sid:?} could not be taken back: {e:#}"
            ),
        }
    }

    /// The person's word on going on after a usage limit (the action `go_on`): `{id, stop}` says no for that stop of
    /// that session (`stop`: its time, as its row says it), only where the deck itself would have it go on;
    /// `{on}` switches it on or off; `{words}` sets what is typed.
    pub(crate) fn act_go_on(&self, b: &Obj) -> anyhow::Result<Done> {
        let said = |ok: bool, text: &str| Ok((ok, Reply::Msg(text.to_string())));
        if let Some(on) = b.get("on") {
            let Some(on) = on.as_bool() else {
                return said(false, tx("要说开还是关", "Say on or off"));
            };
            self.cfg.set(super::collect::obj(json!({"go_on": on})))?;
            return said(
                true,
                if on {
                    tx(
                        "额度重置后，会让停下的会话接着做",
                        "A session stopped by its usage limit goes on once the limit resets",
                    )
                } else {
                    tx(
                        "额度重置后，不再替会话接着做（agent 自己会接着做的照旧）",
                        "Sessions are no longer had to go on after a reset (an agent that goes on by itself still does)",
                    )
                },
            );
        }
        if let Some(w) = b.get("words") {
            let w = py::strip(w.as_str().unwrap_or("")).to_string();
            if w.chars().any(char::is_control) {
                return said(
                    false,
                    tx(
                        "不能有换行、制表符这类控制字符：它们在终端里各是一个按键",
                        "It must hold no control character (a line break, a tab and the like): each is a key of its own in a terminal",
                    ),
                );
            }
            if !crate::config::go_on_words_ok(&w) {
                return said(
                    false,
                    tx(
                        "要一行字，200 个字以内",
                        "It must be one line of at most 200 characters",
                    ),
                );
            }
            self.cfg
                .set(super::collect::obj(json!({"go_on_words": w})))?;
            return said(true, tx("记住了", "Saved"));
        }
        let sid = py::text(at(b, "id"));
        let want = py::num0(at(b, "stop"));
        let s = self.all().iter().find(|s| text_at(s, "id") == sid).cloned();
        let stop = s
            .as_ref()
            .and_then(|s| s.get("stop"))
            .and_then(Value::as_object)
            .filter(|st| (st.f("at").unwrap_or(0.0) - want).abs() < 0.01)
            .cloned();
        let (Some(s), Some(stop)) = (s, stop) else {
            return said(false, tx("这次停下已经过去了", "That stop is over already"));
        };
        let now = sturnus_base::now();
        let cfg = self.cfg.all();
        let accts = self.accounts.accounts_view(now);
        let mut m = self.go_on.lock().unwrap_or_else(|e| e.into_inner());
        self.go_on_load(&mut m, now);
        if !m.loaded {
            return said(
                false,
                tx(
                    "读不出记录，这次没记下",
                    "The record cannot be read: nothing was noted",
                ),
            );
        }
        let stop_at = stop.f("at").unwrap_or(0.0);
        if let Some(d) = m.done(&sid, stop_at) {
            return match d.did.as_str() {
                "typing" => said(
                    false,
                    tx(
                        "Sturnus 已经开始让它接着做了",
                        "Sturnus has begun to have it go on already",
                    ),
                ),
                "typed" | "trial" => {
                    said(false, tx("已经让它接着做了", "It was already had to go on"))
                }
                _ => said(true, tx("这次不接着做", "It does not go on this time")),
            };
        }
        let plan = self.go_on_plan(&mut m, &s, &stop, &cfg, &accts, now);
        if !cancels(&plan) {
            return said(
                false,
                if plan.by == By::Agent {
                    tx(
                        "它会自己接着做，Sturnus 不替它输入：不想让它接着做，在它的终端里按 Esc",
                        "It goes on by itself, and Sturnus types nothing for it: to stop that, press Esc in its terminal",
                    )
                } else {
                    tx(
                        "Sturnus 不会替这次停下接着做，没有可以取消的",
                        "Sturnus would not have this stop go on: there is nothing to cancel",
                    )
                },
            );
        }
        let d = Did {
            session: sid,
            kept: text_at(&s, "kept").to_string(),
            stop: stop_at,
            at: now,
            did: "cancelled".into(),
            why: String::new(),
            place: place(&s),
        };
        self.go_on_put(&mut m, d, "")?;
        said(true, tx("这次不接着做", "It does not go on this time"))
    }
}
