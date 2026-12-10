//! What is said at the line and names no matter: a card called by name, a reading by a model (or by the bot, after it
//! looked things up), a question answered from the record, a team drafted, and the step the person takes. (`card_called`
//! 5653, `secretary_tell` 5670, `secretary_team` 5737, `team_step` 5761, `secretary_work` 5774, `next_go` 5796,
//! `secretary_answer` 5870.)

use std::collections::HashSet;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;

use serde_json::{Value, json};
use sturnus_base::{py, py_len, py_slice, tx};
use sturnus_matters::{
    ANSWER, IDEA_MAX, READ_MAX, TEAM_HINT, TEAM_N, WORK, clip, team_asked, terms_of,
};
use sturnus_store::py::described;
use sturnus_teams::guess_check;

use super::{Desk, data, dict, obj, r_obj, said, stripped, with};
use crate::api::{Ask, Done, Obj};
use crate::config::model_for;
use crate::deck_said::{Kind, Offer, normalized};
use crate::web::Reply;

/// `f'{type(e).__name__}: {e}'[:n]`
fn failed_words(e: &anyhow::Error, n: usize) -> String {
    py_slice(&described(e), 0, n).to_string()
}

/// `{**({'note': looked['note']} if looked and looked['note'] else {})}`
fn note_of(looked: Option<&Value>) -> Vec<(&'static str, Value)> {
    match looked.map(|l| py::get(l, "note")) {
        Some(n) if py::truthy(n) => vec![("note", n.clone())],
        _ => vec![],
    }
}

/// `j[k]` of a judging.
fn it(j: &Value, k: &str) -> anyhow::Result<Value> {
    py::item(j, k).cloned()
}

/// The ids of the cards (`{c['id'] for c in cards}`).
fn ids_of(cards: &[Value]) -> HashSet<String> {
    cards.iter().map(|c| py::py_str(py::get(c, "id"))).collect()
}

impl Desk {
    /// A thread of the part's own for an answer written in the background (`threading.Thread(target=…,
    /// daemon=True).start()`): the request answers at once. What the work raises it writes as the ask's failure itself;
    /// a panic is written the same way, so that no ask is left being worked on by a thread that is gone.
    fn background(
        self: &Arc<Self>,
        aid: &str,
        kind: &'static str,
        work: impl FnOnce(&Desk) + Send + 'static,
    ) {
        let (me, aid) = (self.clone(), aid.to_string());
        std::thread::spawn(move || {
            let went = std::panic::catch_unwind(AssertUnwindSafe(|| work(&me)));
            if let Err(p) = went {
                let words = p
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default();
                let e = py::raise("RuntimeError", words);
                if let Err(e) = me.matters.ask_set(
                    &aid,
                    "failed",
                    None,
                    Some(&failed_words(&e, 300)),
                    Some(&json!([])),
                    &["answering"],
                    Some(kind),
                    None,
                    None,
                ) {
                    tracing::error!(
                        "an answer in the background failed, and so did saying so: {e:#}"
                    );
                }
            }
        });
    }

    /// Words that are nothing but the name of something there is to see (「看板」, "show me the board of the app"):
    /// that page, at once and with no model asked. None: they are not that. OWN: the words are said to the matter ONLY
    /// (on its own page, or picked): then only words that ask with a verb count (「打开产品页面」; 「产品」 alone may be
    /// an answer to its agent), and a card a matter has is that matter's.
    pub fn card_called(&self, text: &Value, only: &str, own: bool) -> anyhow::Result<Option<Done>> {
        let m = &self.matters;
        let low = py::text(text);
        let mine = if own { only } else { "" };
        // (a page of a matter by the name it was given: 「打开 quelea 的控制台」)
        let page = m.page_named(&low, None, mine, own)?;
        if let Some((pm, pn)) = page.filter(|(pm, _)| only.is_empty() || pm == only) {
            m.ask_add(
                py::strip(&py::py_str(text)),
                "show",
                &pm,
                "product",
                "shown",
                Some(self.now()),
                None,
            )?;
            return Ok(Some(data(
                true,
                json!({"kind": "show", "card": "product", "span": "day", "matter": pm, "page": pn, "why": ""}),
            )));
        }
        let hit = m.card_named(&low, None, mine, own)?;
        // (ONLY: the matter the words were about to be sent to; a page of another is not what they name)
        let Some((card, mid, span)) =
            hit.filter(|(_, mid, _)| only.is_empty() || mid.is_empty() || mid == only)
        else {
            return Ok(None);
        };
        let why = if card == "review" {
            format!("{card}:{span}")
        } else {
            card.clone()
        };
        m.ask_add(
            py::strip(&py::py_str(text)),
            "show",
            &mid,
            &why,
            "shown",
            Some(self.now()),
            None,
        )?;
        let shown = self.shown(&json!(card), &json!(span), &json!(mid), None, &json!(""))?;
        Ok(Some((true, Reply::Data(shown))))
    }

    /// What was said at the line and named no matter, taken as the bot takes it. A model reads it once (it is told the
    /// matters, how they stand, and where the person's earlier words went in the end):
    /// - words for a matter: not sent. The page is told which matter and why, shows it, and sends them a few seconds
    ///   later unless the person changes it (words typed into a session cannot be taken back);
    /// - a question about the record: answered from the record by a second call, with no session woken;
    /// - anything else: not left lying. A second call looks through the record for what the words connect to and names
    ///   the one step that carries them out (begin on them, send them to a matter after all, or keep them as a
    ///   thought). The step is the person's to take;
    /// - a reading that failed, or no model that may read the words: kept as an idea, as said. Nothing said is ever
    ///   lost here.
    pub fn secretary_tell(
        self: &Arc<Self>,
        text: &Value,
        keep: bool,
    ) -> anyhow::Result<Option<Done>> {
        let text = stripped(text)?;
        if text.is_empty() {
            return Ok(Some(said(false, tx("先写点什么", "Write something first"))));
        }
        let m = &self.matters;
        let n = py_len(&text);
        if n > IDEA_MAX {
            let (n, most) = (py::commas(n as i64), py::commas(IDEA_MAX as i64));
            return Ok(Some(said(
                false,
                tx(
                    &format!("太长了（{n} 字，最多 {most}），没有保存。分成几条，或者放进文件里"),
                    &format!(
                        "Too long ({n} characters, {most} at most): not kept. Split it, or put it in a file"
                    ),
                ),
            )));
        }
        if let Some(shown) = self.card_called(&json!(text), "", false)? {
            return Ok(Some(shown));
        }
        if keep && team_asked(&text).0 {
            return self.secretary_team(&text, "").map(Some);
        }
        let tasks = self.matters_tasks();
        let desk = m.desk(
            &Value::Object(self.matters_live()),
            &tasks,
            Some(self.now()),
        )?;
        let cards: Vec<Value> = py::get(&desk, "cards")
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| py::truthy(py::get(c, "active")))
            .take(40)
            .cloned()
            .collect();
        let mut j = json!({"kind": "idea", "matter": "", "why": "", "terms": [], "days": 7});
        let mut failed = String::new();
        let mut looked: Option<Value> = None;
        if n > READ_MAX {
            // (not judged by its beginning: its end may say the opposite)
            let most = py::commas(READ_MAX as i64);
            failed = tx(
                &format!("太长，模型只读前 {most} 字，所以没让它判断"),
                &format!(
                    "too long: a model reads only the first {most} characters, so it was not asked"
                ),
            )
            .to_string();
        } else {
            let mut got: Option<Obj> = None;
            let bot = model_for(&self.cfg.all(), "bot").unwrap_or_default();
            let source = py::at(&bot, "source").as_str().unwrap_or("");
            if (self.world.runner)(source) {
                // (the bot looks things up first, on the agent it is set to)
                let mut read = || -> anyhow::Result<()> {
                    let bot = self
                        .bot
                        .get()
                        .ok_or_else(|| py::raise("RuntimeError", "the bot is not loaded"))?;
                    let (g, steps) = bot.bot_read(&text, None, None)?;
                    let g = got.insert(g);
                    let steps = bot.steps_said(&steps)?;
                    let note = g.remove("note").unwrap_or_else(|| json!(""));
                    looked = Some(json!({"steps": steps, "note": note}));
                    Ok(())
                };
                if let Err(e) = read() {
                    let words = py::str_of(&e);
                    let line = tx(
                        &format!("bot 没能先查再定，这次只判断了一次：{words}"),
                        &format!("The bot could not look things up first, and judged once instead: {words}"),
                    )
                    .to_string();
                    self.note(py_slice(&line, 0, 300), false);
                }
            }
            if let Some(g) = got {
                j = Value::Object(g);
            } else if !self.reads("summary") {
                failed = tx(
                    "总结模型的来源带着工具（Pi、Codex），不让它读你的话：在设置里换成 Claude Code 或 API",
                    "the summary model’s source runs with tools (Pi, Codex) and is not given your words: choose Claude Code or an API in the settings",
                )
                .to_string();
            } else {
                // (as before there was a bot to look things up: one reading, of the matters at work by their names)
                let judged = || -> anyhow::Result<Value> {
                    let prompt = m.judge_prompt(&text, &cards, None)?;
                    let how = Ask {
                        timeout: Some(60.0),
                        ..Ask::default()
                    };
                    let reply = self.model.ask(&prompt, "summary", &how)?;
                    let ids = ids_of(&cards);
                    let pages = m.pages_of(None)?;
                    Ok(m.judge_read(&reply, &ids, Some(&pages), None))
                };
                match judged() {
                    Ok(got) => j = got,
                    Err(e) => failed = failed_words(&e, 160),
                }
            }
        }
        // (the judging is read as the Python reads it, `j['…']`: a key it lacks raises KeyError where it is first read)
        let kind = it(&j, "kind")?;
        if kind == "show" {
            // (something that is there already, called up: the page opens it, and nothing more is asked of a model)
            let url = py::get(&j, "url").clone();
            if py::truthy(&url) {
                // (where the product can be seen, found by the bot: kept among the matter's pages, and that page shown)
                let matter = it(&j, "matter")?;
                let page = match self.bot.get() {
                    Some(bot) => bot.product_found(&py::py_str(&matter), &py::py_str(&url))?,
                    None => None,
                };
                let page = page.filter(|p| !p.is_empty());
                if let Some(o) = j.as_object_mut() {
                    o.insert("page".into(), json!(page.clone().unwrap_or_default()));
                }
                if page.is_none()
                    && let Some(l) = looked.as_mut().and_then(Value::as_object_mut)
                {
                    let note = format!(
                        "{}{}",
                        tx(
                            "找到的地址没能打开：",
                            "The address found could not be opened: "
                        ),
                        py::py_str(&url)
                    );
                    l.insert("note".into(), json!(note));
                }
            }
            let matter = it(&j, "matter")?;
            let card = it(&j, "card")?;
            // (all of it decided before anything is written: a judging with no span is shown for the usual one, a
            // day, as judge_read gives it. Fixed in 0.45.1: it raised KeyError after the ask was written)
            let span = match py::get(&j, "span") {
                Value::Null => json!("day"),
                s => s.clone(),
            };
            let why = it(&j, "why")?;
            let what = if card == "review" {
                format!("{}:{}", py::py_str(&card), py::py_str(&span))
            } else {
                py::text(&card)
            };
            m.ask_add(
                &text,
                "show",
                &py::text(&matter),
                &what,
                "shown",
                Some(self.now()),
                looked.as_ref(),
            )?;
            let page = py::or(py::get(&j, "page"), "");
            let shown = self.shown(&card, &span, &matter, Some(page), &why)?;
            return Ok(Some((
                true,
                Reply::Data(with(shown, &note_of(looked.as_ref()))),
            )));
        }
        if kind == "say" {
            let (matter, why) = (it(&j, "matter")?, it(&j, "why")?);
            let jid = m.ask_add(
                &text,
                "say",
                &py::text(&matter),
                &py::text(&why),
                "judged",
                Some(self.now()),
                looked.as_ref(),
            )?;
            let out = with(
                dict(&[
                    ("kind", json!("say")),
                    ("judged", json!(jid)),
                    ("matter", matter),
                    ("why", why),
                ]),
                &note_of(looked.as_ref()),
            );
            return Ok(Some((true, Reply::Data(out))));
        }
        if kind == "ask" {
            let (matter, why) = (it(&j, "matter")?, it(&j, "why")?);
            let aid = m.ask_add(
                &text,
                "ask",
                &py::text(&matter),
                &py::text(&why),
                "answering",
                Some(self.now()),
                looked.as_ref(),
            )?;
            let (a, t) = (aid.clone(), text.clone());
            self.background(&aid, "ask", move |d| d.secretary_answer(&a, &t, &j));
            return Ok(Some(data(true, json!({"kind": "ask", "ask": aid}))));
        }
        if !keep {
            // (asked only whether the words are a page, a question or words for a matter: they are none of these, or
            // could not be read. The caller sends them where they were going)
            return Ok(None);
        }
        if failed.is_empty() && self.reads("assist") {
            let (matter, why) = (it(&j, "matter")?, it(&j, "why")?);
            let aid = m.ask_add(
                &text,
                "work",
                &py::text(&matter),
                &py::text(&why),
                "answering",
                Some(self.now()),
                looked.as_ref(),
            )?;
            let (a, t) = (aid.clone(), text.clone());
            self.background(&aid, "work", move |d| d.secretary_work(&a, &t, &j, &cards));
            return Ok(Some(data(
                true,
                json!({"kind": "work", "ask": aid, "matter": matter}),
            )));
        }
        let matter = it(&j, "matter")?;
        let how = if py::truthy(&matter) { "judged" } else { "" };
        let iid = m.idea_add(&text, &py::text(&matter), how, Some(self.now()))?;
        let words = if failed.is_empty() {
            tx("收着了", "Kept").to_string()
        } else {
            tx(
                &format!("没让模型判断（{failed}），先收着了"),
                &format!("Not read by a model ({failed}): kept"),
            )
            .to_string()
        };
        Ok(Some(data(
            true,
            json!({"kind": "idea", "idea": iid, "matter": matter, "msg": words}),
        )))
    }

    /// Words that ask for a team (MT.team_asked): neither judged nor typed into a session, since a model asked only
    /// which matter they are for sends them to its session, and one agent begins alone on what was meant for several.
    /// The step "team" is drafted: a model writes the goal out from the words and the record, names the matter whose
    /// repository it is, a head count (the one said, else 3) and the check; the person changes what they like and sends
    /// it, or not. With no model that may read the words the step is offered as they were said.
    pub fn secretary_team(self: &Arc<Self>, text: &str, matter: &str) -> anyhow::Result<Done> {
        let m = &self.matters;
        let (_, n) = team_asked(text);
        let live = Value::Object(self.matters_live());
        let desk = m.desk(&live, &self.matters_tasks(), Some(self.now()))?;
        let every: Vec<Value> = py::get(&desk, "cards")
            .as_array()
            .cloned()
            .unwrap_or_default();
        // (and every matter with a repository, at work or not, on the desk or not: a team may be put on a quiet one)
        let seen = ids_of(&every);
        let mut quiet = Vec::new();
        for row in m.rows()?.values() {
            let key = py::text(py::get(row, "key"));
            if py::get(row, "kind") == "repo"
                && !py::truthy(py::get(row, "hidden"))
                && !py::truthy(py::get(row, "into_"))
                && !seen.contains(&py::py_str(py::get(row, "id")))
                && py::isdir(&key)
            {
                let title = py::or(py::get(row, "title"), py::basename(&key));
                quiet.push(json!({"id": py::get(row, "id"), "title": title, "st": "idle", "kind": "repo", "active": false}));
            }
        }
        let active = |c: &&Value| py::truthy(py::get(c, "active"));
        let mut cards: Vec<Value> = every.iter().filter(active).take(40).cloned().collect();
        let rest: Vec<Value> = every
            .iter()
            .filter(|c| !active(c) && py::get(c, "kind") == "repo")
            .cloned()
            .chain(quiet)
            .take(60)
            .collect();
        cards.extend(rest);
        let j = json!({"kind": "work", "matter": matter, "why": "", "terms": terms_of(text, 6), "days": 30, "team": true, "n": n});
        let aid = m.ask_add(
            text,
            "work",
            matter,
            tx("派一队", "a team"),
            "answering",
            Some(self.now()),
            None,
        )?;
        if py_len(text) <= READ_MAX && self.reads("assist") {
            let (a, t) = (aid.clone(), text.to_string());
            self.background(&aid, "work", move |d| d.secretary_work(&a, &t, &j, &cards));
        } else {
            let nx = m.next_of(
                &json!({"do": "team", "matter": matter, "prompt": text, "n": n}),
                text,
                matter,
                None,
            );
            let nx = self.team_step(nx, None)?;
            m.ask_set(
                &aid,
                "answered",
                None,
                Some(tx(
                    "没让模型读这句话，目标就是你说的原话：派出去之前可以写完整。",
                    "No model read these words: the goal is what you said. Write it out before sending the team.",
                )),
                Some(&json!([])),
                &["answering"],
                Some("work"),
                None,
                Some(&nx),
            )?;
        }
        Ok(data(
            true,
            json!({"kind": "work", "ask": aid, "matter": matter}),
        ))
    }

    /// A drafted team step made ready for the person: the head count said in the words wins over a model's, the check
    /// is the repository's own when none was named (TM.guess_check), and a matter with no repository is not offered.
    pub fn team_step(&self, mut nx: Value, n: Option<i64>) -> anyhow::Result<Value> {
        let m = &self.matters;
        let rows = m.rows()?;
        let row = rows
            .get(&m.real(&rows, &py::text(py::get(&nx, "matter"))))
            .cloned();
        let o = match nx.as_object_mut() {
            Some(o) => o,
            None => return Ok(nx),
        };
        if let Some(n) = n.filter(|n| *n != 0) {
            o.insert("n".into(), json!(TEAM_N.0.max(TEAM_N.1.min(n))));
        }
        let key = row
            .as_ref()
            .filter(|r| py::truthy(r) && py::get(r, "kind") == "repo")
            .map(|r| py::text(py::get(r, "key")))
            .filter(|k| py::isdir(k));
        match key {
            // (a team works in one repository: the person picks it)
            None => {
                o.insert("matter".into(), json!(""));
            }
            Some(key) if !py::truthy(py::at(o, "check")) => {
                o.insert("check".into(), json!(guess_check(&key)));
            }
            Some(_) => {}
        }
        Ok(nx)
    }

    /// Words that fit no matter, worked out: what in the record they connect to, and the one step that carries them
    /// out. Nothing is begun here: the step is kept with the words, for the person to take. Words a model finds ask for
    /// nothing are kept as a thought at once, with the matter they bear on.
    pub fn secretary_work(&self, aid: &str, text: &str, j: &Value, cards: &[Value]) {
        let m = &self.matters;
        let jm = py::text(py::get(j, "matter"));
        let team = py::truthy(py::get(j, "team"));
        let jn = py::as_int(py::get(j, "n"));
        let mut ids = ids_of(cards);
        if py::truthy(py::get(j, "matter")) {
            ids.insert(py::py_str(py::get(j, "matter")));
        }
        let work = || -> anyhow::Result<()> {
            let terms: Vec<String> = match py::get(j, "terms") {
                t if py::truthy(t) => py::items(t).iter().map(py::py_str).collect(),
                _ => terms_of(text, 6),
            };
            let days = py::int(&py::or(py::get(j, "days"), 0)).max(30);
            let tasks = self.matters_tasks();
            let (material, src) = m.material(&terms, days, &jm, &tasks, Some(self.now()), 14000)?;
            // (seen on the page while the model reads them)
            m.ask_found(aid, &src)?;
            let lines: Vec<String> = cards
                .iter()
                .map(|c| {
                    let last = py::or_ref(py::get(c, "last"), py::get(c, "text"));
                    format!(
                        "{} | {} | {} | {}",
                        py::py_str(py::get(c, "id")),
                        py::py_str(py::get(c, "title")),
                        py::py_str(py::get(c, "st")),
                        clip(&py::text(last), 90)
                    )
                })
                .collect();
            let matters = if lines.is_empty() {
                "(none yet)".to_string()
            } else {
                lines.join("\n")
            };
            let prompt = py::format(
                WORK,
                &[
                    ("text", py_slice(text, 0, READ_MAX)),
                    ("hint", if team { TEAM_HINT } else { "" }),
                    ("matters", &matters),
                    (
                        "material",
                        if material.is_empty() {
                            "(nothing in the record matched)"
                        } else {
                            &material
                        },
                    ),
                ],
            );
            let how = Ask {
                timeout: Some(180.0),
                ..Ask::default()
            };
            let reply = self.model.ask(&prompt, "assist", &how)?;
            let (answer, used, blocks, mut nx) =
                m.work_read(&reply, &src, text, &jm, Some(&ids), Some(&material))?;
            if team {
                // (asked for a team: a team it is, whatever the model named; the matter it was said to first, when it
                // named none)
                if py::get(&nx, "do") != "team" {
                    let prompt = if matches!(py::get(&nx, "do").as_str(), Some("start" | "say")) {
                        py::get(&nx, "prompt").clone()
                    } else {
                        json!("")
                    };
                    let matter = py::or(py::get(&nx, "matter"), py::or(py::get(j, "matter"), ""));
                    nx = m.next_of(
                        &json!({"do": "team", "matter": matter, "prompt": prompt, "n": py::get(j, "n")}),
                        text,
                        &jm,
                        Some(&ids),
                    );
                }
                let matter = py::or(py::get(&nx, "matter"), py::or(py::get(j, "matter"), ""));
                let mut o = obj(nx);
                o.insert("matter".into(), matter);
                nx = self.team_step(Value::Object(o), jn)?;
            }
            if py::get(&nx, "do") == "keep" {
                // (a thought: among the ideas, where the matter it bears on finds it)
                let nm = py::text(py::get(&nx, "matter"));
                let how = if nm.is_empty() { "" } else { "judged" };
                let iid = m.idea_add(text, &nm, how, Some(self.now()))?;
                if let Some(o) = nx.as_object_mut() {
                    o.insert("idea".into(), json!(iid.unwrap_or_default()));
                }
            }
            m.ask_set(
                aid,
                "answered",
                None,
                Some(&answer),
                Some(&json!(used)),
                &["answering"],
                Some("work"),
                Some(&json!(blocks)),
                Some(&nx),
            )?;
            Ok(())
        };
        if let Err(e) = work() {
            // (not worked out: said so, and the offer to begin on the words as they were said)
            let after = || -> anyhow::Result<()> {
                let seed = if team {
                    json!({"do": "team", "matter": py::or(py::get(j, "matter"), ""), "n": py::get(j, "n")})
                } else {
                    Value::Null
                };
                let nx = m.next_of(&seed, text, &jm, Some(&ids));
                let nx = if team { self.team_step(nx, jn)? } else { nx };
                m.ask_set(
                    aid,
                    "failed",
                    None,
                    Some(&failed_words(&e, 300)),
                    Some(&json!([])),
                    &["answering"],
                    Some("work"),
                    None,
                    Some(&nx),
                )?;
                Ok(())
            };
            if let Err(e2) = after() {
                tracing::error!(
                    "words could not be worked out ({e:#}), and saying so failed: {e2:#}"
                );
            }
        }
    }

    /// The step named for words that fit no matter, taken by the person: carried out ('go': the words go to the
    /// matter's session, or a session begins on them, in the matter's folder or in a folder of a workspace), kept as a
    /// thought, or dropped. Taken in hand once; one that did not go is open again.
    pub fn next_go(&self, b: &Obj) -> anyhow::Result<Done> {
        let m = &self.matters;
        let (aid, how) = (super::word(b, "ask"), py::at(b, "how"));
        let how = match how.as_str() {
            Some(h @ ("go" | "keep" | "drop")) => h,
            _ => return Ok(said(false, tx("不认识的操作", "Unknown action"))),
        };
        let row = m.ask(&aid)?.filter(py::truthy);
        let nx = match &row {
            Some(_) => m.next_take(&aid, Some(self.now()))?.filter(py::truthy),
            None => None,
        };
        let (Some(row), Some(nx)) = (row, nx) else {
            return Ok(said(
                false,
                tx(
                    "这一步已经做过了，或者没有这句话",
                    "This step was taken already, or there are no such words",
                ),
            ));
        };
        // (as it was, unless it goes)
        let mut after = json!({"state": py::get(&nx, "state")});
        let out = self.next_going(b, how, &row, &nx, &mut after);
        // (`finally`: what became of it is written whatever happened; what that raises goes up in place of the rest)
        m.next_set(&aid, &nx, &after)?;
        out
    }

    /// The body of `next_go`'s `try`: AFTER is what the `finally` writes.
    fn next_going(
        &self,
        b: &Obj,
        how: &str,
        row: &Value,
        nx: &Value,
        after: &mut Value,
    ) -> anyhow::Result<Done> {
        let m = &self.matters;
        let nm = py::get(nx, "matter");
        if how != "go" {
            // (the thought it is kept as is the one it was kept as before, open again; dropped, that one is dropped)
            let mut iid = py::get(nx, "idea").clone();
            if !py::truthy(&iid) {
                iid = if how == "keep" {
                    let how = if py::truthy(nm) { "judged" } else { "" };
                    json!(m.idea_add(
                        &py::text(py::get(row, "text")),
                        &py::text(nm),
                        how,
                        Some(self.now())
                    )?)
                } else {
                    json!("")
                };
            }
            let iid = py::or(&iid, "");
            if py::truthy(&iid) {
                let state = if how == "keep" { "open" } else { "dropped" };
                m.idea_set(&py::py_str(&iid), Some(state), None, None)?;
            }
            *after = json!({"state": if how == "keep" { "kept" } else { "dropped" }, "idea": iid});
            return Ok(data(
                true,
                json!({"msg": if how == "keep" { tx("记着了", "Kept") } else { tx("放下了", "Dropped") }}),
            ));
        }
        let text_given = b.get("text").filter(|t| !t.is_null());
        let emptied = text_given.is_some_and(|t| py::strip(&py::py_str(t)).is_empty());
        // (the words for the agent: the person's when they wrote any, else the ones named for the step. Words they
        // emptied are not replaced by the ones they took out)
        let words = || -> String {
            let own = py::strip(&py::text(py::at(b, "text"))).to_string();
            let w = if own.is_empty() {
                py::text(&py::or(py::get(nx, "prompt"), py::get(row, "text").clone()))
            } else {
                own
            };
            py::strip(&w).to_string()
        };
        if py::get(nx, "do") == "team" {
            // (a team put on a matter's repository, with the goal, head count and check as the person left them)
            let rows = m.rows()?;
            let asked = py::or(py::at(b, "matter"), py::or(nm, ""));
            let mid = m.real(&rows, &py::text(&asked));
            if emptied {
                return Ok(said(
                    false,
                    tx("先写要这一队做成什么", "Write what the team is to do first"),
                ));
            }
            let goal = words();
            let n = match b.get("n").filter(|n| !n.is_null()) {
                Some(n) => n.clone(),
                None => py::get(nx, "n").clone(),
            };
            let check = match py::at(b, "check") {
                Value::String(c) => c.clone(),
                _ => py::text(py::get(nx, "check")),
            };
            let check = py::strip(&check).to_string();
            let mut tb = dict(&[
                ("do", json!("team")),
                ("id", json!(mid)),
                ("goal", json!(goal)),
                ("n", n.clone()),
                ("check", json!(check)),
            ]);
            // (the workflow the person picked on the draft and what it asks for; none picked: the standard one)
            for k in ["workflow", "inputs"] {
                if py::truthy(py::at(b, k)) {
                    tb.insert(k.into(), py::at(b, k).clone());
                }
            }
            let (ok, r) = self.team_act(&tb)?;
            if !ok {
                return Ok((false, r));
            }
            let team = py::at(&r_obj(&r), "team").clone();
            *after = json!({"state": "done", "do": "team", "matter": mid, "prompt": goal, "n": n, "check": check, "team": team, "at": self.now()});
            if let Some(w) = tb.get("workflow") {
                after["workflow"] = w.clone();
            }
            let idea = py::get(nx, "idea");
            if py::truthy(idea) {
                m.idea_set(
                    &py::py_str(idea),
                    Some("used"),
                    Some(&mid).filter(|m| !m.is_empty()).map(|m| m.as_str()),
                    Some(&py::py_str(&team)),
                )?;
            }
            return Ok(data(
                true,
                json!({"team": team, "matter": mid, "msg": tx("派出去了", "The team is on it")}),
            ));
        }
        let rows = m.rows()?;
        let mid = if py::truthy(py::at(b, "matter")) {
            m.real(&rows, &py::py_str(py::at(b, "matter")))
        } else if py::truthy(py::at(b, "place")) {
            String::new()
        } else if py::truthy(nm) {
            m.real(&rows, &py::py_str(nm))
        } else {
            String::new()
        };
        let place = py::at(b, "place").as_str().unwrap_or("").to_string();
        if emptied {
            return Ok(said(
                false,
                tx("先写要交给它的话", "Write what it is to be told first"),
            ));
        }
        let prompt = words();
        if py_len(&prompt) > IDEA_MAX {
            return Ok(said(false, tx("太长了", "Too long")));
        }
        enum Go {
            Say,
            Begin,
        }
        let go = if !mid.is_empty() && rows.contains_key(&mid) {
            Go::Say
        } else if !place.is_empty() && place == py::strip(&place) && self.places()?.contains(&place)
        {
            // (a folder of a workspace as the record has it this moment, not as the page was last told, and named as
            // it is: what a session is begun in is this very folder, and no other that only reads like it)
            Go::Begin
        } else {
            return Ok(said(
                false,
                tx(
                    "选一件事，或者一个文件夹，在那里做",
                    "Pick a matter, or a folder, to do it in",
                ),
            ));
        };
        // (the bot's draft: words of the bot's, not the person's, though the session takes them as theirs. Sent as the
        // bot wrote it, it is the bot's; changed by the person but still beginning as it began (a short one: still
        // holding all of it), the bot's changed by them; rewritten, or no other than the person's own words, theirs.
        // Written down where it goes in)
        let drafted = py::text(py::get(nx, "prompt"));
        let composed = Offer::of(Kind::Bot, &drafted, sturnus_base::now())
            .filter(|_| normalized(&drafted) != normalized(&py::text(py::get(row, "text"))));
        let sent_at = sturnus_base::now();
        let went = match go {
            Go::Say => self.matter_say_as(&mid, &json!(prompt), false, composed.as_ref()),
            Go::Begin => self.kept.new_session(&dict(&[
                ("kind", py::or(&self.cfg.get("new_kind"), "claude")),
                ("cwd", json!(place)),
                ("prompt", json!(prompt)),
            ])),
        };
        let (ok, r) = match went {
            Ok(done) => done,
            Err(e) => {
                // (whether they went is not known: the step is theirs again, and says so)
                *after = json!({"state": "open", "maybe": self.now()});
                return Err(e);
            }
        };
        if !ok {
            return Ok((false, r));
        }
        // (gone: said so before anything else is done, so that nothing after this can have them go again)
        let r = r_obj(&r);
        let how_ = if mid.is_empty() || py::at(&r, "how") == "start" {
            "start"
        } else {
            "type"
        };
        let r = with(r, &[("how", json!(how_))]);
        let kept = py::or(py::at(&r, "kept"), "");
        let session = py::or(py::at(&r, "session"), "");
        *after = json!({"state": "done", "do": if how_ == "start" { "start" } else { "say" }, "matter": mid, "prompt": prompt, "kept": kept, "session": session, "how": how_, "at": self.now()});
        if matches!(go, Go::Begin)
            && let (Some(o), Some(kid)) = (&composed, kept.as_str())
        {
            // (a session begun with it: its first words. Said to a matter's session, `matter_say_as` wrote them down)
            crate::deck_said::record_offered(&self.book, o, kid, &prompt, sent_at);
        }
        let mut more = || -> anyhow::Result<()> {
            if !py::truthy(&after["session"]) {
                let title = if py::truthy(py::at(&r, "kept")) {
                    self.book
                        .get(&py::py_str(py::at(&r, "kept")))?
                        .map(|k| py::at(&k, "title").clone())
                        .unwrap_or(Value::Null)
                } else {
                    json!("")
                };
                after["session"] = py::or(&title, "");
            }
            let idea = py::get(nx, "idea");
            if py::truthy(idea) {
                m.idea_set(
                    &py::py_str(idea),
                    Some("used"),
                    Some(&mid).filter(|m| !m.is_empty()).map(|m| m.as_str()),
                    Some(&py::py_str(&after["session"])),
                )?;
            }
            Ok(())
        };
        let _ = more();
        Ok((true, Reply::Data(r)))
    }

    /// The folders of the workspaces not put away, as the record has them this moment, that are there.
    fn places(&self) -> anyhow::Result<HashSet<String>> {
        let mut out = HashSet::new();
        for sp in self.book.spaces()? {
            if py::truthy(py::at(&sp, "archived")) {
                continue;
            }
            for p in py::items(py::at(&sp, "places")) {
                let path = py::py_str(py::get(&p, "path"));
                if py::isdir(&path) {
                    out.insert(path);
                }
            }
        }
        Ok(out)
    }

    /// A question answered from the record: what it is answered from is gathered here, a model writes the answer from
    /// that alone, and the sources it names are kept with it. No session is woken, nothing is typed anywhere.
    pub fn secretary_answer(&self, aid: &str, text: &str, j: &Value) {
        let m = &self.matters;
        let jm = py::text(py::get(j, "matter"));
        let work = || -> anyhow::Result<()> {
            if !self.reads("assist") {
                return Err(py::raise(
                    "RuntimeError",
                    tx(
                        "辅助模型的来源带着工具（Pi、Codex），不让它读记录：在设置里换成 Claude Code 或 API",
                        "the assistant model’s source runs with tools (Pi, Codex) and is not given the record: choose Claude Code or an API in the settings",
                    ),
                ));
            }
            let terms: Vec<String> = py::items(&py::or(py::get(j, "terms"), json!([])))
                .iter()
                .map(py::py_str)
                .collect();
            let days = py::int(&py::or(py::get(j, "days"), 7));
            let tasks = self.matters_tasks();
            let (material, src) = m.material(&terms, days, &jm, &tasks, Some(self.now()), 14000)?;
            // (seen on the page while the model reads them)
            m.ask_found(aid, &src)?;
            if material.is_empty() {
                // (not where it ends: the offer to have a session find out)
                let nx = m.next_of(
                    &json!({"do": "start", "matter": jm, "why": tx("记录里没有", "not in the record")}),
                    text,
                    &jm,
                    None,
                );
                m.ask_set(
                    aid,
                    "answered",
                    None,
                    Some(tx(
                        "记录里没有找到和这个问题有关的内容。可以让一条会话去查。",
                        "Nothing in the record was found for this question. A session can find out.",
                    )),
                    Some(&json!([])),
                    &["answering"],
                    Some("ask"),
                    None,
                    Some(&nx),
                )?;
                return Ok(());
            }
            let prompt = py::format(
                ANSWER,
                &[("q", py_slice(text, 0, READ_MAX)), ("material", &material)],
            );
            let how = Ask {
                timeout: Some(180.0),
                ..Ask::default()
            };
            let reply = self.model.ask(&prompt, "assist", &how)?;
            let (answer, used, blocks) = m.answer_read(&reply, &src, Some(&material))?;
            m.ask_set(
                aid,
                "answered",
                None,
                Some(&answer),
                Some(&json!(used)),
                &["answering"],
                Some("ask"),
                Some(&json!(blocks)),
                None,
            )?;
            Ok(())
        };
        if let Err(e) = work() {
            let failed = m.ask_set(
                aid,
                "failed",
                None,
                Some(&failed_words(&e, 300)),
                Some(&json!([])),
                &["answering"],
                Some("ask"),
                None,
                None,
            );
            if let Err(e2) = failed {
                tracing::error!(
                    "a question could not be answered ({e:#}), and saying so failed: {e2:#}"
                );
            }
        }
    }

    /// A question asked outright (`matter_act`'s `ask`): answered from the record in the background.
    pub(crate) fn ask_outright(self: &Arc<Self>, text: &str, mid: &str) -> anyhow::Result<Done> {
        let aid = self
            .matters
            .ask_add(text, "ask", "", "", "answering", Some(self.now()), None)?;
        let j = json!({"terms": terms_of(text, 6), "days": 30, "matter": mid});
        let (a, t) = (aid.clone(), text.to_string());
        self.background(&aid, "ask", move |d| d.secretary_answer(&a, &t, &j));
        Ok(data(true, json!({"kind": "ask", "ask": aid})))
    }
}
