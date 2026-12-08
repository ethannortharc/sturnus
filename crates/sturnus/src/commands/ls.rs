//! The sessions at a terminal: `sturnus ls`, `sturnus open`. (`cell` 9147, `LS_FILE` 9163, `ls_rows` 9166, `ls_text`
//! 9186, `pick_session` 9200, `open_session` 9216; `main`'s `ls` and `open`, with a word and without.)

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::Result;
use serde_json::{Value, json};
use sturnus_base::py::{self, Row, at, truthy};
use sturnus_base::run::Run;
use sturnus_base::{tx, with_lang};
use sturnus_store::Book;
use sturnus_terms::{Loc, Terms, loc_of};

use super::wide::WIDE;
use super::{World, failed, lang_of, say};

/// The columns a character takes at a terminal: two for a wide one (`east_asian_width` W or F), else one.
fn width(ch: char) -> usize {
    let c = ch as u32;
    let i = WIDE.partition_point(|(_, last)| *last < c);
    if WIDE.get(i).is_some_and(|(first, _)| *first <= c) {
        2
    } else {
        1
    }
}

/// Text cut and padded to n columns of a terminal (a Chinese character takes two).
pub fn cell(s: &str, n: usize) -> String {
    let n = n as i64;
    let full: i64 = s.chars().map(|ch| width(ch) as i64).sum();
    if full <= n {
        return format!("{s}{}", " ".repeat((n - full) as usize));
    }
    let (mut out, mut w) = (String::new(), 0i64);
    for ch in s.chars() {
        let c = width(ch) as i64;
        if w + c > n - 1 {
            break;
        }
        out.push(ch);
        w += c;
    }
    format!("{out}…{}", " ".repeat((n - w - 1).max(0) as usize))
}

/// The list as last printed (`sturnus open 3` means its third), in the cache folder.
pub const LS_FILE: &str = "ls.json";

fn ls_file(cache: &Path) -> PathBuf {
    cache.join(LS_FILE)
}

/// A session as a terminal lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct LsRow {
    pub id: String,
    pub title: String,
    pub space: String,
    pub state: String,
    pub r#where: String,
    pub at: f64,
    pub archived: bool,
}

/// The sessions as a terminal lists them: the running ones first, then the latest; with --all the archived too. One
/// that the record has running, but whose pane is gone (the service was not there to see it end), is shown stopped.
pub fn ls_rows(book: &Book, terms: &Terms, every: bool) -> Result<Vec<LsRow>> {
    let names: HashMap<String, Value> = book
        .spaces()?
        .into_iter()
        .map(|sp| (py::py_str(at(&sp, "id")), at(&sp, "name").clone()))
        .collect();
    let mut out = Vec::new();
    for k in book.all()? {
        let archived = truthy(at(&k, "archived"));
        if archived && !every {
            continue;
        }
        let t = at(&k, "term");
        let loc = if truthy(t) { loc_of(t) } else { None };
        let state = py::py_str(at(&k, "state"));
        // (`T.there(loc) is not False`: a pane that cannot be asked about counts as there)
        let running = truthy(t)
            && state != "stopped"
            && loc
                .as_ref()
                .is_none_or(|l| terms.there(Some(l)) != Some(false));
        let r#where = if !running {
            tx("没有", "none").to_string()
        } else if loc.is_some() {
            let grp = py::py_str(py::get(t, "grp"));
            format!(
                "{} {}",
                py::py_str(py::get(t, "mux")),
                grp.strip_prefix("tmux:").unwrap_or(&grp)
            )
        } else {
            let origin = py::get(t, "origin");
            if truthy(origin) {
                py::py_str(origin)
            } else {
                tx("不在 Zellij 或 tmux 里", "not in Zellij or tmux").to_string()
            }
        };
        let space = match at(&k, "space") {
            Value::String(s) => names.get(s).filter(|n| truthy(n)).map(py::py_str),
            _ => None,
        };
        out.push(LsRow {
            id: py::py_str(at(&k, "id")),
            title: py::str_or(&[at(&k, "title"), at(&k, "name"), at(&k, "id")]),
            space: space.unwrap_or_else(|| tx("未归入", "none").to_string()),
            state: if running { state } else { "stopped".into() },
            r#where,
            at: py::num0(at(&k, "at")),
            archived,
        });
    }
    // (rank: waiting, working, idle first; whatever else, stopped among it, after them)
    let late = |r: &LsRow| !matches!(r.state.as_str(), "waiting" | "working" | "idle");
    out.sort_by(|a, b| {
        (a.archived, late(a))
            .cmp(&(b.archived, late(b)))
            .then(b.at.partial_cmp(&a.at).unwrap_or(std::cmp::Ordering::Equal))
    });
    if !every {
        out.truncate(40);
    }
    Ok(out)
}

/// The sessions as `sturnus ls` prints them; the ids listed are kept in the cache folder, for `sturnus open NUMBER`.
pub fn ls_text(book: &Book, terms: &Terms, cache: &Path, every: bool) -> Result<String> {
    let rows = ls_rows(book, terms, every)?;
    if rows.is_empty() {
        return Ok(tx(
            "还没有会话。在页面上开一个，或者在终端里直接运行 claude / codex。",
            "No sessions yet. Start one from the page, or just run claude / codex in a terminal.",
        )
        .into());
    }
    py::makedirs(cache, 0o777)?;
    let ids: Vec<Value> = rows.iter().map(|r| json!(r.id)).collect();
    sturnus_mail::put(&ls_file(cache), &Value::Array(ids), None)?;
    let word = |state: &str| match state {
        "working" => tx("工作中", "working").to_string(),
        "waiting" => tx("等你", "needs you").to_string(),
        "idle" => tx("空闲", "idle").to_string(),
        "stopped" => tx("已停止", "stopped").to_string(),
        // (a state the record should not hold: the Python stops at it with a KeyError)
        other => other.to_string(),
    };
    let mut lines = vec![format!(
        "{:>3}  {} {} {} {}",
        "",
        cell(tx("会话", "session"), 34),
        cell(tx("工作区", "workspace"), 16),
        cell(tx("状态", "state"), 9),
        tx("终端", "terminal")
    )];
    for (i, r) in rows.iter().enumerate() {
        let archived = if r.archived {
            tx("，已归档", ", archived")
        } else {
            ""
        };
        lines.push(format!(
            "{:>3}  {} {} {} {}",
            i + 1,
            cell(&r.title, 34),
            cell(&r.space, 16),
            cell(&format!("{}{archived}", word(&r.state)), 9),
            r.r#where
        ));
    }
    lines.push(String::new());
    lines.push(
        tx(
            "sturnus open 编号或名字：这个终端进到那条会话；已停止的先新开终端接着做",
            "sturnus open NUMBER or TITLE: this terminal goes to that session; a stopped one gets a new terminal first and goes on",
        )
        .into(),
    );
    Ok(lines.join("\n"))
}

/// `sturnus ls [--all]`.
pub(super) fn ls(w: &World, every: bool, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    with_lang(Some(lang_of(&w.config())), || {
        match w
            .book()
            .and_then(|book| ls_text(&book, &w.terms, &w.cache, every))
        {
            Ok(text) => {
                say(out, &text);
                0
            }
            Err(e) => failed(err, &e),
        }
    })
}

/// The ids of the list last printed, as `A.get(LS_FILE, [])` reads them: None when the file is not there or is no
/// JSON.
fn listed(cache: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(ls_file(cache)).ok()?;
    py::loads(&text).ok()
}

/// What can be counted and indexed of what the list's file holds: a list's items, a string's characters. (Anything
/// else true there stops the Python with a TypeError or KeyError; it is taken here as a list of nothing.)
fn items_of(v: Value) -> Vec<Value> {
    match v {
        Value::Array(a) => a,
        Value::String(s) => s.chars().map(|c| json!(c.to_string())).collect(),
        _ => Vec::new(),
    }
}

/// The session a person means at a terminal: its number in the list last printed, its id, its title (whole, else the
/// one title that holds the words). Returns (session, None) or (None, why).
pub fn pick_session(
    book: &Book,
    terms: &Terms,
    cache: &Path,
    words: &str,
) -> Result<(Option<Row>, Option<String>)> {
    let rows: Vec<Row> = book
        .all()?
        .into_iter()
        .filter(|k| !truthy(at(k, "archived")))
        .collect();
    if py::isdigit(words) {
        let ids = match listed(cache).filter(truthy) {
            Some(v) => items_of(v),
            None => ls_rows(book, terms, false)?
                .into_iter()
                .map(|r| json!(r.id))
                .collect(),
        };
        // (`int(words)`: a digit `int()` cannot read, '²', stops the Python with a ValueError; here it is no number)
        let n = py::py_int(words);
        let hit = rows.into_iter().find(|k| {
            n.is_some_and(|n| {
                0 < n && n as u64 <= ids.len() as u64 && py::eq(at(k, "id"), &ids[n as usize - 1])
            })
        });
        return Ok(match hit {
            Some(k) => (Some(k), None),
            None => (
                None,
                Some(
                    tx(
                        &format!("列表里没有第 {words} 条：先 sturnus ls"),
                        &format!("No number {words} in the list: run sturnus ls first"),
                    )
                    .to_string(),
                ),
            ),
        });
    }
    let name = |k: &Row| py::str_or(&[at(k, "title"), at(k, "name")]);
    let mut hits: Vec<&Row> = rows.iter().filter(|k| at(k, "id") == words).collect();
    if hits.is_empty() {
        hits = rows.iter().filter(|k| name(k) == words).collect();
    }
    if hits.is_empty() {
        let low = py::lower(words);
        hits = rows
            .iter()
            .filter(|k| py::lower(&name(k)).contains(&low))
            .collect();
    }
    Ok(match hits.len() {
        1 => (Some(hits[0].clone()), None),
        0 => (
            None,
            Some(
                tx(
                    &format!("没有叫这个的会话：{words}"),
                    &format!("No session by that name: {words}"),
                )
                .to_string(),
            ),
        ),
        _ => {
            let listed: Vec<String> = hits
                .iter()
                .take(12)
                .map(|k| format!("  {}", name(k)))
                .collect();
            (
                None,
                Some(format!(
                    "{}{}",
                    tx(
                        "有几条都对得上，用编号或写全一点：\n",
                        "Several match; use a number or more of the title:\n"
                    ),
                    listed.join("\n")
                )),
            )
        }
    })
}

/// This terminal goes to a session's terminal; a stopped session is given a new one first, on with its conversation.
/// Returns what to exit with: None, or the words on failure. (What the launch says is printed on OUT.)
pub fn open_session(w: &World, words: &str, out: &mut dyn Write) -> Result<Option<String>> {
    let book = w.book()?;
    let (k, why) = pick_session(&book, &w.terms, &w.cache, py::strip(words))?;
    let Some(k) = k else {
        return Ok(why);
    };
    let t = at(&k, "term");
    let mut loc: Option<Loc> = if truthy(t) { loc_of(t) } else { None };
    let state = py::py_str(at(&k, "state"));
    if truthy(t) && state != "stopped" && loc.is_none() {
        let origin = py::get(t, "origin");
        let (zh, en) = if truthy(origin) {
            (py::py_str(origin), py::py_str(origin))
        } else {
            ("来源不明".to_string(), "origin unknown".to_string())
        };
        return Ok(Some(
            tx(
                &format!("这条会话正在跑，但不在 Zellij 或 tmux 里（{zh}），这里进不去"),
                &format!(
                    "This session is running, but not in Zellij or tmux ({en}): it cannot be entered from here"
                ),
            )
            .to_string(),
        ));
    }
    let there = if state != "stopped" {
        w.terms.there(loc.as_ref())
    } else {
        Some(false)
    };
    if let (Some(at), None) = (&loc, there) {
        // (running where it cannot be told whether its pane is still there: another terminal on the same conversation
        // would be a second agent writing it. Fixed in 0.45.1: the Python launched it again)
        let mux = if at.mux == "zellij" {
            "Zellij"
        } else {
            at.mux.as_str()
        };
        return Ok(Some(
            tx(
                &format!("这条会话在 {mux} 里跑着，但这里看不出它的窗格还在不在：没有再开一个"),
                &format!(
                    "This session is running in {mux}, but whether its pane is still there cannot be told from here: nothing was started"
                ),
            )
            .to_string(),
        ));
    }
    let entered = loc.is_some() && there == Some(true);
    if !entered {
        let prefer = py::text(py::get(at(&k, "last_term"), "grp"));
        let id = py::py_str(at(&k, "id"));
        let r = match (w.launch)(&w.terms, &book, &w.config(), &id, &prefer)? {
            Ok(r) => r,
            Err(why) => return Ok(Some(why)),
        };
        say(out, &r.msg);
        loc = r.loc.clone();
        for _ in 0..40 {
            if loc.is_none() {
                loc = w.terms.marked(&r.marker);
            }
            if loc.is_some() {
                break;
            }
            (w.sleep)(0.25);
        }
        if loc.is_none() {
            return Ok(Some(
                tx(
                    "终端开了，但还没找到它在哪：过一会儿再运行一次",
                    "The terminal was opened but not found yet: run this again in a moment",
                )
                .to_string(),
            ));
        }
    }
    let loc = loc.expect("a place, found or given");
    let (ok, msg) = (w.enter)(&w.terms, &loc)?;
    Ok(if ok {
        None
    } else if msg.is_empty() {
        Some(tx("切不过去", "Could not switch there").to_string())
    } else {
        Some(msg)
    })
}

/// `sturnus open NUMBER|TITLE`: `sys.exit(open_session(words))`.
pub(super) fn open(w: &World, words: &str, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    with_lang(Some(lang_of(&w.config())), || {
        match open_session(w, words, out) {
            Ok(None) => 0,
            Ok(Some(why)) => {
                say(err, &why);
                1
            }
            Err(e) => failed(err, &e),
        }
    })
}

/// `sturnus open` with no word: the deck's address, opened in the browser.
pub fn open_deck(w: &World, out: &mut dyn Write) -> i32 {
    let cfg = w.config();
    let url = format!(
        "http://{}:{}",
        py::py_str(py::get(&cfg, "host")),
        py::py_str(py::get(&cfg, "port"))
    );
    say(out, &url);
    (w.run)(&Run::new([
        if w.mac { "open" } else { "xdg-open" },
        url.as_str(),
    ]));
    0
}
