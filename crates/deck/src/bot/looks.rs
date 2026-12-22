//! The look-up tools an agent at a job is given, each answered here as the text a model reads: every line,
//! separator and "(none)" as the Python writes them. (`sturnus` 5490 to 5576: `look_matters`, `look_matter`,
//! `look_pages`, `look_sessions`, `look_search`, `look_remembered`.)

use serde_json::{Value, json};
use sturnus_base::py;
use sturnus_matters::py::clipv;

use super::Bot;
use super::folders::{built_pages, listens, mentioned_addresses, servers_in};
use crate::api::Obj;
use crate::util::tilde;

/// `f'{x}'` of a value.
fn s(v: &Value) -> String {
    py::py_str(v)
}

/// "A part with nothing in it says so": TITLE, with " (none)" after it when ITEMS is empty, then ITEMS.
fn sec(title: &str, items: Vec<String>) -> Vec<String> {
    let mut out = vec![format!(
        "{title}{}",
        if items.is_empty() { " (none)" } else { "" }
    )];
    out.extend(items);
    out
}

/// `x[k]` of a dict the record or a view made (the key is always there).
fn g<'a>(x: &'a Value, k: &str) -> &'a Value {
    py::get(x, k)
}

/// `str(args.get('id') or '')`
fn id_of(args: &Obj) -> String {
    py::text(py::at(args, "id"))
}

/// `f'no matter {args.get("id")!r}: take an id from `matters`'`
fn no_matter(args: &Obj) -> String {
    format!(
        "no matter {}: take an id from `matters`",
        py::py_repr(py::at(args, "id"))
    )
}

/// The first N of a list a view gave (`(v[k] or [])[:n]`).
fn first(v: &Value, n: usize) -> Vec<Value> {
    v.as_array()
        .map(|a| a.iter().take(n).cloned().collect())
        .unwrap_or_default()
}

/// The pages a product view lists, as the look-ups write them: `- name: url`.
fn pages_kept(p: &Value) -> Vec<String> {
    g(p, "pages")
        .as_array()
        .into_iter()
        .flatten()
        .map(|x| {
            let name = g(x, "name");
            let name = if py::truthy(name) {
                s(name)
            } else {
                "(the product)".into()
            };
            format!("- {name}: {}", s(g(x, "url")))
        })
        .collect()
}

impl Bot {
    pub fn look_matters(&self, _args: &Obj) -> anyhow::Result<String> {
        let m = self.matters.record();
        let (live, tasks) = (self.matters.matters_live(), self.matters.matters_tasks());
        let desk = m.desk(&Value::Object(live), &tasks, Some(self.now()))?;
        let cards: Vec<&Value> = g(&desk, "cards").as_array().into_iter().flatten().collect();
        // (`{c['id']: c for c in …}`: of two of one id, the last)
        let card = |mid: &str| cards.iter().rev().find(|c| g(c, "id") == mid).copied();
        let (rows, pages) = (m.rows()?, m.pages_of(None)?);
        let titles = m._titles_now()?;
        let name_of = |mid: &str| {
            titles
                .iter()
                .rev()
                .find(|x| g(x, "id") == mid)
                .map(|x| g(x, "title").clone())
        };
        let mut sorted: Vec<(&String, &Value)> = rows.iter().collect();
        sorted.sort_by(|a, b| py::num0(g(a.1, "pos")).total_cmp(&py::num0(g(b.1, "pos"))));
        let mut out = Vec::new();
        for (mid, r) in sorted {
            if py::truthy(g(r, "hidden")) || py::truthy(g(r, "into_")) {
                continue;
            }
            let c = card(mid);
            let st = match c {
                Some(c) => format!(
                    "{}{}",
                    s(g(c, "st")),
                    if py::truthy(g(c, "active")) {
                        ", at work lately"
                    } else {
                        ""
                    }
                ),
                None => "quiet".into(),
            };
            let none = json!({});
            let c = c.unwrap_or(&none);
            let at = py::or(&py::or(g(c, "at"), g(r, "made").clone()), 0);
            let repo = g(r, "kind") == "repo";
            let key = py::text(g(r, "key"));
            let about = if repo {
                self.folder_about(&key, 200)
            } else {
                clipv(g(c, "last"), 120)
            };
            let name = name_of(mid).filter(py::truthy);
            let name = match name {
                Some(n) => s(&n),
                None if py::truthy(g(r, "title")) => s(g(r, "title")),
                None => py::basename(&key),
            };
            let kept = pages
                .iter()
                .find(|(k, _)| k == mid)
                .map(|(_, names)| names.join(", "))
                .unwrap_or_default();
            out.push(
                [
                    mid.clone(),
                    name,
                    if repo {
                        tilde(&key)
                    } else {
                        "no folder".into()
                    },
                    st,
                    if py::truthy(&at) {
                        format!("{} ago", self.ago(py::num0(&at)))
                    } else {
                        "-".into()
                    },
                    if about.is_empty() { "-".into() } else { about },
                    if kept.is_empty() { "-".into() } else { kept },
                ]
                .join(" | "),
            );
        }
        let body = if out.is_empty() {
            "(none)".to_string()
        } else {
            out.join("\n")
        };
        Ok(format!(
            "id | name | folder | how it stands | last moved | what it is | web pages kept\n{body}"
        ))
    }

    pub fn look_matter(&self, args: &Obj) -> anyhow::Result<String> {
        let m = self.matters.record();
        let mid = m.real(&m.rows()?, &id_of(args));
        let (live, tasks) = (self.matters.matters_live(), self.matters.matters_tasks());
        let v = m.view(&mid, &Value::Object(live), &tasks, Some(self.now()), false)?;
        let Some(v) = v.filter(py::truthy) else {
            return Ok(no_matter(args));
        };
        let p = m.product(&mid)?.filter(py::truthy).unwrap_or(json!({}));
        let folder = g(&v, "folder");
        let head = [
            format!("{} ({mid})", s(g(&v, "title"))),
            if py::truthy(folder) {
                format!("folder {}", tilde(&s(folder)))
            } else {
                String::new()
            },
            py::text(g(&v, "st")),
            if py::truthy(g(&v, "at")) {
                format!("last moved {} ago", self.ago(py::num0(g(&v, "at"))))
            } else {
                String::new()
            },
        ];
        let mut lines = vec![
            head.into_iter()
                .filter(|x| !x.is_empty())
                .collect::<Vec<_>>()
                .join(" · "),
        ];
        if py::truthy(folder) {
            let about = self.folder_about(&s(folder), 900);
            lines.push(format!(
                "What it is: {}",
                if about.is_empty() {
                    "(no README)"
                } else {
                    &about
                }
            ));
        }
        lines.extend(sec(
            "Sessions:",
            first(g(&v, "sessions"), 8)
                .iter()
                .filter(|x| !py::truthy(g(x, "archived")))
                .map(|x| {
                    let line = g(x, "line");
                    format!(
                        "- {} ({}, {}): {}",
                        s(g(x, "title")),
                        s(g(x, "agent")),
                        s(g(x, "st")),
                        if py::truthy(line) {
                            s(line)
                        } else {
                            "-".into()
                        }
                    )
                })
                .collect(),
        ));
        lines.extend(sec(
            "Open tasks:",
            first(g(&v, "open"), 10)
                .iter()
                .map(|x| {
                    let now = g(x, "now");
                    format!(
                        "- [{}] {}{}",
                        s(g(x, "stage")),
                        clipv(g(x, "title"), 120),
                        if py::truthy(now) {
                            format!(": {}", clipv(now, 160))
                        } else {
                            String::new()
                        }
                    )
                })
                .collect(),
        ));
        let tag = g(&v, "since_tag");
        lines.extend(sec(
            &format!(
                "Commits since the last release{}:",
                if py::truthy(tag) {
                    format!(" ({})", s(tag))
                } else {
                    String::new()
                }
            ),
            first(g(&v, "ahead"), 8)
                .iter()
                .map(|c| format!("- {}", clipv(g(c, "text"), 140)))
                .collect(),
        ));
        lines.extend(sec(
            "Settled lately:",
            first(g(&v, "settled"), 6)
                .iter()
                .map(|d| format!("- {} ({})", s(g(d, "what")), s(g(d, "by"))))
                .collect(),
        ));
        lines.extend(sec(
            "What the person said in it last:",
            first(g(&v, "said"), 6)
                .iter()
                .map(|w| format!("- {}", clipv(g(w, "text"), 200)))
                .collect(),
        ));
        lines.extend(sec("Web pages kept:", pages_kept(&p)));
        Ok(lines.join("\n"))
    }

    pub fn look_pages(&self, args: &Obj) -> anyhow::Result<String> {
        let m = self.matters.record();
        let rows = m.rows()?;
        let mid = m.real(&rows, &id_of(args));
        let Some(r) = rows.get(&mid).filter(|r| py::truthy(r)) else {
            return Ok(no_matter(args));
        };
        let p = m.product(&mid)?.filter(py::truthy).unwrap_or(json!({}));
        let mut out = sec("Pages kept for it:", pages_kept(&p));
        let key = py::text(g(r, "key"));
        let folder = if g(r, "kind") == "repo" && py::isdir(&key) {
            key
        } else {
            String::new()
        };
        if folder.is_empty() {
            out.push("(it has no folder: nothing else to look in)".into());
            return Ok(out.join("\n"));
        }
        let mut running = Vec::new();
        for (port, _pid, cmd) in servers_in(&self.world, &folder) {
            let url = format!("http://127.0.0.1:{port}/");
            let w = Value::Object((self.world.probe)(&url));
            let why = g(&w, "why");
            let how = if py::truthy(g(&w, "ok")) {
                "answers".to_string()
            } else {
                match why.as_str() {
                    Some("framing") => "answers, but refuses to be shown inside another page (a card cannot show it: it opens in a window of its own)".to_string(),
                    Some("down") => "does not answer".to_string(),
                    _ if py::truthy(why) => s(why),
                    _ => "?".to_string(),
                }
            };
            let status = py::or(g(&w, "status"), 0);
            let bare = if py::num0(&status) >= 400.0 {
                format!(" · but has no page at its top ({})", s(&status))
            } else {
                String::new()
            };
            running.push(format!("- {url} · {cmd} · {how}{bare}"));
        }
        out.extend(sec("Servers running now from its folder:", running));
        out.extend(sec(
            "Pages built in its folder (the deck serves them on this machine):",
            built_pages(&folder)
                .into_iter()
                .map(|(rel, size)| format!("- file:{rel} · {} KB", kb(size)))
                .collect(),
        ));
        out.extend(sec(
            "Local addresses its files mention:",
            mentioned_addresses(&folder)
                .into_iter()
                .map(|(u, f)| {
                    let there = if listens(&self.world, &u) {
                        " · something listens there now"
                    } else {
                        " · nothing listens there now"
                    };
                    format!("- {u} · in {f}{there}")
                })
                .collect(),
        ));
        Ok(out.join("\n"))
    }

    pub fn look_sessions(&self, _args: &Obj) -> String {
        let state = self.sessions.state();
        let mut out = Vec::new();
        for x in state
            .get("sessions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let st = g(x, "state");
            if st == "gone" || st == "ended" {
                continue;
            }
            let st = if st == "waiting" {
                "waiting for the person"
            } else if st == "working" {
                "working"
            } else if py::truthy(g(x, "busy_back")) {
                "working (its own turn is over; what it started goes on in the background)"
            } else if py::truthy(g(x, "bg")) {
                "idle, with something it left running"
            } else {
                "idle"
            };
            let folder = py::str_or(&[g(x, "home"), g(x, "cwd")]);
            let doing = clipv(py::or_ref(g(x, "title"), g(x, "summary")), 140);
            out.push(
                [
                    s(g(x, "name")),
                    s(g(x, "kind")),
                    st.to_string(),
                    tilde(&folder),
                    if doing.is_empty() { "-".into() } else { doing },
                ]
                .join(" | "),
            );
        }
        let body = if out.is_empty() {
            "(none)".to_string()
        } else {
            out.join("\n")
        };
        format!("name | agent | state | folder | what it is doing\n{body}")
    }

    pub fn look_search(&self, args: &Obj) -> anyhow::Result<String> {
        let terms: Vec<String> = py::at(args, "terms")
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|t| py::strip(t).chars().count() >= 2)
            .map(|t| sturnus_base::clip(t, 40))
            .take(4)
            .collect();
        if terms.is_empty() {
            return Ok("give one to four phrases".into());
        }
        let days = match py::at(args, "days") {
            Value::Number(n) if !n.is_f64() => n.as_i64().unwrap_or(i64::MAX),
            _ => 14,
        };
        let m = self.matters.record();
        let mid = py::text(py::at(args, "matter"));
        let mid = if m.rows()?.contains_key(&mid) {
            mid
        } else {
            String::new()
        };
        let tasks = self.matters.matters_tasks();
        let (text, _) = m.material(
            &terms,
            days.clamp(1, 90),
            &mid,
            &tasks,
            Some(self.now()),
            9000,
        )?;
        Ok(if text.is_empty() {
            "nothing found".into()
        } else {
            text
        })
    }

    pub fn look_remembered(&self, args: &Obj) -> anyhow::Result<String> {
        let q = py::lower(py::strip(&py::text(py::at(args, "q"))));
        let r = self.matters.remembered_view()?;
        let hit =
            |xs: &[&Value]| q.is_empty() || xs.iter().any(|x| py::lower(&py::text(x)).contains(&q));
        let rules: Vec<String> = g(&r, "rules")
            .as_array()
            .into_iter()
            .flatten()
            .filter(|x| py::truthy(g(x, "on")) && hit(&[g(x, "name"), g(x, "text")]))
            .map(|x| {
                let scope = g(x, "scope_name");
                format!(
                    "- rule ({}{}): {}: {}",
                    s(g(x, "agent")),
                    if py::truthy(scope) {
                        format!(", {}", s(scope))
                    } else {
                        String::new()
                    },
                    s(g(x, "name")),
                    s(g(x, "text"))
                )
            })
            .take(20)
            .collect();
        let decided: Vec<String> = g(&r, "decided")
            .as_array()
            .into_iter()
            .flatten()
            .filter(|d| hit(&[g(d, "what"), g(d, "in"), g(d, "of")]))
            .map(|d| {
                let of = g(d, "of");
                format!(
                    "- decided by {}{}: {}",
                    if g(d, "by") == "you" {
                        "the person"
                    } else {
                        "an agent"
                    },
                    if py::truthy(of) {
                        format!(" in {}", s(of))
                    } else {
                        String::new()
                    },
                    s(g(d, "what"))
                )
            })
            .take(20)
            .collect();
        let none = || vec!["(none)".to_string()];
        let mut out = vec!["Rules:".to_string()];
        out.extend(if rules.is_empty() { none() } else { rules });
        out.push("Decisions:".into());
        out.extend(if decided.is_empty() { none() } else { decided });
        Ok(out.join("\n"))
    }
}

/// `size // 1024 or 1`
pub(crate) fn kb(size: i64) -> i64 {
    match size.div_euclid(1024) {
        0 => 1,
        n => n,
    }
}
