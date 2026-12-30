//! What the news plugin answers and does, and the part as a plugin.
//!
//! - `GET /api/news[?letter=ID&issue=ID]`: everything the page draws: the newsletters (each with how its topics and
//!   sites are rated, and where its issues are sent: the recipients to a browser signed in only, how many to anyone
//!   else), the chosen one's issues by date, one issue with its items and their ratings (and, to a browser signed in
//!   only, what became of its sendings), the run under way, and the search and send services (shipped and the person's
//!   own: whether each can be used, whether its key and account are set, never their values; what a send service sends
//!   from, to a browser signed in only; for an own file where it sends and whether it is switched on for its bytes),
//!   and the models: who writes (to a browser signed in; never its key, only whether one is kept), the briefing model's
//!   label, whether Codex is on this machine, the models the agents' own searches and a search service run on.
//! - `GET /api/news/img?f=NAME`: a picture the deck kept (`fetch::picture_answer`): the page shows only these.
//! - `POST /api/news`, `do`: `letter_set`, `letter_drop`, `weight`, `make`, `stop`, `rate`, `block`, `learn`,
//!   `learned_back`, `learned_clear`; and, **only for the person in a browser signed in** (a phone's key is let in by the
//!   deck's gate and not here), `key_set`, `key_drop`, `trust` (an own search file's switch), the models
//!   (`search_model`, `codex_model`, `service_model`, `writer_set`, `writer_key_set`, `writer_key_drop`), `feed_look`
//!   (what an address typed as a fixed source holds: fetched, nothing kept), and every word of the sending: `send_set` (where a newsletter's issues go), `send` (an issue, by hand, after the page
//!   showed to whom), `send_test`, `send_key_set`, `send_key_drop`, `send_account_set`, `send_account_drop`,
//!   `send_from`, `send_trust` (an own send file's switch).
//!
//! Reading, rating, changing a newsletter and making an issue are open to whoever the deck's gate lets in; a topic's fixed
//! sources are told by name only to a reader not signed in (an address may carry a key), and stay as they are when such
//! a one saves the newsletter. No word of
//! `amail` reads or changes any of it.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Map, Value, json};
use sturnus_base::tx;
use sturnus_deck::api::{self, Done};
use sturnus_deck::catalog;
use sturnus_deck::config::Config;
use sturnus_deck::part;
use sturnus_deck::web::{Answer, Asked, Reply, Web};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_publish::secrets::Secrets;
use sturnus_store::Book;

use super::letter::{self, Letter};
use super::make::{self, HAND_A_DAY};
use super::rate;
use super::search;
use super::send;
use super::sending;
use super::store;
use super::{Clock, NEWS, News, Why, fetch};

/// Where the part's routes stand among the routes (after the push plugin's, 218).
const ORDER: u32 = 219;
/// Issues of a newsletter listed to step through, at most.
pub const ISSUES_LISTED: usize = 60;

/// The `do` words the plugin's action takes (`News::act`), as it dispatches them (`Builtin::dos`; a test holds the two
/// together).
pub const DOS: &[&str] = &[
    "letter_set",
    "letter_drop",
    "weight",
    "make",
    "stop",
    "rate",
    "block",
    "learn",
    "learned_back",
    "learned_clear",
    "key_set",
    "key_drop",
    "trust",
    "search_model",
    "codex_model",
    "service_model",
    "feed_look",
    "writer_set",
    "writer_key_set",
    "writer_key_drop",
    "send_set",
    "send",
    "send_test",
    "send_key_set",
    "send_key_drop",
    "send_account_set",
    "send_account_drop",
    "send_from",
    "send_trust",
];
/// Those only the person, in a browser signed in, may do.
pub const SIGNED_ONLY: &[&str] = &[
    "key_set",
    "key_drop",
    "trust",
    "search_model",
    "codex_model",
    "service_model",
    "feed_look",
    "writer_set",
    "writer_key_set",
    "writer_key_drop",
    "send_set",
    "send",
    "send_test",
    "send_key_set",
    "send_key_drop",
    "send_account_set",
    "send_account_drop",
    "send_from",
    "send_trust",
];

fn said(ok: bool, zh: &str, en: &str) -> anyhow::Result<Done> {
    Ok((ok, Reply::Msg(tx(zh, en).to_string())))
}

fn refused(w: Why) -> anyhow::Result<Done> {
    Ok((false, Reply::Msg(tx(&w.0, &w.1).to_string())))
}

/// The newsletter a reader not signed in sends (B), without the fixed sources of its topics: those kept stay.
fn without_feeds(b: &Map<String, Value>) -> Map<String, Value> {
    let mut b = b.clone();
    for t in b
        .get_mut("topics")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object_mut)
    {
        t.remove("feeds");
    }
    b
}

/// A WHY in the language of the moment.
fn in_lang(w: &Option<(String, String)>) -> Value {
    w.as_ref().map_or(Value::Null, |(zh, en)| json!(tx(zh, en)))
}

/// The address a kept picture NAME is given at ('' none).
pub fn picture_url(name: &str) -> String {
    if fetch::a_picture_name(name) {
        format!("/api/news/img?f={name}")
    } else {
        String::new()
    }
}

impl News {
    /// A newsletter as the page is given it: its fields, and how its topics and sites are rated, and how many issues
    /// were made by hand today. Where its issues are sent (the recipients) only to a browser signed in (SIGNED); any
    /// other reader is told that it is set and how many recipients.
    fn letter_view(&self, l: &Letter, signed: bool) -> Value {
        let ratings = self.ratings(&l.id).unwrap_or_default();
        let by_topic = rate::topics(&ratings);
        let mut v = l.json();
        if let Some(ts) = v["topics"].as_array_mut() {
            for t in ts {
                let id = t["id"].as_str().unwrap_or("").to_string();
                let (n, avg) = by_topic.get(&id).copied().unwrap_or((0, 0.0));
                t["rated"] = json!(n);
                t["avg"] = json!(avg);
                t.as_object_mut().map(|o| o.remove("deck_for"));
                for f in t["feeds"].as_array_mut().into_iter().flatten() {
                    if !signed {
                        f.as_object_mut().map(|o| o.remove("url"));
                    }
                }
            }
        }
        v["sites"] = json!(
            rate::sites(&ratings)
                .iter()
                .map(|(h, n, a)| json!({"host": h, "n": n, "avg": rate::tenth(*a), "how": rate::site_how(*a)}))
                .collect::<Vec<_>>()
        );
        v["rated"] = json!(ratings.iter().filter(|r| rate::worth(r).is_some()).count());
        let today = make::day_text(self.now());
        let start = sturnus_base::py::mktime(
            today[..4].parse().unwrap_or(1970),
            today[5..7].parse().unwrap_or(1),
            today[8..].parse().unwrap_or(1),
            0,
            0,
            0,
        )
        .unwrap_or(0.0);
        v["by_hand_today"] = json!(store::by_hand_since(&self.book, &l.id, start).unwrap_or(0));
        v["learning"] = json!(
            make_lock(&self.live)
                .notes
                .contains_key(&format!("learn:{}", l.id))
        );
        // (the part of a later version: not the page's to draw here)
        if let Some(o) = v.as_object_mut() {
            for k in l.rest.keys() {
                o.remove(k);
            }
        }
        v["send"] = if signed {
            let mut s = l.send.json();
            s["on"] = json!(l.send.on());
            s
        } else {
            l.send.counted()
        };
        v
    }

    /// What became of a sending, as a browser signed in is given it: when, by whom, the kind and the service, how
    /// many, where it stands, why (in the page's language), and for each recipient taken or why not.
    fn sent_view(s: &store::Sent) -> Value {
        let results: Vec<Value> = s
            .results
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|r| {
                        let w = r["why"].as_array().map(|w| {
                            let t = |i: usize| w.get(i).and_then(Value::as_str).unwrap_or("");
                            tx(t(0), t(1)).to_string()
                        });
                        json!({"to": r["to"], "ok": r["ok"] == json!(true), "status": r["status"],
                               "tries": r["tries"], "maybe": r["maybe"] == json!(true), "why": w})
                    })
                    .collect()
            })
            .unwrap_or_default();
        json!({"id": s.id, "issue": s.issue, "kind": s.kind, "service": s.service, "name": s.name, "by": s.by,
               "state": s.state, "begun": s.begun, "ended": s.ended, "count": s.count, "why": in_lang(&s.why),
               "results": results})
    }

    /// An issue as the page is given it: what it is, why it failed or stopped (in the page's language), what it took,
    /// and its items with their ratings and the addresses of their kept pictures; to a browser signed in (SIGNED),
    /// what became of its sendings.
    fn issue_view(&self, i: &store::Issue, signed: bool) -> Value {
        let items = store::items(&self.book, &i.id).unwrap_or_default();
        let rated = store::ratings_of_issue(&self.book, &i.id).unwrap_or_default();
        let items: Vec<Value> = items
            .iter()
            .map(|x| {
                json!({"id": x.id, "pos": x.pos, "topic": x.topic, "topic_name": x.topic_name, "title": x.title,
                       "summary": x.summary, "why": x.why, "url": x.url, "host": x.host, "site": x.site,
                       "when": x.when, "image": picture_url(&x.image), "checked": x.checked,
                       "rating": rated.get(&x.id).map(rate::Rating::json)})
            })
            .collect();
        let sendings = if signed {
            json!(
                store::sent_of_issue(&self.book, &i.id)
                    .unwrap_or_default()
                    .iter()
                    .map(Self::sent_view)
                    .collect::<Vec<_>>()
            )
        } else {
            Value::Null
        };
        json!({"id": i.id, "letter": i.letter, "n": i.n, "by": i.by, "state": i.state, "begun": i.begun,
               "ended": i.ended, "since": i.since, "until": i.until, "title": i.title, "lead": i.lead,
               "why": in_lang(&i.why), "took": i.took, "steps": i.steps, "items": items, "sendings": sendings})
    }

    /// The search and send services as the page is given them, and the plugin's settings of them and of its models
    /// (`News::models_view`). What a send service sends from, the writer's address and model, and the models there are
    /// to choose from, only to a browser signed in (SIGNED).
    fn services_view(&self, signed: bool) -> Value {
        let (all, skipped) = self.services();
        let (sends, send_skipped) = self.send_services();
        let froms: Vec<String> = sends.iter().map(|s| self.send_from(&s.id)).collect();
        let models: Vec<Value> = catalog::claude()
            .into_iter()
            .filter(|m| signed && m.get("gone").is_none())
            .collect();
        let mut v = json!({
            "search_model": if signed { self.search_model() } else { String::new() }, "models": models.iter().map(|m| &m["id"]).collect::<Vec<_>>(),
            "names": models.iter().map(|m| (m["id"].as_str().unwrap_or("").to_string(), json!({"name": m["name"], "alias": m.get("alias").is_some(), "now_name": m.get("now_name"), "needs": m.get("needs")}))).collect::<Map<String, Value>>(),
            "list": all.iter().map(|s| search::view(s, self.key_is_set(&s.id), self.trusted(s), &if signed { self.service_model_chosen(&s.id) } else { String::new() })).collect::<Vec<_>>(),
            "own_at": self.own.to_string_lossy(), "own_fault": search::own_fault(&self.own),
            "skipped": skipped.iter().take(20).collect::<Vec<_>>(), "signed": signed,
            "send": {
                "list": sends.iter().zip(&froms).map(|(s, f)| send::view(
                    s,
                    self.send_secret_is_set(&s.id, false),
                    self.send_secret_is_set(&s.id, true),
                    signed.then_some(f.as_str()),
                    self.send_trusted(s),
                )).collect::<Vec<_>>(),
                "own_at": self.send_own.to_string_lossy(), "own_fault": send::own_fault(&self.send_own),
                "skipped": send_skipped.iter().take(20).collect::<Vec<_>>(),
            },
        });
        if let Some(o) = v.as_object_mut() {
            o.extend(self.models_view(signed));
        }
        v
    }

    /// `GET /api/news`.
    pub fn answer(&self, web: &Web, a: &Asked) -> Answer {
        let signed = web.signed(a.req).is_some();
        let letters = self.letters().unwrap_or_default();
        let asked = a.req.query("letter").unwrap_or_default();
        let chosen = letters
            .iter()
            .find(|l| l.id == asked)
            .or_else(|| letters.first());
        let mut issues = vec![];
        let mut issue = Value::Null;
        let mut latest = Value::Null;
        let mut kept_run = Value::Null;
        if let Some(l) = chosen {
            let all = store::issues(&self.book, &l.id, ISSUES_LISTED).unwrap_or_default();
            let want = a.req.query("issue").unwrap_or_default();
            // (those there is something to read of, and the one being made: a run that failed or was stopped is none)
            let made = store::issues_made(&self.book, &l.id, ISSUES_LISTED).unwrap_or_default();
            let shown = made
                .iter()
                .find(|i| i.id == want)
                .or_else(|| made.iter().find(|i| i.state == "done"));
            if let Some(i) = shown {
                issue = self.issue_view(i, signed);
            }
            if let Some(i) = all.first() {
                // (`misses`: the clock's runs that failed one after another, since the last issue that was made or the last of
                // its runs the person stopped. The page says nothing of one that failed by the clock until they are several: `nwRunHtml`)
                let misses = all
                    .iter()
                    .take_while(|i| i.state != "done" && !(i.state == "stopped" && i.by == "clock"))
                    .filter(|i| i.state == "failed" && i.by == "clock")
                    .count();
                latest = json!({"id": i.id, "n": i.n, "state": i.state, "why": in_lang(&i.why), "begun": i.begun,
                                "ended": i.ended, "by": i.by, "misses": misses, "steps": i.steps});
                // (one the record holds as being made, of no run of this deck's: shown as the record has it. A deck
                // that ended leaves none such, being said as failed when the plugin begins, but in a deck run to try
                // things on, which shows what it finds)
                if i.state == "making" {
                    kept_run = json!({"letter": i.letter, "issue": i.id, "step": i.steps["step"],
                                      "counts": i.steps["counts"], "since": i.begun});
                }
            }
            issues = made
                .iter()
                .map(|i| json!({"id": i.id, "n": i.n, "state": i.state, "begun": i.begun, "until": i.until, "title": i.title}))
                .collect();
        }
        let chosen_id = chosen.map(|l| l.id.clone()).unwrap_or_default();
        // (the test messages of the chosen newsletter, and whether it is being sent: a browser signed in only)
        let send_tests = if signed && !chosen_id.is_empty() {
            json!(
                store::sent_tests(&self.book, &chosen_id, 4)
                    .unwrap_or_default()
                    .iter()
                    .map(Self::sent_view)
                    .collect::<Vec<_>>()
            )
        } else {
            Value::Null
        };
        let sending_now = signed && self.sending_now(&chosen_id);
        let (run, queue, note) = {
            let live = make_lock(&self.live);
            let run = live
                .run
                .as_ref()
                .map(|r| {
                    json!({"letter": r.letter, "issue": r.issue, "step": r.step, "counts": r.counts, "since": r.since})
                })
                .unwrap_or(kept_run);
            // (one just taken out of the line, its issue not begun yet, is still said as waiting)
            let taken = live
                .taken
                .iter()
                .filter(|_| live.run.is_none())
                .map(|t| &t.0.letter);
            let queue: Vec<String> = taken
                .chain(live.queue.iter().map(|j| &j.letter))
                .cloned()
                .collect();
            let note = chosen
                .and_then(|l| live.notes.get(&l.id))
                .map(|w| json!(tx(&w.0, &w.1)));
            (run, queue, note)
        };
        Answer::json(
            a.req,
            &json!({
                "ok": true,
                "letters": letters.iter().map(|l| self.letter_view(l, signed)).collect::<Vec<_>>(),
                "letter": chosen.map(|l| l.id.clone()).unwrap_or_default(),
                "issues": issues, "issue": issue, "latest": latest,
                "run": run, "queue": queue, "note": note,
                "services": self.services_view(signed),
                "send_tests": send_tests, "sending": sending_now,
                "signed": signed, "dry": self.dry, "now": self.now(),
                "limits": {"letters": super::LETTERS_MOST, "topics": letter::TOPICS_MOST,
                           "size": [letter::SIZE_LEAST, letter::SIZE_MOST], "name": letter::NAME_MOST,
                           "want": letter::WANT_MOST, "words": letter::WORDS_MOST, "feeds": letter::FEEDS_MOST,
                           "feed_name": letter::FEED_NAME_MOST, "wish": letter::WISH_MOST,
                           "why": rate::WHY_MOST, "hand_a_day": HAND_A_DAY, "weight": letter::WEIGHT_MOST,
                           "recipients": letter::RECIPIENTS_MOST, "sends_an_hour": sending::AN_HOUR},
            }),
            200,
        )
    }

    /// `GET /api/news/img?f=NAME`.
    pub fn picture(&self, a: &Asked) -> Answer {
        let name = a.req.query("f").unwrap_or_default();
        fetch::picture_answer(&fetch::img_dir(&self.state), &name)
    }

    /// `POST /api/news`.
    pub fn act(&self, web: &Web, a: &Asked) -> anyhow::Result<Done> {
        let empty = Map::new();
        let b = a.body.as_object().unwrap_or(&empty);
        let word = |k: &str| {
            b.get(k)
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string()
        };
        let what = word("do");
        if SIGNED_ONLY.contains(&what.as_str()) && web.signed(a.req).is_none() {
            if what.starts_with("send") {
                return said(
                    false,
                    "发送和发送的设置只能在登录了的浏览器里做",
                    "Sending, and where and how issues are sent, only in a signed-in browser",
                );
            }
            return said(
                false,
                "密钥、自己的搜索文件和模型只能在登录了的浏览器里改",
                "Keys, your own search files and the models are changed only in a signed-in browser",
            );
        }
        let letter = word("letter");
        let ok = |zh: &str, en: &str| said(true, zh, en);
        match what.as_str() {
            "letter_set" => match self.letter_set(&if web.signed(a.req).is_some() {
                b.clone()
            } else {
                without_feeds(b)
            })? {
                Ok(l) => {
                    let mut d = Map::new();
                    d.insert("id".into(), json!(l.id));
                    d.insert("msg".into(), json!(tx("保存了", "Saved")));
                    Ok((true, Reply::Data(d)))
                }
                Err(w) => refused(w),
            },
            "letter_drop" => {
                let id = word("id");
                self.stop(&id);
                if self.letter_drop(&id)? {
                    ok("这份资讯删掉了", "The newsletter is removed")
                } else {
                    said(false, "没有这份资讯", "No such newsletter")
                }
            }
            "weight" => {
                let by = b.get("by").and_then(Value::as_i64).unwrap_or(0).signum();
                let topic = word("topic");
                // (only that topic's weight, over the newsletter as it is kept now)
                let mut found = false;
                if !store::letter_change(&self.book, &letter, |l| {
                    if let Some(t) = l.topics.iter_mut().find(|t| t.id == topic) {
                        t.weight = (t.weight + by).clamp(-letter::WEIGHT_MOST, letter::WEIGHT_MOST);
                        found = true;
                    }
                })? {
                    return said(false, "没有这份资讯", "No such newsletter");
                }
                if !found {
                    return said(false, "没有这个主题", "No such topic");
                }
                ok("改好了", "Changed")
            }
            "make" => match self.make_now(&letter)? {
                Ok(()) => ok("开始生成了", "Being made"),
                Err(w) => refused(w),
            },
            "stop" => {
                if self.stop(&letter) {
                    ok("会在下一步停下", "It stops at its next step")
                } else {
                    said(false, "没有在生成", "Nothing is being made")
                }
            }
            "rate" => {
                let score = b.get("score").and_then(Value::as_i64).unwrap_or(0);
                match self.rate(
                    &word("item"),
                    &word("thumb"),
                    score,
                    b.get("why").and_then(Value::as_str).unwrap_or(""),
                )? {
                    Ok(_) => ok("记下了", "Kept"),
                    Err(w) => refused(w),
                }
            }
            "block" => {
                let on = b.get("on") != Some(&Value::Bool(false));
                match self.block(&letter, &word("host"), on)? {
                    Ok(()) if on => ok("以后不看这个来源了", "This site is left out from now on"),
                    Ok(()) => ok("这个来源又可以出现了", "This site may come again"),
                    Err(w) => refused(w),
                }
            }
            "learn" => self.learn_soon(&letter),
            "learned_back" | "learned_clear" => {
                match self.learned_set(&letter, what == "learned_clear")? {
                    Ok(()) => ok("改好了", "Changed"),
                    Err(w) => refused(w),
                }
            }
            "key_set" => match self.key_set(
                &word("service"),
                Some(b.get("key").and_then(Value::as_str).unwrap_or("")),
            ) {
                Ok(()) => ok("密钥存好了", "The key is kept"),
                Err(w) => refused(w),
            },
            "key_drop" => match self.key_set(&word("service"), None) {
                Ok(()) => ok("密钥删掉了", "The key is taken away"),
                Err(w) => refused(w),
            },
            "trust" => {
                let on = b.get("on") == Some(&Value::Bool(true));
                match self.trust_set(&word("service"), &word("sha"), on)? {
                    Ok(()) if on => ok("打开了：生成时会用它", "Switched on: issues may use it"),
                    Ok(()) => ok("关掉了", "Switched off"),
                    Err(w) => refused(w),
                }
            }
            "search_model" => {
                let m = word("model");
                if !catalog::claude_word(&m) {
                    return said(
                        false,
                        "这不像 Claude Code 的模型：opus、sonnet 这类，或 claude- 开头的一个版本",
                        "That is no model of Claude Code's: one such as opus or sonnet, or a version that begins with claude-",
                    );
                }
                self.setting_put("search_model", Some(json!(m)))?;
                ok("保存了", "Saved")
            }
            "codex_model" => match self.codex_model_set(&word("model"))? {
                Ok(()) => ok("保存了", "Saved"),
                Err(w) => refused(w),
            },
            "feed_look" => match self.feed_look(&word("url")) {
                Ok(f) => {
                    let mut d = Map::new();
                    d.insert(
                        "feed".into(),
                        json!({"url": f.url, "name": f.name, "entries": f.entries, "week": f.week,
                               "latest": f.latest, "when": f.when}),
                    );
                    d.insert("msg".into(), json!(tx("读到了", "It was read")));
                    Ok((true, Reply::Data(d)))
                }
                Err(w) => refused(w),
            },
            "service_model" => match self.service_model_set(&word("service"), &word("model"))? {
                Ok(()) => ok("保存了", "Saved"),
                Err(w) => refused(w),
            },
            "writer_set" => match self.writer_set(b)? {
                Ok(_) => ok("保存了", "Saved"),
                Err(w) => refused(w),
            },
            "writer_key_set" => {
                // (the page sends the address the key was typed for: a writer set elsewhere meanwhile, by another
                // window, is not given a key meant for this one)
                let at = word("url");
                if !at.is_empty() && !self.writer_is_at(&at) {
                    said(
                        false,
                        "写的模型刚被改到了别的地址：密钥没有存。看一下现在的设置，再存一次",
                        "The writer was just set to another address: the key was not kept. Look at what is set now, then save again",
                    )
                } else {
                    match self
                        .writer_key_set(Some(b.get("key").and_then(Value::as_str).unwrap_or("")))
                    {
                        Ok(()) => ok("密钥存好了", "The key is kept"),
                        Err(w) => refused(w),
                    }
                }
            }
            "writer_key_drop" => match self.writer_key_set(None) {
                Ok(()) => ok("密钥删掉了", "The key is taken away"),
                Err(w) => refused(w),
            },
            "send_set" => match self.send_set(&letter, b)? {
                Ok(_) => ok("发送设置保存了", "Sending saved"),
                Err(w) => refused(w),
            },
            "send" => match self.send_issue_seen(
                &letter,
                &word("issue"),
                b.get("at").and_then(Value::as_f64),
            )? {
                Ok(()) => ok(
                    "在发送：交给发送服务以后，结果就显示在这一期下面",
                    "Being sent: what became of it shows under the issue once it is handed to the service",
                ),
                Err(w) => refused(w),
            },
            "send_test" => match self.send_test(&letter, &word("kind"))? {
                Ok(()) => ok(
                    "测试在发送，结果马上显示在这里",
                    "A test is on its way; what became of it shows here in a moment",
                ),
                Err(w) => refused(w),
            },
            "send_key_set" | "send_account_set" => {
                let account = what == "send_account_set";
                let field = if account { "account" } else { "key" };
                match self.send_secret_set(
                    &word("service"),
                    account,
                    Some(b.get(field).and_then(Value::as_str).unwrap_or("")),
                ) {
                    Ok(()) if account => ok("账号存好了", "The account is kept"),
                    Ok(()) => ok("密钥存好了", "The key is kept"),
                    Err(w) => refused(w),
                }
            }
            "send_key_drop" | "send_account_drop" => {
                let account = what == "send_account_drop";
                match self.send_secret_set(&word("service"), account, None) {
                    Ok(()) if account => ok("账号删掉了", "The account is taken away"),
                    Ok(()) => ok("密钥删掉了", "The key is taken away"),
                    Err(w) => refused(w),
                }
            }
            "send_from" => match self.send_from_set(
                &word("service"),
                b.get("from").and_then(Value::as_str).unwrap_or(""),
            )? {
                Ok(()) => ok("发件人保存了", "The sender is saved"),
                Err(w) => refused(w),
            },
            "send_trust" => {
                let on = b.get("on") == Some(&Value::Bool(true));
                match self.send_trust_set(&word("service"), &word("sha"), on)? {
                    Ok(()) if on => ok(
                        "打开了：可以用它发送",
                        "Switched on: issues may be sent by it",
                    ),
                    Ok(()) => ok("关掉了", "Switched off"),
                    Err(w) => refused(w),
                }
            }
            _ => said(false, "不认识的操作", "Unknown action"),
        }
    }

    /// What LETTER learned, written anew on a thread of its own (a model's answer takes a while): the page sees it as
    /// being written until it is.
    fn learn_soon(&self, letter: &str) -> anyhow::Result<Done> {
        if self.letter(letter)?.is_none() {
            return said(false, "没有这份资讯", "No such newsletter");
        }
        if self.dry {
            return refused(super::why(make::DRY.0, make::DRY.1));
        }
        let key = format!("learn:{letter}");
        {
            let mut live = make_lock(&self.live);
            if live.notes.contains_key(&key) {
                return said(false, "正在总结", "Being written already");
            }
            live.notes.insert(key.clone(), super::why("", ""));
        }
        let (me, id) = (self.clone(), letter.to_string());
        let begun = std::thread::Builder::new()
            .name("news-learn".into())
            .spawn(move || {
                let r = me.learn(&id);
                let mut live = make_lock(&me.live);
                live.notes.remove(&format!("learn:{id}"));
                match r {
                    Ok(Err(w)) => {
                        live.notes.insert(id, w);
                    }
                    Err(e) => tracing::warn!("news: what was learned could not be written: {e:#}"),
                    Ok(Ok(_)) => {}
                }
            });
        if begun.is_err() {
            make_lock(&self.live).notes.remove(&key);
            return said(false, "没能开始", "It could not be begun");
        }
        said(
            true,
            "在重新总结，过一会儿就好",
            "Being written anew: a moment",
        )
    }
}

fn make_lock(m: &std::sync::Mutex<make::Live>) -> std::sync::MutexGuard<'_, make::Live> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------- the part as a plugin ----------

/// What the part is made with beside what the kernel gives it: the deck's clock, and where the secrets, the person's
/// own search files and the pictures are (None: their usual places); a test's resolver and door, its sending of a
/// search and of a message, and whether Codex is found.
#[derive(Clone)]
pub struct Parts {
    pub clock: Clock,
    pub secrets: Option<PathBuf>,
    pub own: Option<PathBuf>,
    pub state: Option<PathBuf>,
    pub pages: Option<fetch::Pages>,
    pub send: Option<search::Send>,
    pub post: Option<super::send::Post>,
    pub codex: Option<super::Found>,
}

impl Parts {
    /// On this machine.
    pub fn real() -> Parts {
        Parts {
            clock: Arc::new(sturnus_base::now),
            secrets: None,
            own: None,
            state: None,
            pages: None,
            send: None,
            post: None,
            codex: None,
        }
    }
}

/// The plugin as the deck's built-in plugins are described (`sturnus_deck::builtins`): off until the person switches
/// it on.
pub fn builtin() -> sturnus_deck::builtins::Builtin {
    builtin_with(Parts::real)
}

/// `builtin`, made with the parts PARTS gives each time it loads.
pub fn builtin_with(parts: impl Fn() -> Parts + 'static) -> sturnus_deck::builtins::Builtin {
    let last: Rc<std::cell::RefCell<Option<News>>> = Rc::default();
    let (made, off) = (last.clone(), last);
    sturnus_deck::builtins::Builtin {
        id: NEWS,
        name: ("资讯", "News"),
        about: (
            "按你定的主题，每天或每周（或者手动）生成一份资讯：用 Claude Code 或 Codex 自带的搜索、或你设的搜索服务找新消息，查过链接、存好图片，在「资讯」页里读，可以赞、踩、打分，分数会影响下一期；也可以通过你设的服务用邮件或短信发出去。搜索词会发给搜索服务（或 Anthropic、OpenAI），网页和图片从这台机器去取，发送时一期的内容和收件人交给发送服务。默认关着。",
            "Makes newsletters on topics you set, every day or week (or by hand): finds news with Claude Code's or Codex's own search or a search service you set, checks the links, keeps the pictures, and shows them on a News page where you rate each item; the ratings shape the next issue. An issue can also go out by email or SMS through a service you set. Search words go to the search service (or Anthropic, OpenAI); pages and pictures are fetched from this machine; a sent issue's content and recipients go to the send service. Off until you switch it on.",
        ),
        routes: &[("GET", "/api/news"), ("GET", "/api/news/img")],
        actions: &[NEWS],
        views: &["issue", "adjust", "services"],
        dos: DOS,
        files: &[
            ("news.css", include_str!("../web/news.css")),
            ("news.js", include_str!("../web/news.js")),
        ],
        blurb: "",
        help: "",
        usual_on: false,
        plugin: Box::new(move || {
            let made = made.clone();
            plugin_made(parts(), move |n| *made.borrow_mut() = Some(n.clone()))
        }),
        off: Some(Box::new(move || {
            if let Some(n) = off.borrow_mut().take() {
                n.off.store(true, std::sync::atomic::Ordering::SeqCst);
                let letters: Vec<String> = make_lock(&n.live)
                    .queue
                    .iter()
                    .map(|j| j.letter.clone())
                    .collect();
                for l in letters {
                    n.stop(&l);
                }
            }
        })),
    }
}

/// The part, provided as `news` (`Arc<News>`), with its routes, its action and its loop (the clock). Its tables are
/// made in the record as it loads.
pub fn plugin(parts: Parts) -> Rc<dyn Plugin> {
    plugin_made(parts, |_| {})
}

/// `plugin`, with MADE told of the part each time the plugin loads.
pub fn plugin_made(parts: Parts, made: impl Fn(&News) + 'static) -> Rc<dyn Plugin> {
    plugin_fn(
        NEWS,
        Inject::new([api::CONFIG, api::STORE, api::WEB, api::MODELS]),
        move |ctx, _| {
            let book = ctx.get::<Book>(api::STORE)?;
            let web = ctx.get::<Web>(api::WEB)?;
            let cfg = ctx.get::<Config>(api::CONFIG)?;
            let model = ctx.get::<Arc<dyn api::Model>>(api::MODELS)?;
            let mut n = News::new(book, parts.clock.clone(), cfg, (*model).clone())?;
            if let Some(s) = &parts.secrets {
                n.secrets = Arc::new(Secrets::files(s.clone()));
            }
            if let Some(o) = &parts.own {
                n.own = o.clone();
            }
            if let Some(s) = &parts.state {
                n.state = s.clone();
            }
            if let Some(p) = &parts.pages {
                n.pages = p.clone();
            }
            if let Some(s) = &parts.send {
                n.send = s.clone();
            }
            if let Some(p) = &parts.post {
                n.post = p.clone();
            }
            if let Some(c) = &parts.codex {
                n.codex = c.clone();
            }
            // (the link back an issue sent may carry: the deck's address on the tailnet, as the phone reaches it)
            n.tailnet = web.tailnet.clone();
            match n.note_interrupted() {
                Ok(k) if k > 0 => tracing::info!(
                    "news: {k} issue(s) a deck that ended left being made, said as failed"
                ),
                Ok(_) => {}
                Err(e) => {
                    tracing::warn!("news: what a deck that ended left could not be noted: {e:#}")
                }
            }
            match n.note_interrupted_sendings() {
                Ok(k) if k > 0 => tracing::info!(
                    "news: {k} sending(s) a deck that ended left under way, kept as maybe handed over and not sent again"
                ),
                Ok(_) => {}
                Err(e) => tracing::warn!(
                    "news: what a deck that ended left being sent could not be noted: {e:#}"
                ),
            }
            made(&n);
            ctx.provide(NEWS, Arc::new(n.clone()))?;
            let (q, w) = (n.clone(), web.clone());
            part::route_exact(
                ctx,
                &web,
                ORDER,
                "GET",
                "/api/news",
                Arc::new(move |a| q.answer(&w, a)),
            )?;
            let q = n.clone();
            part::route_exact(
                ctx,
                &web,
                ORDER,
                "GET",
                "/api/news/img",
                Arc::new(move |a| q.picture(a)),
            )?;
            let (q, w) = (n.clone(), web.clone());
            part::action(ctx, &web, NEWS, Arc::new(move |a| q.act(&w, a)))?;
            let q = n.clone();
            part::looping(ctx, "news", move || q.pass())?;
            Ok(())
        },
    )
}
