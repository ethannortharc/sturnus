//! The index: two tables of the sessions' record, and the pass that keeps them.
//!
//! - `know`: a row an item (`Item`): its id, kind, matter (as it was found when its source was read: the one it was
//!   merged into is looked up when a question is asked), when, who wrote it, the line a hit shows, the whole text,
//!   where it is from (`src`), and the unit of its source it was read with (`unit`: a report, a story, a task, a
//!   matter's package, …).
//! - `know_from`: what was indexed from each unit, at which stamp of it, and how many rows that made; as `@NAME`, the
//!   stamp of a whole source when it was last read through; and as `@made`, how the rows were made (`MADE`).
//!
//! What looks like a secret is hidden in an item's line, text and writer as the item is made (`Item::new`), so the
//! index never holds one, and a question finds an item only by what a session may be shown of it.
//!
//! A pass asks each source for its stamp; one whose stamp is what it was is not read further. Of one that moved, the
//! units whose stamps moved are read anew (as many as `UNITS_A_PASS` in a pass, for all sources together), and the
//! units it no longer has are taken out with their rows. Nothing here is the only copy of anything: both tables can
//! be dropped, and the next pass makes them again. A pass that finds the two tables do not agree (the rows counted
//! are not the rows `know_from` says were written), or rows made another way than this program makes them, begins
//! them anew.
//!
//! The conversation is not copied here; its own table (`said`) is given one index of this part's: the times of what a
//! person or an agent said (`TALK_INDEX`), which a question looks through, newest first (`find`).

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, params};
use sha1::{Digest, Sha1};
use sturnus_store::Book;

use super::sources::{self, Source};
use super::{Kind, Know, LINE_MOST, TEXT_MOST, UNITS_A_PASS};

pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS know (id TEXT PRIMARY KEY, kind TEXT NOT NULL, matter TEXT NOT NULL DEFAULT '',
    at REAL NOT NULL DEFAULT 0, by TEXT NOT NULL DEFAULT '', line TEXT NOT NULL, text TEXT NOT NULL,
    src TEXT NOT NULL, unit TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS know_unit ON know (unit);
CREATE INDEX IF NOT EXISTS know_at ON know (at);
CREATE TABLE IF NOT EXISTS know_from (unit TEXT PRIMARY KEY, stamp TEXT NOT NULL, n INTEGER NOT NULL DEFAULT 0,
    at REAL NOT NULL);
";

/// How the rows are made: when it changes (what is hidden in them, say), the index is made again whole, so that no
/// row made the old way stays. 2: what looks like a secret hidden in every item (0.46). 3: a decision a story's model
/// read as the person's, in a turn Sturnus's own words began, says so (`deck_said`; 0.47.0 indexed it as "Decided
/// by: the person").
pub const MADE: &str = "3";

/// The times of what a person or an agent said in the conversation (not the steps): a question looks through the
/// newest of them (`find::Know::talk_rows`). Made once on a record that has none; it costs a read of the
/// conversation's table then (`a_question_on_a_large_record_holds_it_briefly` measures it), and a few bytes a row.
pub const TALK_INDEX: &str =
    "CREATE INDEX IF NOT EXISTS said_talk ON said (at) WHERE who IN ('user', 'assistant')";

/// The index's tables made where they are not yet, and the conversation's index of this part's where the record
/// has the conversation's table.
pub fn make_tables(book: &Book) -> anyhow::Result<()> {
    book.tx(|c| {
        c.execute_batch(SCHEMA)?;
        let said: i64 = c.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'said'",
            [],
            |r| r.get(0),
        )?;
        if said > 0 {
            c.execute_batch(TALK_INDEX)?;
        }
        Ok(())
    })
}

/// What a session may be shown of S as one line: what a terminal would obey and what shows nothing taken out, then
/// what looks like a secret hidden (`hide_secrets`: after the first, so that a mark of no width inside a token does
/// not keep it from being seen), then cut to MOST characters.
pub fn shown_line(s: &str, most: usize) -> String {
    one_line(&hidden(s), most)
}

/// What a session may be shown of S as a text: as `shown_line`, its lines kept.
pub fn shown_text(s: &str, most: usize) -> String {
    plain_text(&hidden(s), most)
}

/// S made plain (`plain_text`) and what looks like a secret in it hidden.
pub fn hidden(s: &str) -> String {
    sturnus_base::text::hide_secrets(&plain_text(s, usize::MAX))
}

/// Hex of the SHA-1 of S.
pub fn sha1_hex(s: &str) -> String {
    Sha1::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The id of the item of KIND read from SRC: the kind's letter, `-`, and twelve hex digits of a hash of SRC. It stays
/// the same while the source's key does. (Some keys are a session's word, a package's ids: twelve digits put finding
/// another key of the same id out of reach, and two that meet all the same are both kept: `put_unit`.)
pub fn id_of(kind: Kind, src: &str) -> String {
    format!("{}-{}", kind.letter(), &sha1_hex(src)[..12])
}

/// Whether S has the shape of an id of the index (not a turn of the conversation: `open::turn_of` reads those): the
/// kind's letter, `-`, twelve hex digits (eight, of a note written before ids had twelve), and `-` with a number
/// when it is the second of its id (`put_unit`).
pub fn an_id(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() < 10
        || b[1] != b'-'
        || !Kind::of_letter(b[0] as char).is_some_and(|k| k != Kind::Talk)
    {
        return false;
    }
    let rest = &s[2..];
    let (hex, more) = match rest.split_once('-') {
        Some((hex, more)) => (hex, Some(more)),
        None => (rest, None),
    };
    matches!(hex.len(), 8 | 12)
        && hex
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        && more.is_none_or(|m| {
            (1..=2).contains(&m.len())
                && m.bytes().all(|c| c.is_ascii_digit())
                && !m.starts_with('0')
        })
}

/// One line of text: no character a terminal would obey, white space however much as one space, cut to MOST
/// characters.
pub fn one_line(s: &str, most: usize) -> String {
    let seen: String = s
        .chars()
        .filter(|c| !sturnus_base::text::unseen(*c))
        .collect();
    sturnus_store::line(&seen, most)
}

/// A whole text: lines kept, every other character a terminal would obey taken out, white space at the ends taken
/// off, cut to MOST characters.
pub fn plain_text(s: &str, most: usize) -> String {
    let kept: String = s
        .chars()
        .filter(|c| {
            (*c == '\n' || *c == '\t' || !c.is_control()) && !sturnus_base::text::unseen(*c)
        })
        .collect();
    sturnus_base::py_slice(kept.trim(), 0, most).to_string()
}

/// An item of the index.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub id: String,
    pub kind: Kind,
    /// The matter's id as it was found when the source was read; '' for none.
    pub matter: String,
    pub at: f64,
    /// Who wrote it, in a short phrase (`sources::BY`).
    pub by: String,
    pub line: String,
    pub text: String,
    pub src: String,
}

impl Item {
    /// An item of KIND from SRC, its line and text made as the index keeps them (LINE: the line a hit shows; '' for
    /// the text's first words): plain, cut, what looks like a secret hidden in them and in who wrote it.
    pub fn new(
        kind: Kind,
        src: &str,
        matter: &str,
        at: f64,
        by: &str,
        line: &str,
        text: &str,
    ) -> Item {
        let text = shown_text(text, TEXT_MOST);
        let line = if line.trim().is_empty() {
            one_line(&text, LINE_MOST)
        } else {
            shown_line(line, LINE_MOST)
        };
        Item {
            id: id_of(kind, src),
            kind,
            matter: matter.to_string(),
            at: if at.is_finite() { at } else { 0.0 },
            by: shown_line(by, 120),
            line,
            text,
            src: src.to_string(),
        }
    }

    pub fn of_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Item> {
        let kind: String = r.get("kind")?;
        Ok(Item {
            id: r.get("id")?,
            kind: Kind::of_word(&kind).unwrap_or(Kind::Work),
            matter: r.get("matter")?,
            at: r.get("at")?,
            by: r.get("by")?,
            line: r.get("line")?,
            text: r.get("text")?,
            src: r.get("src")?,
        })
    }
}

/// What a pass did: the sources it read (their stamp had moved), the units it indexed anew, the rows that made, and
/// whether it left work for the next pass.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Passed {
    pub read: Vec<&'static str>,
    pub units: usize,
    pub rows: usize,
    pub more: bool,
}

/// What was indexed of the source NAME: each unit's stamp, and the source's own as `@NAME`.
fn seen(c: &Connection, name: &str) -> anyhow::Result<HashMap<String, String>> {
    let mut st = c.prepare(
        "SELECT unit, stamp FROM know_from WHERE unit = ?1 OR substr(unit, 1, length(?2)) = ?2",
    )?;
    let got = st.query_map(params![format!("@{name}"), format!("{name}:")], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    Ok(got.collect::<rusqlite::Result<HashMap<_, _>>>()?)
}

/// The two tables agree: the rows there are, are the rows `know_from` says were written. When they do not (the
/// index was dropped, or written by hand), both are emptied and the pass makes them again.
fn agree(book: &Book) -> anyhow::Result<bool> {
    let counts = |c: &Connection| -> anyhow::Result<(i64, i64)> {
        Ok((
            c.query_row("SELECT COUNT(*) FROM know", [], |r| r.get(0))?,
            c.query_row("SELECT COALESCE(SUM(n), 0) FROM know_from", [], |r| {
                r.get(0)
            })?,
        ))
    };
    // (read first: a pass that finds them agreeing, as nearly every pass does, takes no lock of the record)
    let (rows, said) = book.read(counts)?;
    if rows == said {
        return Ok(true);
    }
    book.tx(|c| {
        let (rows, said) = counts(c)?;
        if rows != said {
            c.execute("DELETE FROM know", [])?;
            c.execute("DELETE FROM know_from", [])?;
        }
        Ok(rows == said)
    })
}

/// The index made as this program makes it (`MADE`): when its rows were made another way, both tables are emptied
/// and marked, and the passes make them again.
fn made_so(book: &Book) -> anyhow::Result<()> {
    let made = |c: &Connection| -> anyhow::Result<Option<String>> {
        Ok(c.query_row(
            "SELECT stamp FROM know_from WHERE unit = '@made'",
            [],
            |r| r.get(0),
        )
        .optional()?)
    };
    if book.read(made)?.as_deref() == Some(MADE) {
        return Ok(());
    }
    book.tx(|c| {
        if made(c)?.as_deref() != Some(MADE) {
            c.execute("DELETE FROM know", [])?;
            c.execute("DELETE FROM know_from", [])?;
            c.execute(
                "INSERT INTO know_from (unit, stamp, n, at) VALUES ('@made', ?, 0, 0)",
                [MADE],
            )?;
        }
        Ok(())
    })
}

/// Items of one id kept at most (`ID`, `ID-2`, … `ID-99`): past that, an item is left out, and the counts stay true.
pub const SAME_ID_MOST: usize = 99;

/// One unit's rows and stamp written in place of what it had, inside a change already begun: how many rows that made.
/// (The pass writes so, and a learned note is written so the moment it is written or changed: `learn`.)
pub fn put_unit(
    c: &Connection,
    unit: &str,
    stamp: &str,
    items: &[Item],
    now: f64,
) -> rusqlite::Result<usize> {
    c.execute("DELETE FROM know WHERE unit = ?", [unit])?;
    let mut n = 0;
    for x in items {
        // (an id that another item of the index has already (two keys of one hash, or a key made to have it) is not
        // taken from that one, nor is this one left out: it is kept as the second of the id, `ID-2`, and so on)
        for i in 1..=SAME_ID_MOST {
            let id = if i == 1 {
                x.id.clone()
            } else {
                format!("{}-{i}", x.id)
            };
            let put = c.execute(
                "INSERT OR IGNORE INTO know (id, kind, matter, at, by, line, text, src, unit) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    id,
                    x.kind.word(),
                    x.matter,
                    x.at,
                    x.by,
                    x.line,
                    x.text,
                    x.src,
                    unit
                ],
            )?;
            if put > 0 {
                n += put;
                break;
            }
        }
    }
    c.execute(
        "INSERT INTO know_from (unit, stamp, n, at) VALUES (?, ?, ?, ?) \
         ON CONFLICT (unit) DO UPDATE SET stamp = excluded.stamp, n = excluded.n, at = excluded.at",
        params![unit, stamp, n as i64, now],
    )?;
    Ok(n)
}

/// A unit's rows and stamp written in place of what it had; the units gone taken out; the source's own stamp kept
/// when it was read through. One change.
fn write(
    book: &Book,
    name: &str,
    done: &[(String, String, Vec<Item>)],
    gone: &[String],
    whole: Option<&str>,
    now: f64,
) -> anyhow::Result<usize> {
    book.tx(|c| {
        for unit in gone {
            c.execute("DELETE FROM know WHERE unit = ?", [unit])?;
            c.execute("DELETE FROM know_from WHERE unit = ?", [unit])?;
        }
        let mut rows = 0;
        for (unit, stamp, items) in done {
            rows += put_unit(c, unit, stamp, items, now)?;
        }
        if let Some(stamp) = whole {
            c.execute(
                "INSERT INTO know_from (unit, stamp, n, at) VALUES (?, ?, 0, ?) \
                 ON CONFLICT (unit) DO UPDATE SET stamp = excluded.stamp, at = excluded.at",
                params![format!("@{name}"), stamp, now],
            )?;
        }
        Ok(rows)
    })
}

impl Know {
    /// One pass over the sources: what changed since the last is indexed anew, as much as a pass does. A source that
    /// cannot be read is said in the log and passed over; the others are read all the same.
    pub fn pass(&self) -> anyhow::Result<Passed> {
        // (made again where they were dropped; looked for first, so that a pass takes no lock for it)
        let there: i64 = self.book.read(|c| {
            Ok(c.query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('know', 'know_from')",
                [],
                |r| r.get(0),
            )?)
        })?;
        if there < 2 {
            make_tables(&self.book)?;
        }
        made_so(&self.book)?;
        agree(&self.book)?;
        let mut passed = Passed::default();
        let mut budget = UNITS_A_PASS;
        for mut s in sources::all() {
            if budget == 0 {
                passed.more = true;
                break;
            }
            // (a learned note is put in the index as it is written: while a pass reads the notes, none is changed, so
            // that what the pass writes back is never a note as it was before)
            let _held = (s.name() == "learned").then(|| super::lock(&self.learning));
            if let Err(e) = self.read_source(s.as_mut(), &mut budget, &mut passed) {
                tracing::warn!("know: the source {} could not be read: {e:#}", s.name());
            }
        }
        Ok(passed)
    }

    fn read_source(
        &self,
        s: &mut dyn Source,
        budget: &mut usize,
        passed: &mut Passed,
    ) -> anyhow::Result<()> {
        let name = s.name();
        let seen = self.book.read(|c| seen(c, name))?;
        let Some(stamp) = s.stamp(self)? else {
            // (the source is not there at all: what came of it goes)
            let gone: Vec<String> = seen
                .keys()
                .filter(|u| !u.starts_with('@'))
                .cloned()
                .collect();
            if !seen.is_empty() {
                write(&self.book, name, &[], &gone, None, self.now())?;
                self.book.tx(|c| {
                    c.execute("DELETE FROM know_from WHERE unit = ?", [format!("@{name}")])?;
                    Ok(())
                })?;
            }
            return Ok(());
        };
        if seen.get(&format!("@{name}")) == Some(&stamp) {
            return Ok(());
        }
        passed.read.push(name);
        let units = s.units(self)?;
        let now_has: std::collections::HashSet<&str> =
            units.iter().map(|(u, _)| u.as_str()).collect();
        let gone: Vec<String> = seen
            .keys()
            .filter(|u| !u.starts_with('@') && !now_has.contains(u.as_str()))
            .cloned()
            .collect();
        let changed: Vec<&(String, String)> = units
            .iter()
            .filter(|(u, st)| seen.get(u) != Some(st))
            .collect();
        let take = changed.len().min(*budget);
        let mut done = Vec::with_capacity(take);
        for (unit, st) in changed.iter().take(take) {
            // (a unit that cannot be read is kept as holding nothing, at its stamp: the rest of the source is read)
            let items = s.rows(self, unit).unwrap_or_else(|e| {
                tracing::warn!("know: {unit} could not be read: {e:#}");
                vec![]
            });
            done.push((unit.clone(), st.clone(), items));
        }
        let whole = take == changed.len();
        passed.rows += write(
            &self.book,
            name,
            &done,
            &gone,
            whole.then_some(stamp.as_str()),
            self.now(),
        )?;
        passed.units += take;
        *budget -= take;
        if !whole {
            passed.more = true;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_terminal_obeys_and_what_shows_nothing_are_taken_out() {
        // (a colour loses its escape and stays as text; a turned reading order, a tag, a joiner go)
        assert_eq!(
            plain_text("a\u{202e}b\u{1b}[31mc\r\n\td\u{e0041}", 100),
            "ab[31mc\n\td"
        );
        assert_eq!(one_line("a\u{200f}b\u{feff}  c", 10), "ab c");
    }
}
