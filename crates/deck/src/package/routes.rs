//! The package part's routes and its action, and the part as a plugin: `GET /api/pack` (one matter's package, its
//! life, what git says, its events), `GET /api/packs` (a row for each repository and each matter with a package), and
//! the action `pack` (`put`, `patch`, `life`, `drop`, `update`, `auto`, `switch`, `hold`, `sort`); `GET /api/overview`
//! is `overview`'s.

use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Map, Value, json};
use sturnus_base::{py_slice, tx};
use sturnus_kernel::{Inject, Plugin, plugin_fn};
use sturnus_store::Book;
use sturnus_store::py::described;

use super::behind::behind;
use super::{EVENTS, Pack, Put, Shown, Store, facts::facts, text_of};
use crate::api;
use crate::config::{Config, PACK_AUTO, pack_auto, pack_on, pack_per_day};
use crate::part;
use crate::web::{Answer, Asked, Reply, Web};

/// The paths the part answers, each exactly (with any query).
pub const PATHS: [&str; 3] = ["/api/pack", "/api/packs", "/api/overview"];
/// Their place in the chain of routes (`api::GET`).
pub const ORDER: u32 = 190;

fn obj(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(o) => o,
        _ => Map::new(),
    }
}

fn matter_json(m: &Shown) -> Value {
    json!({"id": m.id, "title": m.title, "kind": m.kind, "key": m.key})
}

/// The checker's faults a session is told of a package it handed in; of more, how many more.
pub const FAULTS_TOLD: usize = 20;

/// How much of one fault is told there, in characters.
pub const FAULT_CHARS: usize = 300;

/// What a put changed, in a line: `about; parts +2 ~1; links -1; flows reordered` (`+` added, `~` changed, `-` removed,
/// `reordered`: the ones that stay stand in another order), the lists in the format's order.
fn changes(changed: &Value) -> String {
    let mut out = vec![];
    if changed["about"] == true {
        out.push("about".to_string());
    }
    for list in sturnus_package::LISTS {
        let c = &changed[list];
        let n = |k: &str| c[k].as_array().map_or(0, Vec::len);
        let mut said: Vec<String> = [("+", "added"), ("~", "changed"), ("-", "removed")]
            .iter()
            .filter(|(_, k)| n(k) > 0)
            .map(|(sign, k)| format!("{sign}{}", n(k)))
            .collect();
        if c["moved"] == true {
            said.push("reordered".into());
        }
        if !said.is_empty() {
            out.push(format!("{list} {}", said.join(" ")));
        }
    }
    out.join("; ")
}

/// `1 fault`, `3 faults`.
fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

/// The faults a session is told, a line each: so many, each cut (a fault quotes what it found, which may be a megabyte
/// long), and of more how many more.
fn told(faults: &[String]) -> String {
    let mut lines: Vec<String> = faults
        .iter()
        .take(FAULTS_TOLD)
        .map(|f| match f.chars().count() > FAULT_CHARS {
            true => format!("- {}…", py_slice(f, 0, FAULT_CHARS)),
            false => format!("- {f}"),
        })
        .collect();
    if faults.len() > FAULTS_TOLD {
        lines.push(format!("- and {} more", faults.len() - FAULTS_TOLD));
    }
    lines.join("\n")
}

impl api::Packs for Pack {
    fn spend_why(&self, mid: &str) -> anyhow::Result<Option<&'static str>> {
        if !crate::config::pack_on(&self.cfg.all()) {
            return Ok(Some("off"));
        }
        if self.store.held(mid)? {
            return Ok(Some("held"));
        }
        Ok(self.spent(mid, self.now())?.then_some("spent"))
    }

    fn hand_in(&self, r: &Map<String, Value>) -> anyhow::Result<String> {
        let t = |k: &str| text_of(r.get(k));
        let folder = Some(t("for"))
            .filter(|f| !f.is_empty())
            .unwrap_or_else(|| t("cwd"));
        let by: String = t("from").chars().take(80).collect();
        let what = if r.contains_key("patch") {
            "patch"
        } else {
            "package"
        };
        // (from a folder that is in no repository at all, with no folder named: the project the asking session's work
        // is on. In a repository that has no matter yet it is refused as before: its package is no other project's)
        let found = match self.matter_of_folder(&folder)? {
            Some(m) => Some(m),
            None if t("for").is_empty() && !self.record().roots.inside(&folder) => {
                match self.record().of_named(&t("from"))? {
                    Some(mid) => self.matter(&mid)?,
                    None => None,
                }
            }
            None => None,
        };
        let Some(m) = found else {
            return Ok(format!(
                "your {what} was not kept: {} is in no repository that has a matter on the person's desk yet (one comes to be once they have spoken to a session in it)",
                py_slice(&folder, 0, 200)
            ));
        };
        // (a patch: laid over the package kept, and the package it makes put as a whole one is)
        let put = match r.get("patch") {
            None => {
                let doc = r.get("doc").cloned().unwrap_or(Value::Null);
                self.store.put(&m.id, &doc, &by, self.now())?
            }
            Some(patch) => match self.lay(&m, patch, &by)? {
                Laid::NoPackage => {
                    return Ok(format!(
                        "your patch of {} was not kept: the project has no package yet to lay it over (hand in the whole file first: amail pack FILE)",
                        m.title
                    ));
                }
                Laid::Faults(faults) => {
                    return Ok(format!(
                        "your patch of {} was not kept: it is not as a patch's form says ({})\n{}",
                        m.title,
                        count(faults.len(), "fault"),
                        told(&faults)
                    ));
                }
                Laid::Put(put) => put,
            },
        };
        Ok(match put {
            Put::Moved => format!(
                "your patch of {} was not kept: the package was being changed at the same moment; hand it in again",
                m.title
            ),
            Put::Refused(faults) if what == "patch" => format!(
                "your patch of {} was not kept: the package it makes is not as the format says ({})\n{}",
                m.title,
                count(faults.len(), "fault"),
                told(&faults)
            ),
            Put::Refused(faults) => {
                format!(
                    "your package of {} was not kept: it is not as the format says ({}; amail pack check FILE says them all)\n{}",
                    m.title,
                    count(faults.len(), "fault"),
                    told(&faults)
                )
            }
            Put::Taken { n: 0, .. } => format!(
                "the package of {} is as it was: nothing in what you handed in is new",
                m.title
            ),
            Put::Taken { changed, n } => format!(
                "the package of {} was updated: {} ({})",
                m.title,
                count(n, "change"),
                changes(&changed)
            ),
        })
    }
}

/// `[open, all]` of a package's issues: `open` counts those `open` and `doing`.
pub(super) fn open_of(items: &Value) -> Value {
    let all = items.as_array().map_or(&[][..], Vec::as_slice);
    let open = all
        .iter()
        .filter(|x| x["state"] == "open" || x["state"] == "doing")
        .count();
    json!([open, all.len()])
}

/// `[done, all]` of a list of features or needs.
pub(super) fn done_of(items: &Value) -> Value {
    let all = items.as_array().map_or(&[][..], Vec::as_slice);
    let done = all.iter().filter(|x| x["state"] == "done").count();
    json!([done, all.len()])
}

/// What laying a patch over the package a matter keeps came to.
enum Laid {
    /// The matter has no package to lay it over.
    NoPackage,
    /// The patch is not as its form says: nothing was laid.
    Faults(Vec<String>),
    /// The put of the package it made (`Put::Moved`: the package was changed meanwhile at both tries).
    Put(Put),
}

impl Pack {
    /// The patch PATCH laid over the package of M and the package that makes put, by BY, as made from the package it was
    /// laid over: when that one was changed between the reading and the writing (a session's hand-in, a step), the
    /// patch is laid again over what is there now, once.
    fn lay(&self, m: &Shown, patch: &Value, by: &str) -> anyhow::Result<Laid> {
        for _ in 0..2 {
            let Some(kept) = self.store.get(&m.id)? else {
                return Ok(Laid::NoPackage);
            };
            let doc = match sturnus_package::apply(&kept.doc, patch) {
                Ok(doc) => doc,
                Err(faults) => return Ok(Laid::Faults(faults)),
            };
            match self
                .store
                .put_as(&m.id, &doc, by, self.now(), None, &[], Some(&kept.doc))?
            {
                Put::Moved => continue,
                put => return Ok(Laid::Put(put)),
            }
        }
        Ok(Laid::Put(Put::Moved))
    }

    /// `GET /api/pack?id=…[&fresh=1]`: None for a matter that is not there.
    pub fn pack_view(&self, id: &str, fresh: bool) -> anyhow::Result<Option<Value>> {
        let Some(m) = self.matter(id)? else {
            return Ok(None);
        };
        let kept = self.store.get(&m.id)?;
        // (a project the person holds, and every project while packages are switched off: git is not asked)
        let cfg = self.cfg.all();
        let (mut on, mut held) = (pack_on(&cfg), self.store.held(&m.id)?);
        let mut facts = if m.kind == "repo" && !held && on {
            facts(&m.key, self.now(), fresh)
        } else {
            Value::Null
        };
        // (asked again once the folder is read, before anything more of it is: the person may have held the project,
        // or switched packages off, meanwhile. What was read is not shown then)
        if !facts.is_null() {
            (on, held) = (pack_on(&self.cfg.all()), self.store.held(&m.id)?);
            if held || !on {
                facts = Value::Null;
            }
        }
        let quiet = held || !on;
        let now = self.now();
        // (the last step of the deck's own, from the record: said whether or not the project is followed just now)
        let last = || -> anyhow::Result<Value> {
            Ok(match self.store.last_of(&m.id, "auto")? {
                Some((at, Value::Object(body))) => {
                    let mut l = Map::new();
                    l.insert("at".into(), json!(at));
                    l.extend(body);
                    Value::Object(l)
                }
                _ => Value::Null,
            })
        };
        // (how far behind, and how it is kept current: of a repository's package)
        // (held, or packages off: git is not asked, so how far behind is not said; what the record says of today and
        // of the last step is. `running`: a request that had gone to a model when the person said so is still out.
        // A step that had not come that far stands, and is not said)
        let hushed = |on: bool| -> anyhow::Result<Value> {
            Ok(
                json!({"mode": pack_auto(&cfg), "per_day": pack_per_day(&cfg), "today": self.today(&m.id, now)?,
                       "state": if self.out(&m.id) { "running" } else if on { "held" } else { "shut" },
                       "next": 0, "why": "", "last": last()?}),
            )
        };
        let (mut behind_v, mut auto_v) = match &kept {
            Some(_) if m.kind == "repo" && quiet => (Value::Null, hushed(on)?),
            Some(k) if m.kind == "repo" => {
                let b = behind(&m.key, &k.doc, now, fresh);
                let st = self.standing(&m, &b, now)?;
                let a = json!({"mode": st.mode, "per_day": st.per_day, "today": st.today, "state": st.state,
                               "next": st.next, "why": st.why, "last": last()?});
                (b, a)
            }
            _ => (Value::Null, Value::Null),
        };
        // (and asked a last time when all is read, so that the answer says one thing throughout: of a project held
        // or switched off while how far behind was read, nothing read is shown, and `on` and `held` say so)
        if m.kind == "repo" && !quiet {
            (on, held) = (pack_on(&self.cfg.all()), self.store.held(&m.id)?);
            if held || !on {
                facts = Value::Null;
                behind_v = Value::Null;
                if kept.is_some() {
                    auto_v = hushed(on)?;
                }
            }
        }
        let (pack, at, by, newest) = match kept {
            Some(k) => (k.doc, k.at, k.by, json!(k.newest)),
            None => (Value::Null, Value::Null, String::new(), json!(0)),
        };
        Ok(Some(json!({
            "ok": true,
            "matter": matter_json(&m),
            "pack": pack,
            "at": at,
            "by": by,
            "newest": newest,
            "life": self.store.life(&m.id)?,
            "facts": facts,
            "events": self.store.events(&m.id, EVENTS)?,
            "behind": behind_v,
            "auto": auto_v,
            "unsure": self.store.unsure(&m.id)?,
            "on": on,
            "held": held,
        })))
    }

    /// `GET /api/packs`: a row for every matter of kind `repo` that is not put away and for every other matter that has
    /// a package, in the matters' order (one merged into another is that one). What git says is asked only for the
    /// matters that have a package. `name` is the project's name as its package has it ("" with none).
    pub fn packs_view(&self) -> anyhow::Result<Value> {
        let have = self.store.matters()?;
        let now = self.now();
        // (a project the person holds, and every project while packages are switched off: git is not asked)
        let (on, held) = (pack_on(&self.cfg.all()), self.store.holds()?);
        let mut rows = vec![];
        for m in self.shown()? {
            let has = have.contains(&m.id);
            if m.merged || !(has || (m.kind == "repo" && !m.hidden)) {
                continue;
            }
            // (asked anew for each project with a package: the person may have held it, or switched packages off,
            // while the rows before it were read)
            let quiet = !on || held.contains(&m.id) || (has && self.quiet(&m.id)?);
            let life = self.store.life(&m.id)?;
            let kept = if has { self.store.get(&m.id)? } else { None };
            let (mut intro, mut langs, mut counts, mut deploys, mut newest) =
                (String::new(), vec![], Value::Null, vec![], json!(0));
            let (mut issues, mut late) = (Value::Null, json!(0));
            let mut name = String::new(); // (what the package calls the project; the matter's title is its folder's)
            if let Some(k) = &kept {
                let d = &k.doc;
                name = text_of(d["about"].get("title"));
                intro = text_of(d["about"].get("intro"));
                let mut ls: Vec<&Value> = d["about"]["langs"]
                    .as_array()
                    .map(|a| a.iter().collect())
                    .unwrap_or_default();
                ls.sort_by(|a, b| {
                    let s = |x: &Value| x["share"].as_f64().unwrap_or(0.0);
                    s(b).total_cmp(&s(a))
                });
                langs = ls
                    .iter()
                    .take(3)
                    .map(|l| json!({"name": l["name"], "share": l["share"]}))
                    .collect();
                let parts = d["parts"].as_array().map_or(&[][..], Vec::as_slice);
                let interfaces: usize = parts
                    .iter()
                    .map(|p| p["gives"].as_array().map_or(0, Vec::len))
                    .sum();
                counts = json!({"parts": parts.len(), "interfaces": interfaces,
                                "features": done_of(&d["features"]), "needs": done_of(&d["needs"])});
                deploys = d["deploys"]
                    .as_array()
                    .map_or(&[][..], Vec::as_slice)
                    .iter()
                    .map(|x| {
                        let t = |k: &str| json!(text_of(x.get(k)));
                        json!({"id": t("id"), "title": t("title"), "kind": t("kind"), "url": t("url"),
                               "version": t("version"), "at": t("at"), "host": t("host"), "open": t("open")})
                    })
                    .collect();
                newest = json!(k.newest);
                issues = open_of(&d["issues"]);
                if quiet {
                    late = Value::Null;
                } else if m.kind == "repo" {
                    // (not known is not level: null, not 0)
                    let b = behind(&m.key, d, now, false);
                    late = if b["known"] == true {
                        json!(b["commits"].as_i64().unwrap_or(0))
                    } else {
                        Value::Null
                    };
                }
            }
            // (asked again before more of the folder is read: a project held, or packages switched off, while how
            // far behind was read is a quiet row, with nothing read shown)
            let quiet = quiet || (has && m.kind == "repo" && self.quiet(&m.id)?);
            if quiet {
                late = Value::Null;
            }
            let (version, last) = if has && m.kind == "repo" && !quiet {
                let f = facts(&m.key, now, false);
                (
                    text_of(f["version"].get("text")),
                    f["commits"]["last"].clone(),
                )
            } else {
                (String::new(), json!(0))
            };
            let last = if last.is_number() { last } else { json!(0) };
            rows.push(json!({
                "id": m.id, "title": m.title, "kind": m.kind, "key": m.key, "has": has, "name": name,
                "life": {"stage": life["stage"], "outcome": life["outcome"], "set": life["set"]},
                "intro": intro, "langs": langs, "counts": counts, "deploys": deploys,
                "version": version, "last": last, "newest": newest, "issues": issues, "behind": late,
                "held": held.contains(&m.id) || (has && self.store.held(&m.id)?),
            }));
        }
        // (packages switched off while the rows were read: the answer says so, and shows nothing read of any row)
        let on = on && pack_on(&self.cfg.all());
        if !on {
            for r in &mut rows {
                r["behind"] = Value::Null;
                r["version"] = json!("");
                r["last"] = json!(0);
            }
        }
        Ok(json!({"ok": true, "now": now, "on": on, "rows": rows}))
    }

    /// The part's routes: the view asked for, 404 for a matter that is not there, 503 when the record cannot be read.
    pub fn answer(&self, a: &Asked) -> Answer {
        let req = a.req;
        let got = match req.bare() {
            "/api/packs" => self.packs_view().map(Some),
            "/api/overview" => match req.query("files") {
                Some(id) => self.overview_files(&id),
                None => self.overview().map(Some),
            },
            _ => {
                let fresh = req.query("fresh").is_some_and(|f| f != "0");
                self.pack_view(&req.query("id").unwrap_or_default(), fresh)
            }
        };
        match got {
            Ok(Some(v)) => Answer::json(req, &v, 200),
            Ok(None) => Answer::json(req, &json!({"ok": false}), 404),
            Err(e) => Answer::json(
                req,
                &json!({"ok": false, "error": py_slice(&described(&e), 0, 200)}),
                503,
            ),
        }
    }

    /// What a put came to, as the action answers it: refused with the checker's faults under `faults`, or what changed
    /// (a patch's put that found the package changed at both tries: said in words).
    fn put_reply(&self, m: &Shown, put: Put) -> anyhow::Result<(bool, Reply)> {
        match put {
            Put::Moved => Ok((
                false,
                Reply::Msg(
                    tx(
                        "补丁没有保存：档案同时在被别的修改改动，请再交一次",
                        "The patch was not kept: the package was being changed at the same moment; hand it in again",
                    )
                    .to_string(),
                ),
            )),
            Put::Refused(faults) => {
                let (zh, en) = (
                    format!("档案不合格式（{} 处），没有保存", faults.len()),
                    format!(
                        "The package is not as the format says ({} faults): not kept",
                        faults.len()
                    ),
                );
                Ok((
                    false,
                    Reply::Data(obj(
                        json!({"msg": tx(&zh, &en), "id": m.id, "faults": faults}),
                    )),
                ))
            }
            Put::Taken { changed, n } => {
                let (zh, en) = if n == 0 {
                    (
                        "档案没有变化".to_string(),
                        "Nothing in the package changed".to_string(),
                    )
                } else {
                    (
                        format!("档案已更新：{n} 处变化"),
                        format!("The package was updated: {n} changes"),
                    )
                };
                Ok((
                    true,
                    Reply::Data(obj(
                        json!({"msg": tx(&zh, &en), "id": m.id, "changed": changed, "n": n}),
                    )),
                ))
            }
        }
    }

    /// The action `pack`: `{"do": "put", "id" | "path", "doc", "by"}`, `{"do": "patch", "id" | "path", "patch", "by"}`,
    /// `{"do": "life", "id", "stage", "outcome", "note", "by"}`, `{"do": "drop", "id", "by"}`, `{"do": "update", "id"}`
    /// (a step now, on a thread of its own), `{"do": "auto", "mode"}` (the setting `pack_auto` saved), `{"do":
    /// "switch", "on"}` (packages kept at all or not: the setting `pack_on`), `{"do": "hold", "id", "on"}` (a project
    /// not analysed and not followed, or followed again), `{"do": "sort", "id", "sort"}` (the person's word that a
    /// matter is `software` or `other`; "" takes it back). A refusal is a
    /// sentence (a put's or a patch's with the faults beside it, under `faults`); what was done comes back as data.
    pub fn act(&self, b: &Map<String, Value>) -> anyhow::Result<(bool, Reply)> {
        let what = text_of(b.get("do"));
        let by: String = text_of(b.get("by")).chars().take(80).collect();
        let msg =
            |s: &str| -> anyhow::Result<(bool, Reply)> { Ok((false, Reply::Msg(s.to_string()))) };
        if ![
            "put", "patch", "life", "drop", "update", "auto", "switch", "hold", "sort",
        ]
        .contains(&what.as_str())
        {
            let (zh, en) = (
                format!("不认识的操作 pack/{what}"),
                format!("Unknown action pack/{what}"),
            );
            return msg(tx(&zh, &en));
        }
        if what == "auto" {
            let mode = text_of(b.get("mode"));
            if !PACK_AUTO.contains(&mode.as_str()) {
                return msg(tx(
                    "方式只能是 follow、daily 或 off",
                    "The mode is one of follow, daily, off",
                ));
            }
            let mut set = Map::new();
            set.insert("pack_auto".into(), json!(mode));
            // (under the gate, as the switch and a hold are: a step is let through to its model before this is
            // acknowledged, or it sees it)
            let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
            self.cfg.set(set)?;
            return Ok((true, Reply::Data(obj(json!({"mode": mode})))));
        }
        if what == "switch" {
            let Some(on) = b.get("on").and_then(Value::as_bool) else {
                return msg(tx("开还是关，要说清楚", "Say whether on or off"));
            };
            let mut set = Map::new();
            set.insert("pack_on".into(), json!(on));
            let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
            // (on holds only once it is saved: a switch that could not be written does not let the deck spend while
            // the page still says off. Off holds in the running deck at once, saved or not: the error says that it
            // was not saved)
            if on {
                self.cfg.set_saved(set)?;
            } else {
                self.cfg.set(set)?;
            }
            return Ok((true, Reply::Data(obj(json!({"on": on})))));
        }
        if ["hold", "sort"].contains(&what.as_str()) {
            let Some(m) = self.matter(&text_of(b.get("id")))? else {
                return msg(tx("没有这件事", "No such matter"));
            };
            let now = self.now();
            if what == "hold" {
                let Some(on) = b.get("on").and_then(Value::as_bool) else {
                    return msg(tx(
                        "暂停还是恢复，要说清楚",
                        "Say whether to hold or to follow",
                    ));
                };
                let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
                self.store.hold(&m.id, on, &by, now)?;
                return Ok((true, Reply::Data(obj(json!({"id": m.id, "held": on})))));
            }
            // (`sort`: the person's word on what the matter is; "" takes it back, and the folder says again. Only a
            // matter with a folder is sorted: one without is a line of status, and has nothing a list would show)
            let sort = text_of(b.get("sort"));
            if m.kind != "repo" {
                return msg(tx(
                    "这件事没有文件夹，不用归类",
                    "This matter has no folder: there is nothing to sort",
                ));
            }
            if sort.is_empty() {
                self.store.unsort(&m.id)?;
            } else if !self.store.sort(&m.id, &sort, "you", &json!({}), now)? {
                return msg(tx(
                    "只能归到「软件」或「其他」",
                    "A matter is sorted as software or as other",
                ));
            }
            return Ok((true, Reply::Data(obj(json!({"id": m.id, "sort": sort})))));
        }
        let m = match (what.as_str(), b.get("path").and_then(Value::as_str)) {
            ("put" | "patch", Some(path)) if !b.contains_key("id") => {
                match self.matter_of_folder(path)? {
                    Some(m) => m,
                    None => {
                        return msg(tx(
                            "这个文件夹还没有对应的事情",
                            "no matter for this folder yet",
                        ));
                    }
                }
            }
            _ => match self.matter(&text_of(b.get("id")))? {
                Some(m) => m,
                None => return msg(tx("没有这件事", "No such matter")),
            },
        };
        // (the time of a put is read when it is made: a patch is laid over the package as it stands then)
        let now = || self.now();
        match what.as_str() {
            "put" => {
                let doc = b.get("doc").cloned().unwrap_or(Value::Null);
                let put = self.store.put(&m.id, &doc, &by, now())?;
                self.put_reply(&m, put)
            }
            "patch" => {
                let patch = b.get("patch").cloned().unwrap_or(Value::Null);
                match self.lay(&m, &patch, &by)? {
                    Laid::NoPackage => msg(tx(
                        "这件事还没有档案，补丁没有可以改的",
                        "This matter has no package yet for a patch to change",
                    )),
                    Laid::Put(put) => self.put_reply(&m, put),
                    Laid::Faults(faults) => {
                        let (zh, en) = (
                            format!("补丁不合格式（{} 处），没有保存", faults.len()),
                            format!(
                                "The patch is not as its form says ({} faults): not kept",
                                faults.len()
                            ),
                        );
                        Ok((
                            false,
                            Reply::Data(obj(
                                json!({"msg": tx(&zh, &en), "id": m.id, "faults": faults}),
                            )),
                        ))
                    }
                }
            }
            "update" => match self.update(&m)? {
                Ok(()) => Ok((
                    true,
                    Reply::Data(obj(
                        json!({"msg": tx("开始更新档案", "Bringing the package up to date"),
                                           "id": m.id}),
                    )),
                )),
                Err(why) => msg(&why),
            },
            "life" => {
                let (stage, outcome, note) = (
                    text_of(b.get("stage")),
                    text_of(b.get("outcome")),
                    text_of(b.get("note")),
                );
                match self
                    .store
                    .set_life(&m.id, &stage, &outcome, &note, &by, now())?
                {
                    Err(why) => msg(&why),
                    Ok(wrote) => {
                        let said = if wrote {
                            tx("状态已改", "Stage set")
                        } else {
                            tx("状态没有变化", "The stage is as it was")
                        };
                        let life = self.store.life(&m.id)?;
                        Ok((
                            true,
                            Reply::Data(obj(json!({"msg": said, "id": m.id, "life": life}))),
                        ))
                    }
                }
            }
            _ => {
                if self.store.drop(&m.id, &by, now())? {
                    Ok((
                        true,
                        Reply::Data(obj(json!({
                            "msg": tx("档案已从这件事上拿掉", "The package was taken off this matter"),
                            "id": m.id,
                        }))),
                    ))
                } else {
                    msg(tx("这件事没有档案", "This matter has no package"))
                }
            }
        }
    }
}

/// What the part is made with, beside what the kernel gives it (its record, the matters, the model, the settings): the
/// deck's clock.
pub struct Parts {
    pub clock: Arc<dyn Fn() -> f64 + Send + Sync>,
}

impl Parts {
    /// On this machine.
    pub fn real() -> Parts {
        Parts {
            clock: Arc::new(sturnus_base::now),
        }
    }
}

/// The package part, with its two routes, its action, and its loop (`Pack::pass`, a pass a minute). Its tables are made
/// in the record as it loads.
pub fn plugin(parts: Parts) -> Rc<dyn Plugin> {
    plugin_fn(
        api::PACKAGE,
        Inject::new(api::needs(api::PACKAGE).iter().copied()),
        move |ctx, _| {
            let book = ctx.get::<Book>(api::STORE)?;
            let web = ctx.get::<Web>(api::WEB)?;
            let matters = ctx.get::<Arc<dyn api::Matters>>(api::MATTERS)?;
            let cfg = ctx.get::<Config>(api::CONFIG)?;
            let model = ctx.get::<Arc<dyn api::Model>>(api::MODELS)?;
            let pack = Pack::new(
                Store::open(book)?,
                (*matters).clone(),
                parts.clock.clone(),
                (*model).clone(),
                cfg,
            );
            ctx.provide(
                api::PACKAGE,
                Arc::new(Arc::new(pack.clone()) as Arc<dyn api::Packs>),
            )?;
            for path in PATHS {
                let p = pack.clone();
                part::route_exact(
                    ctx,
                    &web,
                    ORDER,
                    "GET",
                    path,
                    Arc::new(move |a| p.answer(a)),
                )?;
            }
            let p = pack.clone();
            let act = move |a: &Asked| p.act(&a.body.as_object().cloned().unwrap_or_default());
            part::action(ctx, &web, "pack", Arc::new(act))?;
            let p = pack.clone();
            part::looping(ctx, "pack", move || p.pass())?;
            Ok(())
        },
    )
}
