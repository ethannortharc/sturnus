//! `amail learn`: a note one session leaves for the next, of any agent program, and what may be done to it.
//!
//! The notes are kept for good in a table of the sessions' record, `learned` (not a cache: nothing makes it again).
//! A note stands from the moment it is written: nobody goes through a queue of notes to let them in. It is put in the
//! index (`know`) in the same change that writes it, so that `amail find` finds it at once; a note that no longer
//! stands is no hit, and `amail open` of any note says how it stands and what took its place, or why it was found
//! wrong.
//!
//! The rules are the deck's, here, and nothing an asker says changes them:
//!
//! - A session writes a note, puts a new one in the place of a note a session wrote (`--replaces`), or says one was
//!   found wrong (`--wrong`). A note the person wrote or rewrote (`mine`) only the person changes; one the person put
//!   back (`held`), too, until the person lets it go: the person's word on it holds; one the person set aside, too,
//!   while it is aside. When the person puts back a note that was replaced, the note that stood in its place is set
//!   aside (`aside_for`): the person chose the old one.
//! - Nothing is taken away: a replaced note says what replaced it, a wrong one why and by whom; both stay, and the
//!   person can put either back from the page.
//! - The same text twice in one matter (white space and the case of Latin letters aside) is one note.
//! - A text is plain: what a terminal would obey and what shows nothing are taken out, and then it is 20 to 2,000
//!   characters or it is refused. The words it is to be found by: 200 characters at most.
//! - 20 notes a day from one session's name, and 200 a day in all: names are a session's own word, so the second
//!   bound is the one that holds. Apart from those, 20 notes a day called wrong or replaced from one name, 50 in all
//!   (a note put in the place of another takes that one out of the hits as surely as calling it wrong: it counts
//!   against both bounds). A session that gives many names can use the bounds of all up for a day; the person's own
//!   notes and actions are never bounded.
//!
//! Who asks is the name the question carries (`sturnus_mail::answered`): a session's own word, not proved, and nothing
//! the program says of a note reads as though it were (no session's id is looked up by it). A note says who wrote it
//! wherever it is shown; one that names no session is not written at all, nor one whose name is a word for the
//! person (`you`, `the person`, `user`, `你`) or is anything but one word of letters, digits, `_`, `.` and `-`, 64
//! characters at most: a name of other signs could pass for the person's (`not_a_name`). What looks like a secret in
//! a note's text and the words it is to be found by is hidden wherever a session is shown it (`index::Item::new`,
//! `sturnus_base::text::hide_secrets`); the person's page shows the note as it was written.

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use sturnus_store::Book;

use super::find::day;
use super::index::{self, Item, an_id, hidden, one_line, plain_text, sha1_hex, shown_line};
use super::sources::{PERSON, by_session};
use super::{
    ABOUT_MOST, FRAME, Kind, Know, LINE_MOST, NOTE_LEAST, NOTE_MOST, NOTES_A_DAY, NOTES_A_DAY_ALL,
    WHY_MOST, WRONGS_A_DAY, WRONGS_A_DAY_ALL, lock, said,
};

pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS learned (id TEXT PRIMARY KEY, kind TEXT NOT NULL, text TEXT NOT NULL,
    about TEXT NOT NULL DEFAULT '', matter TEXT NOT NULL DEFAULT '', by TEXT NOT NULL DEFAULT '',
    session TEXT NOT NULL DEFAULT '', at REAL NOT NULL, uses INTEGER NOT NULL DEFAULT 0, used_at REAL,
    state TEXT NOT NULL DEFAULT 'stands', replaced_by TEXT NOT NULL DEFAULT '', wrong_why TEXT NOT NULL DEFAULT '',
    wrong_by TEXT NOT NULL DEFAULT '', wrong_at REAL, mine INTEGER NOT NULL DEFAULT 0,
    same TEXT NOT NULL DEFAULT '', changed REAL NOT NULL DEFAULT 0, held INTEGER NOT NULL DEFAULT 0,
    replaces TEXT NOT NULL DEFAULT '', aside_for TEXT NOT NULL DEFAULT '');
CREATE INDEX IF NOT EXISTS learned_same ON learned (matter, same);
CREATE INDEX IF NOT EXISTS learned_at ON learned (at);
";

/// The columns a note is read with (`Note::of_row`). (`session`, kept in the table, is written '' since 0.46: a
/// session's id looked up by the name it gave would read as checked.)
pub const COLUMNS: &str = "id, kind, text, about, matter, by, at, uses, used_at, state, replaced_by, \
                           wrong_why, wrong_by, wrong_at, mine, same, changed, held, replaces, aside_for";

/// What a note is: a lesson, a way of doing something, a decision with its why.
pub const NOTE_KINDS: [&str; 3] = ["lesson", "howto", "decision"];

pub const USAGE: &str =
    "usage: amail learn \"TEXT\" [--lesson|--howto|--decision] [--about \"WORDS\"]
       amail learn --replaces ID \"TEXT\" [--lesson|--howto|--decision] [--about \"WORDS\"]
       amail learn --wrong ID \"WHY\"";

/// The table made where it is not yet, with the columns added that a table made before them lacks (a note that took
/// the place of another is told so from what that one says of it). It is never dropped: it is the only copy of what
/// it holds.
pub fn make_table(book: &Book) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute_batch(SCHEMA)?;
        let has = |col: &str| -> rusqlite::Result<bool> {
            c.prepare("SELECT 1 FROM pragma_table_info('learned') WHERE name = ?")?
                .exists([col])
        };
        if !has("held")? {
            c.execute_batch("ALTER TABLE learned ADD COLUMN held INTEGER NOT NULL DEFAULT 0")?;
        }
        if !has("replaces")? {
            c.execute_batch(
                "ALTER TABLE learned ADD COLUMN replaces TEXT NOT NULL DEFAULT ''; \
                 UPDATE learned SET replaces = COALESCE((SELECT o.id FROM learned o \
                 WHERE o.replaced_by = learned.id AND o.state = 'replaced' LIMIT 1), '')",
            )?;
        }
        if !has("aside_for")? {
            c.execute_batch("ALTER TABLE learned ADD COLUMN aside_for TEXT NOT NULL DEFAULT ''")?;
        }
        Ok(())
    })
}

/// A learned note as its table keeps it.
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    /// `n-` and twelve hex digits (eight, of a note written before), the index's own scheme for its kind `learned`:
    /// it stays the note's for good.
    pub id: String,
    /// One of `NOTE_KINDS`.
    pub kind: String,
    pub text: String,
    /// The words it is to be found by, beside its text.
    pub about: String,
    /// The matter of the folder it was written from (a note put in the place of another: that one's); '' for none.
    pub matter: String,
    /// The session's name as it gave it; '' for the person.
    pub by: String,
    pub at: f64,
    pub uses: i64,
    pub used_at: Option<f64>,
    /// `stands`, `replaced`, `wrong` or `aside`.
    pub state: String,
    pub replaced_by: String,
    pub wrong_why: String,
    pub wrong_by: String,
    pub wrong_at: Option<f64>,
    /// The person wrote or rewrote it: only the person changes it from then on.
    pub mine: bool,
    /// What its text is the same as another's by (`same_of`).
    pub same: String,
    /// When it was last written or changed.
    pub changed: f64,
    /// The person put it back: their word on it holds, and only the person changes it from then on, until the
    /// person lets it go.
    pub held: bool,
    /// The note this one was written in the place of (`--replaces`); '' for none.
    pub replaces: String,
    /// The note the person put back, which this one had stood in the place of, and so set this one aside; ''
    /// otherwise.
    pub aside_for: String,
}

impl Note {
    pub fn of_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Note> {
        Ok(Note {
            id: r.get("id")?,
            kind: r.get("kind")?,
            text: r.get("text")?,
            about: r.get("about")?,
            matter: r.get("matter")?,
            by: r.get("by")?,
            at: r.get("at")?,
            uses: r.get("uses")?,
            used_at: r.get("used_at")?,
            state: r.get("state")?,
            replaced_by: r.get("replaced_by")?,
            wrong_why: r.get("wrong_why")?,
            wrong_by: r.get("wrong_by")?,
            wrong_at: r.get("wrong_at")?,
            mine: r.get::<_, i64>("mine")? != 0,
            same: r.get("same")?,
            changed: r.get("changed")?,
            held: r.get::<_, i64>("held")? != 0,
            replaces: r.get("replaces")?,
            aside_for: r.get("aside_for")?,
        })
    }

    pub fn stands(&self) -> bool {
        self.state == "stands"
    }

    /// Its unit of the index, and the stamp of that unit: what moves whenever the note is changed.
    pub fn unit(&self) -> String {
        format!("learned:{}", self.id)
    }

    pub fn stamp(&self) -> String {
        format!("{}:{}:{}", self.changed, self.state, self.same)
    }

    /// Whether it is the person's word: written, rewritten or put back by them (it comes before sessions' notes in
    /// the order of hits).
    pub fn the_person_s(&self) -> bool {
        self.mine || self.held || self.by.is_empty()
    }

    /// Who wrote it, as an item says it.
    pub fn who(&self) -> String {
        match (self.mine, self.by.is_empty()) {
            (_, true) => PERSON.to_string(),
            (true, false) => format!("{PERSON}, rewriting a note of {}", by_session(&self.by)),
            (false, false) => by_session(&self.by),
        }
    }

    /// Its kind in words, as `open` and the answers say it.
    pub fn kind_said(&self) -> &'static str {
        match self.kind.as_str() {
            "howto" => "a way of doing something",
            "decision" => "a decision",
            _ => "a lesson",
        }
    }

    /// The line a hit shows: its text as one line.
    pub fn line(&self) -> String {
        one_line(&self.text, LINE_MOST)
    }

    /// The same as a session is shown it: hidden before it is cut, so that no half of a secret is left at the cut.
    pub fn line_hidden(&self) -> String {
        one_line(&hidden(&self.text), LINE_MOST)
    }

    /// How it stands, in a sentence.
    pub fn standing(&self) -> String {
        match self.state.as_str() {
            "stands" => "it stands".into(),
            "replaced" => format!(
                "it was replaced by {}, and is no longer found",
                self.replaced_by
            ),
            "wrong" => format!(
                "{} found it wrong ({}), and it is no longer found",
                if self.wrong_by.is_empty() {
                    PERSON.to_string()
                } else {
                    by_session(&self.wrong_by)
                },
                self.wrong_why
            ),
            _ if !self.aside_for.is_empty() => format!(
                "the person put back {}, which it stood in the place of, and so it is set aside and no longer found",
                self.aside_for
            ),
            _ => "the person set it aside, and it is no longer found".into(),
        }
    }

    /// Its item of the index: kind `learned`, its text with the words it is about, what looks like a secret hidden
    /// as in every item (`Item::new`: so that no search can find a note by a secret's letters, and no hit shows one).
    pub fn item(&self) -> Item {
        let text = if self.about.is_empty() {
            self.text.clone()
        } else {
            format!("{}\nAbout: {}", self.text, self.about)
        };
        let mut it = Item::new(
            Kind::Learned,
            &self.unit(),
            &self.matter,
            self.at,
            &self.who(),
            &self.text,
            &text,
        );
        it.id = self.id.clone();
        it
    }
}

/// A text as a note keeps it: its lines, and nothing a terminal would obey or that shows nothing; white space at the
/// ends taken off.
pub fn note_text(s: &str) -> String {
    plain_text(s, usize::MAX)
}

/// What two texts are one note by: their words, white space however much as one space and the case of Latin letters
/// aside, as a hash.
pub fn same_of(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    sha1_hex(&words.join(" ").to_ascii_lowercase())
}

/// Whether S has the shape of a learned note's id.
pub fn a_note_id(s: &str) -> bool {
    s.starts_with("n-") && an_id(s)
}

/// The note ID in a change already begun.
pub fn note_in(c: &Connection, id: &str) -> rusqlite::Result<Option<Note>> {
    c.query_row(
        &format!("SELECT {COLUMNS} FROM learned WHERE id = ?"),
        [id],
        Note::of_row,
    )
    .optional()
}

/// The note's rows of the index written as it is now, in the same change as the note: one item while it stands, none
/// otherwise; its unit's stamp with them, so that a pass finds the unit as it was written.
pub fn index_note(c: &Connection, n: &Note, now: f64) -> rusqlite::Result<()> {
    // (the index may have been dropped meanwhile: the pass makes it again whole, and a note is never refused for it)
    c.execute_batch(index::SCHEMA)?;
    let items = if n.stands() { vec![n.item()] } else { vec![] };
    index::put_unit(c, &n.unit(), &n.stamp(), &items, now)?;
    Ok(())
}

/// What `amail learn` asks.
#[derive(Debug, Clone, PartialEq)]
pub enum Learn {
    /// A note written; in the place of the note `replaces`, when it says one.
    Write {
        kind: &'static str,
        text: String,
        about: String,
        replaces: Option<String>,
    },
    /// The note ID said to be found wrong, and why.
    Wrong { id: String, why: String },
}

/// The question in ARGS (the command's own words after `learn`), or the sentence that says why it cannot be asked
/// so. The text may be one argument or several (they are joined by a space); after `--`, every word is text.
pub fn learn_of(args: &[String]) -> Result<Learn, String> {
    let (mut kind, mut about, mut replaces, mut wrong) = (None, None, None, None);
    let mut words: Vec<&str> = vec![];
    let mut i = 0;
    let mut flags_end = false;
    let value = |i: usize, flag: &str| -> Result<String, String> {
        args.get(i + 1)
            .cloned()
            .ok_or_else(|| format!("{flag} needs a value ({USAGE})"))
    };
    let id_of = |v: String, flag: &str| -> Result<String, String> {
        if a_note_id(&v) {
            Ok(v)
        } else {
            Err(format!(
                "{flag} names a learned note by its id: n- and twelve hex digits (amail find --kind learned lists them)"
            ))
        }
    };
    while i < args.len() {
        let a = args[i].as_str();
        if flags_end {
            words.push(a);
            i += 1;
            continue;
        }
        match a {
            "--" => flags_end = true,
            "--lesson" | "--howto" | "--decision" => {
                let k = &a[2..];
                let k = NOTE_KINDS.into_iter().find(|x| *x == k).unwrap_or("lesson");
                if kind.is_some_and(|was| was != k) {
                    return Err("a note is one of --lesson, --howto, --decision: give one".into());
                }
                kind = Some(k);
            }
            "--about" => {
                about = Some(value(i, a)?);
                i += 1;
            }
            "--replaces" => {
                replaces = Some(id_of(value(i, a)?, a)?);
                i += 1;
            }
            "--wrong" => {
                wrong = Some(id_of(value(i, a)?, a)?);
                i += 1;
            }
            _ if a.starts_with("--") => {
                return Err(format!("{} is no flag of learn ({USAGE})", one_line(a, 40)));
            }
            _ => words.push(a),
        }
        i += 1;
    }
    let text = words.join(" ");
    if let Some(id) = wrong {
        if kind.is_some() || about.is_some() || replaces.is_some() {
            return Err(
                "--wrong takes the note's id and why it was found wrong, and nothing else".into(),
            );
        }
        if text.trim().is_empty() {
            return Err(format!(
                "say why the note was found wrong: amail learn --wrong {id} \"WHY\""
            ));
        }
        return Ok(Learn::Wrong { id, why: text });
    }
    if text.trim().is_empty() {
        return Err(format!("what is the note? ({USAGE})"));
    }
    Ok(Learn::Write {
        kind: kind.unwrap_or("lesson"),
        text,
        about: about.unwrap_or_default(),
        replaces,
    })
}

/// An answer that refuses by a rule: the framing line, then why (status 1).
fn refused(why: &str) -> Value {
    json!({"code": 1, "text": format!("{FRAME}\n{why}")})
}

/// An answer that something was done, or is there already: the framing line, then what (status 0).
fn done(what: &str, note: &Note) -> Value {
    json!({
        "code": 0,
        "text": format!("{FRAME}\n{what}"),
        "json": {"framing": FRAME, "id": note.id, "state": note.state, "matter": note.matter},
    })
}

/// Why a note may not be changed by a session, or None when it may.
fn not_a_session_s(n: &Note) -> Option<String> {
    if n.mine {
        return Some(format!(
            "{} is the person's (they wrote or rewrote it): only the person changes it, on Sturnus's page.",
            n.id
        ));
    }
    if n.held {
        return Some(format!(
            "The person put {} back: their word on it holds, and only the person changes it now, on Sturnus's page.",
            n.id
        ));
    }
    match n.state.as_str() {
        "aside" => Some(format!(
            "The person set {} aside: only the person changes it now.",
            n.id
        )),
        "replaced" => Some(format!(
            "{} was replaced by {} already: that is the one to change, if it is what is meant.",
            n.id, n.replaced_by
        )),
        _ => None,
    }
}

/// How many notes NAME wrote since SINCE, and how many all sessions did; or, with WRONG, how many they called wrong
/// or put another in the place of.
fn written_since(
    c: &Connection,
    name: &str,
    since: f64,
    wrong: bool,
) -> rusqlite::Result<(i64, i64)> {
    let sql = if wrong {
        "SELECT (SELECT COUNT(*) FROM learned WHERE wrong_by = ?1 AND wrong_at > ?2) \
                + (SELECT COUNT(*) FROM learned WHERE by = ?1 AND replaces != '' AND at > ?2), \
                (SELECT COUNT(*) FROM learned WHERE wrong_by != '' AND wrong_at > ?2) \
                + (SELECT COUNT(*) FROM learned WHERE by != '' AND replaces != '' AND at > ?2)"
    } else {
        "SELECT (SELECT COUNT(*) FROM learned WHERE by = ?1 AND at > ?2), \
                (SELECT COUNT(*) FROM learned WHERE by != '' AND at > ?2)"
    };
    c.query_row(sql, params![name, since], |r| Ok((r.get(0)?, r.get(1)?)))
}

/// Why NAME may write no more notes today (WRONG: call no more wrong, nor put a note in the place of another), or
/// None.
fn over_the_day(
    c: &Connection,
    name: &str,
    now: f64,
    wrong: bool,
) -> rusqlite::Result<Option<String>> {
    let (mine, all) = written_since(c, name, now - 86400.0, wrong)?;
    let (one, every, what) = if wrong {
        (
            WRONGS_A_DAY,
            WRONGS_A_DAY_ALL,
            "notes called wrong or replaced",
        )
    } else {
        (NOTES_A_DAY, NOTES_A_DAY_ALL, "notes written")
    };
    Ok(if mine >= one {
        Some(format!(
            "{one} {what} a day is the most from one session, and {} has reached it: this is not written. Tell the \
             person instead, if it cannot wait.",
            one_line(name, 80)
        ))
    } else if all >= every {
        Some(format!(
            "{every} {what} a day is the most from all sessions together, and they have reached it: this is not \
             written. Tell the person instead, if it cannot wait."
        ))
    } else {
        None
    })
}

/// Characters of a session's name, at most.
pub const NAME_MOST: usize = 64;

/// Whether NAME is a session's name as this part takes one: one word of letters and digits (of any script), `_`, `.`
/// and `-`, 1 to `NAME_MOST` characters. Signs that look like others (a colon of another script, a blank that is no
/// space) are none of those.
pub fn a_name(name: &str) -> bool {
    let n = name.chars().count();
    (1..=NAME_MOST).contains(&n)
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

/// Why NAME cannot be the name a note is written under, or None: it must be a session's, not the person's word for
/// the person, and one word of letters, digits, `_`, `.` and `-` (`a_name`), so that no line that shows it can read
/// as the person's.
pub fn not_a_name(name: &str) -> Option<String> {
    let low = name.trim().to_lowercase();
    if matches!(
        low.as_str(),
        "you" | "the person" | "你" | "person" | "user"
    ) {
        return Some(format!(
            "\"{}\" is a word for the person, not a session's name: a note written under it would pass for the \
             person's. Run it in a session amail knows, or as amail --as NAME learn … with the session's own name.",
            one_line(name, 40)
        ));
    }
    if !a_name(name) {
        let shown: String = name
            .chars()
            .take(40)
            .map(|c| {
                if c.is_alphanumeric() || matches!(c, '_' | '.' | '-') {
                    c
                } else {
                    '?'
                }
            })
            .collect();
        return Some(format!(
            "A session's name is one word of letters, digits, _, . and -, {NAME_MOST} characters at most (\"{shown}\" \
             is not; ? marks what it may not hold): a name of other signs could read as more than a name where a note \
             is shown."
        ));
    }
    None
}

impl Know {
    /// The note ID, as its table has it now.
    pub fn note(&self, id: &str) -> anyhow::Result<Option<Note>> {
        self.book.read(|c| Ok(note_in(c, id)?))
    }

    /// A matter as an answer names it: its title, or that there is none.
    fn matter_said(&self, mid: &str) -> String {
        if mid.is_empty() {
            return "no project (the folder it was written from is in none Sturnus knows of)"
                .into();
        }
        let (_, titles) = self.titles();
        match titles.get(mid).filter(|t| !t.is_empty()) {
            Some(t) => one_line(t, 80),
            None => mid.to_string(),
        }
    }

    /// `amail learn ARGS`, asked by the session FROM from the folder CWD: the answer `{code, text, json}` (code 0 a
    /// note written or there already, 1 refused by a rule, 2 for what cannot be asked so).
    pub fn learn_answer(&self, args: &[String], from: &str, cwd: &str) -> anyhow::Result<Value> {
        let asked = match learn_of(args) {
            Ok(a) => a,
            Err(why) => return Ok(said(2, &why)),
        };
        let name = one_line(from, 80);
        if name.is_empty() {
            return Ok(said(
                2,
                "which session writes this is not known, and a note without one would pass for the person's: run it \
                 in a session amail knows, or as amail --as NAME learn …",
            ));
        }
        if let Some(why) = not_a_name(&name) {
            return Ok(said(2, &why));
        }
        let v = match asked {
            Learn::Write {
                kind,
                text,
                about,
                replaces,
            } => self.write_note(&name, cwd, kind, &text, &about, replaces.as_deref())?,
            Learn::Wrong { id, why } => self.call_wrong(&name, &id, &why)?,
        };
        if v["code"] == 0 {
            self.write_start();
        }
        Ok(v)
    }

    /// A note written by the session NAME from the folder CWD; in the place of REPLACES, when it says one.
    fn write_note(
        &self,
        name: &str,
        cwd: &str,
        kind: &'static str,
        text: &str,
        about: &str,
        replaces: Option<&str>,
    ) -> anyhow::Result<Value> {
        let text = note_text(text);
        let n = text.chars().count();
        if n < NOTE_LEAST {
            return Ok(refused(&format!(
                "A note is at least {NOTE_LEAST} characters of plain text, and this one is {n}: say what the next \
                 session should know, in a sentence or a few."
            )));
        }
        if n > NOTE_MOST {
            return Ok(refused(&format!(
                "A note is at most {NOTE_MOST} characters, and this one is {n}: say it shorter, or as two notes."
            )));
        }
        let about = one_line(about, usize::MAX);
        if about.chars().count() > ABOUT_MOST {
            return Ok(refused(&format!(
                "--about is at most {ABOUT_MOST} characters: the words it is to be found by, not a second text."
            )));
        }
        let now = self.now();
        let here = self.matter_here(name, cwd).unwrap_or_default();
        let same = same_of(&text);
        let _held = lock(&self.learning);
        let got = self.book.tx(|c| -> anyhow::Result<Result<(Note, Option<Note>), Value>> {
            let old = match replaces {
                Some(id) => match note_in(c, id)? {
                    Some(o) => Some(o),
                    None => {
                        return Ok(Err(refused(&format!(
                            "There is no note {id} in Sturnus's record (amail find --kind learned lists them)."
                        ))));
                    }
                },
                None => None,
            };
            if let Some(why) = old.as_ref().and_then(not_a_session_s) {
                return Ok(Err(refused(&why)));
            }
            // (a note put in the place of another is of that one's matter)
            let matter = old.as_ref().map_or(here.clone(), |o| o.matter.clone());
            let there = c
                .query_row(
                    &format!("SELECT {COLUMNS} FROM learned WHERE matter = ? AND same = ? LIMIT 1"),
                    params![matter, same],
                    Note::of_row,
                )
                .optional()?;
            if let Some(s) = there {
                if old.as_ref().is_some_and(|o| o.id == s.id) {
                    return Ok(Err(refused(&format!(
                        "The text is the same as {}'s: nothing would change.",
                        s.id
                    ))));
                }
                let head = format!(
                    "The same note is there already: {}, written {} by {}",
                    s.id,
                    day(s.at, now),
                    s.who()
                );
                return Ok(Err(if s.stands() {
                    done(&format!("{head}. Nothing more was written."), &s)
                } else {
                    refused(&format!(
                        "{head}, and {}: it is not written again.",
                        hidden(&s.standing())
                    ))
                }));
            }
            if let Some(why) = over_the_day(c, name, now, false)? {
                return Ok(Err(refused(&why)));
            }
            // (a note in the place of another takes that one out of the hits, as calling it wrong does: it counts
            // against those bounds too)
            if old.is_some()
                && let Some(why) = over_the_day(c, name, now, true)?
            {
                return Ok(Err(refused(&why)));
            }
            // (the index's scheme for its ids: the kind's letter and twelve hex digits of a key; one already taken is
            // passed over for the next)
            let mut id = String::new();
            for i in 0..64 {
                let cand = index::id_of(Kind::Learned, &format!("learned:{matter}:{same}:{now}:{i}"));
                if note_in(c, &cand)?.is_none() {
                    id = cand;
                    break;
                }
            }
            if id.is_empty() {
                anyhow::bail!("no id is free for a new note");
            }
            let note = Note {
                id,
                kind: kind.to_string(),
                text: text.clone(),
                about: about.clone(),
                matter,
                by: name.to_string(),
                at: now,
                uses: 0,
                used_at: None,
                state: "stands".into(),
                replaced_by: String::new(),
                wrong_why: String::new(),
                wrong_by: String::new(),
                wrong_at: None,
                mine: false,
                same: same.clone(),
                changed: now,
                held: false,
                replaces: old.as_ref().map_or(String::new(), |o| o.id.clone()),
                aside_for: String::new(),
            };
            c.execute(
                &format!(
                    "INSERT INTO learned ({COLUMNS}) VALUES (?, ?, ?, ?, ?, ?, ?, 0, NULL, 'stands', '', '', '', \
                     NULL, 0, ?, ?, 0, ?, '')"
                ),
                params![
                    note.id,
                    note.kind,
                    note.text,
                    note.about,
                    note.matter,
                    note.by,
                    note.at,
                    note.same,
                    note.changed,
                    note.replaces
                ],
            )?;
            index_note(c, &note, now)?;
            let old = match old {
                Some(o) => {
                    c.execute(
                        "UPDATE learned SET state = 'replaced', replaced_by = ?, changed = ? WHERE id = ?",
                        params![note.id, now, o.id],
                    )?;
                    let o = note_in(c, &o.id)?.unwrap_or(o);
                    index_note(c, &o, now)?;
                    Some(o)
                }
                None => None,
            };
            Ok(Ok((note, old)))
        })?;
        let (note, old) = match got {
            Ok(n) => n,
            Err(answer) => return Ok(answer),
        };
        let place = match &old {
            Some(o) => format!(
                " It is in the place of {}, which stays and says what took its place.",
                o.id
            ),
            None => String::new(),
        };
        Ok(done(
            &format!(
                "Written: {}, {} for {}. It stands from now on and amail find finds it; amail open {} shows it.{place}",
                note.id,
                note.kind_said(),
                self.matter_said(&note.matter),
                note.id
            ),
            &note,
        ))
    }

    /// The note ID said by the session NAME to be found wrong, and why.
    fn call_wrong(&self, name: &str, id: &str, why: &str) -> anyhow::Result<Value> {
        let why = one_line(why, usize::MAX);
        if why.chars().count() > WHY_MOST {
            return Ok(refused(&format!(
                "Why it was found wrong is at most {WHY_MOST} characters: what was wrong, in a sentence or two. A \
                 better note is written with amail learn --replaces {id} \"TEXT\"."
            )));
        }
        let now = self.now();
        let _held = lock(&self.learning);
        let got = self.book.tx(|c| -> anyhow::Result<Result<Note, Value>> {
            let Some(n) = note_in(c, id)? else {
                return Ok(Err(refused(&format!(
                    "There is no note {id} in Sturnus's record (amail find --kind learned lists them)."
                ))));
            };
            if let Some(why) = not_a_session_s(&n) {
                return Ok(Err(refused(&why)));
            }
            if n.state == "wrong" {
                return Ok(Err(refused(&format!(
                    "{} was found wrong already: {}.",
                    n.id,
                    hidden(&n.standing())
                ))));
            }
            if let Some(why) = over_the_day(c, name, now, true)? {
                return Ok(Err(refused(&why)));
            }
            c.execute(
                "UPDATE learned SET state = 'wrong', wrong_why = ?, wrong_by = ?, wrong_at = ?, changed = ? \
                 WHERE id = ?",
                params![why, name, now, now, n.id],
            )?;
            let n = note_in(c, &n.id)?.unwrap_or(n);
            index_note(c, &n, now)?;
            Ok(Ok(n))
        })?;
        Ok(match got {
            Ok(n) => done(
                &format!(
                    "Noted: {} is found wrong, by {}. It is no longer found by amail find; it stays, and amail open {} \
                     says why. A better note: amail learn --replaces {} \"TEXT\".",
                    n.id,
                    by_session(name),
                    n.id,
                    n.id
                ),
                &n,
            ),
            Err(answer) => answer,
        })
    }

    /// A learned note opened (`amail open n-…`) by the session FROM: the note whole, how it stands, and the notes it
    /// took the place of, that took its place, or that the person set aside when they put it back. What looks like a
    /// secret is hidden in all of it. None when there is no such note.
    pub fn open_note(&self, id: &str, from: &str) -> anyhow::Result<Option<Value>> {
        self.used(id, from);
        let Some(n) = self.note(id)? else {
            return Ok(None);
        };
        let (rows, titles) = self.titles();
        let matter = self.record().real(&rows, &n.matter);
        let title = titles.get(&matter).cloned().unwrap_or_default();
        let (after, before, put_aside) = self.book.read(|c| {
            let after = if n.replaced_by.is_empty() {
                None
            } else {
                note_in(c, &n.replaced_by)?
            };
            let before = if n.replaces.is_empty() {
                None
            } else {
                note_in(c, &n.replaces)?
            };
            let mut st = c.prepare(&format!(
                "SELECT {COLUMNS} FROM learned WHERE aside_for = ? ORDER BY at"
            ))?;
            let put_aside = st
                .query_map([&n.id], Note::of_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok((after, before, put_aside))
        })?;
        // (counted by the names sessions gave: a count, and nothing more)
        let used = match (n.uses, n.used_at) {
            (0, _) => "never opened by another session yet".to_string(),
            (u, Some(at)) => format!(
                "opened {u} time{} by other sessions (by the names they gave), last {}",
                if u == 1 { "" } else { "s" },
                super::open::when(at)
            ),
            (u, None) => format!(
                "opened {u} time{} by other sessions (by the names they gave)",
                if u == 1 { "" } else { "s" }
            ),
        };
        let (text, about) = (hidden(&n.text), hidden(&n.about));
        let mut lines = vec![
            FRAME.to_string(),
            format!("{}  learned ({})", n.id, n.kind),
            if matter.is_empty() {
                "Matter: none".to_string()
            } else {
                format!("Matter: {} ({matter})", one_line(&title, 80))
            },
            format!("Date: {}", super::open::when(n.at)),
            format!("Written by: {}", shown_line(&n.who(), 200)),
            format!("How it stands: {}", shown_line(&n.standing(), 800)),
            format!("Used: {used}"),
            "From: a note written with amail learn".to_string(),
            String::new(),
            super::open::indented(&text),
        ];
        if !about.is_empty() {
            lines.push(String::new());
            lines.push(format!("To be found by: {about}"));
        }
        let mut around = vec![];
        let said = |x: &Note| {
            format!(
                "{} ({}, {}): {}",
                x.id,
                x.who(),
                day(x.at, self.now()),
                x.line_hidden()
            )
        };
        if let Some(a) = &after {
            around.push(format!("Replaced by {}", said(a)));
        }
        if let Some(b) = &before {
            let back = if b.stands() && n.aside_for == b.id {
                ", which the person put back"
            } else {
                ""
            };
            around.push(format!("It took the place of {}{back}", said(b)));
        }
        for x in &put_aside {
            around.push(format!(
                "Set aside when the person put this one back, having stood in its place: {}",
                said(x)
            ));
        }
        let around: Vec<String> = around.iter().map(|l| shown_line(l, 600)).collect();
        if !around.is_empty() {
            lines.push(String::new());
            lines.push("Around it:".into());
            lines.extend(around.iter().map(|l| format!("  {l}")));
        }
        Ok(Some(json!({
            "code": 0,
            "text": super::find::capped(lines.join("\n")),
            "json": {
                "framing": FRAME, "id": n.id, "kind": "learned", "note": n.kind,
                "matter": if matter.is_empty() { Value::Null } else { json!({"id": matter, "title": title}) },
                "at": n.at, "date": super::open::when(n.at), "by": n.who(), "text": text, "about": about,
                "state": n.state, "standing": n.standing(), "replaced_by": n.replaced_by, "wrong_why": n.wrong_why,
                "wrong_by": n.wrong_by, "uses": n.uses, "around": around, "replaces": n.replaces,
                "aside_for": n.aside_for, "held": n.held,
            },
        })))
    }
}
