//! The record of publish, in the sessions' record (tables beginning `pb_`).
//!
//! - `pb_pieces`: a piece: its id (`p-` and ten hex digits), its matter, its title, what is to be said (`say`, the
//!   brief of it), the address the posts point to (`link`), the matter's files chosen for it (their ids as
//!   「页面和文件」 keeps them, a JSON list), who made it (a session's name; '' the person), when it was made and last
//!   changed, its state (`open`, `done`, `dropped`), and for a piece whose link is a repository on GitHub when its
//!   stars were last read and what failed then.
//! - `pb_versions`: a version: the piece and the platform, its fields (`title`, `text`, `summary`, `where_`, `tags`
//!   and `files` as JSON lists), its language, its state, who wrote it last (`@model`, a session's name, '' the
//!   person), when, what the deck says of it (`note` in Chinese, `note_en`), the session filling it (`filler`, its
//!   kept id), and what a session said its post's address is (`proposed`, by whom, when: a proposal only). One live
//!   version (not `dropped`) per piece and platform.
//! - `pb_posts`: a version that was sent: its address, its id there, when, when its numbers were last read and what
//!   failed then, who said it was sent ('' the person).
//! - `pb_stats`: numbers: of a post (by its version's id) or of a piece (its stars), the day (days since 1970, UTC),
//!   the name (`points`, `comments`, `views`, `likes`, `stars`, …), the value, by whom (`fetched` or `hand`), when.
//!   One row per thing, day and name: a later reading of the same day replaces it.
//! - `pb_accounts`: which account the person posts as on a platform, and a note.
//! - `pb_asked`: what sessions wrote (pieces, versions), when and by whom: the daily limits count them.

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::Value;
use sturnus_store::Book;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS pb_pieces (id TEXT PRIMARY KEY, matter TEXT NOT NULL, title TEXT NOT NULL,
    say TEXT NOT NULL DEFAULT '', link TEXT NOT NULL DEFAULT '', files TEXT NOT NULL DEFAULT '[]',
    by TEXT NOT NULL DEFAULT '', made REAL NOT NULL, at REAL NOT NULL, state TEXT NOT NULL DEFAULT 'open',
    looked REAL NOT NULL DEFAULT 0, fault TEXT NOT NULL DEFAULT '');
CREATE INDEX IF NOT EXISTS pb_pieces_made ON pb_pieces (made);
CREATE TABLE IF NOT EXISTS pb_versions (id TEXT PRIMARY KEY, piece TEXT NOT NULL, platform TEXT NOT NULL,
    title TEXT NOT NULL DEFAULT '', text TEXT NOT NULL DEFAULT '', summary TEXT NOT NULL DEFAULT '',
    where_ TEXT NOT NULL DEFAULT '', tags TEXT NOT NULL DEFAULT '[]', files TEXT NOT NULL DEFAULT '[]',
    lang TEXT NOT NULL DEFAULT '', state TEXT NOT NULL DEFAULT 'draft', by TEXT NOT NULL DEFAULT '',
    made REAL NOT NULL, at REAL NOT NULL, note TEXT NOT NULL DEFAULT '', note_en TEXT NOT NULL DEFAULT '',
    filler TEXT NOT NULL DEFAULT '', proposed TEXT NOT NULL DEFAULT '', proposed_by TEXT NOT NULL DEFAULT '',
    proposed_at REAL NOT NULL DEFAULT 0);
CREATE INDEX IF NOT EXISTS pb_versions_piece ON pb_versions (piece);
CREATE UNIQUE INDEX IF NOT EXISTS pb_versions_live ON pb_versions (piece, platform) WHERE state != 'dropped';
CREATE TABLE IF NOT EXISTS pb_posts (version TEXT PRIMARY KEY, url TEXT NOT NULL, pid TEXT NOT NULL DEFAULT '',
    at REAL NOT NULL, looked REAL NOT NULL DEFAULT 0, fault TEXT NOT NULL DEFAULT '', by TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS pb_stats (of TEXT NOT NULL, day INTEGER NOT NULL, name TEXT NOT NULL, value REAL NOT NULL,
    by TEXT NOT NULL, at REAL NOT NULL, PRIMARY KEY (of, day, name));
CREATE TABLE IF NOT EXISTS pb_accounts (platform TEXT PRIMARY KEY, account TEXT NOT NULL DEFAULT '',
    note TEXT NOT NULL DEFAULT '', at REAL NOT NULL);
CREATE TABLE IF NOT EXISTS pb_asked (n INTEGER PRIMARY KEY AUTOINCREMENT, at REAL NOT NULL, kind TEXT NOT NULL,
    by TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS pb_asked_at ON pb_asked (at);
";

/// Who wrote a version the model drafted.
pub const BY_MODEL: &str = "@model";

/// How long a row of `pb_asked` is kept (the daily limits look a day back).
const ASKED_KEPT: f64 = 3.0 * 86400.0;

/// The tables made in the record where they are not yet.
pub fn make_tables(book: &Book) -> anyhow::Result<()> {
    book.tx(|c| Ok(c.execute_batch(SCHEMA)?))
}

fn list_of(text: &str) -> Vec<String> {
    serde_json::from_str::<Vec<Value>>(text)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}

fn text_of(list: &[String]) -> String {
    serde_json::to_string(list).unwrap_or_else(|_| "[]".into())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Piece {
    pub id: String,
    pub matter: String,
    pub title: String,
    pub say: String,
    pub link: String,
    pub files: Vec<String>,
    pub by: String,
    pub made: f64,
    pub at: f64,
    pub state: String,
    pub looked: f64,
    pub fault: String,
}

impl Piece {
    fn of(r: &Row<'_>) -> rusqlite::Result<Piece> {
        Ok(Piece {
            id: r.get("id")?,
            matter: r.get("matter")?,
            title: r.get("title")?,
            say: r.get("say")?,
            link: r.get("link")?,
            files: list_of(&r.get::<_, String>("files")?),
            by: r.get("by")?,
            made: r.get("made")?,
            at: r.get("at")?,
            state: r.get("state")?,
            looked: r.get("looked")?,
            fault: r.get("fault")?,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Version {
    pub id: String,
    pub piece: String,
    pub platform: String,
    pub title: String,
    pub text: String,
    pub summary: String,
    pub place: String,
    pub tags: Vec<String>,
    pub files: Vec<String>,
    pub lang: String,
    pub state: String,
    pub by: String,
    pub made: f64,
    pub at: f64,
    pub note: String,
    pub note_en: String,
    pub filler: String,
    pub proposed: String,
    pub proposed_by: String,
    pub proposed_at: f64,
}

impl Version {
    fn of(r: &Row<'_>) -> rusqlite::Result<Version> {
        Ok(Version {
            id: r.get("id")?,
            piece: r.get("piece")?,
            platform: r.get("platform")?,
            title: r.get("title")?,
            text: r.get("text")?,
            summary: r.get("summary")?,
            place: r.get("where_")?,
            tags: list_of(&r.get::<_, String>("tags")?),
            files: list_of(&r.get::<_, String>("files")?),
            lang: r.get("lang")?,
            state: r.get("state")?,
            by: r.get("by")?,
            made: r.get("made")?,
            at: r.get("at")?,
            note: r.get("note")?,
            note_en: r.get("note_en")?,
            filler: r.get("filler")?,
            proposed: r.get("proposed")?,
            proposed_by: r.get("proposed_by")?,
            proposed_at: r.get("proposed_at")?,
        })
    }

    /// Whether nothing is written in it yet: its files aside, which a new version takes from its piece.
    pub fn empty(&self) -> bool {
        self.title.is_empty()
            && self.text.is_empty()
            && self.summary.is_empty()
            && self.place.is_empty()
            && self.tags.is_empty()
    }

    /// Whether nobody has done anything with it since it was made: empty, with the files a new one gets. One the person
    /// chose the pictures of, and wrote nothing in, is theirs by then.
    pub fn untouched(&self) -> bool {
        self.empty() && self.at == self.made
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Post {
    pub version: String,
    pub url: String,
    pub pid: String,
    pub at: f64,
    pub looked: f64,
    pub fault: String,
    pub by: String,
}

impl Post {
    fn of(r: &Row<'_>) -> rusqlite::Result<Post> {
        Ok(Post {
            version: r.get("version")?,
            url: r.get("url")?,
            pid: r.get("pid")?,
            at: r.get("at")?,
            looked: r.get("looked")?,
            fault: r.get("fault")?,
            by: r.get("by")?,
        })
    }
}

/// A number kept: of what, the day, the name, the value, by whom, when.
#[derive(Clone, Debug, PartialEq)]
pub struct Stat {
    pub of: String,
    pub day: i64,
    pub name: String,
    pub value: f64,
    pub by: String,
    pub at: f64,
}

// ---------- pieces ----------
//
// (a row is never written back whole from what was read before: a new piece is inserted, never over another; a
// change is an UPDATE of the columns the act changes, of the row as it is in the same transaction. When a piece was
// last looked at and what failed then are the loop's alone: `piece_looked`)

/// A new piece, put into the record: never over another (an id that is there already is an error).
pub fn piece_insert(c: &Connection, p: &Piece) -> anyhow::Result<()> {
    c.execute(
        "INSERT INTO pb_pieces (id, matter, title, say, link, files, by, made, at, state, looked, fault)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            p.id,
            p.matter,
            p.title,
            p.say,
            p.link,
            text_of(&p.files),
            p.by,
            p.made,
            p.at,
            p.state,
            p.looked,
            p.fault
        ],
    )?;
    Ok(())
}

/// What the person changes of a piece (its title, what it says, its link, its files, its state, when), written by its
/// own id onto the row as it is: the row as it was read **in the same transaction** and changed there. Whether there
/// was such a row.
pub fn piece_update(c: &Connection, p: &Piece) -> anyhow::Result<bool> {
    let n = c.execute(
        "UPDATE pb_pieces SET title = ?, say = ?, link = ?, files = ?, state = ?, at = ? WHERE id = ?",
        params![
            p.title,
            p.say,
            p.link,
            text_of(&p.files),
            p.state,
            p.at,
            p.id
        ],
    )?;
    Ok(n == 1)
}

pub fn piece_get(c: &Connection, id: &str) -> anyhow::Result<Option<Piece>> {
    Ok(
        c.query_row("SELECT * FROM pb_pieces WHERE id = ?", [id], Piece::of)
            .optional()?,
    )
}

/// Every piece, the newest first.
pub fn pieces(c: &Connection) -> anyhow::Result<Vec<Piece>> {
    let mut st = c.prepare("SELECT * FROM pb_pieces ORDER BY made DESC, id")?;
    let got = st
        .query_map([], Piece::of)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(got)
}

pub fn pieces_count(c: &Connection) -> anyhow::Result<i64> {
    Ok(c.query_row("SELECT COUNT(*) FROM pb_pieces", [], |r| r.get(0))?)
}

/// The ids of the pieces of MATTER ('' every matter's), the newest first (as `pieces` orders them), and when BEFORE
/// names a piece, only those after it in that order: older, or as old with a greater id.
pub fn piece_ids(
    c: &Connection,
    matter: &str,
    before: Option<&Piece>,
) -> anyhow::Result<Vec<String>> {
    let (made, id) = before.map_or((f64::MAX, ""), |p| (p.made, p.id.as_str()));
    let mut st = c.prepare(
        "SELECT id FROM pb_pieces WHERE (?1 = '' OR matter = ?1) AND (made < ?2 OR (made = ?2 AND id > ?3))
         ORDER BY made DESC, id",
    )?;
    let got = st
        .query_map(params![matter, made, id], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(got)
}

/// How many pieces (not dropped) each matter has: (matter, count).
pub fn pieces_by_matter(c: &Connection) -> anyhow::Result<Vec<(String, i64)>> {
    let mut st = c.prepare(
        "SELECT matter, COUNT(*) FROM pb_pieces WHERE state != 'dropped' GROUP BY matter ORDER BY matter",
    )?;
    let got = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(got)
}

// ---------- versions ----------

/// A new version, put into the record: never over another (one live version a piece and platform: a second is an
/// error, which the caller has looked for in the same transaction).
pub fn version_insert(c: &Connection, v: &Version) -> anyhow::Result<()> {
    c.execute(
        "INSERT INTO pb_versions (id, piece, platform, title, text, summary, where_, tags, files, lang, state, by, made,
            at, note, note_en, filler, proposed, proposed_by, proposed_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            v.id,
            v.piece,
            v.platform,
            v.title,
            v.text,
            v.summary,
            v.place,
            text_of(&v.tags),
            text_of(&v.files),
            v.lang,
            v.state,
            v.by,
            v.made,
            v.at,
            v.note,
            v.note_en,
            v.filler,
            v.proposed,
            v.proposed_by,
            v.proposed_at
        ],
    )?;
    Ok(())
}

/// A version written back by its own id: the row as it was read **in the same transaction** and changed there (its
/// piece and platform are not changed). A version that is neither `ready` nor `filling` keeps no proposal: what a
/// session said of the post of a version is of that version as it was final, and goes when it is no longer so. Whether
/// there was such a row.
pub fn version_update(c: &Connection, v: &Version) -> anyhow::Result<bool> {
    let proposal = matches!(v.state.as_str(), "ready" | "filling");
    let (proposed, proposed_by, proposed_at) = if proposal {
        (v.proposed.as_str(), v.proposed_by.as_str(), v.proposed_at)
    } else {
        ("", "", 0.0)
    };
    let n = c.execute(
        "UPDATE pb_versions SET title = ?, text = ?, summary = ?, where_ = ?, tags = ?, files = ?, lang = ?, state = ?,
            by = ?, made = ?, at = ?, note = ?, note_en = ?, filler = ?, proposed = ?, proposed_by = ?, proposed_at = ?
         WHERE id = ?",
        params![
            v.title,
            v.text,
            v.summary,
            v.place,
            text_of(&v.tags),
            text_of(&v.files),
            v.lang,
            v.state,
            v.by,
            v.made,
            v.at,
            v.note,
            v.note_en,
            v.filler,
            proposed,
            proposed_by,
            proposed_at,
            v.id
        ],
    )?;
    Ok(n == 1)
}

/// What a session says of a version's post (URL, by BY, at AT), or nothing ('' and 0): the proposal's own columns, on
/// the row as it is now, and only while it is `ready` or `filling`. Whether it was written.
pub fn version_propose(
    c: &Connection,
    id: &str,
    url: &str,
    by: &str,
    at: f64,
) -> anyhow::Result<bool> {
    let n = c.execute(
        "UPDATE pb_versions SET proposed = ?, proposed_by = ?, proposed_at = ?
         WHERE id = ? AND state IN ('ready', 'filling')",
        params![url, by, at, id],
    )?;
    Ok(n == 1)
}

pub fn version_get(c: &Connection, id: &str) -> anyhow::Result<Option<Version>> {
    Ok(
        c.query_row("SELECT * FROM pb_versions WHERE id = ?", [id], Version::of)
            .optional()?,
    )
}

/// The live version of PIECE for PLATFORM (not dropped).
pub fn version_live(
    c: &Connection,
    piece: &str,
    platform: &str,
) -> anyhow::Result<Option<Version>> {
    Ok(c.query_row(
        "SELECT * FROM pb_versions WHERE piece = ? AND platform = ? AND state != 'dropped'",
        [piece, platform],
        Version::of,
    )
    .optional()?)
}

/// The live versions of PIECE, as they were made.
pub fn versions_of(c: &Connection, piece: &str) -> anyhow::Result<Vec<Version>> {
    let mut st = c.prepare(
        "SELECT * FROM pb_versions WHERE piece = ? AND state != 'dropped' ORDER BY made, id",
    )?;
    let got = st
        .query_map([piece], Version::of)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(got)
}

// ---------- posts and numbers ----------

/// A new post, put into the record in the transaction that made its version `posted` (read there): whatever was left
/// of an earlier post of the version (none, while the record is whole: `unposted` takes it away with its numbers) is
/// taken away first, its numbers with it; never a row written back from an earlier read.
pub fn post_insert(c: &Connection, p: &Post) -> anyhow::Result<()> {
    post_drop(c, &p.version)?;
    c.execute(
        "INSERT INTO pb_posts (version, url, pid, at, looked, fault, by) VALUES (?, ?, ?, ?, ?, ?, ?)",
        params![p.version, p.url, p.pid, p.at, p.looked, p.fault, p.by],
    )?;
    Ok(())
}

pub fn post_get(c: &Connection, version: &str) -> anyhow::Result<Option<Post>> {
    Ok(c.query_row(
        "SELECT * FROM pb_posts WHERE version = ?",
        [version],
        Post::of,
    )
    .optional()?)
}

/// A post taken back (the person said it was not sent): its numbers with it.
pub fn post_drop(c: &Connection, version: &str) -> anyhow::Result<()> {
    c.execute("DELETE FROM pb_posts WHERE version = ?", [version])?;
    c.execute("DELETE FROM pb_stats WHERE of = ?", [version])?;
    Ok(())
}

/// Every post, the newest first.
pub fn posts(c: &Connection) -> anyhow::Result<Vec<Post>> {
    let mut st = c.prepare("SELECT * FROM pb_posts ORDER BY at DESC, version")?;
    let got = st
        .query_map([], Post::of)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(got)
}

/// A post as 跟踪 lists it: the post, its version's platform, its piece, the piece's title and matter.
#[derive(Clone, Debug, PartialEq)]
pub struct PostRow {
    pub post: Post,
    pub platform: String,
    pub piece: String,
    pub title: String,
    pub matter: String,
}

/// Every post of a version that is `posted`, the newest first, with what 跟踪 says of it (never a version's texts).
pub fn post_rows(c: &Connection) -> anyhow::Result<Vec<PostRow>> {
    let mut st = c.prepare(
        "SELECT s.version, s.url, s.pid, s.at, s.looked, s.fault, s.by, v.platform, v.piece, p.title, p.matter
         FROM pb_posts s JOIN pb_versions v ON v.id = s.version JOIN pb_pieces p ON p.id = v.piece
         WHERE v.state = 'posted' ORDER BY s.at DESC, s.version",
    )?;
    let got = st
        .query_map([], |r| {
            Ok(PostRow {
                post: Post {
                    version: r.get(0)?,
                    url: r.get(1)?,
                    pid: r.get(2)?,
                    at: r.get(3)?,
                    looked: r.get(4)?,
                    fault: r.get(5)?,
                    by: r.get(6)?,
                },
                platform: r.get(7)?,
                piece: r.get(8)?,
                title: r.get(9)?,
                matter: r.get(10)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(got)
}

/// The pieces whose link is a repository on GitHub (their stars are read), the newest first.
pub fn star_pieces(c: &Connection) -> anyhow::Result<Vec<Piece>> {
    let mut st = c.prepare(
        "SELECT * FROM pb_pieces WHERE link LIKE 'https://github.com/%' ORDER BY made DESC, id",
    )?;
    let got = st
        .query_map([], Piece::of)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(got)
}

/// How many posts each matter's pieces have: (matter, count).
pub fn posts_by_matter(c: &Connection) -> anyhow::Result<Vec<(String, i64)>> {
    let mut st = c.prepare(
        "SELECT p.matter, COUNT(*) FROM pb_posts s JOIN pb_versions v ON v.id = s.version
         JOIN pb_pieces p ON p.id = v.piece WHERE v.state = 'posted' GROUP BY p.matter",
    )?;
    let got = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(got)
}

/// When a post's numbers were last read, and what failed then ('' nothing).
pub fn post_looked(c: &Connection, version: &str, at: f64, fault: &str) -> anyhow::Result<()> {
    c.execute(
        "UPDATE pb_posts SET looked = ?, fault = ? WHERE version = ?",
        params![at, fault, version],
    )?;
    Ok(())
}

pub fn piece_looked(c: &Connection, piece: &str, at: f64, fault: &str) -> anyhow::Result<()> {
    c.execute(
        "UPDATE pb_pieces SET looked = ?, fault = ? WHERE id = ?",
        params![at, fault, piece],
    )?;
    Ok(())
}

/// A number kept for its thing, day and name: a later one of the same day replaces it.
pub fn stat_put(c: &Connection, s: &Stat) -> anyhow::Result<()> {
    c.execute(
        "INSERT OR REPLACE INTO pb_stats (of, day, name, value, by, at) VALUES (?, ?, ?, ?, ?, ?)",
        params![s.of, s.day, s.name, s.value, s.by, s.at],
    )?;
    Ok(())
}

/// Every number from the day SINCE on, by thing, day and name: read at once for many things.
pub fn stats_since(c: &Connection, since: i64) -> anyhow::Result<Vec<Stat>> {
    let mut st = c.prepare("SELECT * FROM pb_stats WHERE day >= ? ORDER BY of, day, name")?;
    let got = st
        .query_map([since], |r| {
            Ok(Stat {
                of: r.get("of")?,
                day: r.get("day")?,
                name: r.get("name")?,
                value: r.get("value")?,
                by: r.get("by")?,
                at: r.get("at")?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(got)
}

/// The numbers of OF from the day SINCE on, by day and name.
pub fn stats_of(c: &Connection, of: &str, since: i64) -> anyhow::Result<Vec<Stat>> {
    let mut st =
        c.prepare("SELECT * FROM pb_stats WHERE of = ? AND day >= ? ORDER BY day, name")?;
    let got = st
        .query_map(params![of, since], |r| {
            Ok(Stat {
                of: r.get("of")?,
                day: r.get("day")?,
                name: r.get("name")?,
                value: r.get("value")?,
                by: r.get("by")?,
                at: r.get("at")?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(got)
}

// ---------- accounts ----------

/// The account the person posts as on PLATFORM, and the note when NOTE is given: the columns named, on the row as it
/// is (a note not given stays).
pub fn account_put(
    c: &Connection,
    platform: &str,
    account: &str,
    note: Option<&str>,
    at: f64,
) -> anyhow::Result<()> {
    c.execute(
        "INSERT INTO pb_accounts (platform, account, note, at) VALUES (?1, ?2, COALESCE(?3, ''), ?4)
         ON CONFLICT (platform) DO UPDATE SET account = excluded.account, at = excluded.at,
             note = CASE WHEN ?3 IS NULL THEN pb_accounts.note ELSE excluded.note END",
        params![platform, account, note, at],
    )?;
    Ok(())
}

/// Every account line: (platform, account, note, when).
pub fn accounts(c: &Connection) -> anyhow::Result<Vec<(String, String, String, f64)>> {
    let mut st =
        c.prepare("SELECT platform, account, note, at FROM pb_accounts ORDER BY platform")?;
    let got = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(got)
}

// ---------- what sessions wrote ----------

/// What a session wrote (KIND: `piece` or `version`), counted for the daily limits; old rows let go.
pub fn asked_add(c: &Connection, kind: &str, by: &str, at: f64) -> anyhow::Result<()> {
    c.execute(
        "INSERT INTO pb_asked (at, kind, by) VALUES (?, ?, ?)",
        params![at, kind, by],
    )?;
    c.execute("DELETE FROM pb_asked WHERE at < ?", [at - ASKED_KEPT])?;
    Ok(())
}

/// How many of KIND all sessions wrote since SINCE.
pub fn asked_since(c: &Connection, kind: &str, since: f64) -> anyhow::Result<i64> {
    Ok(c.query_row(
        "SELECT COUNT(*) FROM pb_asked WHERE kind = ? AND at >= ?",
        params![kind, since],
        |r| r.get(0),
    )?)
}
