//! A sync on a matter: what happened, what was thrown in, a check of the person's picture, what is open. And the
//! page of what is remembered, and how the back is organised.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use anyhow::Result;
use regex::Regex;
use rusqlite::{params, params_from_iter};
use serde_json::{Map, Value, json};
use sturnus_store::py::{Arg, dicts, one};

use super::views::Gathered;
use super::{Matters, at, or_now};
use crate::py::{
    basename, casefold, clipv, dumps, eq, float_repr, get, int, is_num, items, loads, num0, or,
    sha1_hex, squash, text, truthy, urandom_hex,
};
use crate::remembered::{Remembered, tools_used};
use crate::words::re;
use crate::{CARDS, CONCEPTS, TIES, fp};

static CHECK_ID: LazyLock<Regex> = LazyLock::new(|| re(r"\A[0-9a-f]{12}\z"));

/// A matter as a sync reads it, read now: (what was gathered, its id, its row, its parts, its repository, its tasks,
/// its sessions as they are seen).
pub struct Stand {
    pub g: Gathered,
    pub mid: String,
    pub m: Value,
    pub ps: Vec<Value>,
    pub repo: Option<Value>,
    pub mine: Vec<Value>,
    pub lv: Map<String, Value>,
}

fn ins(m: &mut Map<String, Value>, k: &str, v: Value) {
    m.insert(k.to_string(), v);
}

impl Matters {
    /// A few questions on how a matter stands, each with the answer the record gives: asked of the person at a sync,
    /// so that only where their picture differs is told. Each is asked only where the record has one answer: whether
    /// what is done was released (where the main branch stands on a release), who decided what was decided lately
    /// (where the record names one side for it), which part is still open (of three that read differently), whether
    /// a session waits on them.
    pub fn _checks(
        m: &Value,
        ps: &[Value],
        repo: Option<&Value>,
        mine: &[Value],
        lv: &Map<String, Value>,
        now: f64,
    ) -> Vec<Value> {
        let _ = m;
        let mut qs: Vec<Value> = Vec::new();
        if let Some(r) = repo.filter(|r| truthy(&r["since"])) {
            qs.push(json!({"kind": "release", "tag": r["since"], "n": r["ahead_n"], "options": ["released", "unreleased", "unsure"],
                "truth": if truthy(&r["ahead_n"]) { "unreleased" } else { "released" }}));
        }
        let mut decs: Vec<(f64, &Value, Value)> = Vec::new();
        for t in mine {
            for d in items(get(t, "decisions")) {
                if d.is_object()
                    && truthy(get(&d, "what"))
                    && among(get(&d, "by"), &["user", "agent"])
                    && is_num(get(&d, "at"))
                {
                    let a = num0(get(&d, "at"));
                    if now - 14.0 * 86400.0 <= a && a <= now {
                        decs.push((a, t, d));
                    }
                }
            }
        }
        decs.sort_by(|a, b| b.0.total_cmp(&a.0));
        // (a thing the record has as decided by both is no question: either answer would be told wrong)
        let mut sides: HashMap<String, HashSet<String>> = HashMap::new();
        for (_, _, d) in &decs {
            sides
                .entry(fp(&text(get(d, "what"))))
                .or_default()
                .insert(text(get(d, "by")));
        }
        for by in ["agent", "user"] {
            // (the latest one decided for them, and the latest they decided themselves)
            let hit = decs
                .iter()
                .find(|x| get(&x.2, "by") == by && sides[&fp(&text(get(&x.2, "what")))].len() == 1);
            if let Some((_, t, d)) = hit {
                let what = text(get(d, "what"));
                qs.push(json!({"kind": "decided", "what": clipv(get(d, "what"), 200), "fp": fp(&what), "task": get(t, "id"),
                    "options": ["you", "agent", "none"], "truth": if by == "user" { "you" } else { "agent" }}));
            }
        }
        let tasks_: Vec<&Value> = ps.iter().filter(|p| p["kind"] == "task").collect();
        let mut open_: Vec<&Value> = tasks_
            .iter()
            .copied()
            .filter(|p| among(&p["stage"], &["wait", "doing"]))
            .collect();
        open_.sort_by(|a, b| num0(&or(get(b, "at"), 0)).total_cmp(&num0(&or(get(a, "at"), 0))));
        let mut done: Vec<&Value> = tasks_
            .iter()
            .copied()
            .filter(|p| {
                among(&p["stage"], &["done", "out"])
                    && num0(&or(get(p, "closed"), 0)) >= now - 30.0 * 86400.0
            })
            .collect();
        done.sort_by(|a, b| {
            num0(&or(get(b, "closed"), 0)).total_cmp(&num0(&or(get(a, "closed"), 0)))
        });
        if let Some(first) = open_.first() {
            let reads = |p: &Value| squash(&casefold(&crate::py::py_str(&p["title"])));
            // (a done part that reads as an open one does is no choice: to the eye it is open)
            let mut taken: HashSet<String> = open_.iter().map(|p| reads(p)).collect();
            let mut others: Vec<&Value> = Vec::new();
            for p in &done {
                if !taken.contains(&reads(p)) && others.len() < 2 {
                    taken.insert(reads(p));
                    others.push(p);
                }
            }
            if others.len() == 2 {
                // (in an order that is no hint, and the same each time)
                let mut opts: Vec<&Value> = vec![first, others[0], others[1]];
                opts.sort_by_key(|p| sha1_hex(&text(&p["id"])));
                let mut titles = Map::new();
                for p in &opts {
                    ins(&mut titles, &text(&p["id"]), json!(clipv(&p["title"], 120)));
                }
                qs.push(json!({"kind": "open", "options": opts.iter().map(|p| p["id"].clone()).collect::<Vec<_>>(), "titles": titles, "truth": first["id"]}));
            }
        }
        if !lv.is_empty() {
            qs.push(json!({"kind": "waiting", "options": ["yes", "no"], "truth": if lv.values().any(|x| get(x, "st") == "prompt") { "yes" } else { "no" }}));
        }
        qs.into_iter()
            .enumerate()
            .map(|(i, q)| {
                let mut o = Map::new();
                ins(&mut o, "id", json!(format!("q{i}")));
                o.extend(q.as_object().cloned().unwrap_or_default());
                Value::Object(o)
            })
            .collect()
    }

    /// Whether a question asked a while ago still has the answer it had then: the record has not moved under it.
    pub fn _still(
        q: &Value,
        ps: &[Value],
        repo: Option<&Value>,
        mine: &[Value],
        lv: &Map<String, Value>,
    ) -> bool {
        match get(q, "kind").as_str() {
            Some("release") => repo.is_some_and(|r| {
                r["since"] == *get(q, "tag")
                    && get(q, "truth")
                        == if truthy(&r["ahead_n"]) {
                            "unreleased"
                        } else {
                            "released"
                        }
            }),
            Some("decided") => {
                let t = mine.iter().find(|t| eq(get(t, "id"), get(q, "task")));
                let by: HashSet<String> = t
                    .map(|t| items(get(t, "decisions")))
                    .unwrap_or_default()
                    .iter()
                    .filter(|d| {
                        d.is_object()
                            && truthy(get(d, "what"))
                            && get(q, "fp").as_str() == Some(fp(&text(get(d, "what"))).as_str())
                    })
                    .map(|d| crate::py::py_str(get(d, "by")))
                    .collect();
                by == HashSet::from([if get(q, "truth") == "you" {
                    "user".to_string()
                } else {
                    "agent".to_string()
                }])
            }
            Some("open") => {
                let st: HashMap<String, Value> = ps
                    .iter()
                    .filter(|p| p["kind"] == "task")
                    .map(|p| (text(&p["id"]), p["stage"].clone()))
                    .collect();
                items(get(q, "options")).iter().all(|o| {
                    let want: &[&str] = if o == get(q, "truth") {
                        &["wait", "doing"]
                    } else {
                        &["done", "out"]
                    };
                    st.get(&text(o)).is_some_and(|s| among(s, want))
                })
            }
            _ => {
                get(q, "truth")
                    == if lv.values().any(|x| get(x, "st") == "prompt") {
                        "yes"
                    } else {
                        "no"
                    }
            }
        }
    }

    /// A matter as a sync reads it, read now: (its id, its row, its parts, its repository, its tasks, its sessions).
    pub fn _stand(
        &self,
        mid: &str,
        live: &Value,
        tasks: &[Value],
        now: f64,
    ) -> Result<Option<Stand>> {
        let g = self.gather(Some(now), false)?;
        let mid = self.real(&g.rows, mid);
        let Some(m) = g.rows.get(&mid).cloned() else {
            return Ok(None);
        };
        let ks: Vec<String> =
            g.of.iter()
                .filter(|(kid, x)| {
                    **x == mid && g.kept.get(*kid).is_some_and(|k| !truthy(at(k, "archived")))
                })
                .map(|(k, _)| k.clone())
                .collect();
        let (ps, repo) = self.parts(&m, tasks, Some(now), true);
        let scope = (at(&m, "kind") == "repo").then(|| json!((self.key_of)(&text(at(&m, "key")))));
        let mine: Vec<Value> = tasks
            .iter()
            .filter(|t| scope.as_ref().is_some_and(|s| eq(get(t, "scope"), s)))
            .cloned()
            .collect();
        let lv: Map<String, Value> = ks
            .iter()
            .map(|k| (k.clone(), crate::py::or(get(live, k), json!({}))))
            .collect();
        Ok(Some(Stand {
            g,
            mid,
            m,
            ps,
            repo,
            mine,
            lv,
        }))
    }

    /// The check a sync shows: the one the page has (by its id); else the one answered since the matter was last
    /// gone through (answered once: a page opened again shows how it went); else, for a page whose own is gone, the
    /// one that waits (two pages come to share one); else a new one in place of any that waits.
    pub(crate) fn _asked(
        &self,
        mid: &str,
        cid: &str,
        last: f64,
        make: impl FnOnce() -> Vec<Value>,
        now: f64,
    ) -> Result<(String, Vec<Value>, Value)> {
        self.book.tx(|c| {
            let mut row = if cid.is_empty() { None } else { one(c, "SELECT * FROM checks WHERE id = ? AND matter = ?", params![cid, mid])? };
            if row.is_none() {
                row = one(c, "SELECT * FROM checks WHERE matter = ? AND done IS NOT NULL AND at > ? ORDER BY done DESC LIMIT 1", params![mid, last])?;
            }
            if row.is_none() && !cid.is_empty() {
                row = one(c, "SELECT * FROM checks WHERE matter = ? AND done IS NULL AND at > ? ORDER BY at DESC LIMIT 1", params![mid, last])?;
            }
            if let Some(row) = row {
                let qs = loads(&text(&row["qs"])).and_then(|v| v.as_array().cloned()).unwrap_or_default();
                let result = if truthy(&row["result"]) { loads(&text(&row["result"])).unwrap_or(Value::Null) } else { Value::Null };
                return Ok((text(&row["id"]), qs, result));
            }
            c.execute("DELETE FROM checks WHERE done IS NULL AND (matter = ? OR at < ?)", params![mid, now - 86400.0])?;
            c.execute("DELETE FROM checks WHERE done IS NOT NULL AND id NOT IN (SELECT id FROM checks WHERE done IS NOT NULL ORDER BY done DESC LIMIT 300)", [])?;
            let qs = make();
            if qs.is_empty() {
                return Ok((String::new(), Vec::new(), Value::Null));
            }
            let cid = urandom_hex(6)?;
            c.execute("INSERT INTO checks (id, matter, at, qs) VALUES (?, ?, ?, ?)", params![cid, mid, now, dumps(&Value::Array(qs.clone()), false)])?;
            Ok((cid, qs, Value::Null))
        })
    }

    fn synced_at(&self, mid: &str) -> Result<f64> {
        Ok(self
            .book
            .meta(&format!("sync:{mid}"), None)?
            .map_or(0.0, |v| v.parse().unwrap_or(0.0)))
    }

    /// A matter gone through with the person: what happened since they last went through it (their words, the
    /// commits, the releases, the parts that moved, what was decided: each as a count of all there is and a list of
    /// the latest), what they threw in for it, the questions of the check (without what the record answers), and what
    /// is open. What has a time to the second (commits, tags) is taken up to the second before this one, so that the
    /// next sync, which begins at this one's time, neither misses nor repeats any.
    pub fn sync(
        &self,
        mid: &str,
        live: &Value,
        tasks: &[Value],
        now: Option<f64>,
        check: &Value,
    ) -> Result<Option<Value>> {
        let now = or_now(now);
        let Some(Stand {
            g,
            mid,
            m,
            ps,
            repo,
            mine,
            lv,
        }) = self._stand(mid, live, tasks, now)?
        else {
            return Ok(None);
        };
        let rows = &g.rows;
        let last = self.synced_at(&mid)?;
        let since = if last != 0.0 {
            last
        } else {
            now - 7.0 * 86400.0
        };
        let (a, b) = (since.trunc() as i64, now.trunc() as i64);
        let mids: Vec<String> = rows
            .keys()
            .filter(|x| self.real(rows, x) == mid)
            .cloned()
            .collect();
        let marks = vec!["?"; mids.len()].join(",");
        let (said_n, ideas) = self.book.read(|c| {
            let mut args: Vec<Value> = mids.iter().map(|x| json!(x)).collect();
            args.extend([json!(since), json!(now)]);
            let said_n = one(c, &format!("SELECT COUNT(*) n FROM went w JOIN said s ON s.kept = w.kept AND s.seg = w.seg AND s.n = w.n WHERE w.matter IN ({marks}) AND w.at > ? AND w.at <= ?"),
                params_from_iter(args.iter().map(Arg)))?.map_or(0, |r| int(&r["n"]));
            let mut args: Vec<Value> = mids.iter().map(|x| json!(x)).collect();
            args.extend([json!(since), json!(since), json!(since)]);
            let ideas = dicts(c, &format!("SELECT * FROM ideas WHERE (matter IN ({marks}) AND (state = 'open' OR at > ? OR closed > ?)) OR (matter = '' AND state = 'open' AND at > ?) ORDER BY at DESC"),
                params_from_iter(args.iter().map(Arg)))?;
            Ok((said_n, ideas))
        })?;
        let said: Vec<Value> = self
            .words(since, None, Some(&mid), 14, Some(&g), Some(live))?
            .into_iter()
            .filter(|w| since < num0(&w["at"]) && num0(&w["at"]) <= now)
            .take(12)
            .collect();
        let mut decided: Vec<Value> = Vec::new();
        for t in &mine {
            for d in items(get(t, "decisions")) {
                if d.is_object()
                    && truthy(get(&d, "what"))
                    && is_num(get(&d, "at"))
                    && since < num0(get(&d, "at"))
                    && num0(get(&d, "at")) <= now
                {
                    let by = match get(&d, "by").as_str() {
                        Some("user") => "you",
                        Some("agent") => "agent",
                        _ => "",
                    };
                    decided.push(json!({"what": clipv(get(&d, "what"), 300), "by": by, "at": d["at"], "task": get(t, "id"), "in": clipv(get(t, "title"), 120)}));
                }
            }
        }
        decided.sort_by(|x, y| num0(&y["at"]).total_cmp(&num0(&x["at"])));
        let mut moved: Vec<Value> = ps
            .iter()
            .filter(|p| p["kind"] == "task" && is_num(get(p, "at")) && since < num0(&p["at"]) && num0(&p["at"]) <= now)
            .map(|p| json!({"id": p["id"], "title": p["title"], "stage": p["stage"], "now": clipv(get(p, "now"), 200), "at": p["at"]}))
            .collect();
        moved.sort_by(|x, y| num0(&y["at"]).total_cmp(&num0(&x["at"])));
        let key = text(at(&m, "key"));
        let there = repo.as_ref().is_some_and(|r| truthy(&r["there"]));
        let (commits, commits_n, commits_more) = if there {
            self.repo.since(&key, a, b, 40)
        } else {
            (Vec::new(), 0, false)
        };
        let tags: Vec<Value> = if there {
            self.repo
                .tags(&key, 300, None)
                .into_iter()
                .filter(|t| int(&t["at"]) >= a && int(&t["at"]) < b)
                .collect()
        } else {
            Vec::new()
        };
        let cid = check
            .as_str()
            .filter(|c| CHECK_ID.is_match(c))
            .unwrap_or("");
        let (cid, qs, result) = self._asked(
            &mid,
            cid,
            last,
            || Self::_checks(&m, &ps, repo.as_ref(), &mine, &lv, now),
            now,
        )?;
        let n_ideas = ideas.len();
        let (n_moved, n_decided, n_tags) = (moved.len(), decided.len(), tags.len());
        moved.truncate(30);
        decided.truncate(30);
        let title = if truthy(at(&m, "title")) {
            at(&m, "title").clone()
        } else {
            json!(basename(&key))
        };
        Ok(Some(
            json!({"id": mid, "title": title, "last": last, "since": since, "now": now,
            "said": said, "said_n": said_n, "commits": commits, "commits_n": commits_n, "commits_more": commits_more,
            "tags": tags.into_iter().take(12).collect::<Vec<_>>(), "tags_n": n_tags,
            "moved": moved, "moved_n": n_moved, "decided": decided, "decided_n": n_decided,
            "ideas": ideas.iter().take(40).map(|i| {
                let mut o = Map::new();
                for k in ["id", "text", "at", "matter", "state", "used"] {
                    ins(&mut o, k, i[k].clone());
                }
                Value::Object(o)
            }).collect::<Vec<_>>(), "ideas_n": n_ideas,
            // (a question as the page is sent it says nothing of its answer: not the answer, and no count that gives it away)
            "check": cid, "checks": qs.iter().map(|q| {
                let mut o = q.as_object().cloned().unwrap_or_default();
                o.retain(|k, _| !["truth", "n", "fp"].contains(&k.as_str()));
                Value::Object(o)
            }).collect::<Vec<_>>(), "result": result,
            "open": ps.iter().filter(|p| p["kind"] == "task" && among(&p["stage"], &["wait", "doing"])).cloned().collect::<Vec<_>>(),
            "ships": repo.as_ref().is_some_and(|r| truthy(&r["tags"]))}),
        ))
    }

    /// The person's answers set against the record, for the questions they were shown (the check CID, as it was
    /// kept): {results: [{id, kind, yours, right, moved, truth, …}], asked, wrong, moved}. A question whose answer the
    /// record no longer gives as it did when it was asked has moved: it is said to have, and is not counted. A check
    /// is answered once: asked again, it gives what it gave. None: no such check, or nothing answered.
    pub fn check(
        &self,
        mid: &str,
        cid: &Value,
        answers: &Value,
        live: &Value,
        tasks: &[Value],
        now: Option<f64>,
    ) -> Result<Option<Value>> {
        let now = or_now(now);
        let Some(Stand {
            mid,
            ps,
            repo,
            mine,
            lv,
            ..
        }) = self._stand(mid, live, tasks, now)?
        else {
            return Ok(None);
        };
        let (Value::Object(answers), Value::String(cid)) = (answers, cid) else {
            return Ok(None);
        };
        let head = |rest: &Value| {
            let mut o = Map::new();
            ins(&mut o, "id", json!(mid));
            ins(&mut o, "check", json!(cid));
            o.extend(rest.as_object().cloned().unwrap_or_default());
            Value::Object(o)
        };
        self.book.tx(|c| {
            let Some(row) = one(
                c,
                "SELECT * FROM checks WHERE id = ? AND matter = ?",
                params![cid, mid],
            )?
            else {
                return Ok(None);
            };
            if truthy(&row["result"]) {
                return Ok(Some(head(
                    &loads(&text(&row["result"])).unwrap_or(json!({})),
                )));
            }
            let mut out: Vec<Value> = Vec::new();
            for q in loads(&text(&row["qs"]))
                .and_then(|v| v.as_array().cloned())
                .unwrap_or_default()
            {
                let yours = answers.get(&text(get(&q, "id"))).unwrap_or(&Value::Null);
                let Value::String(y) = yours else { continue };
                if !items(get(&q, "options")).iter().any(|o| o == y) {
                    continue;
                }
                let still = Self::_still(&q, &ps, repo.as_ref(), &mine, &lv);
                let mut o = q.as_object().cloned().unwrap_or_default();
                o.retain(|k, _| k != "fp" && (still || !["truth", "n"].contains(&k.as_str())));
                ins(&mut o, "yours", json!(y));
                ins(&mut o, "moved", json!(!still));
                ins(
                    &mut o,
                    "right",
                    json!(still && get(&q, "truth") == y.as_str()),
                );
                out.push(Value::Object(o));
            }
            if out.is_empty() {
                return Ok(None);
            }
            let asked = out.iter().filter(|q| q["moved"] == false).count();
            let wrong = out
                .iter()
                .filter(|q| q["moved"] == false && q["right"] == false)
                .count();
            let moved = out.iter().filter(|q| q["moved"] == true).count();
            let res = json!({"results": out, "asked": asked, "wrong": wrong, "moved": moved});
            c.execute(
                "UPDATE checks SET done = ?, result = ? WHERE id = ?",
                params![now, dumps(&res, false), cid],
            )?;
            Ok(Some(head(&res)))
        })
    }

    /// The person has gone through a matter: the next sync tells what happened from here on. AT: the time of what
    /// they were shown (the page's reading), so that what came between that reading and their click is not passed
    /// over; never later than now, never back before the last time.
    pub fn synced(&self, mid: &str, at_: &Value, now: Option<f64>) -> Result<bool> {
        let now = or_now(now);
        let rows = self.rows()?;
        let mid = self.real(&rows, mid);
        if !rows.contains_key(&mid) {
            return Ok(false);
        }
        let when = if is_num(at_) && num0(at_) > 0.0 && num0(at_) <= now {
            num0(at_)
        } else {
            now
        };
        let last = self.synced_at(&mid)?;
        self.book.meta(
            &format!("sync:{mid}"),
            Some(&float_repr(if last > when { last } else { when })),
        )?; // (to the last digit: what happened in that very instant is before it)
        Ok(true)
    }

    /// The page of what is remembered: the rules the agents carry (memory files, standing instructions), what was
    /// decided (the tasks' own notes), what the bot learned from where the person sent their words, the skills,
    /// and the tools used in the last thirty days.
    pub fn remembered(&self, tasks: &[Value], rem: &Remembered, now: Option<f64>) -> Result<Value> {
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
        let mut folders = Map::new();
        for sp in &g.spaces {
            for p in crate::py::at(sp, "places").as_array().into_iter().flatten() {
                ins(&mut folders, &text(get(p, "path")), sp["name"].clone());
            }
        }
        for m in rows.values().filter(|m| at(m, "kind") == "repo") {
            let k = text(at(m, "key"));
            ins(
                &mut folders,
                &k,
                if truthy(at(m, "title")) {
                    at(m, "title").clone()
                } else {
                    json!(basename(&k))
                },
            );
        }
        for k in kept.values() {
            let f = text(at(k, "folder"));
            folders
                .entry(f.clone())
                .or_insert_with(|| json!(basename(&f)));
        }
        let (convs, mut learned) = self.book.read(|c| {
            let convs: Map<String, Value> = dicts(c, "SELECT kept, conv FROM segs", [])?.into_iter().map(|r| (text(&r["conv"]), r["kept"].clone())).collect();
            // (in the order the next judging takes them: what the person changed or kept first, then the latest)
            let learned = dicts(c, "SELECT id, text, at, state, matter, final FROM asks WHERE kind = 'say' AND state IN ('sent', 'changed', 'kept') ORDER BY (state != 'sent') DESC, at DESC LIMIT 200", [])?;
            Ok((convs, learned))
        })?;
        let mut rules = rem.rules(Some(&folders));
        for r in &mut rules {
            let origin = convs.get(&text(&r["origin"])).cloned().unwrap_or(json!(""));
            r["origin"] = origin; // (the session it came from, when the record has it)
        }
        let of: Vec<(Value, String)> = rows
            .values()
            .filter(|m| at(m, "kind") == "repo")
            .map(|m| (json!((self.key_of)(&text(at(m, "key")))), text(at(m, "id"))))
            .collect();
        let mut decided: Vec<Value> = Vec::new();
        for t in tasks {
            let hit = of
                .iter()
                .rev()
                .find(|(s, _)| eq(s, get(t, "scope")))
                .map(|(_, m)| m.clone());
            for d in items(get(t, "decisions")) {
                if !truthy(get(&d, "what")) {
                    continue;
                }
                let (matter, of_) = match &hit {
                    Some(m) => (json!(self.real(rows, m)), json!(title(&self.real(rows, m)))),
                    None => (json!(""), or(get(t, "scope_name"), "")),
                };
                decided.push(json!({"what": clipv(&d["what"], 300), "topic": clipv(get(&d, "topic"), 40), "by": if get(&d, "by") == "user" { "you" } else { "agent" },
                    "at": or(get(&d, "at"), 0), "task": get(t, "id"), "in": clipv(get(t, "title"), 120), "matter": matter, "of": of_}));
            }
        }
        decided.sort_by(|x, y| num0(&y["at"]).total_cmp(&num0(&x["at"])));
        for x in &mut learned {
            let to = if truthy(&x["final"]) {
                title(&self.real(rows, &text(&x["final"])))
            } else {
                String::new()
            };
            let was = if truthy(&x["matter"]) {
                title(&self.real(rows, &text(&x["matter"])))
            } else {
                String::new()
            };
            x.insert("text".into(), json!(clipv(&x["text"], 200)));
            x.insert("to".into(), json!(to));
            x.insert("was".into(), json!(was));
        }
        let n_decided = decided.len();
        let (mine, theirs): (Vec<Value>, Vec<Value>) =
            decided.into_iter().partition(|d| d["by"] == "you");
        let n_you = mine.len();
        let mut both: Vec<Value> = mine
            .into_iter()
            .take(200)
            .chain(theirs.into_iter().take(200))
            .collect();
        both.sort_by(|x, y| num0(&y["at"]).total_cmp(&num0(&x["at"])));
        let repos: Vec<String> = rows
            .values()
            .filter(|m| at(m, "kind") == "repo" && !truthy(at(m, "hidden")))
            .map(|m| text(at(m, "key")))
            .collect();
        Ok(
            json!({"rules": rules, "decided": both, "decided_n": n_decided, "decided_you": n_you,
            "learned": learned.into_iter().map(Value::Object).collect::<Vec<_>>(),
            "skills": rem.skills(&repos), "tools": tools_used(&self.book, now - 30.0 * 86400.0)?}),
        )
    }

    /// One thing the bot learned from where the person sent their words, taken back out.
    pub fn forget(&self, aid: &str) -> Result<bool> {
        self.book.tx(|c| Ok(c.execute("DELETE FROM asks WHERE id = ? AND kind = 'say' AND state IN ('sent', 'changed', 'kept')", [aid])? > 0))
    }

    /// How the back is organised, with what is in it now: the concepts and the ties, each with its count; for the
    /// tie from a word to a matter, how many are counted by each rule and how many the person set.
    pub fn model(&self, tasks: &[Value]) -> Result<Value> {
        let (how, mut n) = self.book.read(|c| {
            let one_ = |q: &str| -> Result<i64> {
                Ok(one(c, q, [])?.map_or(0, |r| int(r.values().next().unwrap_or(&Value::Null))))
            };
            let how: Map<String, Value> = dicts(
                c,
                "SELECT how, COUNT(*) n FROM went WHERE matter != '' GROUP BY how",
                [],
            )?
            .into_iter()
            .map(|r| (text(&r["how"]), r["n"].clone()))
            .collect();
            let mut n: HashMap<&str, i64> = HashMap::new();
            n.insert(
                "word",
                one_("SELECT COUNT(*) FROM said WHERE who = 'user'")?,
            );
            n.insert(
                "idea",
                one_("SELECT COUNT(*) FROM ideas WHERE state = 'open'")?,
            );
            n.insert(
                "scope",
                one_("SELECT COUNT(*) FROM spaces WHERE archived IS NULL")?,
            );
            n.insert(
                "matter",
                one_("SELECT COUNT(*) FROM matters WHERE into_ IS NULL AND hidden IS NULL")?,
            );
            n.insert("session", one_("SELECT COUNT(*) FROM kept")?);
            n.insert(
                "turn",
                one_("SELECT COUNT(*) FROM said WHERE who = 'user'")?,
            );
            n.insert(
                "step",
                one_("SELECT COUNT(*) FROM said WHERE who = 'tool'")?,
            );
            n.insert("review", one_("SELECT COUNT(*) FROM reviews")?);
            n.insert(
                "check",
                one_("SELECT COUNT(*) FROM checks WHERE done IS NOT NULL")?,
            );
            Ok((how, n))
        })?;
        let decisions = |t: &Value| items(&or(get(t, "decisions"), json!([])));
        n.insert(
            "rule",
            tasks.iter().map(|t| decisions(t).len() as i64).sum(),
        );
        n.insert("card", CARDS.len() as i64);
        n.insert(
            "part",
            tasks
                .iter()
                .filter(|t| get(t, "status") != "dropped")
                .count() as i64,
        );
        let mut ties = Vec::new();
        for (a, verb, b, known, where_) in TIES {
            let mut row = Map::new();
            for (k, v) in [
                ("from", a),
                ("verb", verb),
                ("to", b),
                ("known", known),
                ("where", where_),
            ] {
                ins(&mut row, k, json!(v));
            }
            match (*a, *verb) {
                ("word", "went") => {
                    ins(&mut row, "how", Value::Object(how.clone()));
                    ins(&mut row, "n", json!(how.values().map(int).sum::<i64>()));
                    ins(
                        &mut row,
                        "said",
                        how.get("said").cloned().unwrap_or(json!(0)),
                    );
                }
                ("word", "became") => {
                    ins(
                        &mut row,
                        "n",
                        json!(
                            tasks
                                .iter()
                                .flat_map(decisions)
                                .filter(|d| get(d, "by") == "user")
                                .count()
                        ),
                    );
                }
                ("part", "done_by") => {
                    ins(
                        &mut row,
                        "n",
                        json!(
                            tasks
                                .iter()
                                .map(|t| items(&or(get(t, "sessions"), json!([]))).len())
                                .sum::<usize>()
                        ),
                    );
                }
                _ => {}
            }
            ties.push(Value::Object(row));
        }
        let concepts: Vec<Value> = CONCEPTS
            .iter()
            .map(|(i, layer, where_)| json!({"id": i, "layer": layer, "where": where_, "n": n.get(i).map_or(Value::Null, |x| json!(x))}))
            .collect();
        Ok(json!({"concepts": concepts, "ties": ties}))
    }
}

fn among(x: &Value, xs: &[&str]) -> bool {
    super::among(x, xs)
}
