//! The person's word on a matter, on where a word of theirs belongs, or something thrown in. (`matter_act` 5888; the
//! action `matter`, 4681.)

use std::collections::HashSet;
use std::sync::Arc;

use serde_json::{Value, json};
use sturnus_base::{py, py_len, py_slice, tx};
use sturnus_matters::{
    IDEA_MAX, Matters, NOTE_MAX, PAGE_NAME_MAX, PAGES_MAX, READ_MAX, TooLong, look_asked,
    team_asked,
};
use sturnus_store::line;

use super::{Desk, data, r_obj, said, with, word};
use crate::api::{Done, Obj};
use crate::web::Reply;

fn unknown() -> Done {
    said(false, tx("不认识的操作", "Unknown action"))
}

/// `ok, '' if ok else words`
fn ok_or(ok: bool, words: &str) -> Done {
    said(ok, if ok { "" } else { words })
}

/// `int(v)`, where the Python catches what it raises (TypeError, ValueError): None.
fn int_or_none(v: &Value) -> Option<i64> {
    match v {
        Value::Null | Value::Array(_) | Value::Object(_) => None,
        v => py::int_of(v),
    }
}

impl Desk {
    /// The person's word on a matter, on where a word of theirs belongs, or something thrown in.
    pub fn matter_act(self: &Arc<Self>, b: &Obj) -> anyhow::Result<Done> {
        let what = py::at(b, "do").as_str();
        let mid = word(b, "id");
        let m = &self.matters;
        let jid = word(b, "judged");
        let mut judged = Value::Null;
        if !jid.is_empty() && matches!(what, Some("say" | "idea" | "unsay")) {
            // (words the page sends on from a judging: that judging, of words for a matter, with nothing done about it
            // yet, and for 'say' and 'idea' the very words it read)
            judged = m.ask(&jid)?.unwrap_or(Value::Null);
            let same = what == Some("unsay")
                || py::get(&judged, "text").as_str()
                    == Some(py::strip(&py::text(py::at(b, "text"))));
            if !py::truthy(&judged) || py::get(&judged, "kind") != "say" || !same {
                return Ok(said(
                    false,
                    tx(
                        "找不到这句话的判断了，或者话已经变了：再说一遍",
                        "The reading of these words is gone, or the words changed: say them again",
                    ),
                ));
            }
        }
        let Some(what) = what else {
            return Ok(unknown());
        };
        match what {
            // (said at the line, no matter named: the bot's reading of it)
            "tell" => Ok(self
                .secretary_tell(py::at(b, "text"), true)?
                .unwrap_or_else(unknown)),
            // (a page of this machine handed on to the tailnet, so that another device can show it; or no longer)
            "relay" => match py::at(b, "url") {
                Value::String(url) => {
                    let from = py::at(b, "from").as_str().unwrap_or("");
                    self.pages
                        .web_relay(url, py::at(b, "on") != &Value::Bool(false), from)
                }
                _ => Ok(unknown()),
            },
            // (the step named for words that fit no matter, taken by the person)
            "next" => self.next_go(b),
            // (asked outright: answered from the record)
            "ask" => {
                let text = py::strip(&py::text(py::at(b, "text"))).to_string();
                if text.is_empty() {
                    return Ok(said(false, tx("先写问题", "Write a question first")));
                }
                let n = py_len(&text);
                if n > READ_MAX {
                    let (n, most) = (py::commas(n as i64), py::commas(READ_MAX as i64));
                    return Ok(said(
                        false,
                        tx(
                            &format!("问题太长了（{n} 字，最多 {most}）"),
                            &format!("The question is too long ({n} characters, {most} at most)"),
                        ),
                    ));
                }
                self.ask_outright(&text, &mid)
            }
            "team" | "team_stop" | "team_merge" | "team_clear" | "team_draft_drop" => {
                self.team_act(b)
            }
            // (an item of the matter's pages and files: the part of those has it; while it is not loaded, nobody)
            "file_name" | "file_pin" | "file_drop" | "file_back" | "file_move" | "file_ref"
            | "file_page" | "file_drive" => {
                // (a page added there is held to what `product` holds an address to: never this deck's own)
                if what == "file_page"
                    && self.pages.is_deck(py::at(b, "url").as_str().unwrap_or(""))
                {
                    return Ok(said(
                        false,
                        tx(
                            "地址不能是 Sturnus 自己",
                            "The address cannot be Sturnus itself",
                        ),
                    ));
                }
                match self.files.get() {
                    Some(files) => files.file_act(b),
                    None => Ok(unknown()),
                }
            }
            // (the page a matter's product is; never this deck's own address: a page of the deck inside the deck could
            // act as the person)
            "product" => {
                let (url, was) = (py::at(b, "url"), b.get("was"));
                let name = b.get("name").cloned().unwrap_or_else(|| json!(""));
                // (only text: nothing else is read as an address, a name, or "none")
                if !url.is_string()
                    || !name.is_string()
                    || !was.is_none_or(|w| w.is_null() || w.is_string())
                {
                    return Ok(unknown());
                }
                if Matters::page_name(&name).is_none() {
                    return Ok(said(
                        false,
                        tx(
                            &format!("名字用不了：一行，最多 {PAGE_NAME_MAX} 个字"),
                            &format!(
                                "This name cannot be used: one line, {PAGE_NAME_MAX} characters at most"
                            ),
                        ),
                    ));
                }
                let was = was.filter(|w| !w.is_null());
                let ok = !self.pages.is_deck(url.as_str().unwrap_or(""))
                    && m.product_set(&mid, url, &name, was, "", Some(self.now()), false)?;
                Ok(ok_or(
                    ok,
                    tx(
                        &format!(
                            "没有改成。地址要是一个完整的 http 或 https 网址，不带用户名密码，也不能是 Sturnus 自己；名字和地址不能和这件事的另一个页面相同；一件事最多 {PAGES_MAX} 个页面"
                        ),
                        &format!(
                            "Not changed. The address must be a whole http or https address, with no name and password in it, and not Sturnus itself; a name and an address cannot be those of another page of this matter; a matter has {PAGES_MAX} pages at most"
                        ),
                    ),
                ))
            }
            // (a matter with no page yet: where its product can be seen, as the deck finds it with no model asked)
            "product_find" => {
                let found = match self.bot.get() {
                    Some(bot) => bot.found_pages(&mid)?,
                    None => vec![],
                };
                Ok(data(true, json!({"found": found})))
            }
            // (… and one of those taken: kept among its pages, a built one served on this machine first)
            "product_take" => {
                let url = py::at(b, "url").as_str().unwrap_or("").to_string();
                let name = match self.bot.get() {
                    Some(bot) => {
                        let found: HashSet<String> = bot
                            .found_pages(&mid)?
                            .iter()
                            .map(|x| py::py_str(py::at(x, "url")))
                            .collect();
                        if found.contains(&url) {
                            bot.product_found(&mid, &url)?
                        } else {
                            None
                        }
                    }
                    None => None,
                };
                Ok(match name.filter(|n| !n.is_empty()) {
                    Some(name) => data(true, json!({"page": name})),
                    None => said(
                        false,
                        tx(
                            "这个地方现在打不开了：再找一次",
                            "That place cannot be opened now: look again",
                        ),
                    ),
                })
            }
            // (a page a session put there, of an address out on the web: the person says it may be opened)
            "product_ok" => {
                let name = py::at(b, "name");
                let ok = name.is_string() && m.product_ok(&mid, name)?;
                Ok(ok_or(ok, tx("没有这个页面", "No such page")))
            }
            // (a remark on the product, at a spot of what was in view or on the whole)
            "note" => {
                let at = |k: &str| py::at(b, k);
                let nid = match m.note_add(
                    &mid,
                    at("text"),
                    at("url"),
                    at("x"),
                    at("y"),
                    at("w"),
                    at("h"),
                    Some(self.now()),
                ) {
                    Ok(nid) => nid,
                    Err(e) if e.downcast_ref::<TooLong>().is_some() => {
                        let most = py::commas(NOTE_MAX as i64);
                        return Ok(said(
                            false,
                            tx(
                                &format!("太长了（最多 {most} 字）"),
                                &format!("Too long ({most} characters at most)"),
                            ),
                        ));
                    }
                    Err(e) => return Err(e),
                };
                Ok(match nid.filter(|n| !n.is_empty()) {
                    Some(nid) => data(true, json!({"note": nid})),
                    None => said(false, tx("先写点什么", "Write something first")),
                })
            }
            // (a remark of this matter dropped, or one that was dropped taken up again)
            "note_set" => {
                let state = match py::at(b, "state").as_str() {
                    Some("dropped") => "dropped",
                    Some("open") => "open",
                    _ => "",
                };
                let ok = m.note_set(&mid, &json!(word(b, "note")), state)?;
                Ok(ok_or(
                    ok,
                    tx(
                        "没有这一条，或者它已经发出去了",
                        "No such remark, or it has gone already",
                    ),
                ))
            }
            // (remarks turned into work: told to the matter's session as one message, or kept as tasks of its
            // repository)
            "note_send" => self.note_send(b, &mid),
            // (the person's answers at a sync, set against the record)
            "check" => {
                let live = Value::Object(self.matters_live());
                let tasks = self.matters_tasks();
                let out = m.check(
                    &mid,
                    py::at(b, "check"),
                    py::at(b, "answers"),
                    &live,
                    &tasks,
                    Some(self.now()),
                )?;
                Ok(match out.filter(py::truthy) {
                    Some(Value::Object(out)) => (true, Reply::Data(out)),
                    Some(other) => said(true, py::py_str(&other)),
                    None => said(
                        false,
                        tx(
                            "这几题变了，或者一题都没答",
                            "These questions have changed, or none was answered",
                        ),
                    ),
                })
            }
            "synced" => {
                let ok = m.synced(&mid, py::at(b, "at"), Some(self.now()))?;
                Ok(ok_or(ok, tx("没有这件事", "No such matter")))
            }
            // (a memory file put aside, or back: the one thing here that changes what an agent keeps)
            "rule" => {
                // (aside or back, said outright: nothing is read into a missing word)
                let on = py::at(b, "on");
                let ok = on.is_boolean() && self.remembered.rule_set(&word(b, "rule"), on)?;
                Ok(ok_or(
                    ok,
                    tx(
                        "没有这一条，或者它现在改不了",
                        "No such one, or it cannot be changed now",
                    ),
                ))
            }
            // (something learned from where the person sent their words, taken back out)
            "forget" => {
                let ok = m.forget(&word(b, "judged"))?;
                Ok(ok_or(ok, tx("没有这一条", "No such one")))
            }
            // (words judged to be for a matter, and the person stopped them before they went)
            "unsay" => {
                let ok = !jid.is_empty()
                    && m.ask_set(
                        &jid,
                        "dropped",
                        None,
                        None,
                        None,
                        &["judged"],
                        Some("say"),
                        None,
                        None,
                    )?;
                Ok(ok_or(
                    ok,
                    tx(
                        "这句话已经发出或处理过了",
                        "These words have gone or were dealt with already",
                    ),
                ))
            }
            "say" => self.say_to(b, &mid, &jid, &judged),
            // (thrown in: kept as said; it names a matter when it names exactly one)
            "idea" => {
                let text = py::strip(&py::text(py::at(b, "text"))).to_string();
                if !jid.is_empty() && !m.ask_claim(&jid)? {
                    return Ok(gone());
                }
                let mut kept_it = false;
                let out = (|| -> anyhow::Result<Done> {
                    let to = match word(b, "matter") {
                        t if !t.is_empty() => t,
                        _ => m.named(&text, None)?.unwrap_or_default(),
                    };
                    let how = if py::truthy(py::at(b, "matter")) {
                        "said"
                    } else if !to.is_empty() {
                        "named"
                    } else {
                        ""
                    };
                    let iid = match m.idea_add(&text, &to, how, Some(self.now())) {
                        Ok(iid) => iid,
                        // (kept whole or not at all: what is in the box stays there)
                        Err(e) if e.downcast_ref::<TooLong>().is_some() => {
                            let (n, most) = (
                                py::commas(py_len(&text) as i64),
                                py::commas(IDEA_MAX as i64),
                            );
                            return Ok(said(
                                false,
                                tx(
                                    &format!(
                                        "太长了（{n} 字，最多 {most}），没有保存。分成几条，或者放进文件里"
                                    ),
                                    &format!(
                                        "Too long ({n} characters, {most} at most): not kept. Split it, or put it in a file"
                                    ),
                                ),
                            ));
                        }
                        Err(e) => return Err(e),
                    };
                    kept_it = iid.as_deref().is_some_and(|i| !i.is_empty());
                    Ok(match iid.filter(|i| !i.is_empty()) {
                        Some(iid) => data(
                            true,
                            json!({"msg": tx("收着了", "Kept"), "idea": iid, "matter": to}),
                        ),
                        None => said(false, tx("先写点什么", "Write something first")),
                    })
                })();
                if !jid.is_empty() {
                    let state = if kept_it { "kept" } else { "judged" };
                    m.ask_set(
                        &jid,
                        state,
                        None,
                        None,
                        None,
                        &["sending"],
                        Some("say"),
                        None,
                        None,
                    )?;
                }
                out
            }
            "idea_set" => {
                let s = |k: &str| py::at(b, k).as_str();
                // (`clip(used, 200)` of whatever was given, once something was)
                let used = b.get("used").filter(|u| !u.is_null()).map(py::text);
                let ok = m.idea_set(&word(b, "idea"), s("state"), s("matter"), used.as_deref())?;
                Ok(ok_or(ok, tx("没有这一条", "No such note")))
            }
            "add" => {
                let new = m.add(&py::text(py::at(b, "title")), Some(self.now()))?;
                Ok(match new.filter(|n| !n.is_empty()) {
                    Some(new) => data(true, json!({"msg": "", "matter": new})),
                    None => said(false, tx("先起个名字", "Give it a name first")),
                })
            }
            // (where a word of the person belongs: their say stands over what is counted)
            "move" => {
                let ok = match (int_or_none(py::at(b, "seg")), int_or_none(py::at(b, "n"))) {
                    (Some(seg), Some(n)) => m.r#move(&word(b, "kept"), seg, n, &word(b, "to"))?,
                    _ => false,
                };
                Ok(ok_or(
                    ok,
                    tx(
                        "没有这句话，或没有这件事",
                        "No such word, or no such matter",
                    ),
                ))
            }
            "set" => {
                let s = |k: &str| py::at(b, k).as_str();
                let hidden = py::at(b, "hidden").as_bool();
                // (taken out of FROM, the project it was seen in: it may have been taken out, or gone to another, since)
                if let (Some(""), Some(from)) = (s("into"), s("from")) {
                    let rows = m.rows()?;
                    if m.real(&rows, &mid) != m.real(&rows, from) {
                        return Ok(ok_or(
                            false,
                            tx(
                                "它已经不在这个项目里了，没有动它",
                                "It is no longer in this project: left as it is",
                            ),
                        ));
                    }
                }
                let ok = m.set(&mid, s("title"), hidden, s("into"), s("before"))?;
                // (projects made one, or parted: their sessions are told accordingly from now on. Not written now, it
                // is as soon as the record is next gone through)
                if ok
                    && s("into").is_some()
                    && let Err(e) = crate::prefs::in_line(&self.cfg, m)
                {
                    self.note(&e.to_string(), false);
                }
                Ok(ok_or(
                    ok,
                    tx(
                        "没有这件事，或者不能这样并",
                        "No such matter, or it cannot be merged that way",
                    ),
                ))
            }
            _ => Ok(unknown()),
        }
    }

    /// `matter_act`'s `say`: words sent to a matter.
    fn say_to(
        self: &Arc<Self>,
        b: &Obj,
        mid: &str,
        jid: &str,
        judged: &Value,
    ) -> anyhow::Result<Done> {
        let m = &self.matters;
        // (words the page took to be for a matter only because they name it, and that are a page's name and nothing
        // more ("the board of the app"): that page. On a matter's own page, or sent to one the person picked, words
        // are words for its session, whatever they are: an answer of one word to an agent's question is "sync" too)
        let named = py::at(b, "named") == &Value::Bool(true);
        let only = m.real(&m.rows()?, mid);
        let text = py::at(b, "text");
        if jid.is_empty()
            && let Some(shown) = self.card_called(text, &only, !named)?
        {
            return Ok(shown);
        }
        // (words the page took to be for a matter only because they name it, that begin by asking to have something
        // opened or shown, and are no page's name by the rule: read by the bot first, which may know what is meant
        // (「打开 quelea 的管理端」: its product), rather than typed into a session unread. What the reading does not
        // make a page, a question or words for a matter goes on to the matter named, as before)
        if named && jid.is_empty() && team_asked(&py::text(text)).0 {
            // (「派一队把 flexproxy 做成…」: a team on that matter, drafted, not typed)
            return self.secretary_team(py::strip(&py::text(text)), &only);
        }
        let look = py::split(&py::lower(&py::text(text))).join(" ");
        if named
            && jid.is_empty()
            && py_len(&look) <= 80
            && look_asked(&look)
            && let Some(read) = self.secretary_tell(text, false)?
        {
            return Ok(read);
        }
        if !jid.is_empty() && !m.ask_claim(jid)? {
            // (taken in hand once: a second sending of the same words finds them gone)
            return Ok(gone());
        }
        let went = self.matter_say(mid, text, false);
        if !jid.is_empty() {
            // (where they went in the end is what the next judging learns from; not gone: judged words again)
            let ok = matches!(went, Ok((true, _)));
            let rows = m.rows()?;
            let state = if !ok {
                "judged"
            } else if m.real(&rows, &py::text(py::get(judged, "matter"))) == m.real(&rows, mid) {
                "sent"
            } else {
                "changed"
            };
            m.ask_set(
                jid,
                state,
                if ok { Some(mid) } else { None },
                None,
                None,
                &["sending"],
                Some("say"),
                None,
                None,
            )?;
            if let Ok((true, r)) = &went {
                // (the session they went to: what the page follows them by)
                m.ask_went(jid, &Value::Object(r_obj(r)), Some(self.now()))?;
            }
        }
        went
    }

    /// `matter_act`'s `note_send`: remarks turned into work.
    fn note_send(&self, b: &Obj, mid: &str) -> anyhow::Result<Done> {
        let m = &self.matters;
        let how = py::at(b, "how").as_str();
        if !matches!(how, Some("say" | "task")) {
            // (said outright: nothing is typed into a session because a word was missing)
            return Ok(said(false, tx("未知操作", "Unknown action")));
        }
        // (taken in hand first, for the matter as it is at this moment: two pages cannot both send them, and what is
        // told goes to that matter or not at all)
        let (real, notes, text) = m.notes_take(mid, py::at(b, "notes"))?;
        if notes.is_empty() {
            return Ok(said(
                false,
                tx(
                    "没有可以发的评论（可能已经发出去了）",
                    "There is no remark to send (they may have gone already)",
                ),
            ));
        }
        let ids: Vec<String> = notes.iter().map(|n| py::py_str(py::get(n, "id"))).collect();
        let mut went = "open";
        let out = (|| -> anyhow::Result<Done> {
            if how == Some("task") {
                let row = m.rows()?.get(&real).cloned().unwrap_or_else(|| json!({}));
                let key = py::text(py::get(&row, "key"));
                let scope = if py::get(&row, "kind") == "repo" && py::isdir(&key) {
                    self.tasks.scope_at(&key)
                } else {
                    None
                };
                let Some((scope, scope_name)) = scope else {
                    return Ok(said(
                        false,
                        tx(
                            "这件事没有仓库，记不成待办：发给它的会话，或者先收着",
                            "This matter has no repository to keep tasks for: send them to its session instead",
                        ),
                    ));
                };
                // (the whole remark is kept with the task; two remarks that only begin alike are two tasks)
                let mut made: HashSet<Option<String>> = HashSet::new();
                for n in &notes {
                    let t = py::py_str(py::get(n, "text"));
                    let title = if py_len(&t) <= 110 {
                        t.clone()
                    } else {
                        let id = py::py_str(py::get(n, "id"));
                        let tail = py_slice(&id, py_len(&id).saturating_sub(4), py_len(&id));
                        format!("{} #{tail}", line(&t, 100))
                    };
                    let op = json!({"do": "add", "who": "person", "scope": scope, "scope_name": scope_name,
                                    "now": py_slice(&t, 0, 300), "title": title});
                    made.insert((self.world.task_do)(op)?);
                }
                self.tasks_anew();
                went = "task";
                let n = made.len();
                return Ok(data(
                    true,
                    json!({"msg": tx(&format!("记成了 {n} 条待办"), &format!("Kept as {n} tasks")), "n": n}),
                ));
            }
            let (ok, r) = self.matter_say(&real, &json!(text), true)?;
            went = if ok { "sent" } else { "open" };
            Ok(if ok {
                (
                    true,
                    Reply::Data(with(r_obj(&r), &[("n", json!(notes.len()))])),
                )
            } else {
                (false, r)
            })
        })();
        m.notes_went(&ids, went)?;
        out
    }
}

fn gone() -> Done {
    said(
        false,
        tx(
            "这句话已经发出或处理过了",
            "These words have gone or were dealt with already",
        ),
    )
}
