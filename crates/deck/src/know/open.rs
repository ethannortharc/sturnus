//! `amail open ID`: one item whole, with what stands around it in its source, read anew there: a lesson with its
//! report's headline and the sessions it came from; a decision with its why and the person's words that began its
//! turn; a piece of work with what it was for; a package's item with its list and the project; a file with its path
//! or address; a turn of the conversation with the person's words (or what Sturnus itself sent there, by its kind:
//! `sources::said_by`; or what amail handed the session in their place: `sources::by_user`), the steps, and the
//! agent's last words, each cut to its share; a learned note with how it stands and the notes it replaced or that
//! replaced it (`learn::open_note`). What looks like a secret is hidden in all of it: the item as the index keeps it,
//! every line around it, the turn's parts before they are cut.

use serde_json::{Value, json};
use sturnus_base::py;
use sturnus_store::one;

use super::find::{capped, turn_of};
use super::index::{Item, an_id, hidden, one_line, shown_line};
use super::sources::{PERSON, by_deck, by_session, by_user, kept_of_conv, review_of, said_by};
use super::{FRAME, Know, TURN_MOST, TURN_SHARES, said};

pub const USAGE: &str = "usage: amail open ID [--json]";

fn text(v: &Value, k: &str) -> String {
    py::text(py::get(v, k))
}

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    py::get(v, k).as_array().map_or(&[], Vec::as_slice)
}

/// A time as an item shows it: `2026-12-08 14:03`, or `-`.
pub fn when(at: f64) -> String {
    if at <= 0.0 {
        return "-".into();
    }
    let t = py::localtime(at);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        t.year, t.mon, t.mday, t.hour, t.min
    )
}

/// What the record says, set in by two spaces: no line of it begins where the deck's own lines do, so none of it can
/// pass for one of them (a second framing line, an item's head).
pub fn indented(s: &str) -> String {
    s.lines()
        .map(|l| format!("  {l}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The whole of a JSON file of the cache, as the summaries keep it (an object), or nothing.
fn cached(k: &Know, name: &str) -> Value {
    std::fs::read(k.cache.join(name))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .filter(Value::is_object)
        .unwrap_or(Value::Null)
}

/// How many characters of each part of a turn (LENS: the person's words, the steps, the agent's last words) are
/// shown: each its share (`TURN_SHARES`), and what one does not use given to the others, the last words first, then
/// the person's words, then the steps; `TURN_MOST` in all.
pub fn turn_shares(lens: [usize; 3]) -> [usize; 3] {
    let mut got = [0; 3];
    for i in 0..3 {
        got[i] = lens[i].min(TURN_SHARES[i]);
    }
    let mut left = TURN_MOST.saturating_sub(got.iter().sum());
    for i in [2, 0, 1] {
        let more = (lens[i] - got[i]).min(left);
        got[i] += more;
        left -= more;
    }
    got
}

/// TEXT cut to MOST characters and set in (`indented`), with what was cut of WHAT said under it in the deck's own
/// line, not set in.
fn cut_to(text: &str, most: usize, what: &str) -> String {
    let n = text.chars().count();
    if n <= most {
        return indented(text);
    }
    format!(
        "{}\n[cut here: {} more characters of {what} were not shown]",
        indented(sturnus_base::py_slice(text, 0, most)),
        n - most
    )
}

/// What stands after `#` in a source's key, cut at `/`.
fn tail(src: &str) -> Vec<String> {
    src.split_once('#')
        .map(|(_, t)| t.split('/').map(str::to_string).collect())
        .unwrap_or_default()
}

impl Know {
    /// `amail open ARGS`, asked by the session FROM: the answer `{code, text, json}`.
    pub fn open_answer(&self, args: &[String], from: &str) -> anyhow::Result<Value> {
        let ids: Vec<&String> = args.iter().filter(|a| *a != "--json").collect();
        let [id] = ids[..] else {
            return Ok(said(2, USAGE));
        };
        if id.starts_with('-') {
            return Ok(said(2, USAGE));
        }
        let shown = one_line(id, 40);
        let none = || {
            said(
                1,
                &format!(
                    "There is no item {shown} in Sturnus's record (amail find WORDS lists them)."
                ),
            )
        };
        if id.starts_with("t-") {
            return Ok(self.open_turn(id, from)?.unwrap_or_else(none));
        }
        if !an_id(id) {
            return Ok(none());
        }
        // (a learned note is read in its own table: the index has only those that stand)
        if super::learn::a_note_id(id) {
            return Ok(self.open_note(id, from)?.unwrap_or_else(none));
        }
        let item = self.book.read(|c| {
            let mut st = c.prepare(
                "SELECT id, kind, matter, at, by, line, text, src FROM know WHERE id = ?",
            )?;
            let mut rows = st.query_map([id], Item::of_row)?;
            Ok(rows.next().transpose()?)
        })?;
        let Some(mut item) = item else {
            return Ok(none());
        };
        let (rows, titles) = self.titles();
        item.matter = self.record().real(&rows, &item.matter);
        let around = self.around(&item, &titles);
        self.used(&item.id, from);
        let title = titles.get(&item.matter).cloned().unwrap_or_default();
        let mut lines = vec![
            FRAME.to_string(),
            format!("{}  {}", item.id, item.kind.word()),
            if item.matter.is_empty() {
                "Matter: none".to_string()
            } else {
                format!("Matter: {} ({})", shown_line(&title, 80), item.matter)
            },
            format!("Date: {}", when(item.at)),
            format!("Written by: {}", item.by),
            format!("From: {}", shown_line(&item.src, 300)),
            String::new(),
            indented(&item.text),
        ];
        if !around.is_empty() {
            lines.push(String::new());
            lines.push("Around it:".into());
            lines.extend(around.iter().map(|l| format!("  {l}")));
        }
        Ok(json!({
            "code": 0,
            "text": capped(lines.join("\n")),
            "json": {
                "framing": FRAME, "id": item.id, "kind": item.kind.word(),
                "matter": if item.matter.is_empty() { Value::Null } else { json!({"id": item.matter, "title": title}) },
                "at": item.at, "date": when(item.at), "by": item.by, "from": item.src, "text": item.text,
                "around": around,
            },
        }))
    }

    /// What stands around an item in its source, a line each, read anew there ('' where the source is gone), what
    /// looks like a secret hidden in each.
    pub fn around(
        &self,
        item: &Item,
        titles: &std::collections::HashMap<String, String>,
    ) -> Vec<String> {
        let src = item.src.as_str();
        let t = tail(src);
        let mut out = vec![];
        if let Some((span, key)) = review_of(src) {
            let body = self
                .book
                .review(&span, &key)
                .ok()
                .flatten()
                .and_then(|r| serde_json::from_str::<Value>(&py::text(&r["body"])).ok())
                .unwrap_or(Value::Null);
            let head = text(&body, "headline");
            if !head.is_empty() {
                out.push(format!("The report of the {span} {key}: {head}"));
            }
            if let (Some(l), Some(i)) = (t.first(), t.get(1).and_then(|i| i.parse::<usize>().ok()))
            {
                let x = list(&body, l).get(i).cloned().unwrap_or(Value::Null);
                let names: Vec<String> = list(&x, "s")
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|kid| {
                        let n = text(py::get(&body, "sessions"), kid);
                        if n.is_empty() { kid.to_string() } else { n }
                    })
                    .collect();
                if !names.is_empty() {
                    out.push(format!("From the sessions: {}", names.join("; ")));
                }
            }
        } else if let Some(rest) = src.strip_prefix("story:") {
            let sid = rest.split('#').next().unwrap_or("");
            let s = py::get(&cached(self, "stories.json"), sid).clone();
            let turns = list(&s, "turns");
            let n = match t.first().map(String::as_str) {
                Some("topic") => t
                    .get(1)
                    .and_then(|j| j.parse::<usize>().ok())
                    .map(|j| {
                        py::int(py::get(
                            &list(&s, "topics").get(j).cloned().unwrap_or_default(),
                            "n",
                        ))
                    })
                    .unwrap_or(0),
                Some(n) => n.parse::<i64>().unwrap_or(0),
                None => 0,
            };
            if n >= 1
                && let Some(turn) = turns.get(n as usize - 1)
            {
                // (the person's words as they were said, a part of the conversation; or what Sturnus itself sent there,
                // by its kind; or what amail handed the session in their place)
                let raw = text(turn, "words");
                let words = hidden(&raw);
                if !words.is_empty() {
                    let at = py::num0(py::get(turn, "at"));
                    // (looked for among what was sent into the story's own session)
                    let by = self
                        .book
                        .read(|c| {
                            let kid = kept_of_conv(c, sid)?
                                .map(|(kid, _)| kid)
                                .unwrap_or_default();
                            Ok(said_by(c, &kid, &raw, &words, at))
                        })
                        .unwrap_or_else(|_| by_user(&words));
                    out.push(if by == PERSON {
                        format!("The person's words that began the turn: {words}")
                    } else if by_deck(&by) {
                        format!("The words that began the turn ({by}): {words}")
                    } else {
                        format!("The words that began the turn, handed in by {by}: {words}")
                    });
                }
                let ask = hidden(&text(turn, "ask"));
                if !ask.is_empty() && ask != words {
                    out.push(format!("What was asked: {ask}"));
                }
            }
            let name = text(&s, "name");
            if !name.is_empty() {
                out.push(format!("In the story of {}", by_session(&name)));
            }
        } else if let Some(rest) = src.strip_prefix("report:") {
            let sid = rest.split('#').next().unwrap_or("");
            let s = py::get(&cached(self, "reports.json"), sid).clone();
            let r = py::get(&s, "r");
            for (k, label) in [("goal", "The session's goal"), ("now", "Where it stood")] {
                let v = text(r, k);
                if !v.is_empty() {
                    out.push(format!("{label}: {v}"));
                }
            }
            let name = text(&s, "name");
            if !name.is_empty() {
                out.push(format!("In the report of {}", by_session(&name)));
            }
        } else if let Some(rest) = src.strip_prefix("task:") {
            let id = rest.split('#').next().unwrap_or("");
            let task = sturnus_mail::tasks::tasks_read(2.0)
                .ok()
                .flatten()
                .and_then(|c| {
                    one(
                        &c,
                        "SELECT id, title, status, now, next FROM tasks WHERE id = ?",
                        [id],
                    )
                    .ok()
                    .flatten()
                });
            if let Some(task) = task {
                let task = Value::Object(task);
                out.push(format!(
                    "On the task {id}: {} [{}] (amail task show {id})",
                    text(&task, "title"),
                    text(&task, "status")
                ));
            }
        } else if let Some(rest) = src.strip_prefix("pack:") {
            let (mid, what) = rest.split_once(':').unwrap_or((rest, ""));
            let project = titles.get(mid).cloned().unwrap_or_default();
            match what.split_once('/') {
                Some((list_, _)) => out.push(format!(
                    "An item of the list “{list_}” of the package of {project}"
                )),
                None => out.push(format!("What the package of {project} says it is")),
            }
        } else if let Some(rest) = src.strip_prefix("file:") {
            let (mid, fid) = rest.split_once(':').unwrap_or((rest, ""));
            let rows = self.record().rows().unwrap_or_default();
            let f = self
                .book
                .read(|c| {
                    one(
                        c,
                        "SELECT place, path, file FROM mf_files WHERE id = ?",
                        [fid],
                    )
                })
                .ok()
                .flatten();
            if let Some(f) = f {
                let f = Value::Object(f);
                if text(&f, "place") == "folder" {
                    let folder = rows.get(mid).map_or(String::new(), |m| text(m, "key"));
                    out.push(format!("Path: {}", py::pjoin(&folder, &text(&f, "path"))));
                } else {
                    out.push(format!(
                        "A copy Sturnus keeps of {} (the person opens it on the matter's pages and files)",
                        text(&f, "file")
                    ));
                }
            }
        } else if let Some(rest) = src.strip_prefix("page:") {
            let (mid, name) = rest.split_once(':').unwrap_or((rest, ""));
            let url = self
                .book
                .read(|c| {
                    one(
                        c,
                        "SELECT url FROM pages WHERE matter = ? AND name = ?",
                        [mid, name],
                    )
                })
                .ok()
                .flatten()
                .map(|r| py::text(&r["url"]));
            if let Some(url) = url {
                out.push(format!("Address: {url}"));
            }
        } else if let Some(f) = src.strip_prefix("skill:") {
            out.push(format!("File: {f}"));
        }
        out.into_iter().map(|l| shown_line(&l, 600)).collect()
    }

    /// A turn of the conversation, by its name (`find::turn_id`): the person's words that began it (or what amail
    /// handed the session in their place, said to be amail's), the steps, the agent's last words, each cut to its
    /// share of `TURN_MOST` characters (`turn_shares`), what looks like a secret hidden in each. None when there is no
    /// such turn.
    pub fn open_turn(&self, id: &str, from: &str) -> anyhow::Result<Option<Value>> {
        let Some((kid, seg, n)) = turn_of(id) else {
            return Ok(None);
        };
        let rec = self.record();
        let Some(turn) = rec.turn(&kid, seg, n, 2000)? else {
            return Ok(None);
        };
        let (rows, titles) = self.titles();
        let matter = rec.real(&rows, &text(py::get(&turn, "went"), "matter"));
        let title = titles.get(&matter).cloned().unwrap_or_default();
        let at = py::num0(py::get(&turn, "at"));
        let session = text(&turn, "session");
        let name = self
            .book
            .read(|c| one(c, "SELECT name FROM kept WHERE id = ?", [&kid]))?
            .map(|r| py::text(&r["name"]))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| session.clone());
        let items = list(&turn, "items");
        // (a secret is hidden before a part is cut: half a token cut off would no longer have the shape that tells it)
        let steps: Vec<String> = items
            .iter()
            .filter(|x| py::get(x, "who") == "tool")
            .map(|x| format!("- {}", shown_line(&text(x, "text"), 200)))
            .collect();
        let last = items
            .iter()
            .rev()
            .find(|x| py::get(x, "who") == "assistant")
            .map(|x| hidden(&text(x, "text")))
            .unwrap_or_default();
        let raw = text(&turn, "text");
        let words = hidden(&raw);
        // (the person's words; or what Sturnus itself sent there, by its kind (looked for in the words as the record
        // keeps them); or what amail handed the session in their place: a mail through a Codex thread)
        let said_as = self.book.read(|c| Ok(said_by(c, &kid, &raw, &words, at)))?;
        let (said_head, said_cut, said_part) = if said_as == PERSON {
            (
                "The person said:".to_string(),
                "the person's words",
                "the person (their words)".to_string(),
            )
        } else if by_deck(&said_as) {
            (
                format!("The words that began it ({said_as}):"),
                "the words that began it",
                format!("{said_as} (the words that began it)"),
            )
        } else {
            (
                format!("Handed in by {said_as}:"),
                "the words handed in",
                format!("{said_as} (the words handed in)"),
            )
        };
        let all_steps = steps.join("\n");
        let [w_most, s_most, l_most] = turn_shares([
            words.chars().count(),
            all_steps.chars().count(),
            last.chars().count(),
        ]);
        let mut body = format!("{said_head}\n{}", cut_to(&words, w_most, said_cut));
        if !steps.is_empty() {
            // (the steps whole lines at a time, as many as their share holds)
            let (mut shown, mut used) = (vec![], 0);
            for st in &steps {
                let n = st.chars().count() + usize::from(!shown.is_empty());
                if used + n > s_most {
                    break;
                }
                used += n;
                shown.push(st.as_str());
            }
            body += &format!(
                "\n\nSteps ({}):\n{}",
                steps.len(),
                indented(&shown.join("\n"))
            );
            if shown.len() < steps.len() {
                body += &format!(
                    "\n[cut here: {} more steps were not shown]",
                    steps.len() - shown.len()
                );
            }
        }
        body += &format!(
            "\n\nThe agent's last words:\n{}",
            if last.is_empty() {
                indented("(none)")
            } else {
                cut_to(&last, l_most, "the agent's last words")
            }
        );
        if py::truthy(py::get(&turn, "more")) {
            body += "\n(the turn goes on past what is read here)";
        }
        let by = format!(
            "{said_part} and {} (the steps and the answer)",
            by_session(&name)
        );
        let by = shown_line(&by, 400);
        let lines = [
            FRAME.to_string(),
            format!("{id}  talk"),
            if matter.is_empty() {
                "Matter: none".to_string()
            } else {
                format!("Matter: {} ({matter})", shown_line(&title, 80))
            },
            format!("Date: {}", when(at)),
            format!(
                "Session: {} ({})",
                shown_line(&session, 120),
                one_line(&text(&turn, "agent"), 40)
            ),
            format!("Written by: {by}"),
            format!("From: the conversation of session {kid}, part {seg}, word {n}"),
            String::new(),
            body.clone(),
        ];
        self.used(id, from);
        Ok(Some(json!({
            "code": 0,
            "text": capped(lines.join("\n")),
            "json": {
                "framing": FRAME, "id": id, "kind": "talk",
                "matter": if matter.is_empty() { Value::Null } else { json!({"id": matter, "title": title}) },
                "at": at, "date": when(at), "by": by, "session": session, "text": body,
            },
        })))
    }
}
