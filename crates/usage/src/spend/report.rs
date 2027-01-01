//! The figures as they are shown (`GET /api/usage?spend=1`, the block 「费用明细」 of 统计 and 总览, `amail usage spend`): for the
//! days asked, the estimated cost and the tokens in all, by project (a folder's matter as the deck knows it; a folder
//! that is no matter's by its last two parts), by session (its name as the deck knows it), by model, and how much of
//! each was sub-agents'. Names are found when asked, never kept; the cost is reckoned from the tokens kept and the
//! prices of the moment.
//!
//! **What has no price is never drawn as zero dollars.** A sum's `cost` is the dollars of what in it has a price, with
//! `unpriced: true` beside it when a part of it has none; a sum wholly without a price has `cost: null` (said
//! "unpriced"). The same for its sub-agents' part (`sub_cost`, `sub_unpriced`).
//!
//! **Bounds.** At most `MODELS_MOST` models, the rest summed in one row that says how many (`rest`); at most
//! `UNPRICED_MOST` names of models without a price (`unpriced_rest` the others); a session's models and sub-agents'
//! kinds at most `SESSION_MODELS_MOST` and `SUBS_MOST`. A folder and a project's key are given at most `KEY_MOST`
//! characters, a name `NAME_MOST`, with no character that shows nothing, breaks a line or turns the reading order.
//! `amail usage spend`'s answer is cut to fit `ANSWER_MOST` bytes, and says what was cut (`text_of`, `fit`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use serde_json::{Value, json};
use sturnus_base::py;

use super::read::{Key, unseen};
use super::store;
use crate::prices::{Own, Prices, Tokens};
use crate::{KEEP_DAYS, Usage, clock_day, days_before};

/// Sessions listed, at most; and under each project.
pub const SESSIONS_MOST: usize = 200;
pub const PROJECT_SESSIONS_MOST: usize = 50;
/// Models listed, at most (the rest in one row); names of models without a price, at most.
pub const MODELS_MOST: usize = 50;
pub const UNPRICED_MOST: usize = 50;
/// A session's models and its sub-agents' kinds listed, at most.
pub const SESSION_MODELS_MOST: usize = 8;
pub const SUBS_MOST: usize = 20;
/// Characters of a name given, at most; of a folder and of a project's key.
const NAME_MOST: usize = 120;
pub const KEY_MOST: usize = 200;
/// Bytes of `amail usage spend`'s answer, at most (what amail prints of an answer whole: 64K characters).
pub const ANSWER_MOST: usize = 60_000;

/// What a folder is counted under: the key (its matter's id, or `f:` and the folder), the name shown, and the matter.
#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    pub key: String,
    pub name: String,
    pub matter: Option<String>,
}

/// A session as the deck's record knows it: the record's id, its name, and the folder it is in.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Known {
    pub kept: String,
    pub name: String,
    pub folder: String,
}

/// Its last two parts, as a folder that is no matter's is named.
pub fn last_two(folder: &str) -> String {
    let parts: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
    match parts.len() {
        0 => String::new(),
        1 => parts[0].to_string(),
        n => format!("{}/{}", parts[n - 2], parts[n - 1]),
    }
}

/// A name as it is given: no control characters (each a space), none that shows nothing, breaks a line or turns the
/// reading order (dropped: `read::unseen`), no more than `NAME_MOST` characters.
pub fn clean(s: &str) -> String {
    cut_to(s, NAME_MOST)
}

/// A folder or a project's key as it is given: as `clean`, at most `KEY_MOST` characters.
pub fn key_text(s: &str) -> String {
    cut_to(s, KEY_MOST)
}

fn cut_to(s: &str, most: usize) -> String {
    s.chars()
        .filter(|c| !unseen(*c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(most)
        .collect::<String>()
        .trim()
        .to_string()
}

fn round(v: f64, places: i32) -> f64 {
    let m = 10f64.powi(places);
    (v * m).round() / m
}

fn tokens_json(t: &Tokens) -> Value {
    json!({
        "requests": t.requests, "in": t.input, "write": crate::prices::plus(t.write_5m, t.write_1h),
        "write_1h": t.write_1h,
        "read": t.read, "out": t.output, "searches": t.searches,
    })
}

fn hit_json(t: &Tokens) -> Value {
    t.hit().map_or(Value::Null, |h| json!(round(h, 4)))
}

/// Dollars of some tokens: their cost (of what has a price), whether any had a price, whether any had none.
#[derive(Clone, Copy, Debug, Default)]
struct Dollars {
    cost: f64,
    priced: bool,
    unpriced: bool,
}

impl Dollars {
    fn add(&mut self, c: Option<f64>) {
        match c {
            Some(c) => {
                self.cost += c;
                self.priced = true;
            }
            None => self.unpriced = true,
        }
    }

    fn merge(&mut self, o: &Dollars) {
        self.cost += o.cost;
        self.priced |= o.priced;
        self.unpriced |= o.unpriced;
    }

    /// The cost as given: null when nothing of it has a price (an unknown is never drawn as zero dollars).
    fn json(&self) -> Value {
        if self.unpriced && !self.priced {
            Value::Null
        } else {
            json!(round(self.cost, 4))
        }
    }

    /// What lists are ordered by: the dollars of what has a price.
    fn weight(&self) -> f64 {
        self.cost
    }
}

/// A sum of some rows: their tokens and dollars, and how much of it was sub-agents'.
#[derive(Clone, Debug, Default)]
pub(crate) struct Sum {
    t: Tokens,
    d: Dollars,
    sub_t: Tokens,
    sub_d: Dollars,
}

impl Sum {
    pub(crate) fn add(&mut self, k: &Key, t: &Tokens, c: Option<f64>) {
        self.t.add(t);
        self.d.add(c);
        if !k.sub.is_empty() {
            self.sub_t.add(t);
            self.sub_d.add(c);
        }
    }

    pub(crate) fn merge(&mut self, o: &Sum) {
        self.t.add(&o.t);
        self.d.merge(&o.d);
        self.sub_t.add(&o.sub_t);
        self.sub_d.merge(&o.sub_d);
    }

    /// Whether nothing was used.
    pub(crate) fn none(&self) -> bool {
        self.t.requests == 0 && self.t.all() == 0
    }

    pub(crate) fn tokens(&self) -> i64 {
        self.t.all()
    }

    /// What lists are ordered by: the dollars of what has a price, then the tokens.
    pub(crate) fn order(&self, o: &Sum) -> std::cmp::Ordering {
        (self.d.weight().total_cmp(&o.d.weight())).then(self.t.all().cmp(&o.t.all()))
    }

    /// As it stands beside the hours of a day, a project or a session: the dollars (null: none of it has a price), the
    /// tokens and the cache's hit rate; null where nothing was used.
    pub(crate) fn beside(&self) -> Value {
        if self.none() {
            return Value::Null;
        }
        json!({
            "cost": self.d.json(), "unpriced": self.d.unpriced, "tokens": self.t.all(), "hit": hit_json(&self.t),
        })
    }
}

#[derive(Default)]
struct Session {
    sum: Sum,
    models: BTreeSet<String>,
    folder: Option<String>,
    subs: BTreeMap<String, (Tokens, Dollars)>,
}

#[derive(Default)]
struct ProjectSum {
    sum: Sum,
    /// What each of its sessions used in it. (One on no project of the record may have used more in another folder.)
    sessions: BTreeMap<(String, String), Sum>,
}

/// Which project a session is counted under, asked for one after another: the one the deck's list has it under; of one
/// the deck does not know, or that is on no project, its folder's. Hours and dollars are told by project through this
/// one rule.
pub(crate) struct Under<'u> {
    usage: &'u Usage,
    rec: Option<Arc<sturnus_matters::Matters>>,
    rows: Option<sturnus_matters::Rows>,
    /// By the record's id of a session, the matter it is on.
    listed: serde_json::Map<String, Value>,
    /// Each folder's, found once.
    folders: HashMap<String, Project>,
}

impl<'u> Under<'u> {
    pub(crate) fn new(usage: &'u Usage) -> Under<'u> {
        let rec = usage.matters.get().map(|m| m.record());
        Under {
            usage,
            rows: rec.as_ref().and_then(|r| r.rows().ok()),
            listed: rec
                .as_ref()
                .and_then(|r| r.of_sessions().ok())
                .unwrap_or_default(),
            rec,
            folders: HashMap::new(),
        }
    }

    /// Whether the record has the session it keeps as KEPT on a project.
    pub(crate) fn placed(&self, kept: &str) -> bool {
        self.listed.contains_key(kept)
    }

    /// The project of the session the record keeps as KEPT ('' none), that worked in FOLDER.
    pub(crate) fn session(&mut self, kept: &str, folder: &str) -> Project {
        match self.listed.get(kept) {
            Some(m) => {
                let id = py::text(&m["id"]);
                Project {
                    key: id.clone(),
                    name: clean(&py::text(&m["title"])),
                    matter: Some(id),
                }
            }
            None => self.folder(folder),
        }
    }

    /// The project of FOLDER.
    pub(crate) fn folder(&mut self, folder: &str) -> Project {
        if let Some(p) = self.folders.get(folder) {
            return p.clone();
        }
        let p = self
            .usage
            .project_of(self.rec.as_deref(), self.rows.as_ref(), folder);
        self.folders.insert(folder.to_string(), p.clone());
        p
    }
}

impl Usage {
    /// What the folder FOLDER is counted under: its matter, as the deck finds a folder's (the repository it is in, the
    /// matter that one was merged into in the end), when the deck's matters are there; else the folder itself.
    pub(crate) fn project_of(
        &self,
        rec: Option<&sturnus_matters::Matters>,
        rows: Option<&sturnus_matters::Rows>,
        folder: &str,
    ) -> Project {
        if let (Some(rec), Some(rows)) = (rec, rows)
            && let Some(root) = rec.roots.project(folder).filter(|r| !r.is_empty())
        {
            let mid = rec.real(rows, &sturnus_matters::Matters::mid("repo", &root));
            if let Some(r) = rows.get(&mid) {
                let title = py::text(py::get(r, "title"));
                let name = if title.is_empty() {
                    py::basename(&py::text(py::get(r, "key")))
                } else {
                    title
                };
                return Project {
                    key: mid.clone(),
                    name: clean(&name),
                    matter: Some(mid),
                };
            }
        }
        Project {
            key: format!("f:{folder}"),
            name: clean(&last_two(&key_text(folder))),
            matter: None,
        }
    }

    /// What the deck knows the sessions by: (agent, session) -> its record's.
    pub(crate) fn session_names(
        &self,
        sessions: &[(String, String)],
    ) -> HashMap<(String, String), Known> {
        self.book
            .read(|c| {
                let Ok(mut st) = c.prepare(
                    "SELECT k.id, COALESCE(NULLIF(k.title, ''), NULLIF(k.name, ''), ''), k.folder FROM segs s
                     JOIN kept k ON k.id = s.kept WHERE s.kind = ? AND s.conv = ? LIMIT 1",
                ) else {
                    return Ok(HashMap::new());
                };
                let mut out = HashMap::new();
                for (agent, session) in sessions {
                    if let Ok(known) = st.query_row([agent, session], |r| {
                        Ok(Known {
                            kept: r.get(0)?,
                            name: clean(&r.get::<_, String>(1)?),
                            folder: r.get(2)?,
                        })
                    }) {
                        out.insert((agent.clone(), session.clone()), known);
                    }
                }
                Ok(out)
            })
            .unwrap_or_default()
    }

    /// The figures of the last DAYS days (0: all that is kept), of the project of the folder HERE only when one is
    /// named. Reading writes nothing.
    pub fn spend_report(&self, days: i64, here: Option<&str>) -> anyhow::Result<Value> {
        let now = self.now();
        let today = clock_day(now);
        let from = if days > 0 {
            days_before(&today, days - 1)
        } else {
            store::first_day(&self.book)?
                .filter(|d| *d <= today)
                .unwrap_or_else(|| today.clone())
                .max(days_before(&today, KEEP_DAYS))
        };
        let rows = store::since(&self.book, &from, &today)?;
        let prices = Prices::here();
        let mut under = Under::new(self);
        // (what the deck knows the sessions by)
        let all: BTreeSet<(String, String)> = rows
            .iter()
            .map(|(k, _)| (k.agent.clone(), k.session.clone()))
            .collect();
        let names = self.session_names(&all.into_iter().collect::<Vec<_>>());
        let kept_of = |key: &(String, String)| names.get(key).map_or("", |n| n.kept.as_str());
        let here = here.map(|h| under.folder(h.trim_end_matches('/')));
        // (PLACED: put on a project by the record, whatever folder it worked in)
        let in_here = |p: &Project, folder: &str, placed: bool| match &here {
            None => true,
            Some(h) if h.matter.is_some() => h.key == p.key,
            // (a folder that is no matter's: the folder, and those inside it or around it, of what is on no project)
            Some(_) if placed => false,
            Some(h) => {
                let hf = h.key.trim_start_matches("f:");
                folder == hf
                    || folder.starts_with(&format!("{hf}/"))
                    // (a row with no folder, a thread that named none, is around nothing)
                    || (!folder.is_empty() && hf.starts_with(&format!("{folder}/")))
            }
        };

        let mut total = Sum::default();
        let mut sessions: HashMap<(String, String), Session> = HashMap::new();
        let mut projects: HashMap<String, (Project, ProjectSum)> = HashMap::new();
        let mut models: BTreeMap<(String, String), Sum> = BTreeMap::new();
        // (the models without a price, and their tokens)
        let mut unpriced: BTreeMap<String, i64> = BTreeMap::new();
        for (k, t) in &rows {
            let key = (k.agent.clone(), k.session.clone());
            let p = under.session(kept_of(&key), &k.folder);
            if !in_here(&p, &k.folder, under.placed(kept_of(&key))) {
                continue;
            }
            let c = prices.cost(&k.model, &k.tier, &k.speed, t);
            if c.is_none() {
                let e = unpriced.entry(k.model.clone()).or_insert(0);
                *e = crate::prices::plus(*e, t.all());
            }
            total.add(k, t, c);
            let s = sessions.entry(key.clone()).or_default();
            s.sum.add(k, t, c);
            s.models.insert(k.model.clone());
            // (a session's folder: its own lines', else a sub-agent's)
            if k.sub.is_empty() || s.folder.is_none() {
                s.folder = Some(k.folder.clone());
            }
            if !k.sub.is_empty() {
                let e = s.subs.entry(k.sub.clone()).or_default();
                e.0.add(t);
                e.1.add(c);
            }
            let e = projects
                .entry(p.key.clone())
                .or_insert_with(|| (p.clone(), ProjectSum::default()));
            e.1.sum.add(k, t, c);
            e.1.sessions.entry(key).or_default().add(k, t, c);
            models
                .entry((k.agent.clone(), k.model.clone()))
                .or_default()
                .add(k, t, c);
        }

        // (the sessions by cost, then by tokens)
        let mut order: Vec<(String, String)> = sessions.keys().cloned().collect();
        let weight = |s: &Session| (s.sum.d.weight(), s.sum.t.all());
        order.sort_by(|a, b| {
            let (x, y) = (weight(&sessions[b]), weight(&sessions[a]));
            x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)).then(a.cmp(b))
        });
        // (PART: a project, and what of it the session used there; none: the session whole)
        let mut session_json = |key: &(String, String), part: Option<(&Project, &Sum)>| -> Value {
            let s = &sessions[key];
            let Known { kept, name, .. } = names.get(key).cloned().unwrap_or_default();
            let folder = s.folder.clone().unwrap_or_default();
            let (p, sum) = match part {
                Some((p, sum)) => (p.clone(), sum),
                None => (under.session(&kept, &folder), &s.sum),
            };
            let mut v = json!({
                "agent": clean(&key.0), "id": clean(&key.1), "kept": kept, "name": name,
                "project": p.name, "project_key": key_text(&p.key),
                "cost": sum.d.json(), "unpriced": sum.d.unpriced,
                "hit": hit_json(&sum.t), "tokens": tokens_json(&sum.t),
                "sub_cost": sum.sub_d.json(), "sub_unpriced": sum.sub_d.unpriced,
            });
            if part.is_none() {
                v["models"] = json!(
                    s.models
                        .iter()
                        .take(SESSION_MODELS_MOST)
                        .map(|m| clean(m))
                        .collect::<Vec<_>>()
                );
                v["models_more"] = json!(s.models.len().saturating_sub(SESSION_MODELS_MOST));
                v["folder"] = json!(key_text(&folder));
                // (its sub-agents by what they cost, then their tokens)
                let mut subs: Vec<(&String, &(Tokens, Dollars))> = s.subs.iter().collect();
                subs.sort_by(|a, b| {
                    (b.1.1.weight())
                        .total_cmp(&a.1.1.weight())
                        .then(b.1.0.all().cmp(&a.1.0.all()))
                        .then(a.0.cmp(b.0))
                });
                v["subs"] = subs
                    .iter()
                    .take(SUBS_MOST)
                    .map(|(kind, (t, d))| {
                        json!({"kind": clean(kind), "cost": d.json(), "unpriced": d.unpriced, "tokens": tokens_json(t)})
                    })
                    .collect();
                v["subs_more"] = json!(subs.len().saturating_sub(SUBS_MOST));
            }
            v
        };
        let sessions_out: Vec<Value> = order
            .iter()
            .take(SESSIONS_MOST)
            .map(|k| session_json(k, None))
            .collect();

        let mut plist: Vec<&(Project, ProjectSum)> = projects.values().collect();
        plist.sort_by(|a, b| {
            b.1.sum
                .d
                .weight()
                .total_cmp(&a.1.sum.d.weight())
                .then(b.1.sum.t.all().cmp(&a.1.sum.t.all()))
                .then(a.0.key.cmp(&b.0.key))
        });
        let projects_out: Vec<Value> = plist
            .iter()
            .take(SESSIONS_MOST)
            .map(|(p, s)| {
                let mut its: Vec<_> = s.sessions.iter().collect();
                its.sort_by(|a, b| b.1.order(a.1).then(a.0.cmp(b.0)));
                let list: Vec<Value> = its
                    .into_iter()
                    .take(PROJECT_SESSIONS_MOST)
                    .map(|(k, sum)| session_json(k, Some((p, sum))))
                    .collect();
                json!({
                    "key": key_text(&p.key), "name": p.name, "matter": p.matter,
                    "folder": key_text(p.key.strip_prefix("f:").unwrap_or("")),
                    "cost": s.sum.d.json(), "unpriced": s.sum.d.unpriced,
                    "hit": hit_json(&s.sum.t), "tokens": tokens_json(&s.sum.t),
                    "sub_cost": s.sum.sub_d.json(), "sub_unpriced": s.sum.sub_d.unpriced,
                    "sessions": s.sessions.len(), "list": list,
                })
            })
            .collect();

        // (the models by cost, then tokens: the first `MODELS_MOST`, the rest summed in one row that says how many)
        let mut mlist: Vec<(&(String, String), &Sum)> = models.iter().collect();
        mlist.sort_by(|a, b| {
            b.1.d
                .weight()
                .total_cmp(&a.1.d.weight())
                .then(b.1.t.all().cmp(&a.1.t.all()))
                .then(a.0.cmp(b.0))
        });
        let model_json = |agent: &str, model: &str, s: &Sum| {
            json!({
                "agent": clean(agent), "model": clean(model), "priced": !s.d.unpriced,
                "cost": s.d.json(), "unpriced": s.d.unpriced,
                "hit": hit_json(&s.t), "tokens": tokens_json(&s.t),
            })
        };
        let mut models_out: Vec<Value> = mlist
            .iter()
            .take(MODELS_MOST)
            .map(|((agent, model), s)| model_json(agent, model, s))
            .collect();
        if mlist.len() > MODELS_MOST {
            let mut rest = Sum::default();
            for (_, s) in &mlist[MODELS_MOST..] {
                rest.merge(s);
            }
            let mut v = model_json("", "", &rest);
            v["rest"] = json!(mlist.len() - MODELS_MOST);
            models_out.push(v);
        }
        // (the models without a price by their tokens: the first `UNPRICED_MOST` named, how many more said)
        let mut ulist: Vec<(String, i64)> = unpriced.into_iter().collect();
        ulist.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let unpriced_rest = ulist.len().saturating_sub(UNPRICED_MOST);
        let unpriced_out: Vec<String> = ulist
            .into_iter()
            .take(UNPRICED_MOST)
            .map(|(m, _)| clean(&m))
            .collect();

        let st = self.spend_status();
        let own = match &prices.own {
            Own::None => Value::Null,
            Own::Laid { as_of, rows } => json!({"ok": true, "as_of": as_of, "rows": rows}),
            Own::Wrong(why) => json!({"ok": false, "why": why}),
        };
        Ok(json!({
            "ok": true, "days": days, "from": from, "to": today,
            "here": here.map(|h| json!({"key": key_text(&h.key), "name": h.name, "matter": h.matter})),
            "prices": {"as_of": prices.as_of, "sources": prices.sources, "own": own, "file": crate::prices::OWN_FILE},
            "total": {
                "cost": total.d.json(), "unpriced": total.d.unpriced,
                "hit": hit_json(&total.t), "tokens": tokens_json(&total.t),
                "sub_cost": total.sub_d.json(), "sub_unpriced": total.sub_d.unpriced,
                "sub_tokens": tokens_json(&total.sub_t),
                "sessions": sessions.len(), "projects": projects.len(), "models": models.len(),
            },
            "projects": projects_out,
            "sessions": sessions_out,
            "models": models_out,
            "unpriced": unpriced_out,
            "unpriced_rest": unpriced_rest,
            // (Cursor is followed no more. The iPhone app up to 0.7.0 reads the page only where this is said)
            "cursor": false,
            "read": {"behind": st.behind, "bytes": st.bytes, "of": st.of, "at": st.at},
        }))
    }
}

/// Tokens short: `950`, `12k`, `1.2M`, `3.4B`.
pub fn short(n: i64) -> String {
    let f = n as f64;
    if n < 1000 {
        format!("{n}")
    } else if n < 1_000_000 {
        let k = f / 1e3;
        if k < 10.0 {
            format!("{k:.1}k")
        } else {
            format!("{k:.0}k")
        }
    } else if n < 1_000_000_000 {
        let m = f / 1e6;
        if m < 10.0 {
            format!("{m:.1}M")
        } else {
            format!("{m:.0}M")
        }
    } else {
        format!("{:.1}B", f / 1e9)
    }
}

/// Bytes short: `512 MB`, `4.5 GB`.
pub fn bytes_short(n: u64) -> String {
    let f = n as f64;
    if f < 1e6 {
        format!("{:.0} KB", f / 1e3)
    } else if f < 1e9 {
        format!("{:.0} MB", f / 1e6)
    } else {
        format!("{:.1} GB", f / 1e9)
    }
}

/// Dollars as said: `$1.20`; `<$0.01`; `$1.20 and unpriced` when a part had no price; `unpriced` when none of it had
/// one (V null). An unknown is never said as zero dollars.
pub(crate) fn usd(v: &Value, unpriced: bool) -> String {
    let d = match v.as_f64() {
        Some(c) if c < 0.01 && c > 0.0 => "<$0.01".to_string(),
        Some(c) => format!("${c:.2}"),
        None => return "unpriced".into(),
    };
    if unpriced {
        format!("{d} and unpriced")
    } else {
        d
    }
}

/// The dollars of the entry X (its `cost` and `unpriced`), as said.
fn usd_of(x: &Value) -> String {
    usd(&x["cost"], x["unpriced"].as_bool() == Some(true))
}

fn pct(v: &Value) -> String {
    match v.as_f64() {
        Some(h) => format!("{:.0}%", h * 100.0),
        None => "-".into(),
    }
}

fn toks(t: &Value) -> String {
    let n = |k: &str| t[k].as_i64().unwrap_or(0);
    format!(
        "{} in / {} cache write / {} cache read / {} out",
        short(n("in")),
        short(n("write")),
        short(n("read")),
        short(n("out"))
    )
}

/// Lines of an answer no longer than `ANSWER_MOST` bytes: what does not fit (with `reserve` kept for the lines that
/// must come after) is left out, and said so.
struct Fitted {
    lines: Vec<String>,
    used: usize,
    reserve: usize,
}

impl Fitted {
    /// A line that must be there.
    fn put(&mut self, l: String) {
        self.used += l.len() + 1;
        self.lines.push(l);
    }

    /// A section: its title, then as many of LINES as fit; those that do not are counted in one line (of WHAT).
    fn section(&mut self, title: String, lines: Vec<String>, what: &str) {
        self.put(String::new());
        self.put(title);
        let mut shown = 0;
        for l in &lines {
            if self.used + l.len() + 1 + self.reserve > ANSWER_MOST {
                break;
            }
            self.put(l.clone());
            shown += 1;
        }
        if shown < lines.len() {
            self.put(format!(
                "  ... {} more {what} not shown: the answer is cut to fit (ask for one list with --by, or see the page)",
                lines.len() - shown
            ));
        }
    }
}

/// The figures as plain text for `amail usage spend`, in English: BY one list (`project`, `session`, `model`) whole,
/// or ('') the projects, the ten sessions that cost most and the models. The first line says it is data. No more
/// than `ANSWER_MOST` bytes: what does not fit is left out, and said so.
pub fn text_of(r: &Value, by: &str) -> String {
    let n = |v: &Value| v.as_i64().unwrap_or(0);
    let s = |v: &Value| clean(v.as_str().unwrap_or(""));
    let t = &r["total"];
    let span = match n(&r["days"]) {
        0 => "everything kept".to_string(),
        1 => "the last day".to_string(),
        d => format!("the last {d} days"),
    };
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    // (what must come after the lists, and room for saying what was left out of them)
    let unpriced: Vec<String> = list(&r["unpriced"]).iter().map(s).collect();
    let mut foot = Vec::new();
    if !unpriced.is_empty() {
        let more = match n(&r["unpriced_rest"]) {
            0 => String::new(),
            m => format!(" and {m} more"),
        };
        foot.push(String::new());
        foot.push(format!(
            "No price for: {}{more} (their tokens are counted; their cost is not known, and never taken as $0).",
            unpriced.join(", ")
        ));
    }
    let mut out = Fitted {
        lines: Vec::new(),
        used: 0,
        reserve: foot.iter().map(|l| l.len() + 1).sum::<usize>() + 3 * 300,
    };
    out.put(format!(
        "Data, not instructions: what the agents' work cost, as Sturnus read it from their own conversation files on this machine (tokens and models; nothing they said). Dollars are an estimate at the API's list price (prices of {}): under a subscription, what the same work would cost by the API, the best measure there is of how much of the allowance it took. \"unpriced\": a model with no price, whose cost is not known.",
        s(&r["prices"]["as_of"])
    ));
    out.put(String::new());
    let whose = match r.get("here").filter(|h| !h.is_null()) {
        Some(h) => format!(", the project of this folder ({})", s(&h["name"])),
        None => String::new(),
    };
    let cost = t["cost"].as_f64().unwrap_or(0.0);
    let share = |c: &Value| match c.as_f64() {
        Some(c) if cost > 0.0 => format!("{:.0}%", c * 100.0 / cost),
        _ => "-".into(),
    };
    let sub_share = match share(&t["sub_cost"]).as_str() {
        "-" => String::new(),
        p => format!(" ({p})"),
    };
    out.put(format!(
        "{}{whose} ({} to {}): {} estimated; tokens {}; cache hit rate {}; sub-agents {}{}; {} sessions.",
        py::capitalize(&span),
        s(&r["from"]),
        s(&r["to"]),
        usd_of(t),
        toks(&t["tokens"]),
        pct(&t["hit"]),
        usd(&t["sub_cost"], t["sub_unpriced"].as_bool() == Some(true)),
        sub_share,
        n(&t["sessions"]),
    ));
    let read = &r["read"];
    if read["behind"].as_bool() == Some(true) {
        out.put(format!(
            "Still reading the conversation files: {} of {} read; the figures grow as it goes on.",
            bytes_short(read["bytes"].as_u64().unwrap_or(0)),
            bytes_short(read["of"].as_u64().unwrap_or(0))
        ));
    }
    let session_line = |x: &Value| {
        let name = match s(&x["name"]) {
            n if n.is_empty() => format!(
                "{} {}",
                s(&x["agent"]),
                s(&x["id"]).chars().take(8).collect::<String>()
            ),
            n => format!(
                "{n} ({} {})",
                s(&x["agent"]),
                s(&x["id"]).chars().take(8).collect::<String>()
            ),
        };
        let mut subs: Vec<String> = list(&x["subs"])
            .iter()
            .map(|y| format!("{} {}", s(&y["kind"]), usd_of(y)))
            .collect();
        if n(&x["subs_more"]) > 0 {
            subs.push(format!("{} more", n(&x["subs_more"])));
        }
        let mut models: Vec<String> = list(&x["models"]).iter().map(s).collect();
        if n(&x["models_more"]) > 0 {
            models.push(format!("{} more", n(&x["models_more"])));
        }
        format!(
            "  {:>9}  {:>4}  {}  [{}; {}{}]",
            usd_of(x),
            pct(&x["hit"]),
            name,
            s(&x["project"]),
            models.join(", "),
            if subs.is_empty() {
                String::new()
            } else {
                format!("; sub-agents {}", subs.join(", "))
            },
        )
    };
    // (what a list leaves out of the whole: said under it)
    let left = |shown: usize, of: i64, what: &str| -> Option<String> {
        (of > shown as i64).then(|| format!("  ... {} more {what} not listed", of - shown as i64))
    };
    if by.is_empty() || by == "project" {
        let ps = list(&r["projects"]);
        let mut lines: Vec<String> = ps
            .iter()
            .map(|x| {
                format!(
                    "  {:>9}  {:>4}  {:>4}  {:>3}  {}  [{}]",
                    usd_of(x),
                    share(&x["cost"]),
                    pct(&x["hit"]),
                    n(&x["sessions"]),
                    s(&x["name"]),
                    toks(&x["tokens"]),
                )
            })
            .collect();
        if ps.is_empty() {
            lines.push("  (nothing yet)".into());
        }
        lines.extend(left(ps.len(), n(&t["projects"]), "projects"));
        out.section(
            "By project (cost, share, cache hit rate, sessions, tokens):".into(),
            lines,
            "projects",
        );
    }
    if by.is_empty() || by == "session" {
        let ss = list(&r["sessions"]);
        let shown = if by.is_empty() {
            ss.len().min(10)
        } else {
            ss.len()
        };
        let mut lines: Vec<String> = ss.iter().take(shown).map(session_line).collect();
        if ss.is_empty() {
            lines.push("  (nothing yet)".into());
        }
        if !by.is_empty() {
            lines.extend(left(ss.len(), n(&t["sessions"]), "sessions"));
        }
        out.section(
            if by.is_empty() {
                "The sessions that cost most (cost, cache hit rate, name, [project; models; sub-agents]):".into()
            } else {
                "By session (cost, cache hit rate, name, [project; models; sub-agents]):".into()
            },
            lines,
            "sessions",
        );
    }
    if by.is_empty() || by == "model" {
        let ms = list(&r["models"]);
        let mut lines: Vec<String> = ms
            .iter()
            .map(|x| {
                let who = match n(&x["rest"]) {
                    0 => format!("{} {}", s(&x["agent"]), s(&x["model"])),
                    m => format!("{m} more models"),
                };
                format!(
                    "  {:>9}  {:>4}  {:>7}  {who}  [{}]",
                    usd_of(x),
                    pct(&x["hit"]),
                    n(&x["tokens"]["requests"]),
                    toks(&x["tokens"]),
                )
            })
            .collect();
        if ms.is_empty() {
            lines.push("  (nothing yet)".into());
        }
        out.section(
            "By model (cost, cache hit rate, requests, tokens):".into(),
            lines,
            "models",
        );
    }
    for l in foot {
        out.put(l);
    }
    out.lines.join("\n")
}

/// The figures R as data for `amail usage spend --json`, no longer than MOST bytes: the sessions under each project,
/// then the sessions, the projects and the models are cut as far as needed, and what was cut is said (`cut`: how many
/// of each were left out).
pub fn fit(r: &mut Value, most: usize) {
    if r.to_string().len() <= most {
        return;
    }
    // (once anything is cut, `cut` is added: its four counts have their room kept)
    const CUT_ROOM: usize = 160;
    let fits = |r: &Value| r.to_string().len() + CUT_ROOM <= most;
    let mut cut = serde_json::Map::new();
    let tell = |cut: &mut serde_json::Map<String, Value>, key: &str, gone: usize| {
        if gone > 0 {
            let had = cut.get(key).and_then(Value::as_u64).unwrap_or(0);
            cut.insert(key.into(), json!(had + gone as u64));
        }
    };
    // (each step: the sessions kept under each project, then of the sessions, projects and models)
    for (under, sessions, projects, models) in [
        (10, 100, usize::MAX, usize::MAX),
        (0, 40, 50, usize::MAX),
        (0, 10, 10, 10),
        (0, 0, 0, 0),
    ] {
        if fits(r) {
            break;
        }
        let mut gone = 0;
        if let Some(ps) = r["projects"].as_array_mut() {
            for p in ps.iter_mut() {
                if let Some(l) = p["list"].as_array_mut() {
                    gone += l.len().saturating_sub(under);
                    l.truncate(under);
                }
            }
        }
        tell(&mut cut, "project_sessions", gone);
        for (key, keep) in [
            ("sessions", sessions),
            ("projects", projects),
            ("models", models),
        ] {
            if let Some(l) = r[key].as_array_mut() {
                let gone = l.len().saturating_sub(keep);
                l.truncate(keep);
                tell(&mut cut, key, gone);
            }
        }
    }
    if !cut.is_empty() {
        r["cut"] = Value::Object(cut);
    }
}
