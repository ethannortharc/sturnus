//! What the matters' part asks of the bot: the person's words read by the agent the bot is set to, where a matter's
//! product can be seen, an address found kept among a matter's pages, and what the bot looked at as the person is
//! shown it. (`sturnus` 5578 to 5651: `bot_read`, `found_pages`, `steps_said`, `product_found`.)

use std::collections::HashSet;

use serde_json::{Map, Value, json};
use sturnus_agents::Step;
use sturnus_base::{py, py_slice, tx};
use sturnus_matters::py::clipv;

use super::Bot;
use super::folders::{built_pages, mentioned_addresses, port_of, servers_among};
use super::looks::kb;
use crate::api::Obj;

fn obj(v: Value) -> Obj {
    match v {
        Value::Object(o) => o,
        _ => Obj::new(),
    }
}

impl Bot {
    /// What the person said at the line, read by the agent the bot is set to, after it looked things up with the
    /// deck's tools: (the judging as judge_read gives it, with a page's address and a note to the person; the calls it
    /// made).
    pub fn bot_read(
        &self,
        text: &str,
        m: Option<&Obj>,
        key: Option<&str>,
    ) -> anyhow::Result<(Obj, Vec<Value>)> {
        let mt = self.matters.record();
        let prompt = sturnus_matters::bot::prompt(
            py_slice(text, 0, sturnus_matters::READ_MAX),
            &mt.learned_text()?,
        );
        let (reply, steps) = self.run_job(
            "bot",
            &prompt,
            self.tools(None),
            sturnus_matters::bot::STEPS as i64,
            150.0,
            m,
            key,
        )?;
        let rows = mt.rows()?;
        let offered = steps
            .iter()
            .filter(|s| s.tool == "pages")
            .map(|s| s.out.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let ids: HashSet<String> = rows
            .iter()
            .filter(|(_, r)| !py::truthy(py::get(r, "hidden")))
            .map(|(mid, _)| mid.clone())
            .collect();
        let pages = mt.pages_of(Some(&rows))?;
        let j = mt.judge_read(&reply, &ids, Some(&pages), Some(&offered));
        Ok((obj(j), steps.iter().map(Step::to_value).collect()))
    }

    /// Where a matter's product can be seen, found with no model asked: servers running from its folder, pages built
    /// in it, addresses its files name that something listens at now. [{url, what}], what runs first.
    pub fn found_pages(&self, mid: &str) -> anyhow::Result<Vec<Obj>> {
        let m = self.matters.record();
        let rows = m.rows()?;
        let r = rows.get(&m.real(&rows, mid));
        let key = r.map(|r| py::text(py::get(r, "key"))).unwrap_or_default();
        let folder = match r {
            Some(r) if py::get(r, "kind") == "repo" && py::isdir(&key) => key,
            _ => return Ok(vec![]),
        };
        let mut out: Vec<Obj> = Vec::new();
        // (one that answers with a page: not one that is down, or has nothing at that address)
        let there = |out: &mut Vec<Obj>, url: &str, what: &str, kind: &str| {
            let w = Value::Object((self.world.probe)(url));
            let why = py::get(&w, "why");
            if (why == "" || why == "framing")
                && py::num0(&py::or(py::get(&w, "status"), 0)) < 400.0
            {
                let mut o = obj(json!({"url": url, "what": what, "kind": kind}));
                if !py::truthy(py::get(&w, "ok")) {
                    o.insert("bar".into(), json!("framing"));
                }
                out.push(o);
            }
        };
        // (what listens on this machine, read once for all of it. Fixed in 0.45.1: it was read for each question)
        let heard = (self.world.listening)();
        let servers = servers_among(&self.world, &folder, &heard);
        let ports: HashSet<i64> = servers.iter().map(|(port, _, _)| *port).collect();
        for (port, _, cmd) in &servers {
            there(
                &mut out,
                &format!("http://127.0.0.1:{port}/"),
                cmd,
                "running",
            );
        }
        out.extend(built_pages(&folder).into_iter().map(|(rel, size)| {
            obj(json!({"url": format!("file:{rel}"), "what": format!("{} KB", kb(size)), "kind": "built"}))
        }));
        for (u, f) in mentioned_addresses(&folder) {
            // (one that runs from the folder is listed as running already)
            if port_of(&u)
                .is_some_and(|p| heard.iter().any(|(q, _)| *q == p) && !ports.contains(&p))
            {
                there(&mut out, &u, &f, "named");
            }
        }
        out.truncate(10);
        Ok(out)
    }

    /// What the bot looked at, one short line each, as the person is shown it: the tool, and what it was asked of
    /// (a matter by its name).
    pub fn steps_said(&self, steps: &[Value]) -> anyhow::Result<Vec<Obj>> {
        let titles = self.matters.record()._titles_now()?;
        let mut out = Vec::new();
        for s in steps {
            let none = Map::new();
            let a = match py::get(s, "args") {
                Value::Object(a) if !a.is_empty() => a,
                _ => &none,
            };
            let id = py::at(a, "id");
            let terms = py::at(a, "terms");
            let arg = if py::truthy(id) {
                if matches!(id, Value::Array(_) | Value::Object(_)) {
                    return Err(py::raise(
                        "TypeError",
                        format!("unhashable type: '{}'", py::py_type(id)),
                    ));
                }
                // (`names.get(id, id)`: the matter's name, by an id that is one)
                titles
                    .iter()
                    .rev()
                    .find(|x| id.is_string() && py::get(x, "id") == id)
                    .map_or_else(|| id.clone(), |x| py::get(x, "title").clone())
            } else if py::truthy(terms) {
                // (each term as its text: fixed in 0.45.1, a number among them raised TypeError, and the bot's whole
                // reading was lost)
                let each = match terms {
                    Value::Number(_) | Value::Bool(_) => vec![terms.clone()],
                    other => py::items(other),
                };
                json!(each.iter().map(py::py_str).collect::<Vec<_>>().join(" · "))
            } else {
                py::or(py::at(a, "q"), "")
            };
            let tool = py::item(s, "tool")?;
            out.push(obj(
                json!({"tool": tool, "arg": clipv(&json!(py::text(&arg)), 80)}),
            ));
        }
        Ok(out)
    }

    /// An address the bot found a matter's product at, kept among its pages as a session's page would be (by
    /// 'bot'): the name it is kept by, or None. A page built in the folder ("file:<path>") is served on this machine
    /// first, and kept by that address.
    pub fn product_found(&self, mid: &str, url: &str) -> anyhow::Result<Option<String>> {
        let m = self.matters.record();
        let rows = m.rows()?;
        let mid = m.real(&rows, mid);
        let Some(r) = rows.get(&mid).filter(|r| py::truthy(r)) else {
            return Ok(None);
        };
        let mut name = tx("找到的页面", "Found page").to_string();
        let mut url = url.to_string();
        if let Some(rest) = url.strip_prefix("file:") {
            let rel = rest.trim_matches('/').to_string();
            let folder = if py::get(r, "kind") == "repo" {
                py::text(py::get(r, "key"))
            } else {
                String::new()
            };
            let page = if folder.is_empty() {
                String::new()
            } else {
                py::realpath(&py::pjoin(&folder, &rel))
            };
            // (only a page built_pages names: nothing else of the folder is served)
            if page.is_empty()
                || !page.starts_with(&format!("{}/", py::realpath(&folder)))
                || !built_pages(&folder).iter().any(|(x, _)| *x == rel)
            {
                return Ok(None);
            }
            let Some(port) = self.shelf.serve(&py::dirname(&page))? else {
                return Ok(None);
            };
            url = format!(
                "http://127.0.0.1:{port}/{}",
                py::url_quote(&py::basename(&page), "/")
            );
            name = tx(
                &format!("打包的页面（{rel}）"),
                &format!("Built page ({rel})"),
            )
            .to_string();
        } else {
            let u = py::urlsplit(&url).map_err(|e| py::raise("ValueError", e))?;
            if u.hostname()
                .is_some_and(|h| ["127.0.0.1", "localhost", "::1"].contains(&h.as_str()))
            {
                let port = u
                    .port()
                    .map_err(|e| py::raise("ValueError", e))?
                    .filter(|p| *p != 0)
                    .map_or(80, i64::from);
                name = tx(&format!("本机 {port} 端口"), &format!("Port {port} here")).to_string();
            }
        }
        let have = m.product(&mid)?.unwrap_or(json!({}));
        if let Some(x) = py::get(&have, "pages")
            .as_array()
            .into_iter()
            .flatten()
            .rev()
            .find(|x| py::get(x, "url") == url.as_str())
        {
            return Ok(Some(py::py_str(py::get(x, "name"))));
        }
        let name = sturnus_base::clip(&name, sturnus_matters::PAGE_NAME_MAX);
        let kept = m.product_set(
            &mid,
            &json!(url),
            &json!(name),
            None,
            "bot",
            Some(self.now()),
            false,
        )?;
        Ok(kept.then_some(name))
    }
}
