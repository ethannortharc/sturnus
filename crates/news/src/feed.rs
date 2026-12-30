//! Fixed sources (`docs/design/briefs/80-news-sources.md`): the feeds a topic names, read on every run.
//!
//! - What is read: RSS 2.0, RSS 1.0 and Atom (`read`), by a small reader of its own: tags with their attributes, text,
//!   CDATA; comments, processing instructions and a DTD are skipped, and nothing a DTD declares is ever expanded. It
//!   goes once through the text and reads what is there of a feed that is cut or badly closed.
//! - It is fetched as a page is (`fetch::Pages::get`: public addresses only, every redirect judged, the same seconds),
//!   `FEED_MOST` bytes at most.
//! - What a feed says is material, as what a search found is: each text one bounded line without markup, each link a
//!   whole http(s) address.
//! - `News::feed_look`: what an address the person typed holds, before it is kept with a topic: the feed itself, the one
//!   an ordinary page names, or one at a usual path of its site.

use std::collections::HashMap;

use super::fetch::{self, Fail, Pages};
use super::letter;
use super::search::{self, Find};
use super::{News, Why, why};

/// Bytes read of a feed at most (what lies beyond is not read); entries read of one at most.
pub const FEED_MOST: u64 = 3 << 20;
pub const ENTRIES_MOST: usize = 200;
/// Entries without a day that count as new: the first of a feed, which lists the newest first by custom.
pub const UNDATED_MOST: usize = 10;
/// What is asked for.
const ACCEPT: &str = "application/rss+xml,application/atom+xml,application/xml;q=0.9,text/xml;q=0.9,text/html;q=0.6,*/*;q=0.5";
/// Where a site's feed usually is, tried where its page names none.
const USUAL: [&str; 4] = ["/feed", "/rss.xml", "/atom.xml", "/index.xml"];

/// One entry of a feed: its title, its link, what it says of itself, and when it came out (seconds; None: not said).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub title: String,
    pub url: String,
    pub text: String,
    pub at: Option<f64>,
}

/// A feed read: its own name, and its entries in its own order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Feed {
    pub name: String,
    /// Where it was read, the redirections followed.
    pub at: String,
    pub entries: Vec<Entry>,
}

/// Why a body is no feed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fault {
    /// A page (HTML), not a feed.
    Page,
    /// Written in an encoding this program does not read.
    Encoding,
    /// Anything else.
    Other,
}

// ---------- the text of a body ----------

/// The characters Windows-1252 has where Latin-1 has control characters (0x80 to 0x9F; those it has none for: U+FFFD).
const CP1252: [u16; 32] = [
    0x20AC, 0xFFFD, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039,
    0x0152, 0xFFFD, 0x017D, 0xFFFD, 0xFFFD, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0xFFFD, 0x017E, 0x0178,
];

/// The text of a feed's BODY: by its byte order mark, else by what its first line says it is written in (UTF-8 where
/// it says nothing). None: an encoding not read here.
fn text(body: &[u8]) -> Option<String> {
    let wide = |big: bool| {
        let units: Vec<u16> = body[2..]
            .chunks_exact(2)
            .map(|c| {
                if big {
                    u16::from_be_bytes([c[0], c[1]])
                } else {
                    u16::from_le_bytes([c[0], c[1]])
                }
            })
            .collect();
        String::from_utf16_lossy(&units)
    };
    if let Some(rest) = body.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return Some(String::from_utf8_lossy(rest).into_owned());
    }
    if body.starts_with(&[0xFF, 0xFE]) {
        return Some(wide(false));
    }
    if body.starts_with(&[0xFE, 0xFF]) {
        return Some(wide(true));
    }
    let head = String::from_utf8_lossy(&body[..body.len().min(200)]).to_ascii_lowercase();
    let named = head
        .trim_start()
        .strip_prefix("<?xml")
        .and_then(|h| h.split("?>").next())
        .and_then(|h| {
            fetch::attributes(h)
                .into_iter()
                .find(|(k, _)| k == "encoding")
        })
        .map(|(_, v)| v.trim().to_string())
        .unwrap_or_default();
    match named.as_str() {
        "" | "utf-8" | "utf8" | "us-ascii" | "ascii" => {
            Some(String::from_utf8_lossy(body).into_owned())
        }
        "iso-8859-1" | "latin1" | "latin-1" | "windows-1252" | "cp1252" => Some(
            body.iter()
                .map(|b| match b {
                    0x80..=0x9F => char::from_u32(u32::from(CP1252[usize::from(b - 0x80)]))
                        .unwrap_or(char::REPLACEMENT_CHARACTER),
                    b => char::from(*b),
                })
                .collect(),
        ),
        _ => None,
    }
}

// ---------- the pieces of a feed ----------

/// One piece of a feed's text.
#[derive(Debug, PartialEq)]
enum Piece<'a> {
    /// A tag that opens: its name (as written), what stands after it, and whether it closes itself.
    Open(&'a str, &'a str, bool),
    Close(&'a str),
    /// Text with its character references as written; the text of a CDATA section, which has none.
    Text(&'a str),
    Data(&'a str),
}

/// The pieces of T, one after another: each byte is gone over once, and whatever does not close ends with the text.
struct Pieces<'a> {
    t: &'a str,
    at: usize,
}

impl<'a> Pieces<'a> {
    /// Past the next END, or the end of the text: what stands before it.
    fn until(&mut self, end: &str) -> &'a str {
        let rest = &self.t[self.at..];
        let (part, past) = match rest.find(end) {
            Some(i) => (&rest[..i], i + end.len()),
            None => (rest, rest.len()),
        };
        self.at += past;
        part
    }

    /// Past the `>` that ends a tag (one within quotes ends none): what stands before it.
    fn tag(&mut self) -> &'a str {
        let rest = &self.t[self.at..];
        let mut quote = 0u8;
        for (i, b) in rest.bytes().enumerate() {
            if quote != 0 {
                if b == quote {
                    quote = 0;
                }
            } else if b == b'"' || b == b'\'' {
                quote = b;
            } else if b == b'>' {
                self.at += i + 1;
                return &rest[..i];
            }
        }
        self.at = self.t.len();
        rest
    }
}

impl<'a> Iterator for Pieces<'a> {
    type Item = Piece<'a>;

    fn next(&mut self) -> Option<Piece<'a>> {
        loop {
            let rest = &self.t[self.at..];
            if rest.is_empty() {
                return None;
            }
            if !rest.starts_with('<') {
                let end = rest.find('<').unwrap_or(rest.len());
                self.at += end;
                return Some(Piece::Text(&rest[..end]));
            }
            if rest.starts_with("<!--") {
                self.at += 4;
                self.until("-->");
            } else if rest.starts_with("<![CDATA[") {
                self.at += 9;
                return Some(Piece::Data(self.until("]]>")));
            } else if rest.starts_with("<?") {
                self.at += 2;
                self.until("?>");
            } else if rest.starts_with("<!") {
                // (a DTD, with what it declares between brackets: past all of it)
                let end = rest.find('>').unwrap_or(rest.len());
                if rest[..end].contains('[') {
                    self.until("]");
                }
                self.until(">");
            } else if rest.starts_with("</") {
                self.at += 2;
                return Some(Piece::Close(self.until(">").trim()));
            } else {
                self.at += 1;
                let inner = self.tag();
                let end = inner
                    .find(|c: char| c.is_ascii_whitespace() || c == '/')
                    .unwrap_or(inner.len());
                return Some(Piece::Open(
                    &inner[..end],
                    &inner[end..],
                    inner.ends_with('/'),
                ));
            }
        }
    }
}

// ---------- texts ----------

/// HTML as plain text: what stands within `<script>` and `<style>` left out, every tag a space; character references
/// are left as they are.
fn plain(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut skip = "";
    let mut pieces = Pieces { t: html, at: 0 };
    loop {
        // (a `<` that begins no tag is a character)
        let rest = &html[pieces.at..];
        if let Some(after) = rest.strip_prefix('<') {
            let tag = after
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?'));
            if !tag {
                if skip.is_empty() {
                    out.push('<');
                }
                pieces.at += 1;
                continue;
            }
        }
        let Some(p) = pieces.next() else { return out };
        match p {
            Piece::Open(n, _, empty) => {
                out.push(' ');
                if skip.is_empty() && !empty {
                    skip = ["script", "style"]
                        .into_iter()
                        .find(|s| n.eq_ignore_ascii_case(s))
                        .unwrap_or("");
                }
            }
            Piece::Close(n) => {
                out.push(' ');
                if n.eq_ignore_ascii_case(skip) {
                    skip = "";
                }
            }
            Piece::Text(t) | Piece::Data(t) => {
                if skip.is_empty() {
                    out.push_str(t);
                }
            }
        }
    }
}

/// A time as feeds write it, in seconds: `Tue, 10 Jun 2003 04:00:00 GMT` (the weekday and the seconds may be missing,
/// the year may have two digits, the zone is a name or `+0200`) or `2003-12-13T18:30:02+01:00` (or the day alone, taken
/// at noon). A time without a zone is read as UTC. None for anything else, a zone not known here among it.
pub fn moment(t: &str) -> Option<f64> {
    let t = t.trim();
    if t.len() > 80 || !t.is_ascii() {
        return None;
    }
    let digits = |s: &str, least: usize, most: usize| -> Option<i32> {
        ((least..=most).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse().ok())
            .flatten()
    };
    let clock = |s: &str| -> Option<(i32, i32, i32)> {
        let mut p = s.split(':');
        let (h, m) = (digits(p.next()?, 1, 2)?, digits(p.next()?, 2, 2)?);
        let s = match p.next() {
            Some(s) => digits(s.split(['.', ',']).next()?, 2, 2)?,
            None => 0,
        };
        (h < 24 && m < 60 && s <= 60 && p.next().is_none()).then_some((h, m, s))
    };
    let zone = |z: &str| -> Option<i32> {
        let z = z.to_ascii_uppercase();
        // (`GMT+0800`: by what follows)
        let z = ["GMT", "UTC"]
            .iter()
            .find_map(|n| z.strip_prefix(n))
            .unwrap_or(&z);
        let by = z
            .strip_prefix('+')
            .map(|r| (1, r))
            .or_else(|| z.strip_prefix('-').map(|r| (-1, r)));
        if let Some((sign, r)) = by {
            let r = r.replace(':', "");
            let n = digits(&r, 1, 4).filter(|_| r.len() != 3)?;
            let (h, m) = if r.len() == 4 {
                (n / 100, n % 100)
            } else {
                (n, 0)
            };
            return (h <= 14 && m < 60).then_some(sign * (h * 3600 + m * 60));
        }
        let quarters = match z {
            "" | "Z" | "UT" | "WET" => 0,
            "EST" | "CDT" => -20,
            "EDT" => -16,
            "CST" | "MDT" => -24,
            "MST" | "PDT" => -28,
            "PST" | "AKDT" => -32,
            "AKST" => -36,
            "HST" => -40,
            "BST" | "CET" | "WEST" => 4,
            "CEST" | "EET" | "SAST" => 8,
            "EEST" | "MSK" => 12,
            "IST" => 22,
            "HKT" | "SGT" | "AWST" => 32,
            "JST" | "KST" => 36,
            "AEST" => 40,
            "AEDT" => 44,
            "NZST" => 48,
            "NZDT" => 52,
            _ => return None,
        };
        Some(quarters * 900)
    };
    let made = |y: i32, mo: i32, d: i32, (h, mi, s): (i32, i32, i32), off: i32| -> Option<f64> {
        ((1970..=9999).contains(&y) && (1..=12).contains(&mo) && (1..=31).contains(&d))
            .then(|| (sturnus_base::py::timegm((y, mo, d, h, mi, s)) - i64::from(off)) as f64)
    };
    let b = t.as_bytes();
    if b.len() >= 10 && b[4] == b'-' && b[7] == b'-' {
        let (y, mo, d) = (
            digits(&t[..4], 4, 4)?,
            digits(&t[5..7], 2, 2)?,
            digits(&t[8..10], 2, 2)?,
        );
        let rest = t[10..].trim_start_matches(['T', 't', ' ']);
        if rest.is_empty() {
            return made(y, mo, d, (12, 0, 0), 0);
        }
        let end = rest.find(['Z', 'z', '+', '-', ' ']).unwrap_or(rest.len());
        return made(y, mo, d, clock(&rest[..end])?, zone(rest[end..].trim())?);
    }
    // (the weekday before a comma, or without one: past it)
    let rest = t.split_once(',').map_or(t, |(_, r)| r);
    let mut w = rest.split_ascii_whitespace().peekable();
    if w.peek()
        .is_some_and(|x| x.bytes().all(|b| b.is_ascii_alphabetic()))
    {
        w.next();
    }
    let d = digits(w.next()?, 1, 2)?;
    let mon = w.next()?.get(..3)?.to_ascii_lowercase();
    let mo = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ]
    .iter()
    .position(|m| *m == mon)? as i32
        + 1;
    let year = w.next()?;
    let y = match digits(year, 2, 4)? {
        y if year.len() == 2 && y < 70 => 2000 + y,
        y if year.len() == 2 => 1900 + y,
        y => y,
    };
    let at = match w.next() {
        Some(c) => clock(c)?,
        None => (12, 0, 0),
    };
    made(y, mo, d, at, zone(w.next().unwrap_or(""))?)
}

// ---------- a feed ----------

/// A field gathered as it was written (character references read once), and whether it is HTML (its tags are to be taken
/// out still) or plain text.
#[derive(Default)]
struct Words {
    t: String,
    html: bool,
}

impl Words {
    fn plain(&self) -> String {
        if self.html {
            plain(&self.t)
        } else {
            self.t.clone()
        }
    }
}

/// What an entry is gathered in.
#[derive(Default)]
struct Draft {
    title: Words,
    link: String,
    /// The address the link is read from ('': the feed's own); whether it is known to be a page (one said to be a PDF
    /// gives way to it).
    base: String,
    page: bool,
    guid: String,
    text: Words,
    long: Words,
    /// The days it says: when it came out, the same in Dublin Core's words, and when it was changed.
    out: String,
    issued: String,
    changed: String,
}

impl Draft {
    /// Where the text of the field NAME is gathered; None: a field not read.
    fn slot(&mut self, name: &str) -> Option<&mut String> {
        Some(match name {
            "title" => &mut self.title.t,
            "link" => &mut self.link,
            "guid" => &mut self.guid,
            "description" | "summary" => &mut self.text.t,
            "content" | "content:encoded" => &mut self.long.t,
            "pubdate" | "published" => &mut self.out,
            "dc:date" | "issued" => &mut self.issued,
            "updated" | "modified" => &mut self.changed,
            _ => return None,
        })
    }

    /// The field NAME begins, its text said to be of KIND: a title is plain text where nothing is said, anything longer
    /// HTML (many write it so and say nothing). What stands in XHTML is taken apart with the feed's own tags.
    fn begins(&mut self, name: &str, kind: &str) {
        let html = matches!(kind, "html" | "text/html");
        let plain = matches!(kind, "text" | "text/plain") || kind.contains("xhtml");
        match name {
            "title" => self.title.html = html,
            "description" | "summary" => self.text.html = !plain,
            "content" | "content:encoded" => self.long.html = !plain,
            _ => {}
        }
    }

    /// The entry, its link read from the feed's address BASE where nothing nearer is said; None without a title and a
    /// link.
    fn entry(self, base: &str) -> Option<Entry> {
        let title = fetch::text_of(&self.title.plain(), search::TITLE_MOST);
        // (a guid stands for the link only where it is a whole address)
        let guid = self.guid.trim();
        let link = match self.link.trim() {
            "" if guid.starts_with("http") => guid,
            link => link,
        };
        let base = if self.base.is_empty() {
            base
        } else {
            &self.base
        };
        let url = fetch::joined(base, link).and_then(|u| search::whole_link(&u))?;
        let text = if self.text.t.trim().is_empty() {
            &self.long
        } else {
            &self.text
        };
        (!title.is_empty()).then(|| Entry {
            title,
            url,
            text: fetch::text_of(&text.plain(), search::TEXT_MOST),
            at: [&self.out, &self.issued, &self.changed]
                .into_iter()
                .find_map(|t| moment(t)),
        })
    }
}

/// Characters of a field gathered at most; tags within one another at most (beyond, the rest is not read).
const FIELD_MOST: usize = 20_000;
const DEEP_MOST: usize = 64;

/// A tag that is open: its name as written (small letters) and as it is read here (`own`), the prefixes it declares, and
/// the address the links within it are read from, where it says one (`xml:base`).
struct Tag {
    raw: String,
    name: String,
    spaces: Vec<(String, String)>,
    base: Option<String>,
}

/// The name RAW (small letters) as it is read here: by the namespace its prefix stands for, not by the prefix, which a
/// feed chooses as it likes. ATOM: the feed is an Atom feed, of tags with the prefix ROOT.
fn own(raw: &str, spaces: &[(String, String)], open: &[Tag], atom: bool, root: &str) -> String {
    let (prefix, name) = raw.split_once(':').unwrap_or(("", raw));
    let space = spaces
        .iter()
        .chain(open.iter().rev().flat_map(|t| &t.spaces))
        .find(|(p, _)| p == prefix)
        .map_or("", |(_, s)| s.as_str());
    let (rss, dublin) = (
        [
            "http://purl.org/rss/1.0/",
            "http://my.netscape.com/rdf/simple/0.9/",
            "http://backend.userland.com/rss2",
        ],
        "http://purl.org/dc/elements/1.1/",
    );
    match space {
        "http://www.w3.org/2005/Atom" | "http://purl.org/atom/ns#" if atom => name.to_string(),
        "http://www.w3.org/2005/Atom" | "http://purl.org/atom/ns#" => format!("atom:{name}"),
        "http://purl.org/rss/1.0/modules/content/" => format!("content:{name}"),
        s if s == dublin => format!("dc:{name}"),
        s if rss.contains(&s) => name.to_string(),
        _ if atom && !prefix.is_empty() && prefix == root => name.to_string(),
        _ => raw.to_string(),
    }
}

/// The feed in BODY, read from the address BASE; why it is none.
pub fn read(body: &[u8], base: &str) -> Result<Feed, Fault> {
    let t = text(body).ok_or(Fault::Encoding)?;
    let mut feed = Feed {
        at: base.to_string(),
        ..Feed::default()
    };
    let mut head = String::new();
    // (the tags open now; how deep the entry gathered now is, and the field of it; from which tag on a field's text is
    // left out, a style sheet's within XHTML; whether it is an Atom feed, and its tags' prefix)
    let mut open: Vec<Tag> = vec![];
    let mut draft: Option<(usize, Draft)> = None;
    let mut field = String::new();
    let mut mute: Option<usize> = None;
    let (mut atom, mut root) = (false, String::new());
    let mut rooted = false;
    for p in (Pieces { t: &t, at: 0 }) {
        match p {
            Piece::Open(raw, more, empty) => {
                let raw = raw.to_ascii_lowercase();
                if !rooted {
                    let (prefix, name) = raw.split_once(':').unwrap_or(("", &raw));
                    match name {
                        "feed" => (atom, root) = (true, prefix.to_string()),
                        "rss" | "rdf" => {}
                        "html" | "head" | "body" => return Err(Fault::Page),
                        _ => return Err(Fault::Other),
                    }
                    rooted = true;
                }
                if open.len() >= DEEP_MOST {
                    break;
                }
                let (mut spaces, mut from) = (vec![], None);
                if more.contains("xmlns") || more.contains("xml:base") {
                    for (k, v) in fetch::attributes(more) {
                        let v = v.trim();
                        if k == "xml:base" {
                            let of = open.iter().rev().find_map(|t| t.base.as_deref());
                            from = fetch::joined(of.unwrap_or(base), &fetch::decoded(v));
                        } else if let Some(p) =
                            k.strip_prefix("xmlns").filter(|_| spaces.len() < 32)
                            && (p.is_empty() || p.starts_with(':'))
                        {
                            spaces.push((p.trim_start_matches(':').to_string(), v.to_string()));
                        }
                    }
                }
                let name = own(&raw, &spaces, &open, atom, &root);
                let begins = matches!(name.as_str(), "item" | "entry") && !empty;
                // (one that begins where the one before was not closed: that one ends here)
                if begins && let Some((at, d)) = draft.take_if(|(at, _)| open.len() == *at + 1) {
                    feed.entries.extend(d.entry(base));
                    open.truncate(at);
                    field.clear();
                }
                if begins && draft.is_none() {
                    if feed.entries.len() >= ENTRIES_MOST {
                        break;
                    }
                    draft = Some((open.len(), Draft::default()));
                } else if let Some((at, d)) = draft.as_mut() {
                    let has = if open.len() == *at + 1 {
                        fetch::attributes(more)
                    } else {
                        vec![]
                    };
                    let of = |k: &str| {
                        has.iter()
                            .find(|(n, _)| n == k)
                            .map_or("", |(_, v)| v.trim())
                    };
                    let near = || {
                        let of = open.iter().rev().find_map(|t| t.base.clone());
                        from.clone().or(of).unwrap_or_default()
                    };
                    let kind = of("type").to_ascii_lowercase();
                    if open.len() > *at + 1 {
                        // (a tag within a field, as XHTML has them: words on either side of it stay apart)
                        if let Some(to) = d.slot(&field) {
                            to.push(' ');
                        }
                        let tag = raw.rsplit(':').next().unwrap_or("");
                        if !empty && mute.is_none() && matches!(tag, "style" | "script") {
                            mute = Some(open.len());
                        }
                    } else if name == "link" && !of("href").is_empty() {
                        // (Atom's link stands in an attribute; of several, the one that is the entry's own page)
                        let page = kind.is_empty() || kind.contains("html");
                        if matches!(of("rel"), "" | "alternate")
                            && (d.link.is_empty() || (page && !d.page))
                        {
                            d.link = fetch::text_of(of("href"), sturnus_publish::LINK_MOST);
                            d.base = near();
                            d.page = page;
                        }
                    } else if !empty && (name != "guid" || of("ispermalink") != "false") {
                        d.begins(&name, &kind);
                        if name == "link" {
                            d.base = near();
                        }
                        field = name.clone();
                    }
                }
                if !empty {
                    open.push(Tag {
                        raw,
                        name,
                        spaces,
                        base: from,
                    });
                }
            }
            Piece::Close(raw) => {
                let raw = raw.to_ascii_lowercase();
                // (back to the tag of that name, whatever was left open within it; one nothing opened closes nothing)
                let Some(k) = open.iter().rposition(|t| t.raw == raw) else {
                    continue;
                };
                open.truncate(k);
                mute = mute.filter(|m| *m < k);
                if let Some((_, d)) = draft.take_if(|(at, _)| k <= *at) {
                    feed.entries.extend(d.entry(base));
                    field.clear();
                } else if draft.as_ref().is_some_and(|(at, _)| k == *at + 1) {
                    field.clear();
                } else if let Some(to) = draft.as_mut().and_then(|(_, d)| d.slot(&field)) {
                    to.push(' ');
                }
            }
            Piece::Text(s) | Piece::Data(s) => {
                let of_feed = |k: usize| open.iter().rev().nth(k).map_or("", |t| t.name.as_str());
                let to = match draft.as_mut() {
                    Some((_, d)) => d.slot(&field).filter(|_| mute.is_none()),
                    None => (of_feed(0) == "title" && matches!(of_feed(1), "channel" | "feed"))
                        .then_some(&mut head),
                };
                if let Some(to) = to.filter(|to| to.len() < FIELD_MOST) {
                    if matches!(p, Piece::Data(_)) {
                        to.push_str(s);
                    } else {
                        to.push_str(&fetch::decoded(s));
                    }
                }
            }
        }
    }
    if !rooted {
        return Err(Fault::Other);
    }
    // (cut within its last entry: what is there of it, where that is a title and a link)
    if let Some((_, d)) = draft.take() {
        feed.entries.extend(d.entry(base));
    }
    feed.name = fetch::text_of(&head, letter::FEED_NAME_MOST);
    Ok(feed)
}

impl Feed {
    /// Its entries that came out from FROM (seconds) on, as finds, in its own order: those that say no day (or one well
    /// to come) are taken for new, the first `UNDATED_MOST` of them. One a few hours ahead (a zone said wrongly) is of now.
    pub fn finds(&self, from: f64, now: f64) -> Vec<Find> {
        let mut undated = 0;
        self.entries
            .iter()
            .filter_map(|e| {
                let at = e.at.filter(|t| *t <= now + 86400.0).map(|t| t.min(now));
                match at {
                    Some(t) if t < from => return None,
                    Some(_) => {}
                    None => {
                        undated += 1;
                        if undated > UNDATED_MOST {
                            return None;
                        }
                    }
                }
                Some(Find {
                    title: e.title.clone(),
                    url: e.url.clone(),
                    text: e.text.clone(),
                    when: at.map(super::make::day_text).unwrap_or_default(),
                    image: String::new(),
                    site: String::new(),
                })
            })
            .collect()
    }
}

/// The LISTS one after another in turns: the first of each, then the second of each, and so on.
pub fn in_turns(lists: Vec<Vec<Find>>) -> Vec<Find> {
    let mut lists: Vec<_> = lists.into_iter().map(Vec::into_iter).collect();
    let mut out = vec![];
    loop {
        let round: Vec<Find> = lists.iter_mut().filter_map(Iterator::next).collect();
        if round.is_empty() {
            return out;
        }
        out.extend(round);
    }
}

/// Why a site's feed could not be read, for the person.
fn unread(f: &Fail) -> Why {
    let status = |w: &str| w.strip_prefix("answered ").map(str::to_string);
    match f {
        Fail::Gone(w) => match status(w) {
            Some(s) => why(
                format!("这个地址上没有东西（{s}）"),
                format!("nothing is at this address ({s})"),
            ),
            None => why("找不到这个网站", "no such site was found"),
        },
        Fail::Refused(_) => why(
            "这不是公网上的地址，不去读",
            "it is no public address of the internet: not read",
        ),
        Fail::Other(w) => match status(w) {
            Some(s) => why(
                format!("网站没有给（{s}）"),
                format!("the site did not give it ({s})"),
            ),
            None if w.starts_with("no answer in") => {
                why("网站太久没有回答", "the site took too long to answer")
            }
            None => why("没连上这个网站", "the site could not be reached"),
        },
    }
}

/// Why a body that came is no feed, for the person.
fn no_feed(f: Fault) -> Why {
    match f {
        Fault::Page => why(
            "这是一个网页，不是订阅源",
            "it is a page of the web, not a feed",
        ),
        Fault::Encoding => why(
            "它用的文字编码读不了",
            "it is written in an encoding that is not read",
        ),
        Fault::Other => why("这不是 RSS 或 Atom 订阅源", "it is no RSS or Atom feed"),
    }
}

impl Pages {
    /// The same with the time a feed is given: two and a half times a page's (20 seconds). Some are made anew when
    /// nobody asked for them for a while, as in the morning: six seconds were measured of one that takes half of one else.
    fn patient(&self) -> Pages {
        Pages {
            wait: self.wait * 5 / 2,
            ..self.clone()
        }
    }

    /// The feed at URL; why not. Asked for once more a moment later where the site did not answer or not well (a feed
    /// that is not read is a source short for the whole issue), not where nothing is there or it is no feed.
    pub fn feed(&self, url: &str) -> Result<Feed, Why> {
        let patient = self.patient();
        let get = || patient.get(url, ACCEPT, FEED_MOST, false);
        let (at, body) = match get() {
            Err(Fail::Other(_)) => {
                std::thread::sleep(self.wait / 4);
                get()
            }
            got => got,
        }
        .map_err(|f| unread(&f))?;
        read(&body, &at).map_err(no_feed)
    }

    /// The feeds at URLS, some at a time (`fetch::at_once`), STEP told how many are done: each by its address.
    pub fn feeds(
        &self,
        urls: &[String],
        stop: &dyn Fn() -> bool,
        step: &(dyn Fn(usize) + Sync),
    ) -> HashMap<String, Result<Feed, Why>> {
        fetch::at_once(urls.len(), stop, step, &|i| self.feed(&urls[i]))
            .into_iter()
            .zip(urls)
            .filter_map(|(f, u)| Some((u.clone(), f?)))
            .collect()
    }
}

/// What the name of a feed of comments has in it.
const COMMENTS: [&str; 9] = [
    "comment",
    "评论",
    "評論",
    "留言",
    "回复",
    "コメント",
    "kommentar",
    "comentario",
    "댓글",
];

/// Whether the address U says that comments are there: by its path and query, not by the site's name; a commentary is
/// an article.
fn of_comments(u: &str) -> bool {
    let u = u.to_ascii_lowercase();
    let after = u.split_once("://").map_or("", |(_, r)| r);
    let path = after.find(['/', '?']).map_or("", |i| &after[i..]);
    path.match_indices("comment")
        .any(|(i, m)| !path[i + m.len()..].starts_with("ar"))
}

/// The feeds a page names in its head, those on its own site first (a page may name another's too), in its order.
#[derive(Default)]
struct Named {
    feeds: Vec<String>,
    /// Those whose name speaks of comments: a column can be called that too, so they come last of all.
    comments: Vec<String>,
    /// Those that are comments by their address: never taken.
    never: Vec<String>,
}

/// The feeds the page BODY (read from AT) names.
fn named(body: &[u8], at: &str) -> Named {
    let html = String::from_utf8_lossy(body);
    let mut out = Named::default();
    for p in (Pieces { t: &html, at: 0 }) {
        let more = match p {
            Piece::Open(n, more, _) if n.eq_ignore_ascii_case("link") => more,
            Piece::Open(n, ..) if n.eq_ignore_ascii_case("body") => break,
            _ => continue,
        };
        let has = fetch::attributes(more);
        let of = |k: &str| {
            has.iter()
                .find(|(n, _)| n == k)
                .map_or(String::new(), |(_, v)| v.trim().to_ascii_lowercase())
        };
        let kind = of("type");
        if !of("rel").split_ascii_whitespace().any(|r| r == "alternate")
            || !(kind.contains("rss+xml") || kind.contains("atom+xml"))
        {
            continue;
        }
        let href = has.iter().find(|(n, _)| n == "href").map(|(_, v)| v);
        let Some(u) = href
            .and_then(|h| fetch::joined(at, &fetch::text_of(h, sturnus_publish::LINK_MOST)))
            .and_then(|u| search::whole_link(&u))
        else {
            continue;
        };
        // (as a reader sees it: a letter can be written as its number)
        let title = fetch::decoded(&of("title")).to_lowercase();
        let to = if of_comments(&u) {
            &mut out.never
        } else if COMMENTS.iter().any(|c| title.contains(c)) {
            &mut out.comments
        } else {
            &mut out.feeds
        };
        if !to.contains(&u) {
            to.push(u);
        }
        if out.feeds.len() + out.comments.len() + out.never.len() >= 12 {
            break;
        }
    }
    let host = |u: &str| {
        let h = super::make::host_of_url(u).unwrap_or_default();
        h.strip_prefix("www.").unwrap_or(&h).to_string()
    };
    let here = host(at);
    let within = |a: &str, b: &str| a == b || a.ends_with(&format!(".{b}"));
    for of in [&mut out.feeds, &mut out.comments] {
        of.sort_by_key(|u| !(within(&host(u), &here) || within(&here, &host(u))));
        of.truncate(4);
    }
    out
}

/// What was found at an address the person typed: the feed's own address and name, and what it holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Looked {
    pub url: String,
    pub name: String,
    /// Entries in all, those of the last seven days (as an issue looks back over them), and the newest: its title and its
    /// day ('' not said).
    pub entries: usize,
    pub week: usize,
    pub latest: String,
    pub when: String,
}

impl News {
    /// What the address TYPED holds (a site's page or its feed; `https://` may be left out): fetched now, nothing kept.
    /// Why not.
    pub fn feed_look(&self, typed: &str) -> Result<Looked, Why> {
        if self.dry {
            return Err(why(
                "这是试用的 Sturnus（STURNUS_DRY）：不读取网站",
                "This is a Sturnus to try things on (STURNUS_DRY): no site is read",
            ));
        }
        let typed = typed.trim();
        let whole = if typed.contains("://") {
            typed.to_string()
        } else {
            format!("https://{typed}")
        };
        let url = letter::feed_address(&whole).ok_or_else(|| {
            why(
                "写一个网站的地址，比如 sspai.com，或它的订阅源地址",
                "Type a site’s address, such as sspai.com, or the address of its feed",
            )
        })?;
        let looked = |url: &str, f: &Feed| {
            let now = self.now();
            let week = super::make::day_at(now, -6, 0);
            let newest = f
                .entries
                .iter()
                .enumerate()
                .max_by(|(i, a), (j, b)| {
                    let t = |e: &Entry| e.at.filter(|t| *t <= now + 86400.0).unwrap_or(0.0);
                    t(a).total_cmp(&t(b)).then(j.cmp(i))
                })
                .map(|(_, e)| e.clone())
                .unwrap_or_default();
            Looked {
                url: url.to_string(),
                name: letter::feed_name(&f.name, url),
                entries: f.entries.len(),
                week: f
                    .entries
                    .iter()
                    .filter(|e| e.at.is_some_and(|t| t >= week && t <= now + 86400.0))
                    .count(),
                latest: newest.title,
                when: newest.at.map(super::make::day_text).unwrap_or_default(),
            }
        };
        let (at, body) = self
            .pages
            .patient()
            .get(&url, ACCEPT, FEED_MOST, false)
            .map_err(|f| unread(&f))?;
        let fault = match read(&body, &at) {
            Ok(f) => return Ok(looked(&url, &f)),
            Err(Fault::Encoding) => return Err(no_feed(Fault::Encoding)),
            Err(f) => f,
        };
        // (an ordinary page: the feeds it names; where none of them is one, where a site's feed usually is, what the page
        // itself calls comments apart; and those last)
        let names = named(&body, &at);
        let usual: Vec<String> = USUAL.iter().filter_map(|p| fetch::joined(&at, p)).collect();
        let mut found = None;
        for (to_try, last) in [
            (&names.feeds, false),
            (&usual, false),
            (&names.comments, true),
        ] {
            // (one that is comments, or leads there, is not tried, or not taken)
            let comments = |u: &String| {
                of_comments(u) || names.never.contains(u) || !last && names.comments.contains(u)
            };
            let to_try: Vec<String> = to_try.iter().filter(|u| !comments(u)).cloned().collect();
            let mut got = self.pages.feeds(&to_try, &|| false, &|_| {});
            found = to_try
                .into_iter()
                .filter_map(|u| got.remove(&u)?.ok().map(|f| (u, f)))
                .find(|(_, f)| !f.entries.is_empty() && !comments(&f.at));
            if found.is_some() {
                break;
            }
        }
        match found {
            Some((u, f)) => Ok(looked(&u, &f)),
            None if fault == Fault::Page => Err(why(
                "这个网站上没找到订阅源（RSS 或 Atom），没法固定读它",
                "No feed (RSS or Atom) was found on this site: it cannot be a fixed source",
            )),
            None => Err(no_feed(fault)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(t: &str) -> Feed {
        read(t.as_bytes(), "https://site.example/feed/all.xml").unwrap()
    }

    #[test]
    fn an_rss_feed_is_read() {
        let f = feed(
            r#"<?xml version="1.0"?><!-- a <comment> --><rss version="2.0" xmlns:atom="a"><channel>
<title>Made &amp; shown</title><link>https://site.example</link><image><title>Logo</title></image>
<atom:link href="https://site.example/feed" rel="self"/>
<item><title><![CDATA[Lamp: a <canvas> toy & more]]></title><link>https://a.example/x?a=1&amp;b=2</link>
<description><![CDATA[<p>One</p><p>two &amp; <b>three</b></p><script>alert("<p>no</p>")</script>]]></description>
<pubDate>Tue, 10 Mar 2026 09:05:00 +0800</pubDate><atom:link href="https://wrong.example/"/></item>
<item><title>By its guid</title><guid>https://a.example/guid</guid><pubDate>9 Mar 26 23:00 GMT</pubDate></item>
<item><title>A guid that is no address</title><guid isPermaLink="false">17</guid></item>
<item><title>Another</title><guid>17</guid></item>
<item><title>No good link</title><link>javascript:alert(1)</link></item>
<item><link>https://a.example/untitled</link></item></channel></rss>"#,
        );
        assert_eq!(f.name, "Made & shown");
        let of: Vec<(&str, &str)> = f
            .entries
            .iter()
            .map(|e| (e.title.as_str(), e.url.as_str()))
            .collect();
        assert_eq!(
            of,
            [
                ("Lamp: a <canvas> toy & more", "https://a.example/x?a=1&b=2"),
                ("By its guid", "https://a.example/guid"),
            ]
        );
        assert_eq!(f.entries[0].text, "One two & three");
        assert_eq!(f.entries[0].at, moment("2026-03-10T01:05:00Z"));
        assert_eq!(f.entries[1].at, moment("2026-03-09T23:00:00+00:00"));
    }

    #[test]
    fn an_atom_feed_is_read_with_or_without_a_prefix() {
        for p in ["", "atom:"] {
            let f = feed(&format!(
                r#"<{p}feed xmlns="x"><{p}title>Launches</{p}title><{p}link href="https://site.example/"/>
<{p}entry><{p}id>tag:1</{p}id><{p}published>2026-03-10T05:27:04-08:00</{p}published><{p}updated>2026-03-11T00:00:00Z</{p}updated>
<{p}link rel="self" href="https://site.example/e/1.atom"/><{p}link rel="alternate" type="text/html" href="/p/one?a=1&amp;b=2"/>
<{p}title type="html">One &amp;amp; &lt;b&gt;only&lt;/b&gt;</{p}title><{p}content type="html">&lt;p&gt;Simple&lt;/p&gt;&lt;p&gt;tool&lt;/p&gt;</{p}content></{p}entry>
<{p}entry><{p}title>Two</{p}title><{p}link href='https://b.example/2'/><{p}updated>2026-03-08</{p}updated>
<{p}summary type="xhtml"><div>Words<br/>apart</div></{p}summary></{p}entry></{p}feed>"#
            ));
            assert_eq!(f.name, "Launches");
            assert_eq!(f.entries.len(), 2, "{p}");
            assert_eq!(f.entries[0].title, "One & only");
            assert_eq!(f.entries[0].url, "https://site.example/p/one?a=1&b=2");
            assert_eq!(f.entries[0].text, "Simple tool");
            assert_eq!(f.entries[0].at, moment("2026-03-10T13:27:04Z"));
            assert_eq!(f.entries[1].text, "Words apart");
            assert_eq!(f.entries[1].at, moment("2026-03-08T12:00:00Z"));
        }
    }

    #[test]
    fn an_rdf_feed_is_read() {
        let f = feed(
            r#"<rdf:RDF xmlns:rdf="r"><channel rdf:about="x"><title>Old</title></channel>
<item rdf:about="y"><title>One</title><link>https://a.example/1</link><dc:date>2026-03-10T00:00:00Z</dc:date></item></rdf:RDF>"#,
        );
        assert_eq!((f.name.as_str(), f.entries.len()), ("Old", 1));
        assert!(f.entries[0].at.is_some());
    }

    #[test]
    fn a_feed_cut_or_badly_closed_gives_what_is_there() {
        let f = feed(
            "<rss><channel><title>T</title><item><title>One</title><link>https://a.example/1</link>\
             <item><title>Two<link>https://a.example/2</link></item><item><title>Three</title><link>https://a.example/3</link><descr",
        );
        let of: Vec<&str> = f.entries.iter().map(|e| e.url.as_str()).collect();
        assert_eq!(of, ["https://a.example/1", "https://a.example/3"]);
        let f = feed("<rss><channel></item></title><item></rss></item>");
        assert!(f.entries.is_empty());
    }

    #[test]
    fn what_a_dtd_declares_is_not_expanded_and_what_is_no_feed_is_said() {
        let f = feed(
            "<!DOCTYPE rss [<!ENTITY a \"aaaa\"><!ENTITY b \"&a;&a;\"><!ENTITY f SYSTEM \"file:///etc/passwd\">]>\
             <rss><channel><title>T</title><item><title>x &b; &f;</title><link>https://a.example/1</link></item></channel></rss>",
        );
        assert_eq!(f.entries[0].title, "x &b; &f;");
        let base = "https://site.example/";
        for (t, want) in [
            ("<!doctype html><HTML><head></head></html>", Fault::Page),
            ("{\"items\": []}", Fault::Other),
            ("", Fault::Other),
            ("<opml></opml>", Fault::Other),
            (
                "<?xml version=\"1.0\" encoding=\"gb2312\"?><rss></rss>",
                Fault::Encoding,
            ),
        ] {
            assert_eq!(read(t.as_bytes(), base), Err(want), "{t}");
        }
    }

    #[test]
    fn other_encodings_are_read_by_what_the_feed_says() {
        let t = b"<?xml version='1.0' encoding='ISO-8859-1'?><rss><channel><title>Caf\xe9 \x93x\x94</title></channel></rss>";
        assert_eq!(
            read(t, "https://a.example/").unwrap().name,
            "Caf\u{e9} \u{201c}x\u{201d}"
        );
        let mut wide = vec![0xFF, 0xFE];
        for u in "<rss><channel><title>\u{4e2d}\u{6587}</title></channel></rss>".encode_utf16() {
            wide.extend(u.to_le_bytes());
        }
        assert_eq!(
            read(&wide, "https://a.example/").unwrap().name,
            "\u{4e2d}\u{6587}"
        );
    }

    /// A feed made to be slow to read is read in no time: each byte is gone over once, and nothing nests without end.
    #[test]
    fn a_hostile_feed_is_soon_over() {
        let begun = std::time::Instant::now();
        let head = "<rss><channel><item>";
        for t in [
            format!("{head}{}{}", "<a>".repeat(300_000), "</b>".repeat(300_000)),
            format!("{head}{}", "<".repeat(1_000_000)),
            format!("{head}{}", "<a b=\"".repeat(200_000)),
            format!("{head}<title>{}", "&".repeat(1_000_000)),
            format!("{head}<description>{}", "&lt;p".repeat(300_000)),
            format!("{head}{}", "<!".repeat(500_000)),
        ] {
            let _ = read(t.as_bytes(), "https://a.example/");
        }
        assert!(begun.elapsed().as_secs() < 20, "{:?}", begun.elapsed());
    }

    #[test]
    fn a_time_is_read_as_feeds_write_it() {
        let noon = moment("2026-03-10T12:00:00Z").unwrap();
        for t in [
            "Tue, 10 Mar 2026 12:00:00 GMT",
            "10 Mar 26 12:00 UT",
            "Tue 10 March 2026 05:00:00 PDT",
            "Tue, 10 Mar 2026 20:00:00 +0800",
            "2026-03-10T20:00:00.123+08:00",
            "2026-03-10 12:00",
            "2026-03-10",
        ] {
            assert_eq!(moment(t), Some(noon), "{t}");
        }
        for t in [
            "",
            "soon",
            "2026-13-40",
            "40 Mar 2026",
            "10 Foo 2026",
            "\u{4eca}\u{5929}",
            "2026-03-10T99:00",
        ] {
            assert_eq!(moment(t), None, "{t}");
        }
    }

    #[test]
    fn several_feeds_take_turns_and_entries_without_a_day_are_few() {
        let f = |u: &str| Find {
            title: u.into(),
            url: u.into(),
            text: String::new(),
            when: String::new(),
            image: String::new(),
            site: String::new(),
        };
        let of: Vec<String> =
            in_turns(vec![vec![f("a1"), f("a2"), f("a3")], vec![], vec![f("b1")]])
                .into_iter()
                .map(|x| x.url)
                .collect();
        assert_eq!(of, ["a1", "b1", "a2", "a3"]);
        let e = |at: Option<f64>| Entry {
            title: "t".into(),
            url: "https://a.example/".into(),
            text: String::new(),
            at,
        };
        let now = 1_800_000_000.0;
        let mut entries = vec![
            e(Some(now - 10.0)),
            e(Some(now - 999_999.0)),
            e(Some(now + 9e6)),
        ];
        entries.extend((0..30).map(|_| e(None)));
        let feed = Feed {
            at: String::new(),
            name: String::new(),
            entries,
        };
        assert_eq!(feed.finds(now - 1000.0, now).len(), 1 + UNDATED_MOST);
    }

    /// A feed chooses its prefixes as it likes: a tag is what its namespace says.
    #[test]
    fn tags_are_known_by_their_namespace() {
        let f = feed(
            r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:r="http://purl.org/rss/1.0/" xmlns:when="http://purl.org/dc/elements/1.1/">
<r:channel><r:title>Prefixed</r:title></r:channel><r:item><r:title>One</r:title><r:link>https://a.example/1</r:link>
<when:date>2026-03-10T00:00:00Z</when:date><when:title>Not this</when:title></r:item></rdf:RDF>"#,
        );
        assert_eq!((f.name.as_str(), f.entries.len()), ("Prefixed", 1));
        assert_eq!(f.entries[0].title, "One");
        assert_eq!(f.entries[0].at, moment("2026-03-10").map(|t| t - 43200.0));
        // (Atom's own link within RSS is no link of the entry, whatever its prefix)
        let f = feed(
            r#"<rss xmlns:x="http://www.w3.org/2005/Atom"><channel><title>R</title><item><title>T</title>
<x:link href="https://wrong.example/"/><link>https://a.example/right</link></item></channel></rss>"#,
        );
        assert_eq!(f.entries[0].url, "https://a.example/right");
    }

    /// A link is read from the nearest address its feed says its links are read from (`xml:base`).
    #[test]
    fn links_are_read_from_the_address_the_feed_says() {
        let f = feed(
            r#"<feed xmlns="http://www.w3.org/2005/Atom" xml:base="https://blog.example/"><title>B</title>
<entry xml:base="news/"><title>a</title><link href="one"/></entry><entry><title>b</title><link href="two"/></entry>
<entry><title>c</title><link xml:base="/x/" href="?p=3"/></entry></feed>"#,
        );
        let of: Vec<&str> = f.entries.iter().map(|e| e.url.as_str()).collect();
        assert_eq!(
            of,
            [
                "https://blog.example/news/one",
                "https://blog.example/two",
                "https://blog.example/x/?p=3"
            ]
        );
        assert_eq!(
            feed("<rss><channel><item><title>t</title><link>../a</link></item></channel></rss>")
                .entries[0]
                .url,
            "https://site.example/a"
        );
    }

    /// Of an entry's several links its page is taken, wherever it stands; another form of it where there is no page.
    #[test]
    fn an_entry_s_page_is_taken_before_its_other_forms() {
        let of = |links: &str| {
            feed(&format!(
                "<feed><entry><title>t</title>{links}</entry></feed>"
            ))
            .entries[0]
                .url
                .clone()
        };
        let pdf = "<link rel='alternate' type='application/pdf' href='/a.pdf'/>";
        let page = "<link rel='alternate' type='text/html' href='/a'/>";
        let own = "<link rel='self' href='/self'/>";
        assert_eq!(of(&format!("{own}{pdf}{page}")), "https://site.example/a");
        assert_eq!(of(&format!("{page}{pdf}")), "https://site.example/a");
        assert_eq!(of(&format!("{own}{pdf}")), "https://site.example/a.pdf");
    }

    /// Text said to be plain, or taken apart from XHTML, is not read as HTML once more.
    #[test]
    fn a_text_is_read_by_its_kind() {
        let of = |s: &str| {
            feed(&format!(
                "<feed><entry><title>t</title><link href='/a'/>{s}</entry></feed>"
            ))
            .entries[0]
                .text
                .clone()
        };
        let x = "<content type='xhtml'><div><style>b { color: red }</style><p>Use <code>&lt;input></code></p>here</div></content>";
        assert_eq!(of(x), "Use <input> here");
        assert_eq!(of("<summary type='text'>a &lt;b> c</summary>"), "a <b> c");
        assert_eq!(of("<summary>a &lt;b>b&lt;/b> c</summary>"), "a b c");
    }

    #[test]
    fn a_zone_not_known_makes_no_time() {
        let utc = moment("Tue, 10 Mar 2026 12:00:00 GMT");
        for t in [
            "Tue, 10 Mar 2026 21:00:00 JST",
            "Tue, 10 Mar 2026 13:00:00 CET",
            "Tue, 10 Mar 2026 20:00:00 +08",
            "Tue, 10 Mar 2026 20:00:00 GMT+0800",
            "2026-03-10T17:30:00+05:30",
        ] {
            assert_eq!(moment(t), utc, "{t}");
        }
        for t in [
            "Tue, 10 Mar 2026 21:00:00 XYZ",
            "Tue, 10 Mar 2026 21:00:00 +99",
        ] {
            assert_eq!(moment(t), None, "{t}");
        }
    }

    /// Entries read at most; a day ahead (a zone said wrongly) is today, one further ahead no day at all.
    #[test]
    fn what_is_read_of_a_long_feed_and_of_days_to_come() {
        let items: String = (0..ENTRIES_MOST + 1)
            .map(|i| format!("<item><title>{i}</title><link>https://a.example/{i}</link></item>"))
            .collect();
        let f = feed(&format!("<rss><channel>{items}</channel></rss>"));
        assert_eq!(f.entries.len(), ENTRIES_MOST);
        let now = 1_800_000_000.0;
        let e = |at: f64| Entry {
            title: "t".into(),
            url: "https://a.example/".into(),
            text: String::new(),
            at: Some(at),
        };
        let f = Feed {
            at: String::new(),
            name: String::new(),
            entries: vec![e(now + 80_000.0), e(now + 90_000.0)],
        };
        let days: Vec<String> = f.finds(now, now).into_iter().map(|f| f.when).collect();
        assert_eq!(days, [super::super::make::day_text(now), String::new()]);
    }

    #[test]
    fn the_feeds_a_page_names_are_found() {
        let page = br#"<!doctype html><html><head><link rel="stylesheet" href="/a.css">
<link rel="alternate" type="application/rss+xml" title="Site &raquo; Comments Feed" href="/comments/feed">
<LINK REL="alternate" TYPE="application/rss+xml" HREF="/feed?a=1&amp;b=2"><link rel=alternate type=application/atom+xml href=atom.xml>
<link rel="alternate" hreflang="de" href="/de"></head><body><link rel="alternate" type="application/rss+xml" href="/late"></body>"#;
        assert_eq!(
            named(page, "https://site.example/blog/").feeds,
            [
                "https://site.example/feed?a=1&b=2",
                "https://site.example/blog/atom.xml"
            ]
        );
    }

    #[test]
    fn a_day_said_twice_is_read() {
        let f = read(
            br#"<rss xmlns:d="http://purl.org/dc/elements/1.1/"><channel><item><title>A</title><link>/a</link>
<pubDate>Tue, 10 Mar 2026 12:00:00 GMT</pubDate><d:date>2026-03-10T12:00:00Z</d:date></item><item><title>B</title>
<link>/b</link><pubDate>soon</pubDate><d:date>2026-03-10T12:00:00Z</d:date></item></channel></rss>"#,
            "https://site.example/",
        )
        .unwrap();
        let day = moment("2026-03-10T12:00:00Z");
        assert!(day.is_some());
        assert_eq!((f.entries[0].at, f.entries[1].at), (day, day));
    }
}
