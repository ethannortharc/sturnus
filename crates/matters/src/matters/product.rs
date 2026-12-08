//! A matter's product, where it is a page, and what the person remarks on it.

use std::collections::HashMap;

use anyhow::Result;
use rusqlite::{Connection, ErrorCode, params, params_from_iter};
use serde_json::{Value, json};
use sturnus_store::py::{Arg, Row, dicts};

use super::{Matters, Rows, TooLong, at, or_now};
use crate::py::{
    basename, casefold, nfkc, num0, py_int, py_str, sha1_hex, squash, strip, text, truthy,
    urandom_hex,
};
use crate::{NOTE_MAX, PAGE_NAME_MAX, PAGES_MAX, WEB};

/// (scheme, hostname, username, password)
type Split = (String, Option<String>, Option<String>, Option<String>);

/// What `urllib.parse.urlsplit(url)` and its `port`, `hostname`, `username`, `password` give of an http(s) address
/// (Python 3.9's): (scheme, hostname, username, password), or None where it raises (a bracket not closed, a port that
/// is no number or out of range, a host that NFKC turns into another address).
fn urlsplit(url: &str) -> Option<Split> {
    let url: String = url
        .chars()
        .filter(|c| !matches!(c, '\t' | '\r' | '\n'))
        .collect();
    let mut rest = url.as_str();
    let mut scheme = String::new();
    if let Some(i) = rest.find(':')
        && i > 0
        && rest.as_bytes()[0].is_ascii_alphabetic()
        && rest[..i]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        scheme = rest[..i].to_lowercase();
        rest = &rest[i + 1..];
    }
    let mut netloc = "";
    if let Some(r) = rest.strip_prefix("//") {
        let delim = r.find(['/', '?', '#']).unwrap_or(r.len());
        netloc = &r[..delim];
        if netloc.contains('[') != netloc.contains(']') {
            return None; // ("Invalid IPv6 URL")
        }
    }
    if !netloc.is_empty() && !netloc.is_ascii() {
        // (looking for characters like ℀ that expand to 'a/c': IDNA uses NFKC equivalence)
        let n: String = netloc
            .chars()
            .filter(|c| !matches!(c, '@' | ':' | '#' | '?'))
            .collect();
        let n2 = nfkc(&n);
        if n != n2 && n2.contains(['/', '?', '#', '@', ':']) {
            return None;
        }
    }
    let (userinfo, hostinfo) = match netloc.rfind('@') {
        Some(i) => (Some(&netloc[..i]), &netloc[i + 1..]),
        None => (None, netloc),
    };
    let (username, password) = match userinfo {
        Some(u) => match u.split_once(':') {
            Some((a, b)) => (Some(a.to_string()), Some(b.to_string())),
            None => (Some(u.to_string()), None),
        },
        None => (None, None),
    };
    let (hostname, port) = match hostinfo.split_once('[') {
        Some((_, bracketed)) => {
            let (h, p) = bracketed.split_once(']').unwrap_or((bracketed, ""));
            (h, p.split_once(':').map_or("", |(_, p)| p))
        }
        None => hostinfo.split_once(':').unwrap_or((hostinfo, "")),
    };
    if !port.is_empty() {
        let p = py_int(port)?;
        if !(0..=65535).contains(&p) {
            return None; // ("Port out of range 0-65535")
        }
    }
    let hostname = (!hostname.is_empty()).then(|| hostname.to_string());
    Some((scheme, hostname, username, password))
}

/// The pages by the name they are told apart by, the first that has each.
type Named = Vec<(String, Row)>;

/// What a part keeps beside a page, written in the change that writes the page: given the connection of that change
/// and the matter the page's row then belongs to.
pub type Then<'a> = &'a dyn Fn(&Connection, &str) -> Result<()>;

/// The same for a page renamed or moved: given also the row as it was, its matter and its name. That is the row the
/// record found in the change itself, the one that was written, whatever the caller read before.
pub type Moved<'a> = &'a dyn Fn(&Connection, (&str, &str), &str) -> Result<()>;

/// An error of what a part writes beside a page is an error of its own: never taken for a name given twice, which
/// is what the record answers with false.
fn beside(done: Result<()>) -> Result<()> {
    done.map_err(|e| anyhow::anyhow!("what is kept beside the page could not be written: {e:#}"))
}

impl Matters {
    /// A page's name as it is kept: one line of at most forty characters, or None for what is no name (not text,
    /// longer, or with what a line does not hold). '' is the name of the page that was given none.
    pub fn page_name(name: &Value) -> Option<String> {
        let name = match name {
            Value::Null => return Some(String::new()),
            Value::String(s) => s,
            _ => return None,
        };
        let n = squash(name);
        if n.chars().count() > PAGE_NAME_MAX
            || n.chars().any(|ch| {
                (ch as u32) < 32 || ch as u32 == 127 || matches!(ch, '<' | '>' | '"' | '`' | '\\')
            })
        {
            None
        } else {
            Some(n)
        }
    }

    /// What two names of a page are the same by: letters of either case and width, and spaces however many.
    pub fn _name_key(name: &str) -> String {
        squash(&casefold(&nfkc(name)))
    }

    /// A whole http or https address a browser takes, of some host, with no name and password in it: it (as it
    /// is kept and shown), or None.
    pub fn web_address(url: &Value) -> Option<String> {
        let url = strip(url.as_str()?);
        let (scheme, host, user, password) = urlsplit(url)?; // (a port that is none is no address a browser takes)
        let whole = WEB
            .find(url)
            .is_some_and(|m| m.start() == 0 && m.end() == url.len());
        let filled = |x: &Option<String>| x.as_deref().is_some_and(|x| !x.is_empty());
        (whole
            && (scheme == "http" || scheme == "https")
            && filled(&host)
            && !filled(&user)
            && !filled(&password))
        .then(|| url.to_string())
    }

    /// The pages of a matter and of those merged into it, its own first, as they were made: (all of them, {name
    /// as it is told apart: the one that has it}).
    pub(crate) fn _pages(
        &self,
        c: &Connection,
        rows: &Rows,
        mid: &str,
    ) -> Result<(Vec<Row>, Named)> {
        let mut family = vec![mid.to_string()];
        family.extend(
            rows.keys()
                .filter(|m| *m != mid && self.real(rows, m) == mid)
                .cloned(),
        );
        let mut args: Vec<Value> = family.iter().map(|m| json!(m)).collect();
        args.push(json!(mid));
        let got = dicts(
            c,
            &format!(
                "SELECT * FROM pages WHERE matter IN ({}) ORDER BY (matter = ?) DESC, made, name",
                vec!["?"; family.len()].join(",")
            ),
            params_from_iter(args.iter().map(Arg)),
        )?;
        let mut have: Vec<(String, Row)> = Vec::new();
        for r in &got {
            let k = Self::_name_key(&text(&r["name"]));
            if !have.iter().any(|(x, _)| *x == k) {
                have.push((k, r.clone()));
            }
        }
        Ok((got, have))
    }

    /// A page given to a matter as a new one, and only as that: the person's own (BY ''), or as a session gave it
    /// (BY, ASK: one put back as it was). Nothing that is there is changed: false when a page of the matter, or of
    /// one merged into it (also one that stands behind another of its name), has the name or the address, or when
    /// together they are as many pages as a matter has. THEN runs in the same change, after the page is written,
    /// with the matter it was written to: what a part keeps beside a page is written with it, or neither is.
    #[allow(clippy::too_many_arguments)]
    pub fn product_add(
        &self,
        mid: &str,
        url: &str,
        name: &str,
        by: &str,
        ask: bool,
        now: Option<f64>,
        then: Then<'_>,
    ) -> Result<bool> {
        let rows = self.rows()?;
        let mid = self.real(&rows, mid);
        let url = strip(url).to_string();
        let (Some(name), Some(_)) = (
            Self::page_name(&json!(name)),
            Self::web_address(&json!(url)),
        ) else {
            return Ok(false);
        };
        if !rows.contains_key(&mid) {
            return Ok(false);
        }
        let by: String = by.chars().filter(|ch| *ch as u32 >= 32).take(80).collect();
        let now = or_now(now);
        let key = Self::_name_key;
        // (http://host:port and http://host:port/ are one address)
        let bare = |x: &str| {
            if x.ends_with('/') && x.matches('/').count() == 3 {
                x[..x.len() - 1].to_string()
            } else {
                x.to_string()
            }
        };
        let done = self.book.tx(|c| {
            let (got, named) = self._pages(c, &rows, &mid)?;
            if got.len() >= PAGES_MAX
                || named.iter().any(|(k, _)| *k == key(&name))
                || got.iter().any(|r| bare(&text(&r["url"])) == bare(&url))
            {
                return Ok(false);
            }
            c.execute(
                "INSERT INTO pages (matter, name, url, made, at, by, ask) VALUES (?, ?, ?, ?, ?, ?, ?)",
                params![mid, name, url, now, now, by, i64::from(!by.is_empty() && ask)],
            )?;
            beside(then(c, &mid))?;
            Ok(true)
        });
        match done {
            // (two at once gave one name: the second is not taken)
            Err(e)
                if e.downcast_ref::<rusqlite::Error>()
                    .and_then(rusqlite::Error::sqlite_error_code)
                    == Some(ErrorCode::ConstraintViolation) =>
            {
                Ok(false)
            }
            other => other,
        }
    }

    /// A page of a matter given another name by the person, or moved to another matter (TO; the matter itself: only
    /// renamed), and nothing else of it changed: its address, who gave it, and whether it still waits for the
    /// person's word (a new name or another matter is no word on whether it may be loaded). One row, changed once:
    /// a page moved is never in both matters, nor in neither. False when the page is not there, when another page
    /// where it goes has the name, or, for one that goes to another matter, when that matter has its pages already
    /// or one of the same address. THEN runs in the same change, after the row is written, with the row as
    /// it was (its matter, its name) and the matter it now belongs to: what a part keeps beside a page goes with it,
    /// or neither changes.
    pub fn product_move(
        &self,
        mid: &str,
        was: &str,
        to: &str,
        name: &str,
        now: Option<f64>,
        then: Moved<'_>,
    ) -> Result<bool> {
        let rows = self.rows()?;
        let (mid, to) = (self.real(&rows, mid), self.real(&rows, to));
        let (Some(was), Some(name)) = (Self::page_name(&json!(was)), Self::page_name(&json!(name)))
        else {
            return Ok(false);
        };
        if !rows.contains_key(&mid) || !rows.contains_key(&to) {
            return Ok(false);
        }
        let now = or_now(now);
        let key = Self::_name_key;
        // (http://host:port and http://host:port/ are one address)
        let bare = |x: &str| {
            if x.ends_with('/') && x.matches('/').count() == 3 {
                x[..x.len() - 1].to_string()
            } else {
                x.to_string()
            }
        };
        let done = self.book.tx(|c| {
            let (_, have) = self._pages(c, &rows, &mid)?;
            let Some(old) = have
                .iter()
                .find(|(k, _)| *k == key(&was))
                .map(|(_, r)| r.clone())
            else {
                return Ok(false);
            };
            let itself = |r: &Row| (&r["matter"], &r["name"]) == (&old["matter"], &old["name"]);
            let (got, named) = self._pages(c, &rows, &to)?;
            if named.iter().any(|(k, r)| *k == key(&name) && !itself(r)) {
                return Ok(false);
            }
            let home = if to == mid {
                text(&old["matter"])
            } else {
                if got.len() >= PAGES_MAX
                    || got
                        .iter()
                        .any(|r| bare(&text(&r["url"])) == bare(&text(&old["url"])))
                {
                    return Ok(false);
                }
                to.clone()
            };
            c.execute(
                "UPDATE pages SET matter = ?, name = ?, at = ? WHERE matter = ? AND name = ?",
                params![home, name, now, Arg(&old["matter"]), Arg(&old["name"])],
            )?;
            beside(then(c, (&text(&old["matter"]), &text(&old["name"])), &home))?;
            Ok(true)
        });
        match done {
            // (two at once gave one name: the second is not taken)
            Err(e)
                if e.downcast_ref::<rusqlite::Error>()
                    .and_then(rusqlite::Error::sqlite_error_code)
                    == Some(ErrorCode::ConstraintViolation) =>
            {
                Ok(false)
            }
            other => other,
        }
    }

    /// A page of a matter's product given, by its name ('' for the one with no name), or taken away (no address):
    /// whether it was. The address: see `web_address`.
    /// WAS (the person changes a page that is there, by the name it had): its name, its address, or both; refused
    /// when that page is gone, or when another page has the new name or the new address.
    /// With no WAS, the person gives a page: a name is one page's (said again with another address, the page is now
    /// there), and an address is one page's (given another name, that page has it now, unless the name is another's).
    /// BY (a session shows a page): it adds pages and moves its own and other sessions'. What the person gave it does
    /// not change: their page keeps its address and the name they gave it (one of theirs with no name may be given
    /// one), and a page shown under a name of theirs is kept beside it under a name of its own. ASK: the address is out
    /// on the web, and is not to be loaded until the person says so.
    #[allow(clippy::too_many_arguments)]
    pub fn product_set(
        &self,
        mid: &str,
        url: &Value,
        name: &Value,
        was: Option<&Value>,
        by: &str,
        now: Option<f64>,
        ask: bool,
    ) -> Result<bool> {
        let rows = self.rows()?;
        let mid = self.real(&rows, mid);
        let changing = was.is_some_and(|w| !w.is_null());
        let name = Self::page_name(name);
        let was = if changing {
            was.and_then(Self::page_name)
        } else {
            None
        };
        let (Some(mut name), Value::String(url)) = (name, url) else {
            return Ok(false);
        };
        if !rows.contains_key(&mid) || (changing && was.is_none()) {
            return Ok(false);
        }
        let url = strip(url).to_string();
        if !url.is_empty() && Self::web_address(&json!(url)).is_none() {
            return Ok(false);
        }
        let by: String = by.chars().filter(|ch| *ch as u32 >= 32).take(80).collect();
        let now = or_now(now);
        let key = Self::_name_key;
        let same_row = |a: &Row, b: &Row| (&a["matter"], &a["name"]) == (&b["matter"], &b["name"]);
        let done = self.book.tx(|c| {
            let (got, have) = self._pages(c, &rows, &mid)?;
            let have_get = |k: &str| have.iter().find(|(x, _)| x == k).map(|(_, r)| r.clone());
            let put = |r: &Row, f: &HashMap<&str, Value>| -> Result<()> {
                let pick = |k: &str| f.get(k).cloned().unwrap_or_else(|| r[k].clone());
                c.execute(
                    "UPDATE pages SET name = ?, url = ?, at = ?, by = ?, ask = ? WHERE matter = ? AND name = ?",
                    params![Arg(&pick("name")), Arg(&pick("url")), now, Arg(&pick("by")), Arg(&pick("ask")), Arg(&r["matter"]), Arg(&r["name"])],
                )?;
                Ok(())
            };
            let old = if changing { have_get(&key(was.as_deref().unwrap_or(""))) } else { None };
            if changing && old.is_none() {
                return Ok(false); // (the page that was to be changed is there no more: nothing else is touched in its place)
            }
            if url.is_empty() {
                let gone = if changing { old.clone() } else { have_get(&key(&name)) };
                if let Some(g) = gone {
                    c.execute("DELETE FROM pages WHERE matter = ? AND name = ?", params![Arg(&g["matter"]), Arg(&g["name"])])?;
                }
                return Ok(true);
            }
            // (http://host:port and http://host:port/ are one address)
            let bare = |x: &str| if x.ends_with('/') && x.matches('/').count() == 3 { x[..x.len() - 1].to_string() } else { x.to_string() };
            let same = got.iter().find(|r| bare(&text(&r["url"])) == bare(&url)).cloned();
            let mut named = have_get(&key(&name));
            if changing {
                let old = old.expect("a page to change");
                if named.as_ref().is_some_and(|n| !same_row(n, &old)) || same.as_ref().is_some_and(|s| !same_row(s, &old)) {
                    return Ok(false); // (another page has the name, or the address)
                }
                put(&old, &HashMap::from([("name", json!(name)), ("url", json!(url)), ("by", json!("")), ("ask", json!(0))]))?;
                return Ok(true);
            }
            if !by.is_empty()
                && let Some(same) = &same
            {
                // (a session shows an address that is a page already: shown again; one with no name may be given one)
                let mut f = HashMap::new();
                if !name.is_empty() && !truthy(&same["name"]) && named.is_none() {
                    f.insert("name", json!(name));
                }
                put(same, &f)?;
                return Ok(true);
            }
            if !by.is_empty() && named.as_ref().is_some_and(|n| !truthy(&n["by"])) {
                // (… under a name the person gave another page: kept beside it, under a name of its own)
                let free = (2..10).map(|i| format!("{name} {i}")).find(|n| n.chars().count() <= PAGE_NAME_MAX && have_get(&key(n)).is_none());
                let Some(free) = free else { return Ok(false) };
                name = free;
                named = None;
            }
            if by.is_empty()
                && let Some(same) = &same
            {
                // (the person gives an address that is a page already: it is theirs now, by the name they say)
                if !name.is_empty() && key(&text(&same["name"])) != key(&name) && named.is_some() {
                    return Ok(false);
                }
                let mut f = HashMap::from([("by", json!("")), ("ask", json!(0))]);
                if !name.is_empty() {
                    f.insert("name", json!(name));
                }
                put(same, &f)?;
                return Ok(true);
            }
            let asked = i64::from(!by.is_empty() && ask);
            if let Some(named) = &named {
                // (the page of that name is now there)
                put(named, &HashMap::from([("name", json!(name)), ("url", json!(url)), ("by", json!(by)), ("ask", json!(asked))]))?;
                return Ok(true);
            }
            if got.len() >= PAGES_MAX {
                return Ok(false);
            }
            c.execute(
                "INSERT INTO pages (matter, name, url, made, at, by, ask) VALUES (?, ?, ?, ?, ?, ?, ?)",
                params![mid, name, url, now, now, by, asked],
            )?;
            Ok(true)
        });
        match done {
            // (two at once gave one name: the second is not taken)
            Err(e)
                if e.downcast_ref::<rusqlite::Error>()
                    .and_then(rusqlite::Error::sqlite_error_code)
                    == Some(ErrorCode::ConstraintViolation) =>
            {
                Ok(false)
            }
            other => other,
        }
    }

    /// The person says a page a session put there, of an address out on the web, may be opened: whether there is
    /// such a page.
    pub fn product_ok(&self, mid: &str, name: &Value) -> Result<bool> {
        let rows = self.rows()?;
        let mid = self.real(&rows, mid);
        let Some(name) = Self::page_name(name) else {
            return Ok(false);
        };
        if !rows.contains_key(&mid) {
            return Ok(false);
        }
        self.book.tx(|c| {
            let r = self
                ._pages(c, &rows, &mid)?
                .1
                .into_iter()
                .find(|(k, _)| *k == Self::_name_key(&name))
                .map(|(_, r)| r);
            if let Some(r) = &r {
                c.execute(
                    "UPDATE pages SET ask = 0 WHERE matter = ? AND name = ?",
                    params![Arg(&r["matter"]), Arg(&r["name"])],
                )?;
            }
            Ok(r.is_some())
        })
    }

    /// A matter's product and what was remarked on it: {id, title, pages: [{name, url, at, by, ask}] (as they
    /// were made; those of matters merged into it with them), page (the name of the one last given or shown), url
    /// (its address, '' with none), repo, notes: [...]}, the notes the newest first, those dropped left out.
    pub fn product(&self, mid: &str) -> Result<Option<Value>> {
        let rows = self.rows()?;
        let mid = self.real(&rows, mid);
        let Some(m) = rows.get(&mid) else {
            return Ok(None);
        };
        let (pages, notes) = self.book.read(|c| {
            let mut have: Vec<Row> = self._pages(c, &rows, &mid)?.1.into_iter().map(|(_, r)| r).collect();
            have.sort_by(|a, b| num0(&a["made"]).total_cmp(&num0(&b["made"])).then_with(|| text(&a["name"]).cmp(&text(&b["name"]))));
            let pages: Vec<Value> = have
                .iter()
                .map(|r| json!({"name": r["name"], "url": r["url"], "at": r["at"], "by": r["by"], "ask": truthy(&r["ask"])}))
                .collect();
            // (those still to be dealt with first: what was dealt with long ago does not push them off the page)
            let mut notes = dicts(c, "SELECT * FROM notes WHERE matter = ? AND state != 'dropped' ORDER BY (state IN ('open', 'sending')) DESC, at DESC LIMIT 300", [&mid])?;
            for n in &mut notes {
                if n["state"] == "sending" {
                    n.insert("state".into(), json!("open")); // (in hand this moment: still open, as far as the page is told)
                }
            }
            Ok((pages, notes))
        })?;
        // (two given at one moment: the later made)
        let mut cur: Option<&Value> = None;
        for p in &pages {
            if cur.is_none_or(|c| num0(&p["at"]) >= num0(&c["at"])) {
                cur = Some(p);
            }
        }
        let title = if truthy(at(m, "title")) {
            at(m, "title").clone()
        } else {
            json!(basename(&text(at(m, "key"))))
        };
        Ok(Some(
            json!({"id": mid, "title": title, "pages": pages, "page": cur.map_or(json!(""), |c| c["name"].clone()),
            "url": cur.map_or(json!(""), |c| c["url"].clone()), "repo": at(m, "kind") == "repo", "notes": notes}),
        ))
    }

    /// A remark on a matter's product, at a spot of what was in view or on the whole: its id, or None. One too long is
    /// refused (`TooLong`), not cut short.
    #[allow(clippy::too_many_arguments)]
    pub fn note_add(
        &self,
        mid: &str,
        text_: &Value,
        url: &Value,
        x: &Value,
        y: &Value,
        w: &Value,
        h: &Value,
        now: Option<f64>,
    ) -> Result<Option<String>> {
        let rows = self.rows()?;
        let mid = self.real(&rows, mid);
        let t = strip(&crate::py::text(text_)).to_string();
        if !rows.contains_key(&mid) || t.is_empty() {
            return Ok(None);
        }
        if t.chars().count() > NOTE_MAX {
            return Err(TooLong.into());
        }
        let part = |v: &Value| {
            v.as_f64()
                .filter(|f| v.is_number() && (0.0..=1.0).contains(f))
        };
        let size = |v: &Value| {
            v.as_f64()
                .filter(|f| v.is_number() && *f > 0.0 && *f <= 20000.0)
                .map(|f| f.trunc() as i64)
        };
        let (mut x, mut y) = (part(x), part(y));
        if x.is_none() || y.is_none() {
            (x, y) = (None, None);
        }
        let now = or_now(now);
        let nid = format!(
            "n-{}",
            &sha1_hex(&format!(
                "{}\x1f{}",
                crate::py::float_repr(now),
                urandom_hex(4)?
            ))[..10]
        );
        let u = crate::py::text(url);
        let u = if WEB
            .find(&u)
            .is_some_and(|m| m.start() == 0 && m.end() == u.len())
        {
            py_str(url)
        } else {
            String::new()
        };
        self.book.tx(|c| {
            c.execute(
                "INSERT INTO notes (id, matter, url, x, y, w, h, text, at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![nid, mid, u, x, y, size(w), size(h), t, now],
            )?;
            Ok(())
        })?;
        Ok(Some(nid))
    }

    /// A remark of a matter dropped, or one that was dropped taken up again: whether it was. Nothing else is set
    /// this way: one that went to a session or became a task stays what it is.
    pub fn note_set(&self, mid: &str, nid: &Value, state: &str) -> Result<bool> {
        let rows = self.rows()?;
        let mid = self.real(&rows, mid);
        let frm = match state {
            "dropped" => "open",
            "open" => "dropped",
            _ => return Ok(false),
        };
        let Value::String(nid) = nid else {
            return Ok(false);
        };
        if !rows.contains_key(&mid) {
            return Ok(false);
        }
        let done = (state != "open").then(sturnus_base::now);
        self.book.tx(|c| {
            Ok(c.execute(
                "UPDATE notes SET state = ?, done = ? WHERE id = ? AND matter = ? AND state = ?",
                params![state, done, nid, mid, frm],
            )? > 0)
        })
    }

    /// The open remarks named, of one matter, taken in hand to be told or kept as tasks: (the matter as it now is,
    /// the remarks the oldest first, the words for its session). Taken once: asked for again, by another page or
    /// after a failure that was no failure, they are not there to take. Where a remark was put is said as parts of
    /// what was in view: the page inside cannot be read from here.
    pub fn notes_take(&self, mid: &str, nids: &Value) -> Result<(String, Vec<Value>, String)> {
        let rows = self.rows()?;
        let mid = self.real(&rows, mid);
        let want = match nids {
            Value::Array(a) => {
                crate::words::unique(a.iter().filter_map(Value::as_str).map(String::from))
            }
            _ => Vec::new(),
        };
        if !rows.contains_key(&mid) || want.is_empty() {
            return Ok((mid, Vec::new(), String::new()));
        }
        let notes = self.book.tx(|c| {
            let mut args: Vec<Value> = vec![json!(mid)];
            args.extend(want.iter().map(|n| json!(n)));
            // (made in the same moment, as a page sends several at once: in the order they were made. Fixed in 0.45.1:
            // they went in the order of their ids, which are made by chance)
            let notes = dicts(
                c,
                &format!("SELECT * FROM notes WHERE matter = ? AND state = 'open' AND id IN ({}) ORDER BY at, rowid", vec!["?"; want.len()].join(",")),
                params_from_iter(args.iter().map(Arg)),
            )?;
            for n in &notes {
                c.execute("UPDATE notes SET state = 'sending' WHERE id = ? AND state = 'open'", [text(&n["id"])])?;
            }
            Ok(notes)
        })?;
        if notes.is_empty() {
            return Ok((mid, Vec::new(), String::new()));
        }
        let pct = |v: &Value| (num0(v) * 100.0).round_ties_even() as i64;
        let dim = |v: &Value| if truthy(v) { py_str(v) } else { "?".into() };
        let where_ = |n: &Row| {
            if n["x"].is_null() {
                String::new()
            } else {
                format!(
                    " [at {}% from the left, {}% from the top of a view {}x{}]",
                    pct(&n["x"]),
                    pct(&n["y"]),
                    dim(&n["w"]),
                    dim(&n["h"])
                )
            }
        };
        let urls = crate::words::unique(
            notes
                .iter()
                .filter(|n| truthy(&n["url"]))
                .map(|n| text(&n["url"])),
        );
        let head = if urls.len() == 1 {
            format!("Remarks on the product as it is shown at {}", urls[0])
        } else {
            "Remarks on the product".to_string()
        };
        let page = |n: &Row| {
            if urls.len() > 1 && truthy(&n["url"]) {
                format!(" ({})", text(&n["url"]))
            } else {
                String::new()
            }
        };
        let lines: Vec<String> = notes
            .iter()
            .enumerate()
            .map(|(i, n)| format!("{}.{}{} {}", i + 1, where_(n), page(n), text(&n["text"])))
            .collect();
        let body = if notes.len() > 1 {
            format!("{head}:\n{}", lines.join("\n"))
        } else {
            format!("{head}: {}", lines[0].chars().skip(3).collect::<String>())
        };
        Ok((mid, notes.into_iter().map(Value::Object).collect(), body))
    }

    /// What became of remarks that were taken in hand: sent, task, or open again (they did not go).
    pub fn notes_went(&self, nids: &[String], state: &str) -> Result<usize> {
        if !["sent", "task", "open"].contains(&state) {
            return Ok(0);
        }
        let done = (state != "open").then(sturnus_base::now);
        self.book.tx(|c| {
            let mut n = 0;
            for id in nids {
                n += c.execute(
                    "UPDATE notes SET state = ?, done = ? WHERE id = ? AND state = 'sending'",
                    params![state, done, id],
                )?;
            }
            Ok(n)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_read_as_urlsplit_reads_it() {
        // (each as Python 3.9's web_address gives it)
        let w = |u: &str| Matters::web_address(&json!(u));
        for (u, want) in [
            (" http://127.0.0.1:8080/a ", Some("http://127.0.0.1:8080/a")),
            ("https://app.example:99999/x", None),
            ("http://[::1", None),
            ("https://u:p@app.example/", None),
            ("https://@x.example:8_0/", Some("https://@x.example:8_0/")),
            ("HTTP://x.example/", None),
            ("https://x.example:-1/", None),
            ("https://x.example:+80/", Some("https://x.example:+80/")),
            ("https://x.example:８０/", Some("https://x.example:８０/")),
            ("https://x.example:/", Some("https://x.example:/")),
            ("https://@x.example/", Some("https://@x.example/")),
            ("https://x℀y.example/", None),
            ("https://x.example:-0/", Some("https://x.example:-0/")),
            ("https://[::1]:80/", Some("https://[::1]:80/")),
            ("https://u@x.example/", None),
            ("https://:p@x.example/", None),
        ] {
            assert_eq!(w(u).as_deref(), want, "{u}");
        }
    }
}
