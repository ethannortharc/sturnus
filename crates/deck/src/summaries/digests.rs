//! Each workspace's overview: its sessions grouped by the thing they work on, where each thing stands, and a line for
//! the whole. Made by the summary model from the sessions' own summaries while the workspace's dashboard is open, and
//! again when those change: at most every two minutes after the last, ten after one that failed. (`sturnus`: `DIGEST`
//! 2724, `DIGEST_ST` 2735, `class Digests` 2738.)

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use sturnus_base::py;

use super::{
    DAY, World, answer_of, at, described, each, lock, makedirs, newest, read_obj, write_json,
};
use crate::api::{self, Ask, Model, Obj};
use crate::util::{one_line, standing};

pub struct Digests {
    world: World,
    model: Arc<dyn Model>,
    file: PathBuf,
    data: RwLock<Arc<Obj>>,
    /// (workspace -> when its dashboard last said it was open)
    wanted: Mutex<HashMap<String, f64>>,
    /// (workspace -> not before then)
    next: Mutex<HashMap<String, f64>>,
    busy: Mutex<Option<String>>,
    errors: Mutex<Obj>,
}

/// How long ago, in the overview's words (`ago_text`, 2804), by the part's clock.
pub fn ago_text(now: f64, t: f64) -> String {
    let s = now - t;
    if s < 120.0 {
        "刚才".to_string()
    } else if s < 3600.0 {
        format!("{} 分钟前", (s / 60.0).floor() as i64)
    } else if s < 86400.0 {
        format!("{} 小时前", (s / 3600.0).floor() as i64)
    } else {
        format!("{} 天前", (s / 86400.0).floor() as i64)
    }
}

impl Digests {
    pub fn new(world: World, model: Arc<dyn Model>) -> Digests {
        let file = world.cache.join("digests.json");
        Digests {
            data: RwLock::new(Arc::new(read_obj(&file))),
            wanted: Mutex::new(HashMap::new()),
            next: Mutex::new(HashMap::new()),
            busy: Mutex::new(None),
            errors: Mutex::new(Obj::new()),
            world,
            model,
            file,
        }
    }

    /// The sessions of a workspace an overview is made of: those at work in it now, the latest forty.
    pub fn sessions(wkey: &str, sessions: &[Obj]) -> Vec<Obj> {
        let mut ss: Vec<Obj> = sessions
            .iter()
            .filter(|s| {
                at(s, "workspace").as_str() == Some(wkey)
                    && !py::truthy(at(s, "stale"))
                    && !matches!(at(s, "state").as_str(), Some("gone" | "ended"))
                    && !py::truthy(at(s, "starting"))
                    && (!py::truthy(at(s, "unknown")) || py::truthy(at(s, "summary")))
            })
            .cloned()
            .collect();
        ss.sort_by(|a, b| newest(a, "at").total_cmp(&newest(b, "at")));
        ss.truncate(40);
        ss
    }

    /// What an overview is made from (a session's state comes and goes, the page shows that itself).
    pub fn basis(ss: &[Obj]) -> String {
        let mut by_id: Vec<&Obj> = ss.iter().collect();
        by_id.sort_by_key(|s| py::py_str(at(s, "id")));
        let rows: Vec<Value> = by_id
            .iter()
            .map(|s| {
                json!([
                    at(s, "id"),
                    at(s, "title"),
                    at(s, "summary"),
                    at(s, "needs_you"),
                    at(s, "project"),
                    at(s, "branch")
                ])
            })
            .collect();
        let text = py::dumps(&Value::Array(rows), false);
        let hex: String = Sha1::digest(text.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        hex[..12].to_string()
    }

    pub fn due(&self, wkey: &str, ss: &[Obj]) -> bool {
        let now = self.world.now();
        let wanted = lock(&self.wanted).get(wkey).copied().unwrap_or(0.0);
        // (one session needs no grouping; the dashboard not open for ten minutes)
        if ss.len() < 2 || now - wanted > 600.0 {
            return false;
        }
        let cur = self
            .data
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(wkey)
            .cloned();
        let same = cur
            .as_ref()
            .filter(|c| py::truthy(c))
            .is_some_and(|c| py::get(c, "basis") == &json!(Self::basis(ss)));
        !same && now >= lock(&self.next).get(wkey).copied().unwrap_or(0.0)
    }

    /// A workspace's overview made. W: `{key, name, …}`; SS: its sessions (`sessions`); PNAME: a session's project's
    /// name.
    pub fn make(&self, w: &Obj, ss: &[Obj], pname: &dyn Fn(&Obj) -> Value) {
        let wkey = py::py_str(at(w, "key"));
        *lock(&self.busy) = Some(wkey.clone());
        let ok = match self.write(w, &wkey, ss, pname) {
            Ok(()) => true,
            Err((e, ok)) => {
                lock(&self.errors).insert(wkey.clone(), json!(described(&e)));
                ok
            }
        };
        *lock(&self.busy) = None;
        let next = self.world.now() + if ok { 120.0 } else { 600.0 };
        lock(&self.next).insert(wkey, next);
    }

    /// The `try` of `make`; Err: what failed, and whether it failed after the overview was made (`ok` was set).
    fn write(
        &self,
        w: &Obj,
        wkey: &str,
        ss: &[Obj],
        pname: &dyn Fn(&Obj) -> Value,
    ) -> Result<(), (anyhow::Error, bool)> {
        let now = self.world.now();
        let row = |s: &Obj| -> String {
            let st = standing(s).0;
            let parts: Vec<String> = [pname(s), at(s, "branch").clone()]
                .iter()
                .filter(|x| py::truthy(x))
                .map(py::py_str)
                .collect();
            let place = if parts.is_empty() {
                "—".to_string()
            } else {
                parts.join(" · ")
            };
            let shown = super::prompts::digest_st(st);
            let mut what = format!(
                "{} — {}",
                py::py_str(&py::or(at(s, "title"), "（还没有总结）")),
                py::py_str(&py::or(at(s, "summary"), ""))
            );
            if py::truthy(at(s, "needs_you")) {
                what.push_str(&format!(
                    "；它最后提到想让用户：{}",
                    py::py_str(at(s, "needs_you"))
                ));
            }
            let when = py::num(py::or_ref(
                py::or_ref(at(s, "at"), at(s, "since")),
                &json!(now),
            ))
            .unwrap_or(now);
            let mut line = format!(
                "- {}｜{place}｜{shown}｜{}｜{}",
                py::py_str(at(s, "name")),
                ago_text(now, when),
                one_line(&json!(what), 300)
            );
            if py::truthy(at(s, "parent_id")) {
                line.push_str(&format!("｜由 {} 开的", py::py_str(at(s, "parent"))));
            }
            line
        };
        let rows: Vec<String> = ss.iter().map(row).collect();
        let prompt = py::format(
            super::prompts::DIGEST,
            &[
                ("ws", &py::py_str(at(w, "name"))),
                ("rows", &rows.join("\n")),
            ],
        );
        let fail = |e: anyhow::Error| (e, false);
        let out = self
            .model
            .ask(&prompt, "summary", &Ask::default())
            .map_err(fail)?;
        let r = answer_of(&out).map_err(fail)?;
        let mut by: HashMap<String, Value> = HashMap::new();
        for s in ss {
            by.insert(py::py_str(at(s, "name")), at(s, "id").clone());
        }
        let (mut seen, mut items): (HashSet<String>, Vec<Value>) = (HashSet::new(), Vec::new());
        for x in each(py::get(&r, "items")).map_err(fail)? {
            if !x.is_object() {
                continue;
            }
            let mut names: Vec<String> = Vec::new();
            for n in each(py::get(&x, "sessions")).map_err(fail)? {
                if let Value::String(n) = n
                    && !names.contains(&n)
                {
                    names.push(n);
                }
            }
            let ids: Vec<Value> = names
                .iter()
                .filter_map(|n| by.get(n))
                .filter(|id| !seen.contains(&py::py_str(id)))
                .cloned()
                .collect();
            let thing = one_line(py::get(&x, "thing"), 24);
            if !ids.is_empty() && !thing.is_empty() {
                seen.extend(ids.iter().map(py::py_str));
                items.push(json!({"thing": thing, "now": one_line(py::get(&x, "now"), 120), "sessions": ids}));
            }
        }
        // (a new dict, not changed in place: the state is read from it meanwhile)
        let week = self.world.now() - 7.0 * DAY;
        let all = {
            let mut data = self.data.write().unwrap_or_else(|e| e.into_inner());
            let mut kept: Obj = data
                .iter()
                .filter(|(_, v)| py::num0(py::get(v, "at")) > week)
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            kept.insert(
                wkey.to_string(),
                json!({"at": self.world.now(), "basis": Self::basis(ss), "headline": one_line(py::get(&r, "headline"), 140), "items": items}),
            );
            *data = Arc::new(kept);
            data.clone()
        };
        lock(&self.errors).shift_remove(wkey);
        let done = |e: anyhow::Error| (e, true);
        makedirs(&self.world.cache).map_err(done)?;
        write_json(&self.file, &Value::Object((*all).clone())).map_err(done)
    }

    /// A workspace's dashboard is open (`self.digests.wanted[key] = time.time()`, the route `/api/digest`).
    pub fn want(&self, wkey: &str) {
        let now = self.world.now();
        lock(&self.wanted).insert(wkey.to_string(), now);
    }
}

impl Digests {
    /// Every overview as it is kept, its basis too (`self.data`).
    pub fn data(&self) -> Arc<Obj> {
        self.data.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// When a workspace's overview may be made next (`self.next.get(wkey)`).
    pub fn next_of(&self, wkey: &str) -> Option<f64> {
        lock(&self.next).get(wkey).copied()
    }
}

impl api::Digests for Digests {
    fn view(&self) -> Obj {
        self.data
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|(k, v)| {
                let mut o = Obj::new();
                for x in ["at", "headline", "items"] {
                    o.insert(x.into(), py::get(v, x).clone());
                }
                (k.clone(), Value::Object(o))
            })
            .collect()
    }

    fn busy(&self) -> Option<String> {
        lock(&self.busy).clone()
    }

    fn errors(&self) -> Obj {
        lock(&self.errors).clone()
    }
}
