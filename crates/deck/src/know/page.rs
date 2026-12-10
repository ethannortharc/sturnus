//! The person's list of learned notes (情报 → 「学到的」) and what the person does to one: set it aside (it is
//! no longer a hit), put it back (it stands, and the person's word on it holds: no session calls it wrong or puts
//! another in its place from then on; and the note that stood in its place, if it was replaced, is set aside: the
//! person chose the old one), let go of that hold (sessions may change it again, unless the person rewrote it), or
//! rewrite it in place (it is then the person's, and no session changes it; the words a session gave it to be found
//! by go with the session's text).
//!
//! Both are the web's: `GET /api/know?learned=1` and `POST /api/know` pass the deck's gate (from this machine or the
//! person's own devices, signed in, the deck's own page asking, to the port), as every action of the page does. No
//! question a session leaves in the mail home is of this kind, and nothing `amail` hands in is read here.

use std::collections::HashMap;

use rusqlite::{OptionalExtension, params};
use serde_json::{Map, Value, json};
use sturnus_base::tx;

use super::index::one_line;
use super::learn::{COLUMNS, Note, a_note_id, index_note, note_in, note_text, same_of};
use super::{Know, NOTE_LEAST, NOTE_MOST, NOTES_LISTED, lock};
use crate::api::Done;
use crate::web::{Answer, Asked, Reply};

/// A note as the page is given it: with the lines of the note that replaced it and of the note the person put back
/// that set it aside (`aside_line`), and the notes set aside when the person put this one back (`put_aside`).
fn shown(
    n: &Note,
    lines: &HashMap<String, String>,
    put_aside: &HashMap<String, Vec<String>>,
) -> Value {
    json!({
        "id": n.id, "kind": n.kind, "text": n.text, "about": n.about, "by": n.by, "mine": n.mine,
        "held": n.held, "at": n.at, "uses": n.uses, "used_at": n.used_at, "state": n.state,
        "replaced_by": n.replaced_by,
        "replaced_line": lines.get(&n.replaced_by).cloned().unwrap_or_default(),
        "wrong_why": n.wrong_why, "wrong_by": n.wrong_by,
        "aside_for": n.aside_for,
        "aside_line": lines.get(&n.aside_for).cloned().unwrap_or_default(),
        "put_aside": put_aside.get(&n.id).cloned().unwrap_or_default(),
    })
}

/// Notes followed from the one a note was replaced by, at most: past that a chain of replacements is not followed.
const CHAIN_MOST: usize = 100;

fn said(ok: bool, msg: &str, more: Value) -> anyhow::Result<Done> {
    let mut m = Map::new();
    m.insert("msg".into(), json!(msg));
    if let Value::Object(o) = more {
        m.extend(o);
    }
    Ok((ok, Reply::Data(m)))
}

fn no(zh: &str, en: &str) -> anyhow::Result<Done> {
    said(false, tx(zh, en), json!({}))
}

impl Know {
    /// The notes, the newest first (`NOTES_LISTED` at most), by the matter each is in now: `{groups: [{id, title,
    /// notes}], n, more}`; a matter's group comes before another when its newest note is newer, and the notes of no
    /// matter come last, together.
    pub fn learned_view(&self) -> anyhow::Result<Value> {
        let (notes, n) = self.book.read(|c| {
            let mut st = c.prepare(&format!(
                "SELECT {COLUMNS} FROM learned ORDER BY at DESC, id LIMIT ?"
            ))?;
            let notes = st
                .query_map([NOTES_LISTED], Note::of_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let n: i64 = c.query_row("SELECT COUNT(*) FROM learned", [], |r| r.get(0))?;
            Ok((notes, n))
        })?;
        let lines: HashMap<String, String> =
            notes.iter().map(|x| (x.id.clone(), x.line())).collect();
        let mut put_aside: HashMap<String, Vec<String>> = HashMap::new();
        for x in notes
            .iter()
            .filter(|x| !x.aside_for.is_empty() && x.state == "aside")
        {
            put_aside
                .entry(x.aside_for.clone())
                .or_default()
                .push(x.id.clone());
        }
        let (rows, titles) = self.titles();
        let rec = self.record();
        let mut order: Vec<String> = vec![];
        let mut by: HashMap<String, Vec<Value>> = HashMap::new();
        for x in &notes {
            let mid = rec.real(&rows, &x.matter);
            if !by.contains_key(&mid) {
                order.push(mid.clone());
            }
            by.entry(mid)
                .or_default()
                .push(shown(x, &lines, &put_aside));
        }
        // (the notes of no matter, together at the end)
        order.sort_by_key(|m| m.is_empty());
        let groups: Vec<Value> = order
            .into_iter()
            .map(|mid| {
                let title = if mid.is_empty() {
                    String::new()
                } else {
                    titles.get(&mid).cloned().unwrap_or_else(|| mid.clone())
                };
                json!({"id": mid, "title": title, "notes": by.remove(&mid).unwrap_or_default()})
            })
            .collect();
        Ok(json!({
            "ok": true, "now": self.now(), "groups": groups, "n": n,
            "more": (n as usize).saturating_sub(notes.len()),
        }))
    }

    /// `GET /api/know?learned=1`: the person's list of learned notes. Nothing else is asked here yet.
    pub fn page_answer(&self, a: &Asked) -> Answer {
        let req = a.req;
        if req.query("learned").as_deref() != Some("1") {
            return Answer::json(req, &json!({"ok": false}), 404);
        }
        match self.learned_view() {
            Ok(v) => Answer::json(req, &v, 200),
            Err(e) => {
                tracing::warn!("know: the learned notes could not be listed: {e:#}");
                let msg = tx(
                    "记录现在读不出来，过一会儿再试",
                    "The record cannot be read just now: try again in a moment",
                );
                Answer::json(req, &json!({"ok": false, "msg": msg}), 503)
            }
        }
    }

    /// `POST /api/know`: what the person does to a note. `{do: aside, id}` sets one that stands aside (no longer a
    /// hit); `{do: back, id}` puts one set aside, replaced or found wrong back (it stands again, and is held: no
    /// session changes it from then on), and when it was replaced, sets aside the session's note that stands in its
    /// place now (the end of the chain of replacements: the person chose the old one; a note that is the person's
    /// own stays); `{do: free, id}` lets go of a note held so (sessions may replace it or call it wrong again; one
    /// the person rewrote stays theirs); `{do: rewrite, id, text}` rewrites one in place, and it is the person's from
    /// then on (the words it was to be found by, a session's, go). The person's word holds over any session's: a note
    /// of a session the person may change whatever it is.
    pub fn page_act(&self, body: &Value) -> anyhow::Result<Done> {
        let what = body.get("do").and_then(Value::as_str).unwrap_or("");
        let id = body.get("id").and_then(Value::as_str).unwrap_or("");
        if !matches!(what, "aside" | "back" | "free" | "rewrite") {
            return no("没有这个动作", "No such action");
        }
        if !a_note_id(id) {
            return no("没有这条", "No such note");
        }
        let text = match what {
            "rewrite" => {
                let t = note_text(body.get("text").and_then(Value::as_str).unwrap_or(""));
                let n = t.chars().count();
                if n < NOTE_LEAST {
                    return no(
                        &format!("至少要写 {NOTE_LEAST} 个字"),
                        &format!("At least {NOTE_LEAST} characters, please"),
                    );
                }
                if n > NOTE_MOST {
                    return no(
                        &format!("最多 {NOTE_MOST} 个字，现在是 {n} 个"),
                        &format!("At most {NOTE_MOST} characters; this is {n}"),
                    );
                }
                t
            }
            _ => String::new(),
        };
        let now = self.now();
        let mut set_aside: Option<String> = None;
        let got = {
            let _held = lock(&self.learning);
            self.book
                .tx(|c| -> anyhow::Result<Result<Note, (&str, &str)>> {
                    let Some(n) = note_in(c, id)? else {
                        return Ok(Err(("没有这条", "No such note")));
                    };
                    match what {
                        "aside" if n.state != "stands" => {
                            return Ok(Err((
                                "这条已经不算数了，不用再搁置",
                                "This note does not stand now: there is nothing to set aside",
                            )));
                        }
                        "aside" => {
                            c.execute(
                                "UPDATE learned SET state = 'aside', changed = ? WHERE id = ?",
                                params![now, id],
                            )?;
                        }
                        "back" if n.state == "stands" => {
                            return Ok(Err(("这条本来就算数", "This note stands already")));
                        }
                        "back" => {
                            c.execute(
                                "UPDATE learned SET state = 'stands', replaced_by = '', wrong_why = '', wrong_by = '', \
                                 wrong_at = NULL, held = 1, aside_for = '', changed = ? WHERE id = ?",
                                params![now, id],
                            )?;
                            // (the note that stands in its place now: the end of the chain of replacements)
                            let mut next = if n.state == "replaced" {
                                n.replaced_by.clone()
                            } else {
                                String::new()
                            };
                            let mut seen = vec![n.id.clone()];
                            while !next.is_empty() && seen.len() <= CHAIN_MOST && !seen.contains(&next) {
                                let Some(x) = note_in(c, &next)? else {
                                    break;
                                };
                                seen.push(next.clone());
                                if x.state == "replaced" {
                                    next = x.replaced_by.clone();
                                    continue;
                                }
                                if x.stands() && !x.the_person_s() {
                                    c.execute(
                                        "UPDATE learned SET state = 'aside', aside_for = ?, changed = ? WHERE id = ?",
                                        params![id, now, x.id],
                                    )?;
                                    let x = note_in(c, &x.id)?.unwrap_or(x);
                                    index_note(c, &x, now)?;
                                    set_aside = Some(x.id);
                                }
                                break;
                            }
                        }
                        "free" if !n.held => {
                            return Ok(Err((
                                "这条没有被你恢复过，没有什么可放开的",
                                "This note is not held by you: there is nothing to let go",
                            )));
                        }
                        "free" => {
                            c.execute(
                                "UPDATE learned SET held = 0, changed = ? WHERE id = ?",
                                params![now, id],
                            )?;
                        }
                        _ => {
                            let same = same_of(&text);
                            let other: Option<String> = c
                                .query_row(
                                    "SELECT id FROM learned WHERE matter = ? AND same = ? AND id != ? LIMIT 1",
                                    params![n.matter, same, id],
                                    |r| r.get(0),
                                )
                                .optional()?;
                            if other.is_some() {
                                return Ok(Err((
                                    "同一件事里已经有一条一样的了",
                                    "The same note is there already in this matter",
                                )));
                            }
                            c.execute(
                                "UPDATE learned SET text = ?, same = ?, about = '', mine = 1, changed = ? \
                                 WHERE id = ?",
                                params![text, same, now, id],
                            )?;
                        }
                    }
                    let n = note_in(c, id)?.unwrap_or(n);
                    index_note(c, &n, now)?;
                    Ok(Ok(n))
                })?
        };
        let n = match got {
            Ok(n) => n,
            Err((zh, en)) => return no(zh, en),
        };
        self.write_start();
        let (zh, en) = match what {
            "aside" => (
                "搁置了：agent 查不到它了，可以再恢复".to_string(),
                "Set aside: agents no longer find it; it can be put back".to_string(),
            ),
            "back" => match &set_aside {
                Some(x) => (
                    format!("恢复了：agent 又能查到它，会话不能再改它；替换它的那条（{x}）搁置了"),
                    format!(
                        "Put back: agents find it again, and no session changes it now; the note that stood in its \
                         place ({x}) is set aside"
                    ),
                ),
                None => (
                    "恢复了：agent 又能查到它，会话不能再改它".to_string(),
                    "Put back: agents find it again, and no session changes it now".to_string(),
                ),
            },
            "free" if n.mine => (
                "放开了；这条是你改写过的，会话还是不能改它".to_string(),
                "Let go; you rewrote it, so it stays yours and no session changes it".to_string(),
            ),
            "free" => (
                "放开了：会话又可以替换它，或说它有错".to_string(),
                "Let go: sessions may replace it or call it wrong again".to_string(),
            ),
            _ => (
                "改好了：这条现在是你的，会话不能再改它".to_string(),
                "Rewritten: it is yours now, and no session changes it".to_string(),
            ),
        };
        said(
            true,
            tx(&zh, &en),
            json!({"id": n.id, "state": n.state, "mine": n.mine, "held": n.held, "line": one_line(&n.text, 80),
                   "set_aside": set_aside}),
        )
    }
}
