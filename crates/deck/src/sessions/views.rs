//! What a collect makes of its sessions beside the state's rows: the workspaces and projects (`layout`, 3727), the
//! channels (`boards_view`, 3767), a window the hooks never saw (`window`, 3794), the panes' titles (`retitle`,
//! 3808), amail's view (`publish`, 3922), the locks to let go (`lock_issues`, 3938).

use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};
use sturnus_base::{now, paths, py, py_slice, tx};
use sturnus_terms::Loc;
use sturnus_transcripts::last_said;

use super::collect::{loc_value, obj};
use super::world::{loc_of, post_at};
use super::{Hub, ME_NAME, Own, at, has, order_rank, over, text_at};
use crate::api::{Obj, Sessions as _};
use crate::util::{busy_back, standing, ws_name};

/// `loc["session"].removeprefix("tmux:")`
fn group_shown(session: &str) -> &str {
    session.strip_prefix("tmux:").unwrap_or(session)
}

/// A window the hooks never saw (it opened before them): its conversation, if found, says what it does; busy while
/// that is being written. Still 'unknown': no mail reaches it.
pub fn window(
    kind: &str,
    pid: i64,
    loc: Option<&Loc>,
    start: f64,
    cwd: Option<&str>,
    transcript: Option<&str>,
    session: Option<&str>,
) -> Obj {
    // (when its conversation was last written: none when its file is not there)
    let moved = transcript.and_then(|f| py::getmtime(f).ok());
    let now = now();
    let moved_v = moved.map_or(Value::Null, Value::from);
    let said = last_said(transcript, &moved_v);
    let place = match loc {
        Some(l) => format!("{}:{}", group_shown(&l.session), l.pane),
        None => format!("pid {pid}"),
    };
    let mut name: Vec<char> = kind.chars().collect();
    if let Some(c) = name.first_mut() {
        *c = c.to_ascii_uppercase();
    }
    let name: String = name.into_iter().collect();
    let stirred = moved.filter(|m| *m != 0.0);
    obj(json!({
        "id": format!("{kind}-window:{pid}"), "name": format!("{name} · {place}"), "kind": kind, "pid": pid,
        "state": if stirred.is_some_and(|m| now - m < 20.0) { "working" } else { "idle" },
        "since": stirred.unwrap_or(start), "at": moved.unwrap_or(now),
        "cwd": cwd, "loc": loc_value(loc), "unknown": true, "transcript": transcript, "session": session, "said": said,
    }))
}

/// Push locks whose holder has exited, or has not stirred for hours: the person may release them.
pub fn lock_issues(sessions: &[Obj], locks: &[Value]) -> Vec<Value> {
    let mut out = Vec::new();
    for l in locks.iter().filter_map(Value::as_object) {
        let holder = py::py_str(at(l, "holder"));
        let s = sessions
            .iter()
            .rev()
            .find(|s| at(s, "name").as_str() == Some(holder.as_str()));
        let why = match s {
            None => tx(
                &format!("{holder} 已经退出"),
                &format!("{holder} has exited"),
            )
            .to_string(),
            Some(s) if over(s) => tx(
                &format!("{holder} 已经退出"),
                &format!("{holder} has exited"),
            )
            .to_string(),
            Some(s)
                if text_at(s, "state") != "working"
                    && now() - py::num0(at(s, "at")) > 3.0 * 3600.0 =>
            {
                let hours = ((now() - py::num0(at(s, "at"))) / 3600.0).floor() as i64;
                tx(
                    &format!("{holder} {hours} 小时没动静"),
                    &format!("{holder} has been quiet for {hours} h"),
                )
                .to_string()
            }
            Some(_) => continue,
        };
        let mut l = l.clone();
        l.insert("why".into(), why.into());
        out.push(Value::Object(l));
    }
    out
}

impl Hub {
    /// The workspaces (those with sessions on them, and the configured ones) with their projects; each project with
    /// its git facts, how many sessions work on it, when it last moved.
    pub(crate) fn layout(&self, sessions: &[Obj]) -> (Vec<Value>, Obj) {
        let p_ = &self.projects;
        let mut projects = Obj::new();
        let mut wss = Obj::new();
        let entry = |projects: &mut Obj, p: &Obj| {
            let key = py::py_str(at(p, "key"));
            if !projects.contains_key(&key) {
                let ws = at(p, "workspace");
                let ws = if py::truthy(ws) {
                    json!(sturnus_mail::key_of("w", &py::py_str(ws)))
                } else {
                    ws.clone()
                };
                projects.insert(
                    key.clone(),
                    json!({
                        "key": at(p, "key"), "name": at(p, "name"), "path": at(p, "path"), "git": at(p, "git"), "workspace": ws,
                        "facts": p_.facts_of(&key), "live": 0, "at": 0,
                    }),
                );
            }
            key
        };
        for w in p_.workspace_paths() {
            let k = sturnus_mail::key_of("w", &w);
            wss.insert(k.clone(), json!({"key": k, "name": ws_name(&w), "path": w, "projects": [], "live": 0, "groups": {}}));
        }
        for s in sessions {
            let on = !has(s, "hidden") && !has(s, "stale") && !over(s);
            let p = at(s, "project")
                .as_str()
                .and_then(|k| p_.known_of(k))
                .filter(|p| !p.is_empty());
            if let Some(p) = p
                && !has(s, "hidden")
            {
                let key = entry(&mut projects, &p);
                let e = projects[&key].as_object_mut().expect("an entry is a dict");
                let live = py::int(at(e, "live")) + i64::from(on);
                e.insert("live".into(), live.into());
                let moved = py::max(at(e, "at"), &py::or(at(s, "at"), 0));
                e.insert("at".into(), moved);
            }
            let w = at(s, "workspace")
                .as_str()
                .and_then(|k| wss.get_mut(k))
                .and_then(Value::as_object_mut);
            if let Some(w) = w
                && on
            {
                let live = py::int(at(w, "live")) + 1;
                w.insert("live".into(), live.into());
                if let Some(loc) = loc_of(s)
                    && let Some(groups) = w.get_mut("groups").and_then(Value::as_object_mut)
                {
                    let n = py::int(at(groups, &loc.session)) + 1;
                    groups.insert(loc.session, n.into());
                }
            }
        }
        let configured = p_.configured();
        let shown: Vec<String> = wss
            .iter()
            .filter(|(_, w)| {
                let path = py::py_str(py::get(w, "path"));
                py::truthy(py::get(w, "live")) || configured.contains(&path) || p_.ever_has(&path)
            })
            .map(|(k, _)| k.clone())
            .collect();
        for k in &shown {
            for p in p_.projects_in(&py::py_str(py::get(&wss[k], "path"))) {
                entry(&mut projects, &p);
            }
        }
        for e in projects.values_mut().filter_map(Value::as_object_mut) {
            let mut moved = at(e, "at").clone();
            if let Some(works) = py::get(at(e, "facts"), "works").as_array() {
                for x in works {
                    moved = py::max(&moved, py::get(x, "at"));
                }
            }
            e.insert("at".into(), moved);
            let ws = at(e, "workspace").as_str().and_then(|k| wss.get_mut(k));
            if let Some(list) = ws
                .and_then(|w| w.get_mut("projects"))
                .and_then(Value::as_array_mut)
            {
                list.push(at(e, "key").clone());
            }
        }
        // (not `shown`: that is the method that says what the page is to show, and a set by its name stood in its way from 0.41.1 to 0.43.1)
        *self.shown_projects.write().unwrap() =
            Some(projects.keys().cloned().collect::<HashSet<String>>());
        let of =
            |k: &Value, field: &str| py::num0(py::get(&projects[k.as_str().unwrap_or("")], field));
        let mut out: Vec<Value> = Vec::new();
        for k in &shown {
            let Some(Value::Object(mut w)) = wss.get(k).cloned() else {
                continue;
            };
            let mut mine = at(&w, "projects").as_array().cloned().unwrap_or_default();
            mine.sort_by(|a, b| {
                of(b, "live")
                    .total_cmp(&of(a, "live"))
                    .then(of(b, "at").total_cmp(&of(a, "at")))
            });
            let groups = at(&w, "groups").as_object().cloned().unwrap_or_default();
            let mut names: Vec<&String> = groups.keys().collect();
            names.sort_by(|a, b| py::num0(&groups[*b]).total_cmp(&py::num0(&groups[*a])));
            // (when anything in it last moved)
            let moved = mine
                .iter()
                .map(|k| py::get(&projects[k.as_str().unwrap_or("")], "at").clone())
                .reduce(|a, b| py::max(&a, &b))
                .unwrap_or(json!(0));
            w.insert("groups".into(), json!(names));
            w.insert("projects".into(), Value::Array(mine));
            w.insert("at".into(), moved);
            out.push(Value::Object(w));
        }
        out.sort_by(|a, b| {
            let n = |w: &Value, k: &str| py::num0(py::get(w, k));
            n(b, "live")
                .total_cmp(&n(a, "live"))
                .then(n(b, "at").total_cmp(&n(a, "at")))
                .then_with(|| py::py_str(py::get(a, "name")).cmp(&py::py_str(py::get(b, "name"))))
        });
        (out, projects)
    }

    /// Every channel as the page lists it: what is new for the person, the last post, its discussions, who is on it.
    pub(crate) fn boards_view(&self, own: &mut Own) -> anyhow::Result<Obj> {
        let mut out = Obj::new();
        for (k, meta) in sturnus_mail::channels()? {
            let d = sturnus_mail::home().join("channels").join(&k);
            let mt = |x: &str| {
                let p = d.join(x).to_string_lossy().into_owned();
                if py::isdir(&p) {
                    py::getmtime(&p).unwrap_or(0.0)
                } else {
                    0.0
                }
            };
            let seen_file = d.join("seen").join(format!("{ME_NAME}.json"));
            let seen = sturnus_base::get(&seen_file)
                .and_then(|v| v.as_object().and_then(|o| o.get("at").cloned()))
                .unwrap_or(json!(0));
            let sig = json!([mt("posts"), mt("topics"), mt("seen"), seen]);
            if let Some((was, v)) = own.boards_at.get(&k)
                && *was == sig
            {
                out.insert(k, Value::Object(v.clone()));
                continue;
            }
            // (what is new for the person, by the files' names; only the newest 500 of them read: a channel holds 3000)
            let posts = d.join("posts");
            let mut names: Vec<String> = if mt("posts") != 0.0 {
                sturnus_mail::listdir(&posts)?
                    .into_iter()
                    .filter(|f| f.ends_with(".json"))
                    .collect()
            } else {
                Vec::new()
            };
            names.sort();
            let seen_at = py::num0(&seen);
            let after: Vec<&String> = names.iter().filter(|f| post_at(f) > seen_at).collect();
            let new: Vec<Obj> = after[after.len().saturating_sub(500)..]
                .iter()
                .filter_map(|f| sturnus_base::get(posts.join(f)))
                .filter_map(|p| p.as_object().cloned())
                .filter(|p| sturnus_mail::good_post(p) && at(p, "from") != ME_NAME)
                .collect();
            // (not `names and …`: an empty channel would send [] and break the page)
            let last = names
                .last()
                .and_then(|f| sturnus_base::get(posts.join(f)))
                .unwrap_or(Value::Null);
            let last = match last.as_object().filter(|l| !l.is_empty()) {
                Some(l) => json!({
                    "from": at(l, "from"), "kind": at(l, "kind"), "text": py_slice(&py::text(at(l, "text")), 0, 240),
                    "at": at(l, "at"), "topic": at(l, "topic"),
                }),
                None => last,
            };
            let mut topics = Vec::new();
            for t in sturnus_mail::topics(&k)?.iter().take(30) {
                let mut row = Obj::new();
                for k2 in ["id", "title", "closed", "members", "at", "max", "by"] {
                    row.insert(k2.into(), at(t, k2).clone());
                }
                // (only read: fixed in 0.45.1, the Python kept a discussion's count in its file as the page read it)
                row.insert("n".into(), sturnus_mail::topic_count(&k, t)?.into());
                topics.push(Value::Object(row));
            }
            let members: Vec<String> = sturnus_mail::members(&k)?
                .into_iter()
                .filter(|m| m != ME_NAME)
                .collect();
            let v = obj(json!({
                "key": k, "name": py::or(py::get(&meta, "name"), k.clone()),
                "kind": py::or(py::get(&meta, "kind"), "project"), "path": py::get(&meta, "path"),
                "unread": new.len() + after.len().saturating_sub(500),
                "calls": new.iter().filter(|p| sturnus_mail::calls(p, ME_NAME)).count(),
                "last": last, "topics": topics, "members": members,
            }));
            own.boards_at.insert(k.clone(), (sig, v.clone()));
            out.insert(k, Value::Object(v));
        }
        Ok(out)
    }

    /// Each agent's pane carries its name and what it is doing, whether or not a terminal is attached to its session
    /// (Zellij's rename-pane by the pane's id needs none: T.rename_pane); a pane two sessions share (one suspended
    /// under the other) shows the livelier one.
    pub(crate) fn retitle(&self, own: &mut Own, sessions: &[Obj]) -> anyhow::Result<()> {
        // (a pane -> (how pressing, the session), in the order the panes were met)
        let mut best: Vec<(String, (i64, bool, f64), &Obj)> = Vec::new();
        for s in sessions {
            let Some(loc) = loc_of(s) else { continue };
            if over(s) || has(s, "unknown") {
                continue;
            }
            let key = format!("{}:{}", loc.session, loc.pane);
            let state = match busy_back(s) {
                true => "working",
                false => text_at(s, "state"),
            };
            let rank = (order_rank(state), has(s, "stale"), -py::num0(at(s, "at")));
            match best.iter_mut().find(|(k, ..)| *k == key) {
                Some(had) if rank < had.1 => (had.1, had.2) = (rank, s),
                Some(_) => {}
                None => best.push((key, rank, s)),
            }
        }
        let mut changed = false;
        let now = now();
        for (key, _, s) in best {
            let Some(loc) = loc_of(s) else { continue };
            let mark = match text_at(s, "state") {
                "working" => "●",
                _ if busy_back(s) => "●",
                "waiting" => "◆",
                _ => "○",
            };
            let summary = py::text(at(s, "summary"));
            let what = py_slice(&summary, 0, 28);
            let mut title = format!("{mark} {}", py::py_str(at(s, "name")));
            if !what.is_empty() {
                title.push_str(&format!(" · {what}"));
            }
            let same = self
                .titles
                .lock()
                .unwrap()
                .get(&key)
                .and_then(Value::as_str)
                == Some(title.as_str());
            if same || now < own.failed.get(&key).copied().unwrap_or(0.0) {
                continue;
            }
            let ok = if loc.mux == "tmux" {
                self.terms.tmux().title(&loc, &title)
            } else {
                self.terms.rename_pane(&loc, &title)
            };
            if ok {
                self.titles.lock().unwrap().insert(key, title.into());
                changed = true;
            } else {
                own.failed.insert(key, now + 120.0); // (try again in a while, not every pass)
            }
        }
        if changed {
            let titles = Value::Object(self.titles.lock().unwrap().clone());
            sturnus_mail::put(&paths::cache().join("titles.json"), &titles, None)?;
        }
        Ok(())
    }

    /// The deck's view for amail (amail status, waits): how each session stands, what it is on, its report.
    pub(crate) fn publish(&self, sessions: &[Obj]) -> anyhow::Result<()> {
        let mut out = Obj::new();
        // (which project's and which workspace's rules a session goes by, `prefs::tell`: as the page's list has it)
        let state = self.state();
        let listed = |k: &str| at(&state, k).as_array().into_iter().flatten();
        let kept: HashMap<&str, &Value> = listed("kept")
            .filter_map(|k| Some((py::get(k, "id").as_str()?, k)))
            .collect();
        for s in sessions {
            if has(s, "starting") || (has(s, "unknown") && !has(s, "summary")) {
                continue;
            }
            let (st, label) = standing(s);
            let place = match loc_of(s) {
                Some(l) => json!(format!("{} pane {}", group_shown(&l.session), l.pane)),
                None => json!({}),
            };
            let project = at(s, "project")
                .as_str()
                .and_then(|k| self.projects.known_of(k));
            let workspace = match at(s, "workspace") {
                w if py::truthy(w) => self
                    .projects
                    .ws_channel(&py::py_str(w))
                    .map_or(Value::Null, Value::Object),
                w => w.clone(),
            };
            let mut row = obj(json!({
                    "name": at(s, "name"), "kind": at(s, "kind"), "state": st, "label": label, "title": py::or(at(s, "title"), ""),
                    "summary": py::or(at(s, "summary"), ""), "needs_you": py::or(at(s, "needs_you"), ""),
                    "since": at(s, "since"), "at": at(s, "at"),
                    "where": place, "parent": if has(s, "parent_id") { at(s, "parent").clone() } else { Value::Null },
                    "origin": at(s, "origin"), "project": self.projects.channel(project.as_ref()),
                    "workspace": workspace, "branch": py::or(at(s, "branch"), ""),
            }));
            // (at work only by what it started: who reads this may still write to it)
            if busy_back(s) {
                row.insert("back".into(), true.into());
            }
            if let Some(k) = kept.get(text_at(s, "kept")) {
                for w in ["space", "folder"] {
                    row.insert(w.into(), py::text(py::get(k, w)).into());
                }
                let on = py::get(py::get(k, "matter"), "id");
                row.insert("matter".into(), py::text(on).into());
                // (whose word this is: another session may go by the name by the time it is read)
                row.insert("session".into(), at(s, "session").clone());
            }
            out.insert(py::py_str(at(s, "name")), Value::Object(row));
        }
        let mut reps = Obj::new();
        if let Some(reports) = self.summaries.get().map(|x| x.reports()) {
            for v in reports.data().values().filter_map(Value::as_object) {
                if has(v, "r") && at(v, "name").as_str().is_some_and(|n| out.contains_key(n)) {
                    let mut r = at(v, "r").as_object().cloned().unwrap_or_default();
                    r.insert("at".into(), at(v, "at").clone());
                    reps.insert(py::py_str(at(v, "name")), Value::Object(r));
                }
            }
        }
        // (and where each workspace is, for a session that begins there, before it is listed)
        let spaces: Obj = listed("spaces")
            .filter(|sp| !py::truthy(py::get(sp, "archived")))
            .filter_map(|sp| {
                let places = py::get(sp, "places").as_array()?.iter();
                let paths: Vec<&Value> = places.map(|p| py::get(p, "path")).collect();
                Some((py::get(sp, "id").as_str()?.to_string(), json!(paths)))
            })
            .collect();
        let view = json!({"at": now(), "sessions": out, "reports": reps, "spaces": spaces});
        sturnus_mail::put(&sturnus_mail::path(&["deck.json"])?, &view, None)?;
        Ok(())
    }
}
