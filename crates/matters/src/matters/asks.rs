//! The bot: what was said at the line and named no matter; the step that carries out words that fit no matter, and
//! where words went; what a model answers, read defensively; what a question is answered from.

use std::collections::HashSet;
use std::sync::LazyLock;

use anyhow::Result;
use regex::Regex;
use rusqlite::{params, params_from_iter};
use serde_json::{Map, Value, json};
use sturnus_store::py::{Arg, dicts, one};

use super::{Matters, Pages, Rows, among, at, or_now};
use crate::py::{
    basename, clip, clipv, day_text, dumps, get, is_int, is_num, items, loads, lower, num, num0,
    or, py_str, sha1_hex, squash, strip, text, truthy,
};
use crate::words::{MATTER_CARDS, card_needs_matter, re};
use crate::{
    BLOCK_MAX, FOUND_MAX, IDEA_MAX, JUDGE, NEXT_DO, NEXT_STATES, READ_MAX, TEAM_N, WEB, day_start,
};

/// The states a judging or an answer is taken from by default (`ask_set`'s FRM).
pub const ASK_FROM: &[&str] = &["judged", "sending", "answering"];

/// An answer that came as something that could not be read (the Python's ValueError): not shown as it came, since
/// braces and quotes are no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unread;

impl std::fmt::Display for Unread {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the answer came as something that could not be read")
    }
}

impl std::error::Error for Unread {}

static TEAM_ID: LazyLock<Regex> = LazyLock::new(|| re(r"\At-[0-9a-f]{8}\z"));
static FILE_URL: LazyLock<Regex> = LazyLock::new(|| re(r"\A(?:file:[\w.\-/ ()（）]{1,200})\z"));
static MARK: LazyLock<Regex> = LazyLock::new(|| re(r"\[(S\d{1,3})\]"));
static SPACES: LazyLock<Regex> = LazyLock::new(|| re(r"\s+"));
static CN_STOP: LazyLock<Regex> = LazyLock::new(|| re("[，。；：！？、（）【】「」『』《》“”‘’]"));

/// The first N characters of a string (`s[:n]`).
fn head(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn ins(m: &mut Map<String, Value>, k: &str, v: Value) {
    m.insert(k.to_string(), v);
}

impl Matters {
    // ---------- the bot: what was said at the line and named no matter ----------

    /// LOOKED: what the bot looked at before it decided, and what it said to the person ({steps: [{tool, arg}], note}).
    #[allow(clippy::too_many_arguments)]
    pub fn ask_add(
        &self,
        text_: &str,
        kind: &str,
        matter: &str,
        why: &str,
        state: &str,
        now: Option<f64>,
        looked: Option<&Value>,
    ) -> Result<String> {
        let now = or_now(now);
        let aid = format!(
            "a-{}",
            &sha1_hex(&format!("{}\x1f{text_}", crate::py::float_repr(now)))[..10]
        );
        let looked = looked
            .filter(|l| truthy(l))
            .map_or(String::new(), |l| dumps(l, false));
        self.book.tx(|c| {
            c.execute(
                "INSERT OR REPLACE INTO asks (id, text, at, kind, matter, why, state, looked) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                params![aid, head(text_, IDEA_MAX), now, kind, matter, clip(why, 120), state, looked],
            )?;
            Ok(())
        })?;
        Ok(aid)
    }

    /// What the bot looked at for some words, as it was kept: {steps: [{tool, arg}], note}, or None.
    pub fn looked_read(raw: &Value) -> Option<Value> {
        let v = match raw {
            r if !truthy(r) => Value::Null,
            Value::String(s) => loads(s)?,
            _ => return None,
        };
        let Value::Object(v) = v else { return None };
        let steps: Vec<Value> = items(&or(v.get("steps").unwrap_or(&Value::Null), json!([])))
            .iter()
            .filter(|x| x.is_object() && get(x, "tool").is_string())
            .map(|x| json!({"tool": clipv(get(x, "tool"), 20), "arg": clipv(get(x, "arg"), 80)}))
            .take(12)
            .collect();
        let note = match v.get("note") {
            Some(Value::String(s)) => clip(s, 300),
            _ => String::new(),
        };
        Some(json!({"steps": steps, "note": note}))
    }

    /// What became of it: taken from one of the states FRM only (and of KIND, when named), in one step, so that two
    /// who try the same thing do not both do it. One that has its end keeps it.
    #[allow(clippy::too_many_arguments)]
    pub fn ask_set(
        &self,
        aid: &str,
        state: &str,
        final_: Option<&str>,
        answer: Option<&str>,
        sources: Option<&Value>,
        frm: &[&str],
        kind: Option<&str>,
        blocks: Option<&Value>,
        next: Option<&Value>,
    ) -> Result<bool> {
        let mut q = format!(
            "UPDATE asks SET state = ?, final = COALESCE(?, final), answer = COALESCE(?, answer), sources = COALESCE(?, sources), blocks = COALESCE(?, blocks), next = COALESCE(?, next), done = ? WHERE id = ? AND state IN ({})",
            vec!["?"; frm.len()].join(",")
        );
        let done = if ASK_FROM.contains(&state) {
            Value::Null
        } else {
            json!(sturnus_base::now())
        };
        let mut args: Vec<Value> = vec![
            json!(state),
            final_.map_or(Value::Null, |x| json!(x)),
            answer.map_or(Value::Null, |x| json!(x)),
            sources.map_or(Value::Null, |x| json!(dumps(x, false))),
            blocks.map_or(Value::Null, |x| json!(dumps(x, false))),
            next.map_or(Value::Null, |x| json!(dumps(x, false))),
            done,
            json!(aid),
        ];
        args.extend(frm.iter().map(|s| json!(s)));
        if let Some(kind) = kind.filter(|k| !k.is_empty()) {
            q.push_str(" AND kind = ?");
            args.push(json!(kind));
        }
        self.book
            .tx(|c| Ok(c.execute(&q, params_from_iter(args.iter().map(Arg)))? > 0))
    }

    /// Take judged words in hand to send or keep them: only once, and only while nothing was done with them.
    pub fn ask_claim(&self, aid: &str) -> Result<bool> {
        self.ask_set(
            aid,
            "sending",
            None,
            None,
            None,
            &["judged"],
            Some("say"),
            None,
            None,
        )
    }

    /// At the deck's start: nothing is answering or sending any more. A question whose answer was being written
    /// when the deck stopped has none; words taken in hand and not sent are judged words again.
    pub fn settle(&self) -> Result<()> {
        self.book.tx(|c| {
            c.execute("UPDATE asks SET state = 'failed', answer = 'interrupted', done = ? WHERE kind = 'ask' AND state = 'answering'", [sturnus_base::now()])?;
            // (words being worked out when the deck stopped: not worked out, and the step still theirs to take; a step
            // taken in hand and not carried out is open again)
            for r in dicts(c, "SELECT id, text, matter, kind, state, next FROM asks WHERE kind IN ('work', 'ask') AND (state = 'answering' OR next LIKE '%\"going\"%')", [])? {
                let nx = self.next_read(&r["next"]);
                if r["kind"] == "work" && r["state"] == "answering" {
                    let nx = self.next_of(&Value::Null, &py_str(&r["text"]), &text(&r["matter"]), None);
                    c.execute("UPDATE asks SET state = 'failed', answer = 'interrupted', next = ?, done = ? WHERE id = ?", params![dumps(&nx, false), sturnus_base::now(), text(&r["id"])])?;
                } else if let Some(Value::Object(mut nx)) = nx
                    && nx.get("state") == Some(&json!("going"))
                {
                    // (whether the words went before the deck stopped is not known: the step is the person's again, and says so)
                    let maybe = or(nx.get("taken").unwrap_or(&Value::Null), json!(sturnus_base::now()));
                    ins(&mut nx, "state", json!("open"));
                    ins(&mut nx, "maybe", maybe);
                    c.execute("UPDATE asks SET next = ? WHERE id = ?", params![dumps(&Value::Object(nx), false), text(&r["id"])])?;
                }
            }
            c.execute("UPDATE asks SET state = 'judged' WHERE kind = 'say' AND state = 'sending'", [])?;
            c.execute("UPDATE notes SET state = 'open' WHERE state = 'sending'", [])?; // (remarks taken in hand and never told: open again)
            Ok(())
        })
    }

    pub fn ask(&self, aid: &str) -> Result<Option<Value>> {
        let Some(r) = self
            .book
            .read(|c| one(c, "SELECT * FROM asks WHERE id = ?", [aid]))?
        else {
            return Ok(None);
        };
        // (what is kept is read as what comes from a model is: a row written by another version is no reason for the page to fail)
        let read = || -> Option<(Vec<Value>, Vec<Value>)> {
            let raw = text(&r["sources"]);
            let sources = loads(if raw.is_empty() { "[]" } else { &raw })?;
            let sources: Vec<Value> = match sources {
                Value::Array(a) => a
                    .into_iter()
                    .filter(|x| x.is_object() && get(x, "id").is_string())
                    .collect(),
                Value::Object(_) | Value::String(_) => Vec::new(),
                _ => return None, // (no list: the Python stops at it, and keeps neither)
            };
            let raw = text(&r["blocks"]);
            let blocks = loads(if raw.is_empty() { "[]" } else { &raw })?;
            let ids: HashSet<String> = sources.iter().map(|x| text(&x["id"])).collect();
            Some((sources.clone(), Self::blocks_read(&blocks, &ids, None)))
        };
        let (sources, blocks) = read().unwrap_or_default();
        // (what was found in the record for these words, before a model read it: the page shows the looking as it goes)
        let found: Vec<Value> = {
            let raw = text(&r["found"]);
            match loads(if raw.is_empty() { "[]" } else { &raw }) {
                Some(Value::Array(a)) => a
                    .into_iter()
                    .filter(|x| x.is_object() && get(x, "id").is_string())
                    .take(FOUND_MAX)
                    .collect(),
                _ => Vec::new(),
            }
        };
        let mut out = r.clone();
        ins(&mut out, "sources", json!(sources));
        ins(&mut out, "blocks", json!(blocks));
        ins(&mut out, "found", json!(found));
        ins(
            &mut out,
            "next",
            self.next_read(&r["next"]).unwrap_or(Value::Null),
        );
        ins(&mut out, "went", self.went_read(&r["went"]));
        ins(
            &mut out,
            "looked",
            Self::looked_read(&r["looked"]).unwrap_or(Value::Null),
        );
        Ok(Some(Value::Object(out)))
    }

    /// What the record was found to hold for these words, kept while they are still being read: the pieces handed to
    /// the model, each as a source is kept. It stays beside what the answer then names as used.
    pub fn ask_found(&self, aid: &str, src: &[Value]) -> Result<bool> {
        let found = Value::Array(src.iter().take(FOUND_MAX).cloned().collect());
        self.book.tx(|c| {
            Ok(c.execute(
                "UPDATE asks SET found = ? WHERE id = ? AND state = 'answering'",
                params![dumps(&found, false), aid],
            )? > 0)
        })
    }

    pub fn asks(&self, since: f64, kind: Option<&str>, limit: i64) -> Result<Vec<Value>> {
        let rows = self.book.read(|c| match kind.filter(|k| !k.is_empty()) {
            Some(k) => dicts(c, "SELECT id, text, at, kind, matter, why, state, final, done, next, went, looked FROM asks WHERE at >= ? AND kind = ? ORDER BY at DESC LIMIT ?", params![since, k, limit]),
            None => dicts(c, "SELECT id, text, at, kind, matter, why, state, final, done, next, went, looked FROM asks WHERE at >= ? ORDER BY at DESC LIMIT ?", params![since, limit]),
        })?;
        Ok(rows
            .into_iter()
            .map(|mut r| {
                let (nx, went, looked) = (
                    self.next_read(&r["next"]),
                    self.went_read(&r["went"]),
                    Self::looked_read(&r["looked"]),
                );
                ins(&mut r, "next", nx.unwrap_or(Value::Null));
                ins(&mut r, "went", went);
                ins(&mut r, "looked", looked.unwrap_or(Value::Null));
                Value::Object(r)
            })
            .collect())
    }

    // ---------- the step that carries out words that fit no matter, and where words went ----------

    /// How words that fit no matter stand, in a word: being worked out, their step waiting on the person, handed on
    /// (and then as the WORD they became in the session stands), kept as a thought (and then as that IDEA stands: it
    /// may have been used or dropped elsewhere since), dropped, or not worked out.
    pub fn work_st(a: &Value, word: Option<&Value>, idea: Option<&Value>) -> String {
        let nx = get(a, "next");
        let nst = get(nx, "state");
        if get(a, "state") == "answering" {
            return "asking".into();
        }
        if nst == "done"
            && let Some(w) = word.filter(|w| truthy(w))
            && among(get(w, "st"), &["go", "done", "cut", "none"])
        {
            return text(get(w, "st"));
        }
        if among(nst, &["kept", "dropped"])
            && let Some(i) = idea.filter(|i| truthy(i))
        {
            return match get(i, "state").as_str() {
                Some("used") => "used",
                Some("dropped") => "dropped",
                _ => "idea",
            }
            .into();
        }
        match nst.as_str() {
            Some("open") => "next",
            Some("going") => "go",
            Some("done") => "handed",
            Some("kept") => "idea",
            Some("dropped") => "dropped",
            _ if get(a, "state") == "failed" => "failed",
            _ if get(a, "kind") == "ask" => "asked",
            _ => "idea",
        }
        .into()
    }

    /// The word in a session that a step's words became once handed on: said in that session, the same words, at
    /// the handing on or after it; of several, the first. None when it is not among WORDS (yet). (Its place in WORDS.)
    pub fn became(nx: &Value, words: &[Value]) -> Option<usize> {
        if !truthy(nx) || get(nx, "state") != "done" || !truthy(get(nx, "kept")) {
            return None;
        }
        let same = |t: &Value| head(strip(&SPACES.replace_all(&text(t), " ")), 200);
        let (want, when) = (same(get(nx, "prompt")), num0(&or(get(nx, "at"), 0)) - 30.0);
        let mut best: Option<usize> = None;
        for (i, w) in words.iter().enumerate() {
            if get(w, "kept") == get(nx, "kept")
                && same(get(w, "text")) == want
                && num0(&or(get(w, "at"), 0)) >= when
                && best
                    .is_none_or(|b| num0(&or(get(w, "at"), 0)) < num0(&or(get(&words[b], "at"), 0)))
            {
                best = Some(i);
            }
        }
        best
    }

    /// `_plain`: a string or a number as text of at most N characters; anything else ''.
    pub fn _plain(v: &Value, n: usize) -> String {
        match v {
            Value::String(_) | Value::Number(_) => clip(&py_str(v), n),
            _ => String::new(),
        }
    }

    /// The step as it is kept: what a model named (NX), made sure of. One that cannot be read is the offer to begin on
    /// the words as they were said: an offer does nothing until the person takes it.
    pub fn next_of(
        &self,
        nx: &Value,
        text_: &str,
        matter: &str,
        ids: Option<&HashSet<String>>,
    ) -> Value {
        let empty = json!({});
        let nx = if nx.is_object() { nx } else { &empty };
        let known = among(get(nx, "do"), NEXT_DO);
        let mut doit = if known {
            text(get(nx, "do"))
        } else {
            "start".into()
        };
        let m = get(nx, "matter");
        let mut mid = match m.as_str() {
            Some(s) if ids.is_none_or(|ids| ids.contains(s)) => s.to_string(),
            _ => String::new(),
        };
        if !known {
            mid = if ids.is_none_or(|ids| ids.contains(matter)) {
                matter.to_string()
            } else {
                String::new()
            };
        }
        if doit == "say" && mid.is_empty() {
            doit = "start".into();
        }
        let prompt = head(
            strip(get(nx, "prompt").as_str().unwrap_or("")),
            READ_MAX * 2,
        );
        let prompt = if doit == "keep" {
            String::new()
        } else if prompt.is_empty() {
            head(strip(text_), READ_MAX * 2)
        } else {
            prompt
        };
        let mut out = Map::new();
        ins(&mut out, "do", json!(doit));
        ins(&mut out, "matter", json!(mid));
        ins(&mut out, "prompt", json!(prompt));
        ins(&mut out, "why", json!(Self::_plain(get(nx, "why"), 120)));
        ins(
            &mut out,
            "state",
            json!(if doit == "keep" { "kept" } else { "open" }),
        );
        if doit == "team" {
            out.extend(Self::_team_of(nx));
        }
        Value::Object(out)
    }

    /// What a team's step carries beyond the goal: a head count (1 to 8; the usual when none or nonsense is named) and
    /// the check every merge must pass (one line; empty when not known).
    pub fn _team_of(nx: &Value) -> Map<String, Value> {
        let n = get(nx, "n");
        let n = if is_int(n) {
            match (n.as_i64(), n.as_u64()) {
                (Some(i), _) if TEAM_N.0 <= i && i <= TEAM_N.1 => i,
                (Some(i), _) if i > TEAM_N.1 => TEAM_N.1,
                (None, Some(_)) => TEAM_N.1,
                _ => TEAM_N.2,
            }
        } else {
            TEAM_N.2
        };
        let check = strip(get(nx, "check").as_str().unwrap_or(""));
        let check = if !check.contains('\n') && check.chars().count() <= 1000 {
            check
        } else {
            ""
        };
        let mut out = Map::new();
        ins(&mut out, "n", json!(n));
        ins(&mut out, "check", json!(check));
        if let Some(t) = get(nx, "team").as_str().filter(|t| TEAM_ID.is_match(t)) {
            // (the team it became, once sent)
            ins(&mut out, "team", json!(t));
        }
        out
    }

    pub fn next_read(&self, raw: &Value) -> Option<Value> {
        let nx = match raw {
            Value::String(s) if !s.is_empty() => loads(s)?,
            _ => return None,
        };
        if !nx.is_object()
            || !among(get(&nx, "do"), NEXT_DO)
            || !among(get(&nx, "state"), NEXT_STATES)
        {
            return None;
        }
        let mut out = Map::new();
        ins(&mut out, "do", nx["do"].clone());
        ins(
            &mut out,
            "matter",
            json!(Self::_plain(get(&nx, "matter"), 60)),
        );
        ins(
            &mut out,
            "prompt",
            json!(get(&nx, "prompt").as_str().unwrap_or("")),
        );
        ins(&mut out, "why", json!(Self::_plain(get(&nx, "why"), 120)));
        ins(&mut out, "state", nx["state"].clone());
        ins(&mut out, "idea", json!(Self::_plain(get(&nx, "idea"), 40)));
        if let Value::Object(w) = self.went_read(&nx) {
            out.extend(w);
        }
        for k in ["taken", "maybe", "at"] {
            let v = get(&nx, k);
            if is_num(v) && num0(v) > 0.0 {
                ins(&mut out, k, v.clone());
            }
        }
        if nx["do"] == "team" {
            out.extend(Self::_team_of(&nx));
        }
        Some(Value::Object(out))
    }

    /// Where words went: the session that got them, how, and when. {} when they went nowhere yet.
    pub fn went_read(&self, raw: &Value) -> Value {
        let w = match raw {
            Value::String(s) if s.is_empty() => Value::Null,
            Value::String(s) => match loads(s) {
                Some(w) => w,
                None => return json!({}),
            },
            other => other.clone(),
        };
        let kept = get(&w, "kept");
        if !w.is_object() || !kept.is_string() || !truthy(kept) {
            return json!({});
        }
        let when = get(&w, "at");
        json!({"kept": Self::_plain(kept, 60), "session": Self::_plain(get(&w, "session"), 120),
            "how": if get(&w, "how") == "start" { "start" } else { "type" }, "at": if is_num(when) { when.clone() } else { json!(0) }})
    }

    /// Kept with judged words once they are sent: the session they went to.
    pub fn ask_went(&self, aid: &str, r: &Value, now: Option<f64>) -> Result<Value> {
        let mut m = r.as_object().cloned().unwrap_or_default();
        ins(&mut m, "at", json!(or_now(now)));
        let w = self.went_read(&Value::Object(m));
        if truthy(&w) {
            self.book.tx(|c| {
                Ok(c.execute(
                    "UPDATE asks SET went = ? WHERE id = ?",
                    params![dumps(&w, false), aid],
                )?)
            })?;
        }
        Ok(w)
    }

    /// Take the step in hand to carry it out or to settle it: once, and only while it is not carried out. The step
    /// as it was, or None. One that has been in hand for ten minutes was never put down (what became of it could not
    /// be written): it is the person's again, and says that its words may have gone.
    pub fn next_take(&self, aid: &str, now: Option<f64>) -> Result<Option<Value>> {
        let now = or_now(now);
        self.book.tx(|c| {
            let r = one(c, "SELECT next FROM asks WHERE id = ? AND kind IN ('work', 'ask') AND state IN ('answered', 'failed')", [aid])?;
            let mut nx = r.and_then(|r| self.next_read(&r["next"]));
            if let Some(Value::Object(x)) = &mut nx
                && x.get("state") == Some(&json!("going"))
                && now - x.get("taken").map_or(now, num0) > 600.0
            {
                let taken = x["taken"].clone();
                ins(x, "state", json!("open"));
                ins(x, "maybe", taken);
            }
            let Some(nx) = nx.filter(|n| among(get(n, "state"), &["open", "kept", "dropped"])) else { return Ok(None) };
            let mut going = nx.as_object().cloned().unwrap_or_default();
            ins(&mut going, "state", json!("going"));
            ins(&mut going, "taken", json!(now));
            c.execute("UPDATE asks SET next = ? WHERE id = ?", params![dumps(&Value::Object(going), false), aid])?;
            Ok(Some(nx))
        })
    }

    /// What became of the step taken in hand (NX as it was taken): only one in hand is changed. CHANGE: the fields
    /// that change, as the Python's keyword arguments.
    pub fn next_set(&self, aid: &str, nx: &Value, change: &Value) -> Result<bool> {
        self.book.tx(|c| {
            let r = one(c, "SELECT next FROM asks WHERE id = ?", [aid])?;
            let cur = r.and_then(|r| self.next_read(&r["next"]));
            if !cur.is_some_and(|c| get(&c, "state") == "going") {
                return Ok(false);
            }
            let mut m = nx.as_object().cloned().unwrap_or_default();
            m.extend(change.as_object().cloned().unwrap_or_default());
            c.execute(
                "UPDATE asks SET next = ? WHERE id = ?",
                params![dumps(&Value::Object(m), false), aid],
            )?;
            Ok(true)
        })
    }

    /// What a model worked out of words that fit no matter: what they connect to (text, sources, blocks, as an answer
    /// is read) and the step that carries them out.
    pub fn work_read(
        &self,
        reply: &str,
        src: &[Value],
        text_: &str,
        matter: &str,
        ids: Option<&HashSet<String>>,
        material: Option<&str>,
    ) -> Result<(String, Vec<Value>, Vec<Value>, Value)> {
        let j = Self::_json(reply, 200000);
        let (answer, used, blocks) = self.answer_read(reply, src, material)?;
        let nx = j.as_ref().map_or(Value::Null, |j| get(j, "next").clone());
        Ok((answer, used, blocks, self.next_of(&nx, text_, matter, ids)))
    }

    /// Where the person's judged words went in the end, the ones they changed first: what the next judging is told.
    /// [(the words, the matter's id, its name, state)]: by its id, since two matters can have one name.
    pub fn learned(&self, rows: &Rows, n: i64) -> Result<Vec<(String, String, String, String)>> {
        let got = self.book.read(|c| {
            dicts(c, "SELECT text, state, final FROM asks WHERE kind = 'say' AND state IN ('sent', 'changed', 'kept') ORDER BY (state != 'sent') DESC, at DESC LIMIT ?", [n])
        })?;
        Ok(got
            .iter()
            .map(|r| {
                let mid = if truthy(&r["final"]) && r["state"] != "kept" {
                    self.real(rows, &text(&r["final"]))
                } else {
                    String::new()
                };
                let name = rows
                    .get(&mid)
                    .map_or(String::new(), |m| text(at(m, "title")));
                (clipv(&r["text"], 140), mid, name, text(&r["state"]))
            })
            .collect())
    }

    /// Where the person's earlier words went in the end, one line each, as a model reading new words is told.
    pub fn learned_text(&self) -> Result<String> {
        let by: Rows = self
            ._titles_now()?
            .into_iter()
            .map(|m| (text(at(&m, "id")), m))
            .collect();
        Ok(self
            .learned(&by, 8)?
            .into_iter()
            .map(|(t, mid, name, st)| {
                let to = if mid.is_empty() {
                    "kept as an idea".to_string()
                } else {
                    format!("matter {mid} ({name})")
                };
                format!(
                    "- <<<{t}>>> -> {to}{}",
                    if st == "changed" {
                        " (the person changed it to this)"
                    } else {
                        ""
                    }
                )
            })
            .collect::<Vec<_>>()
            .join("\n"))
    }

    pub fn judge_prompt(&self, text_: &str, cards: &[Value], _now: Option<f64>) -> Result<String> {
        let pages = self.pages_of(None)?;
        let lines: Vec<String> = cards
            .iter()
            .map(|c| {
                let id = py_str(get(c, "id"));
                let names = pages
                    .iter()
                    .find(|(m, _)| *m == id)
                    .map(|(_, n)| n.join(", "))
                    .unwrap_or_default();
                format!(
                    "{id} | {} | {} | {} | {}",
                    py_str(get(c, "title")),
                    py_str(get(c, "st")),
                    clipv(&or(get(c, "last"), get(c, "text").clone()), 90),
                    if names.is_empty() {
                        "-".to_string()
                    } else {
                        names
                    }
                )
            })
            .collect();
        let examples = self.learned_text()?;
        let matters = lines.join("\n");
        Ok(crate::py::format(
            JUDGE,
            &[
                (
                    "matters",
                    if matters.is_empty() {
                        "(none yet)"
                    } else {
                        &matters
                    },
                ),
                (
                    "examples",
                    if examples.is_empty() {
                        "(none yet)"
                    } else {
                        &examples
                    },
                ),
                ("text", &head(text_, READ_MAX)),
            ],
        ))
    }

    /// The first JSON object in a model's reply, or None. A reply is read no further than its first MOST characters
    /// and tried from no more than its first forty braces: a reply that is nothing but braces costs no time.
    pub fn _json(reply: &str, most: usize) -> Option<Value> {
        let s: &str = match reply.char_indices().nth(most) {
            Some((i, _)) => &reply[..i],
            None => reply,
        };
        let b = s.as_bytes();
        let (mut i, mut tries) = (s.find('{'), 0);
        while let Some(start) = i {
            if tries >= 40 {
                break;
            }
            tries += 1;
            let (mut depth, mut quote, mut esc) = (0i64, false, false);
            for j in start..b.len() {
                let ch = b[j];
                if quote {
                    if esc {
                        esc = false;
                    } else if ch == b'\\' {
                        esc = true;
                    } else if ch == b'"' {
                        quote = false;
                    }
                } else if ch == b'"' {
                    quote = true;
                } else if ch == b'{' {
                    depth += 1;
                } else if ch == b'}' {
                    depth -= 1;
                    if depth == 0 {
                        if let Some(v) = loads(&s[start..=j]).filter(Value::is_object) {
                            return Some(v);
                        }
                        break;
                    }
                }
            }
            i = s[start + 1..].find('{').map(|k| k + start + 1);
        }
        None
    }

    /// A judging as it may be acted on: a matter is named only by an id that was in the list, and without one words
    /// are never 'say'. A page is named only by a name the matter's pages have (PAGES: {matter: [name]}). OFFERED (an
    /// agent that looked things up): what its look-ups said of where products can be seen; an address for the product
    /// is taken only when it stands there as it was given (an address of the web or this machine, or a page built in
    /// the folder, "file:<path>"), and what the agent says to the person (a note) is kept.
    pub fn judge_read(
        &self,
        reply: &str,
        ids: &HashSet<String>,
        pages: Option<&Pages>,
        offered: Option<&str>,
    ) -> Value {
        let j = Self::_json(reply, 40000).unwrap_or_else(|| json!({}));
        let g = |k: &str| get(&j, k);
        let mut kind = if among(g("kind"), &["show", "say", "ask", "idea"]) {
            text(g("kind"))
        } else {
            "idea".into()
        };
        let mut matter = match g("matter").as_str() {
            Some(m) if ids.contains(m) => m.to_string(),
            _ => String::new(),
        };
        if kind == "say" && matter.is_empty() {
            kind = "idea".into();
        }
        let card = match g("card").as_str() {
            Some(c) if card_needs_matter(c).is_some() => c.to_string(),
            _ => String::new(),
        };
        if kind == "show"
            && (card.is_empty() || (card_needs_matter(&card) == Some(true) && matter.is_empty()))
        {
            kind = "ask".into(); // (asked to be shown something no card is for: the nearest thing is to answer from the record)
        }
        let terms: Vec<String> = match g("terms") {
            Value::Array(a) => a
                .iter()
                .filter_map(Value::as_str)
                .filter(|t| strip(t).chars().count() >= 2)
                .map(|t| clip(t, 40))
                .take(4)
                .collect(),
            _ => Vec::new(),
        };
        let days = if is_num(g("days")) {
            num(g("days")).unwrap_or(7.0)
        } else {
            7.0
        };
        if kind == "show" && !MATTER_CARDS.contains(&card.as_str()) {
            matter = String::new(); // (a page that is no matter's is nobody's: it is not said to be the one the reading named beside it)
        }
        let said = g("page")
            .as_str()
            .map_or(String::new(), |p| squash(&lower(p)));
        let page = if kind == "show" && card == "product" && !said.is_empty() {
            pages
                .and_then(|p| p.iter().find(|(m, _)| *m == matter))
                .and_then(|(_, names)| names.iter().find(|n| squash(&lower(n)) == said).cloned())
                .unwrap_or_default()
        } else {
            String::new()
        };
        let mut url = g("url")
            .as_str()
            .map_or(String::new(), |u| strip(u).to_string());
        let ok = kind == "show"
            && card == "product"
            && !matter.is_empty()
            && page.is_empty()
            && offered.is_some_and(|o| !url.is_empty() && o.contains(url.as_str()))
            && (Self::web_address(&json!(url)).is_some()
                || (FILE_URL.is_match(&url) && !url.contains("..")));
        if !ok {
            url = String::new();
        }
        let note = match g("note") {
            Value::String(n) if offered.is_some() => clip(n, 300),
            _ => String::new(),
        };
        let mut out = Map::new();
        ins(&mut out, "kind", json!(kind));
        ins(&mut out, "matter", json!(matter));
        ins(
            &mut out,
            "why",
            json!(clip(g("why").as_str().unwrap_or(""), 120)),
        );
        ins(&mut out, "terms", json!(terms));
        ins(
            &mut out,
            "days",
            json!(days.clamp(1.0, 90.0).trunc() as i64),
        );
        if !note.is_empty() {
            ins(&mut out, "note", json!(note));
        }
        if kind == "show" {
            ins(&mut out, "card", json!(card));
            ins(
                &mut out,
                "span",
                if among(g("span"), &["day", "week", "month"]) {
                    g("span").clone()
                } else {
                    json!("day")
                },
            );
            ins(&mut out, "page", json!(page));
            if !url.is_empty() {
                ins(&mut out, "url", json!(url));
            }
        }
        Value::Object(out)
    }

    /// What a question is answered from, read from the record: where its words occur in what was said (each turn
    /// once, the part of it around the words), the reports of the days asked about, the tasks of the matter in
    /// question (else those that moved last), with what they made. Returns (the text for the model, the sources:
    /// [{id, kind, label, …}]): each piece carries a mark the answer names, and what it takes to open the original.
    /// No more than ROOM characters in all, marks and labels counted.
    pub fn material(
        &self,
        terms: &[String],
        days: i64,
        matter: &str,
        tasks: &[Value],
        now: Option<f64>,
        room: usize,
    ) -> Result<(String, Vec<Value>)> {
        let now = or_now(now);
        let g = self.gather(Some(now), false)?;
        let (rows, kept) = (&g.rows, &g.kept);
        let title = |mid: &str| {
            rows.get(mid).map_or(String::new(), |m| {
                if truthy(at(m, "title")) {
                    text(at(m, "title"))
                } else {
                    basename(&text(at(m, "key")))
                }
            })
        };
        let day = |t: &Value| {
            if truthy(t) {
                day_text(num0(t), true)
            } else {
                "?".into()
            }
        };
        let (mut src, mut out, used): (Vec<Value>, Vec<String>, std::cell::Cell<usize>) =
            (Vec::new(), Vec::new(), std::cell::Cell::new(0));
        let mut add = |kind: &str, r: Value, label: &str, body: &str| -> bool {
            let body = strip(body);
            let piece = format!("[S{}] {label}\n{body}", src.len() + 1);
            let len = piece.chars().count();
            if body.is_empty() || used.get() + len + 2 > room {
                return false;
            }
            let mut s = Map::new();
            ins(&mut s, "id", json!(format!("S{}", src.len() + 1)));
            ins(&mut s, "kind", json!(kind));
            ins(&mut s, "label", json!(clip(label, 140)));
            s.extend(r.as_object().cloned().unwrap_or_default());
            src.push(Value::Object(s));
            out.push(piece);
            used.set(used.get() + len + 2);
            true
        };
        // (the part of a long text the words stand in)
        let around = |t: &str, term: &str, width: usize| -> String {
            let t = squash(t);
            let chars: Vec<char> = t.chars().collect();
            let lowt = lower(&t);
            let i = lowt.find(&lower(term)).map(|b| lowt[..b].chars().count());
            match i {
                Some(i) if chars.len() > width => {
                    let a = (i as i64 - (width / 3) as i64)
                        .min(chars.len() as i64 - width as i64)
                        .max(0) as usize;
                    format!(
                        "{}{}{}",
                        if a > 0 { "…" } else { "" },
                        chars[a..a + width].iter().collect::<String>(),
                        if a + width < chars.len() { "…" } else { "" }
                    )
                }
                _ => clip(&t, width),
            }
        };
        let mut seen: HashSet<(String, i64, i64, String)> = HashSet::new();
        for term in terms {
            let mut took = 0;
            for hit in self.book.find(term, 60)? {
                // (many of them may be one turn's: each turn counts once, eight turns a term)
                if took >= 8 {
                    break;
                }
                let hit = Value::Object(hit);
                if num0(&or(&hit["at"], json!(now))) < now - days as f64 * 86400.0
                    || !among(&hit["who"], &["user", "assistant"])
                {
                    continue;
                }
                let (hk, hs, hn) = (
                    text(&hit["kept"]),
                    crate::py::int(&hit["seg"]),
                    crate::py::int(&hit["n"]),
                );
                // (the word of the person that began the turn it stands in: what the source opens)
                let (w, m) = self.book.read(|c| {
                    let w = one(c, "SELECT seg, n, text FROM said WHERE kept = ? AND who = 'user' AND (seg < ? OR (seg = ? AND n <= ?)) ORDER BY seg DESC, n DESC LIMIT 1", params![hk, hs, hs, hn])?;
                    let m = match &w {
                        Some(w) => one(c, "SELECT matter FROM went WHERE kept = ? AND seg = ? AND n = ?", params![hk, crate::py::int(&w["seg"]), crate::py::int(&w["n"])])?,
                        None => None,
                    };
                    Ok((w, m))
                })?;
                let Some(w) = w else { continue };
                let (ws, wn, who) = (
                    crate::py::int(&w["seg"]),
                    crate::py::int(&w["n"]),
                    text(&hit["who"]),
                );
                if !seen.insert((hk.clone(), ws, wn, who.clone())) {
                    continue;
                }
                let mid = m
                    .as_ref()
                    .filter(|m| truthy(&m["matter"]))
                    .map_or(String::new(), |m| self.real(rows, &text(&m["matter"])));
                let k = kept.get(&hk).cloned().unwrap_or(json!({}));
                let session = text(&or(get(&k, "title"), or(get(&k, "name"), "")));
                let says = if who == "user" {
                    "the person said"
                } else {
                    "the agent answered"
                };
                let mut body = around(&text(&hit["text"]), term, 700);
                if who == "assistant" {
                    body.push_str(&format!("\n(in answer to: {})", clipv(&w["text"], 200)));
                }
                let of = title(&mid);
                let label = format!(
                    "{} · {} · {session} · {says}",
                    day(&hit["at"]),
                    if of.is_empty() { "—" } else { &of }
                );
                let r = json!({"kept": hk, "seg": w["seg"], "n": w["n"], "matter": mid, "at": hit["at"], "who": who, "of": of, "session": session});
                if add("turn", r, &label, &body) {
                    took += 1;
                }
            }
        }
        for i in 0..days.clamp(0, 31) {
            // (the reports of the days asked about, the latest first, while there is room)
            let key = day_text(day_start(now) - i as f64 * 86400.0 + 3600.0, false);
            let r = self.book.review("day", &key)?;
            let b = r
                .filter(|r| truthy(&r["body"]))
                .and_then(|r| loads(&text(&r["body"])));
            let Some(b) = b.filter(Value::is_object) else {
                continue;
            };
            let rows_ = |k: &str| -> Vec<Value> {
                match get(&b, k) {
                    Value::Array(a) => a.iter().filter(|x| x.is_object()).cloned().collect(),
                    _ => Vec::new(),
                }
            };
            let s = |v: &Value, k: &str| text(get(v, k));
            let mut lines = vec![text(get(&b, "headline"))];
            for w in rows_("work") {
                let did = items(get(&w, "did"))
                    .iter()
                    .map(py_str)
                    .collect::<Vec<_>>()
                    .join("; ");
                lines.push(format!(
                    "- did ({}): {}: {did} ({})",
                    s(&w, "project"),
                    s(&w, "thing"),
                    s(&w, "state")
                ));
            }
            for o in rows_("open") {
                lines.push(format!(
                    "- not finished: {}; next: {}",
                    s(&o, "what"),
                    s(&o, "next")
                ));
            }
            for x in rows_("problems") {
                let cause = text(&or(get(&x, "cause"), "?"));
                lines.push(format!(
                    "- problem: {}; cause: {cause}; {}",
                    s(&x, "what"),
                    if truthy(get(&x, "fixed")) {
                        "solved"
                    } else {
                        "not solved"
                    }
                ));
            }
            for x in rows_("lessons") {
                lines.push(format!("- lesson: {}", s(&x, "what")));
            }
            let body: String = head(
                &lines
                    .iter()
                    .filter(|l| !strip(l).is_empty())
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("\n"),
                2400,
            );
            if used.get() + 200 > room
                || !add(
                    "review",
                    json!({"span": "day", "key": key}),
                    &format!("the report of {key}"),
                    &body,
                )
            {
                break;
            }
        }
        let scope = rows
            .get(matter)
            .filter(|m| at(m, "kind") == "repo")
            .map(|m| json!((self.key_of)(&text(at(m, "key")))));
        let mut mine: Vec<&Value> = tasks
            .iter()
            .filter(|t| {
                scope
                    .as_ref()
                    .is_none_or(|s| crate::py::eq(get(t, "scope"), s))
                    && get(t, "status") != "dropped"
            })
            .collect();
        let of: Vec<(Value, String)> = rows
            .values()
            .filter(|m| at(m, "kind") == "repo")
            .map(|m| (json!((self.key_of)(&text(at(m, "key")))), text(at(m, "id"))))
            .collect();
        mine.sort_by(|a, b| num0(&or(get(b, "at"), 0)).total_cmp(&num0(&or(get(a, "at"), 0))));
        for t in mine.into_iter().take(if scope.is_some() { 10 } else { 8 }) {
            let tail = |v: &Value| -> Vec<Value> {
                let xs = items(&or(v, json!([])));
                xs[xs.len().saturating_sub(3)..].to_vec()
            };
            let ds: Vec<String> = tail(get(t, "decisions"))
                .iter()
                .filter(|d| d.is_object())
                .map(|d| {
                    format!(
                        "{} decided: {}",
                        if get(d, "by") == "user" {
                            "the person"
                        } else {
                            "the agent"
                        },
                        clipv(get(d, "what"), 160)
                    )
                })
                .collect();
            let made: Vec<String> = tail(get(t, "results"))
                .iter()
                .map(|x| format!("made: {}", clipv(x, 160)))
                .collect();
            let mut parts = vec![format!("status: {}", py_str(get(t, "status")))];
            parts.push(if truthy(get(t, "now")) {
                format!("now: {}", clipv(get(t, "now"), 300))
            } else {
                String::new()
            });
            parts.push(if truthy(get(t, "next")) {
                format!("next: {}", clipv(get(t, "next"), 200))
            } else {
                String::new()
            });
            parts.extend(ds);
            parts.extend(made);
            let body = parts
                .into_iter()
                .filter(|x| !x.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            let hit = of
                .iter()
                .rev()
                .find(|(s, _)| crate::py::eq(s, get(t, "scope")))
                .map(|(_, m)| m.clone());
            let mid = hit
                .filter(|m| !m.is_empty())
                .map_or(String::new(), |m| self.real(rows, &m));
            let of_ = {
                let t_ = title(&mid);
                if t_.is_empty() {
                    text(get(t, "scope_name"))
                } else {
                    t_
                }
            };
            let ttl = clipv(get(t, "title"), 100);
            add(
                "task",
                json!({"task": get(t, "id"), "matter": mid, "of": of_, "title": ttl, "at": get(t, "at")}),
                &format!("task · {of_} · {ttl} (last change {})", day(get(t, "at"))),
                &body,
            );
        }
        Ok((out.join("\n\n"), src))
    }

    /// The blocks an answer carries, as the page may show them: only the kinds there are templates for, every entry
    /// text of a fitting length, a source's mark only when it is one that was handed in; what is empty is left out. A
    /// page to open is a whole http(s) address, and, when the TEXT a model was given is at hand, one that stands in
    /// it: an address is found in the record, not made up.
    pub fn blocks_read(blocks: &Value, ids: &HashSet<String>, text_: Option<&str>) -> Vec<Value> {
        // (text as it can be kept and shown: a number is its figures, nought too; half a character is no character)
        let s = |v: &Value, n: usize| match v {
            Value::String(_) | Value::Number(_) => clip(&py_str(v), n),
            _ => String::new(),
        };
        let mark = |v: &Value| match v.as_str() {
            Some(x) if ids.contains(x) => x.to_string(),
            _ => String::new(),
        };
        let rows = |v: &Value, n: usize| -> Vec<Value> {
            match v {
                Value::Array(a) => a
                    .iter()
                    .take(n * 2)
                    .filter(|x| x.is_object() || x.is_array())
                    .take(n)
                    .cloned()
                    .collect(),
                _ => Vec::new(),
            }
        };
        let mut out: Vec<Value> = Vec::new();
        for b in blocks
            .as_array()
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .take(BLOCK_MAX * 3)
        {
            if !b.is_object() {
                continue;
            }
            let (kind, title) = (get(b, "kind"), s(get(b, "title"), 80));
            let got: Option<Value> = match kind.as_str() {
                Some("numbers") => {
                    let items: Vec<Value> = rows(get(b, "items"), 6)
                        .iter()
                        .filter(|x| x.is_object())
                        .map(|x| json!({"label": s(get(x, "label"), 40), "value": s(get(x, "value"), 24), "note": s(get(x, "note"), 80)}))
                        .filter(|x| truthy(&x["label"]) && truthy(&x["value"]))
                        .collect();
                    (!items.is_empty()).then(|| json!({"kind": "numbers", "items": items}))
                }
                Some("table") => {
                    let cols: Vec<String> = get(b, "columns")
                        .as_array()
                        .map_or(&[][..], Vec::as_slice)
                        .iter()
                        .take(6)
                        .map(|c| s(c, 40))
                        .collect();
                    let body: Vec<Vec<String>> = rows(get(b, "rows"), 20)
                        .iter()
                        .filter_map(Value::as_array)
                        .map(|r| {
                            let mut row: Vec<String> =
                                r.iter().take(cols.len()).map(|c| s(c, 200)).collect();
                            row.resize(cols.len().max(row.len()), String::new());
                            row
                        })
                        .filter(|r| r.iter().any(|c| !c.is_empty()))
                        .collect();
                    (cols.len() >= 2 && cols.iter().all(|c| !c.is_empty()) && !body.is_empty())
                        .then(|| json!({"kind": "table", "title": title, "columns": cols, "rows": body}))
                }
                Some(k @ ("timeline" | "list")) => {
                    let items: Vec<Value> = rows(get(b, "items"), 20)
                        .iter()
                        .filter(|x| x.is_object())
                        .map(|x| json!({"when": if k == "timeline" { s(get(x, "when"), 24) } else { String::new() }, "text": s(get(x, "text"), 300),
                            "note": s(get(x, "note"), 160), "s": mark(get(x, "s"))}))
                        .filter(|x| truthy(&x["text"]) && (k == "list" || truthy(&x["when"])))
                        .collect();
                    (!items.is_empty()).then(|| json!({"kind": k, "title": title, "items": items}))
                }
                Some("choices") => {
                    let opts = crate::words::unique(
                        get(b, "options")
                            .as_array()
                            .map_or(&[][..], Vec::as_slice)
                            .iter()
                            .take(40)
                            .map(|o| s(o, 160))
                            .filter(|o| !o.is_empty()),
                    );
                    let opts: Vec<String> = opts.into_iter().take(4).collect();
                    // (one next question that is plainly the one to ask is a choice too)
                    (!opts.is_empty()).then(|| json!({"kind": "choices", "question": s(get(b, "question"), 160), "options": opts}))
                }
                Some("page") => {
                    let url = get(b, "url").as_str().unwrap_or("");
                    // (an address that stands in the text by itself, as it is written there: not a part of a longer one, not one
                    // that is only named inside another, and without the full stop or bracket that follows it in a sentence)
                    // (in a Chinese sentence an address ends where its punctuation begins)
                    let there: Option<HashSet<String>> = text_.map(|t| {
                        WEB.find_iter(t)
                            .map(|m| {
                                CN_STOP
                                    .split(m.as_str())
                                    .next()
                                    .unwrap_or("")
                                    .trim_end_matches([
                                        '.', ',', ';', ':', '!', '?', ')', ']', '}', '>',
                                    ])
                                    .to_string()
                            })
                            .collect()
                    });
                    let whole = WEB
                        .find(url)
                        .is_some_and(|m| m.start() == 0 && m.end() == url.len());
                    (whole
                        && there.as_ref().is_none_or(|t| t.contains(url))
                        && !out.iter().any(|o| o["kind"] == "page"))
                    .then(|| json!({"kind": "page", "title": title, "url": url}))
                }
                _ => None,
            };
            if let Some(got) = got
                && out.len() < BLOCK_MAX
            {
                out.push(got);
            }
        }
        out
    }

    /// An answer as the page shows it: its text, the sources it names (those that were handed to it), and the blocks
    /// it carries. One that came as braces that cannot be read is refused (`Unread`).
    pub fn answer_read(
        &self,
        reply: &str,
        src: &[Value],
        material: Option<&str>,
    ) -> Result<(String, Vec<Value>, Vec<Value>)> {
        let j = Self::_json(reply, 200000); // (an answer with full blocks is long)
        if j.is_none()
            && reply
                .trim_start_matches(crate::py::isspace)
                .starts_with('{')
        {
            return Err(Unread.into()); // (not shown as it came: braces and quotes are no answer)
        }
        let jt = j.as_ref().filter(|j| truthy(j));
        let answer = match jt.map(|j| get(j, "answer")) {
            Some(Value::String(a)) => a.clone(),
            _ => strip(reply).to_string(),
        };
        let empty = json!({});
        let j = j.as_ref().unwrap_or(&empty);
        let ids: HashSet<String> = src.iter().map(|x| text(get(x, "id"))).collect();
        let blocks = Self::blocks_read(get(j, "blocks"), &ids, material);
        let mut marks: HashSet<String> = MARK
            .captures_iter(&answer)
            .map(|c| c[1].to_string())
            .collect();
        if let Value::Array(used) = get(j, "used") {
            marks.extend(used.iter().filter_map(Value::as_str).map(String::from));
        }
        for b in &blocks {
            for x in items(&or(get(b, "items"), json!([]))) {
                if truthy(get(&x, "s")) {
                    marks.insert(text(get(&x, "s")));
                }
            }
        }
        Ok((
            head(&answer, 12000),
            src.iter()
                .filter(|x| marks.contains(&text(get(x, "id"))))
                .cloned()
                .collect(),
            blocks,
        ))
    }
}
