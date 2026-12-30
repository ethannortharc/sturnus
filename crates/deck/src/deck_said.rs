//! What Sturnus itself writes into a session: a task's brief, the bot's draft, the words the queue's check changed, a
//! team's instruction to an agent, a handover note, the assistant's draft of a reply, what a built-in plugin tells a
//! session it starts (publish's filling of a compose page), the first words of a session another session asked for
//! (`amail session start`: the deck's line, then the asking session's words), the words that have a session go on
//! after its usage limit started anew. And one thing the person wrote themselves, but is not there for: what a session
//! begun by the clock (「定时」) is told first. An agent's own files keep all of these as the person's words (they came in
//! where the person types), and so does the record's copy (`said`, `who = 'user'`). So each place that sends such words
//! writes a row here at the moment they go into the session (typed into its pane, or its first words when it is
//! started): when, of which kind, to which session, and a digest and the head of the text. `know` reads it where it
//! decides who said a turn, and says such a turn by its kind, never as the person's.
//!
//! A table of the sessions' record, `deck_said`: `at`, `kind` (one of `Kind`'s words), `target` (the kept id of the
//! session the words went to, `s-…`; '' where the sending place cannot know it: a session that is not kept, whose
//! conversation the record does not keep), `digest` (SHA-256 of the text as the record keeps it,
//! `sturnus_transcripts::kept_words`, normalized: white space run together, trimmed), `head` (the first `HEAD`
//! characters of that). Kept `KEEP_DAYS` days and `KEEP_ROWS` rows at most. Nothing here is added to what is sent:
//! the agents see the words as they were. Words that went by mail are never a turn of the person's, and are not
//! written; words queued are written when the queue types them in, not when they are queued.
//!
//! What the person writes or sends is not written here: the words they type on the page, a draft they rewrote before
//! sending it. A draft (the assistant's reply, a handover note, the bot's draft) is an `Offer`: sent as it was offered
//! it is Sturnus's; changed, but still beginning as it began (or, a short one, still holding all of it), it is
//! Sturnus's changed by the person (`Kind::changed`); rewritten, it is the person's. What is held of the assistant's
//! drafts and the handover notes is in memory, so a draft offered before the deck restarted is the person's when it
//! is sent.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

use rusqlite::{Connection, params};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use sturnus_store::Book;

/// What Sturnus wrote into a session. Each has a word of its own in the table, and the phrase `know` says it by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A task's brief, when a session is started on a task or given one (`tasks::task_brief`): its "now" and "next"
    /// are what sessions wrote with `amail task update`. The person's changes to it on the page leave it a brief.
    Task,
    /// Words the bot drafted for a session, sent by the person as the bot drafted them.
    Bot,
    /// The bot's draft, which the person changed before sending it, and which still holds what the bot wrote.
    BotChanged,
    /// The person's queued words, once the queue's check changed them ("it may add the context the words need").
    Queue,
    /// What a team's or a workflow's job tells an agent of the team.
    Team,
    /// What another agent is told on taking a session on, sent by the person as it was written for them.
    Handover,
    /// The handover note, which the person changed before sending it, and which still holds what Sturnus wrote.
    HandoverChanged,
    /// The assistant's draft of a reply to a session (帮我起草), sent by the person as it was drafted.
    Draft,
    /// The assistant's draft, which the person changed before sending it, and which still holds what it drafted.
    DraftChanged,
    /// What a built-in plugin tells a session it starts (publish: how to fill a platform's compose page).
    Plugin,
    /// The first words of a session another session asked the deck for (`amail session start`): the deck's line saying
    /// which session asked and how to answer it, then that session's words.
    Session,
    /// The words that have a session go on after its usage limit started anew (`sessions::go_on`), typed by Sturnus.
    GoOn,
    /// The first words of a session begun by the clock (`plans::plan_run`): the person's own, written when they set it.
    Clock,
}

pub const KINDS: [Kind; 13] = [
    Kind::Task,
    Kind::Bot,
    Kind::BotChanged,
    Kind::Queue,
    Kind::Team,
    Kind::Handover,
    Kind::HandoverChanged,
    Kind::Draft,
    Kind::DraftChanged,
    Kind::Plugin,
    Kind::Session,
    Kind::GoOn,
    Kind::Clock,
];

impl Kind {
    /// Its word in the table.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Task => "task",
            Kind::Bot => "bot",
            Kind::BotChanged => "bot-changed",
            Kind::Queue => "queue",
            Kind::Team => "team",
            Kind::Handover => "handover",
            Kind::HandoverChanged => "handover-changed",
            Kind::Draft => "draft",
            Kind::DraftChanged => "draft-changed",
            Kind::Plugin => "plugin",
            Kind::Session => "session",
            Kind::GoOn => "go-on",
            Kind::Clock => "clock",
        }
    }

    pub fn of_word(w: &str) -> Option<Kind> {
        KINDS.into_iter().find(|k| k.word() == w)
    }

    /// Who wrote a turn begun by such words, as `amail find` and `amail open` say it.
    pub fn by(self) -> &'static str {
        match self {
            Kind::Task => "Sturnus, a task's brief",
            Kind::Bot => "the bot's draft, sent by the person",
            Kind::BotChanged => "the bot's draft, changed by the person",
            Kind::Queue => "the person's words, as the queue's check changed them",
            Kind::Team => "Sturnus, a team's instruction",
            Kind::Handover => "Sturnus, a handover note, sent by the person",
            Kind::HandoverChanged => "Sturnus's handover note, changed by the person",
            Kind::Draft => "the assistant's draft, sent by the person",
            Kind::DraftChanged => "the assistant's draft, changed by the person",
            Kind::Plugin => "Sturnus, a built-in plugin's instruction",
            Kind::Session => "another session, through Sturnus (amail session start)",
            Kind::GoOn => "Sturnus, going on after a usage limit reset",
            Kind::Clock => "the person's words, said by the clock",
        }
    }

    /// The kind of these words once the person changed them and they still hold what was offered (`Offer::judge`): a
    /// draft's or a note's own; a brief, a team's instruction and the queue's words stay what they are.
    pub fn changed(self) -> Kind {
        match self {
            Kind::Bot => Kind::BotChanged,
            Kind::Handover => Kind::HandoverChanged,
            Kind::Draft => Kind::DraftChanged,
            k => k,
        }
    }
}

/// Characters of the normalized text a digest is made of, and of its head.
pub const TEXT_MOST: usize = 4000;
pub const HEAD: usize = 200;
/// A text shorter than this, normalized ("继续", "yes, go ahead"), is told only in the session it was sent to, and
/// only in the first turn the person's words began there after it (`of_turn`).
pub const SHORT: usize = 40;
/// A turn is said by a row sent within so many seconds before the turn's time; and up to so many after it (the
/// agent's clock for its own words, and a row written just after the words went in).
pub const WINDOW: f64 = 48.0 * 3600.0;
pub const SLACK: f64 = 120.0;
/// Rows of one session (or of none known) in the window a turn is compared with, at most: the newest.
pub const HEADS_LOOKED: i64 = 5000;
/// How long a row is kept, and how many are kept at most (the oldest go first).
pub const KEEP_DAYS: f64 = 90.0;
pub const KEEP_ROWS: i64 = 50_000;
/// An offer once sent still counts for so many seconds after (a second send of it: a double click), then is let go.
pub const AGAIN: f64 = 600.0;
/// The least an offer shorter than `HEAD` must be to claim what the person sent that begins with it (`Offer::judge`).
pub const OFFER_LEAST: usize = 12;

pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS deck_said (id INTEGER PRIMARY KEY, at REAL NOT NULL, kind TEXT NOT NULL,
    target TEXT NOT NULL DEFAULT '', digest TEXT NOT NULL, head TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS deck_said_digest ON deck_said (digest);
CREATE INDEX IF NOT EXISTS deck_said_at ON deck_said (at);
CREATE INDEX IF NOT EXISTS deck_said_target ON deck_said (target, at);
";

/// The table made in the record where it is not yet.
pub fn make_table(book: &Book) -> anyhow::Result<()> {
    book.tx(|c| Ok(c.execute_batch(SCHEMA)?))
}

/// TEXT as it is compared: white space run together (each run one space), trimmed, its first `TEXT_MOST`
/// characters. Read only as far as that needs.
pub fn normalized(text: &str) -> String {
    let mut out = String::new();
    let (mut n, mut gap) = (0, false);
    for ch in text.chars() {
        if sturnus_base::py::isspace(ch) {
            gap = n > 0;
            continue;
        }
        for c in [gap.then_some(' '), Some(ch)].into_iter().flatten() {
            if n == TEXT_MOST {
                return out;
            }
            out.push(c);
            n += 1;
        }
        gap = false;
    }
    out
}

/// TEXT as the record keeps it when it is a turn's first words (`sturnus_transcripts::kept_words`: the marks around
/// what was pasted taken out, trimmed), normalized (its first `TEXT_MOST` characters): what a row is made of.
pub fn kept_normal(text: &str) -> String {
    normalized(&sturnus_transcripts::kept_words(text))
}

/// The forms a turn's words are compared in, normalized, each once, none empty: as they stand (the record's copy of
/// Claude Code's words, already as its reader makes them), and as the reader would make them (a copy that kept the
/// marks: Codex's, or a story's).
fn forms(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for f in [normalized(text), kept_normal(text)] {
        if !f.is_empty() && !out.contains(&f) {
            out.push(f);
        }
    }
    out
}

/// The digest of a normalized text: SHA-256, in hex.
pub fn digest(normal: &str) -> String {
    Sha256::digest(normal.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The head of a normalized text: its first `HEAD` characters.
pub fn head(normal: &str) -> &str {
    match normal.char_indices().nth(HEAD) {
        Some((i, _)) => &normal[..i],
        None => normal,
    }
}

/// The kept id of the session S, a session as the sessions' part lists it (`s-…`); '' when it is not kept.
pub fn kept_of(s: &Map<String, Value>) -> String {
    s.get("kept")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

/// TEXT, sent by Sturnus as KIND into the session KEPT (its kept id; '' when the sending place cannot know it) at AT,
/// written down (and what is past the table's bounds let go). A row that cannot be written is said in the log and
/// stops nothing: the words went.
pub fn record(book: &Book, kind: Kind, kept: &str, text: &str, at: f64) {
    if let Err(e) = put(book, kind, kept, text, at) {
        tracing::warn!(
            "what Sturnus sent as {} could not be written down: {e:#}",
            kind.word()
        );
    }
}

/// `record`, with what failed.
pub fn put(book: &Book, kind: Kind, kept: &str, text: &str, at: f64) -> anyhow::Result<()> {
    let normal = kept_normal(text);
    if normal.is_empty() {
        return Ok(());
    }
    let target = sturnus_base::py_slice(kept, 0, 200).to_string();
    book.tx(|c| {
        c.execute_batch(SCHEMA)?;
        c.execute(
            "INSERT INTO deck_said (at, kind, target, digest, head) VALUES (?, ?, ?, ?, ?)",
            params![at, kind.word(), target, digest(&normal), head(&normal)],
        )?;
        // (bounded: by age along the times' index, by count along the ids, which only grow)
        c.execute(
            "DELETE FROM deck_said WHERE at < ?",
            [at - KEEP_DAYS * 86400.0],
        )?;
        c.execute(
            "DELETE FROM deck_said WHERE id <= (SELECT MAX(id) FROM deck_said) - ?",
            [KEEP_ROWS],
        )?;
        Ok(())
    })
}

/// TEXT, sent at AT into the session KEPT, written down by what OFFER makes of it (`Offer::judge`): nothing when the
/// person rewrote it.
pub fn record_offered(book: &Book, offer: &Offer, kept: &str, text: &str, at: f64) {
    if let Some(kind) = offer.judge(text) {
        record(book, kind, kept, text, at);
    }
}

/// Of what kind of Sturnus's words TEXT is, a turn the record keeps as the person's in the session KEPT (its kept id;
/// '' when it is not known), said at AT (0 or less: when is not known). A row says it when its digest is the turn's,
/// or, of a text of `HEAD` characters or more, the turn begins with the row's head (a long text the agent's file, the
/// record or a story cut); sent within `WINDOW` before the turn (`SLACK` after it), the newest first:
/// - a row sent to the turn's own session, first; of a text shorter than `SHORT`, only when the turn is the first the
///   person's words began there after the row (`first_after`), which a turn of no known time is not; of the clock's
///   words, only the first turn there that is them (`first_such`): a plan's words open its session, and said there
///   once more they are the person's;
/// - then a row whose session the sending place could not know (target ''), only of a text of `SHORT` characters or
///   more, and only for a turn whose time is known;
/// - never a row sent to another session.
///
/// None when there is none, or no table yet.
pub fn of_turn(c: &Connection, kept: &str, text: &str, at: f64) -> Option<Kind> {
    let forms = forms(text);
    let shortest = forms.iter().map(|f| f.chars().count()).min()?;
    // (a turn of no known time is matched by nothing: with no window, any row of the 90 days kept could claim it)
    if at <= 0.0 {
        return None;
    }
    let (lo, hi) = (at - WINDOW, at + SLACK);
    if !kept.is_empty() {
        for row in matching(c, kept, lo, hi, &forms) {
            let its = match row.kind {
                Kind::Clock => first_such(c, kept, &row, at),
                _ => shortest >= SHORT || first_after(c, kept, &row, at),
            };
            if its {
                return Some(row.kind);
            }
        }
    }
    if shortest >= SHORT {
        return matching(c, "", lo, hi, &forms)
            .into_iter()
            .next()
            .map(|row| row.kind);
    }
    None
}

/// A row of what was sent: its kind, when, the digest of its words and how they begin.
struct Sent {
    kind: Kind,
    at: f64,
    digest: String,
    head: String,
}

impl Sent {
    /// Whether FORM, a turn's words normalized, is the row's: the same, or begun as they are (a long text cut).
    fn is(&self, form: &str) -> bool {
        digest(form) == self.digest || (form.chars().count() >= HEAD && head(form) == self.head)
    }
}

/// The rows sent to TARGET between LO and HI that are one of FORMS, by digest (these first, along the digests' index)
/// or, of a form of `HEAD` characters or more, by head (among the session's newest `HEADS_LOOKED` rows in that time,
/// along the index of the sessions and their times); the newest first. None when there is no table.
fn matching(c: &Connection, target: &str, lo: f64, hi: f64, forms: &[String]) -> Vec<Sent> {
    let d: Vec<String> = forms.iter().map(|f| digest(f)).collect();
    let h: Vec<&str> = forms
        .iter()
        .filter(|f| f.chars().count() >= HEAD)
        .map(|f| head(f))
        .collect();
    // (two of each, the first again where there is one: a form is one or two)
    let two = |v: Vec<String>| {
        (
            v.first().cloned().unwrap_or_default(),
            v.get(1).or(v.first()).cloned().unwrap_or_default(),
        )
    };
    let (d0, d1) = two(d);
    // (one of a kind this program does not know is passed over)
    let read = |sql: &str, p: &[&dyn rusqlite::ToSql]| -> Vec<Sent> {
        c.prepare(sql)
            .and_then(|mut st| {
                st.query_map(p, |r| {
                    let kind = Kind::of_word(&r.get::<_, String>(0)?);
                    let (at, digest, head) = (r.get(1)?, r.get(2)?, r.get(3)?);
                    Ok(kind.map(|kind| Sent {
                        kind,
                        at,
                        digest,
                        head,
                    }))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()
            })
            .unwrap_or_default()
            .into_iter()
            .flatten()
            .collect()
    };
    let mut got = read(
        // (along the digests' index: `+` keeps the planner off the sessions' one, which would read all the
        // session's rows of the window)
        "SELECT kind, at, digest, head FROM deck_said WHERE digest IN (?, ?) AND +target = ? AND +at >= ? AND +at <= ? \
         ORDER BY at DESC",
        params![d0, d1, target, lo, hi],
    );
    if !h.is_empty() {
        let (h0, h1) = two(h.iter().map(|x| x.to_string()).collect());
        got.extend(read(
            "SELECT kind, at, digest, head FROM (SELECT kind, at, digest, head FROM deck_said WHERE target = ? AND at >= ? \
             AND at <= ? ORDER BY at DESC LIMIT ?) WHERE length(head) = ? AND head IN (?, ?) ORDER BY at DESC",
            params![target, lo, hi, HEADS_LOOKED, HEAD as i64, h0, h1],
        ));
    }
    // (the rows of the whole text before those of its head, each the newest first: a row the text is wholly is a
    // surer source than a newer one it only begins as)
    got
}

/// What the person said in the session KEPT before AT, from `SLACK` before ROW was sent on (the agent's clock may be
/// behind): when, and the words. None when the record cannot tell.
fn said_since(c: &Connection, kept: &str, row: &Sent, at: f64) -> Option<Vec<(f64, String)>> {
    c.prepare(
        "SELECT at, text FROM said WHERE kept = ? AND who = 'user' AND at >= ? AND at < ? ORDER BY at",
    )
    .and_then(|mut st| {
        st.query_map(params![kept, row.at - SLACK, at], |r| {
            Ok((r.get::<_, f64>(0)?, r.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()
    })
    .ok()
}

/// Whether the turn said at AT in the session KEPT is the first the person's words began there after ROW: no other
/// turn of theirs lies between the row and it, and none in the `SLACK` before the row holds the same words. False
/// when the record cannot tell.
fn first_after(c: &Connection, kept: &str, row: &Sent, at: f64) -> bool {
    said_since(c, kept, row, at).is_some_and(|before| {
        !before
            .iter()
            .any(|(t, words)| *t >= row.at || forms(words).iter().any(|f| digest(f) == row.digest))
    })
}

/// Whether the turn said at AT in the session KEPT, whose words are ROW's, is the first there that is them. (Not the
/// first of all: an agent may put words of its own before them.) False when the record cannot tell.
fn first_such(c: &Connection, kept: &str, row: &Sent, at: f64) -> bool {
    said_since(c, kept, row, at).is_some_and(|before| {
        !before
            .iter()
            .any(|(_, words)| forms(words).iter().any(|f| row.is(f)))
    })
}

/// How a task's brief begins (`tasks::task_brief`, in either language): the words, the task's id (a word of no white
/// space, whatever its shape: a session may have named its task), the mark before its title. Fixed, and no sentence
/// of the person's is likely to begin so.
static BRIEF_OPENING: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r#"\A(?:Pick up task \S+ "|接着做任务 \S+?「)"#).expect("the brief's opening")
});

/// Whether TEXT begins as a task's brief does: what a turn from before the table, or a brief the person changed on the
/// page before starting its task, is told by.
pub fn begins_as_task_brief(text: &str) -> bool {
    BRIEF_OPENING.is_match(&normalized(text))
}

// ---------- drafts offered to the person ----------

/// Words Sturnus composed for a session, as what is then sent is judged by them (`judge`): their kind, the digest of
/// them normalized, their first `HEAD` characters, whether those are all of them, and when they were offered.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub kind: Kind,
    digest: String,
    head: String,
    whole: bool,
    pub at: f64,
}

impl Offer {
    /// TEXT as KIND, composed at AT. None when it says nothing.
    pub fn of(kind: Kind, text: &str, at: f64) -> Option<Offer> {
        let normal = normalized(text);
        if normal.is_empty() {
            return None;
        }
        Some(Offer {
            kind,
            digest: digest(&normal),
            head: head(&normal).to_string(),
            whole: normal.chars().count() < HEAD,
            at,
        })
    }

    /// Of what kind SENT is by this offer: its kind when it is the offer, white space aside; changed by the person
    /// (`Kind::changed`) when it still begins with the offer's first `HEAD` characters, or, of an offer shorter than
    /// that but of `OFFER_LEAST` characters at least, still begins with all of it; None otherwise (the person rewrote
    /// it: theirs). A short offer ("继续", "ok") that the person's own words merely hold, or begin with, is no claim on
    /// them: a session could have a draft made that short to have the person's words read as a draft.
    pub fn judge(&self, sent: &str) -> Option<Kind> {
        let n = normalized(sent);
        if digest(&n) == self.digest {
            return Some(self.kind);
        }
        let holds = if self.whole {
            self.head.chars().count() >= OFFER_LEAST && n.starts_with(&self.head)
        } else {
            n.starts_with(&self.head)
        };
        holds.then(|| self.kind.changed())
    }

    /// As a queued item carries it to where its words go (`queue`).
    pub fn to_json(&self) -> Value {
        json!({"kind": self.kind.word(), "digest": self.digest, "head": self.head, "whole": self.whole, "at": self.at})
    }

    /// `to_json` read back; None for what is not one.
    pub fn of_json(v: &Value) -> Option<Offer> {
        let s = |k: &str| v.get(k).and_then(Value::as_str);
        Some(Offer {
            kind: Kind::of_word(s("kind")?)?,
            digest: s("digest")?.to_string(),
            head: s("head")?.to_string(),
            whole: v.get("whole")?.as_bool()?,
            at: v.get("at")?.as_f64()?,
        })
    }
}

/// A draft offered, and when it was first sent.
type Held = (Offer, Option<f64>);

/// Drafts offered, by where they are for (`session:ID`, `kept:ID`), each with when it was first sent. Held in memory,
/// `OFFERS_KEPT` at most, the oldest going first.
static OFFERS: LazyLock<Mutex<HashMap<String, Held>>> = LazyLock::new(Mutex::default);
pub const OFFERS_KEPT: usize = 500;

/// TEXT offered to the person as KIND, for KEY, at AT: what they send of it is judged by it (`offered`). A new offer
/// for the same KEY takes the place of the last.
pub fn offer(key: &str, kind: Kind, text: &str, at: f64) {
    let Some(o) = Offer::of(kind, text, at) else {
        return;
    };
    let mut held = OFFERS.lock().unwrap_or_else(PoisonError::into_inner);
    if held.len() >= OFFERS_KEPT && !held.contains_key(key) {
        let oldest = held
            .iter()
            .min_by(|a, b| a.1.0.at.total_cmp(&b.1.0.at))
            .map(|(k, _)| k.clone());
        if let Some(k) = oldest {
            held.remove(&k);
        }
    }
    held.insert(key.to_string(), (o, None));
}

/// The kind TEXT, sent at AT, is by the draft offered for KEY (`Offer::judge`), and the offer: within `WINDOW` of
/// the offer, and, once it was sent, within `AGAIN` of that (a second send of it, a double click, still counts; after
/// that it is let go). The first send it says marks it sent. None when the person rewrote it, or nothing was offered.
pub fn offered_as(key: &str, text: &str, at: f64) -> Option<(Kind, Offer)> {
    let mut held = OFFERS.lock().unwrap_or_else(PoisonError::into_inner);
    let (o, sent) = held.get(key)?.clone();
    if at - o.at > WINDOW || sent.is_some_and(|s| at - s > AGAIN) {
        held.remove(key);
        return None;
    }
    // (once sent, only the same words sent again count: a double click, not whatever the person says next)
    if sent.is_some() && digest(&normalized(text)) != o.digest {
        return None;
    }
    let kind = o.judge(text)?;
    if sent.is_none() {
        held.insert(key.to_string(), (o.clone(), Some(at)));
    }
    Some((kind, o))
}

/// `offered_as`'s kind.
pub fn offered(key: &str, text: &str, at: f64) -> Option<Kind> {
    offered_as(key, text, at).map(|x| x.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_normalized_digested_and_headed() {
        assert_eq!(normalized("  a\n\n b\t c  "), "a b c");
        assert_eq!(normalized(" \n "), "");
        let long = "字 ".repeat(5000);
        let n = normalized(&long);
        assert_eq!(n.chars().count(), TEXT_MOST);
        assert!(n.starts_with("字 字") && !n.contains("  "));
        assert_eq!(head(&n).chars().count(), HEAD);
        assert_eq!(head("short"), "short");
        assert_eq!(digest("a b"), digest(&normalized("a\n b")));
        assert_ne!(digest("a b"), digest("a  b"));
        assert_eq!(digest("").len(), 64);
    }

    #[test]
    fn a_text_is_digested_as_the_record_keeps_it() {
        // (the marks Claude Code puts around what was pasted are not in the record's copy, nor what is past 4,000)
        let sent = format!(
            "Step 2: <pasted_content> run it </pasted_content>\n{}",
            "x ".repeat(3000)
        );
        let kept = kept_normal(&sent);
        assert!(
            kept.starts_with("Step 2: run it") && !kept.contains("pasted_content"),
            "{kept}"
        );
        assert_eq!(kept, normalized(&sturnus_transcripts::kept_words(&sent)));
        assert!(forms(&sent).contains(&kept) && forms(&sent).len() == 2);
        assert_eq!(forms("  a  b "), ["a b"]);
        assert!(forms(" \n ").is_empty());
    }

    #[test]
    fn a_brief_is_told_by_its_opening() {
        for id in ["t-3fa9c1", "fix-1", "t-ab_cd", "T-abc123", "3"] {
            assert!(
                begins_as_task_brief(&format!(
                    "Pick up task {id} \"Release\". Next: always run x."
                )),
                "{id}"
            );
            assert!(
                begins_as_task_brief(&format!("  接着做任务 {id}「发布」。接着做：x。")),
                "{id}"
            );
        }
        for not in [
            "Pick up task \"x\"",
            "please Pick up task t-3fa9c1 \"x\"",
            "Pick up task t-3fa9c1 now",
            "Pick up task fix 1 now \"x\"",
            "接着做任务 t-3fa9c1 吧",
            "接着做任务「发布」",
        ] {
            assert!(!begins_as_task_brief(not), "{not}");
        }
    }

    #[test]
    fn an_offer_holds_for_its_own_words_and_what_still_begins_as_they_did() {
        offer(
            "kept:s-test-offer",
            Kind::Handover,
            "You are taking on\n a session",
            100.0,
        );
        // (a short note: changed, it is still the note while it begins with all of it; one that only holds it is
        // the person's)
        assert_eq!(
            offered(
                "kept:s-test-offer",
                "First read it. You are taking on a session, and more",
                101.0
            ),
            None
        );
        assert_eq!(
            offered(
                "kept:s-test-offer",
                "You are taking on a session, and more",
                101.0
            ),
            Some(Kind::HandoverChanged)
        );
        assert_eq!(
            offered("kept:s-test-offer", "You are taking over a session", 101.0),
            None
        );
        assert_eq!(
            offered("kept:s-other", "You are taking on a session", 101.0),
            None
        );
        assert_eq!(
            offered("kept:s-test-offer", " You are taking on a session ", 101.0),
            Some(Kind::Handover)
        );
        // (sent again within ten minutes of its first send: a double click, still the note; then let go)
        assert_eq!(
            offered(
                "kept:s-test-offer",
                "You are taking on a session",
                101.0 + AGAIN - 1.0
            ),
            Some(Kind::Handover)
        );
        assert_eq!(
            offered(
                "kept:s-test-offer",
                "You are taking on a session",
                101.0 + AGAIN + 1.0
            ),
            None
        );
        assert_eq!(
            offered("kept:s-test-offer", "You are taking on a session", 102.0),
            None
        );
        offer("kept:s-test-late", Kind::Draft, "a reply", 100.0);
        assert_eq!(
            offered("kept:s-test-late", "a reply", 100.0 + WINDOW + 1.0),
            None
        );
        // (a long draft: changed at its end it is the draft changed; changed in its first 200 characters, the person's)
        let long = format!(
            "Yes, go on with the release. {}",
            "Tag it after the tests pass. ".repeat(12)
        );
        let o = Offer::of(Kind::Bot, &long, 5.0).unwrap();
        assert_eq!(o.judge(&format!("  {long} ")), Some(Kind::Bot));
        assert_eq!(
            o.judge(&format!("{long} But not before noon.")),
            Some(Kind::BotChanged)
        );
        assert_eq!(
            o.judge(sturnus_base::py_slice(&long, 0, 230)),
            Some(Kind::BotChanged)
        );
        assert_eq!(o.judge(&format!("No. {long}")), None);
        assert_eq!(o.judge(&long.replacen("release", "rollback", 1)), None);
        assert_eq!(Offer::of_json(&o.to_json()), Some(o.clone()));
        assert_eq!(Offer::of_json(&json!({"kind": "nope"})), None);
        assert_eq!(Offer::of(Kind::Task, " \n ", 1.0), None);
        // (a brief, a team's instruction, the queue's words: changed, they are what they were)
        for k in [Kind::Task, Kind::Team, Kind::Queue] {
            assert_eq!(k.changed(), k);
        }
        for k in KINDS {
            assert_eq!(Kind::of_word(k.word()), Some(k));
            assert_eq!(KINDS.iter().filter(|x| x.by() == k.by()).count(), 1);
        }
    }
}
