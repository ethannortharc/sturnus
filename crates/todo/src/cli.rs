//! `amail todo …`: what a session asks of the person's list. It opens no record: what it asks goes to the deck as a
//! question in the mail home (`sturnus_mail::answered`, the kinds of `asked::ASKED`), which works from a sandbox too, and
//! what the deck answers is printed made plain.

use serde_json::{Map, Value, json};
use sturnus_deck::know::index::plain_text;
use sturnus_mail::answered::{self, Failed};

use super::asked::ANSWERED_WITHIN;
use super::when;

/// When a session should reach for it, as it is told at its start while the plugin is on: its clause of the sentence of
/// triggers (`todo (…)`); how is said by `amail help todo`.
pub const BLURB: &str =
    "the person's own to-do list: add to it when they ask, say when what they gave you is ready";

pub const USAGE: &str = "usage: amail todo [--all]
       amail todo show ID
       amail todo add \"what\" [--note TEXT] [--when W] [--every E] [--here | --list NAME]
       amail todo done ID [--day YYYY-MM-DD]
       amail todo ready ID \"what there is to look at\"
The person's own list, not yours: what you work through is kept with amail task. It names what was given to you and the
open ones of this project (--all: everything on it, when the person asks about their day). Put one down, or tick one
off, only when the person asks you to in this session; your name stands beside it. W is today, tomorrow, week,
next-week, later or a day as YYYY-MM-DD (later when nothing is said); E is day, weekday, week or month; --here puts it
under this project. Of one that comes back, done ticks the time that has come, once; one still to come is named by its
day. A task that was given to you stays theirs: when there is something to look at, say so with ready, and they tick it
off.
Ends 0 done, 1 refused, 2 what cannot be asked so, 3 no deck answered.";

/// The plugin's commands as `amail help` has its own.
pub const HELP: &str = "  amail todo [--all]           the person's own list: what was given to you, and the open ones of this project
  amail todo show ID          one of them, with its note
  amail todo add \"what\" [--note TEXT] [--when today|tomorrow|week|next-week|later|YYYY-MM-DD]
      [--every day|weekday|week|month] [--here | --list NAME]
                              put one down there, only when the person asks you to
  amail todo done ID          tick one off, only when the person asks you to
  amail todo ready ID \"what there is to look at\"
                              of one that was given to you: the person looks, and ticks it off";

/// The question the words A ask: its kind and its body.
pub fn question(a: &[String]) -> Result<(&'static str, Value), String> {
    let mut b = Map::new();
    let (cmd, rest) = match a.split_first() {
        None => return Ok(("todo-list", json!({}))),
        Some((c, rest)) => (c.as_str(), rest),
    };
    match cmd {
        "--all" | "list" => {
            let all = cmd == "--all" || rest.iter().any(|x| x == "--all");
            if rest.iter().any(|x| x != "--all") {
                return Err("amail todo [--all]".into());
            }
            Ok(("todo-list", json!({"all": all})))
        }
        "show" => match rest {
            [id] => Ok(("todo-show", json!({"id": id}))),
            _ => Err("amail todo show ID".into()),
        },
        "done" => match rest {
            [id] => Ok(("todo-done", json!({"id": id}))),
            [id, way, day] | [way, day, id] if way == "--day" => match when::day(day) {
                Some(_) => Ok(("todo-done", json!({"id": id, "day": day}))),
                None => Err("--day is the day it stands on, as YYYY-MM-DD".into()),
            },
            _ => Err("amail todo done ID [--day YYYY-MM-DD]".into()),
        },
        "ready" => match rest {
            [id, words] => Ok(("todo-ready", json!({"id": id, "text": words}))),
            _ => Err("amail todo ready ID \"what there is to look at\"".into()),
        },
        "add" => {
            let mut words: Option<&String> = None;
            let mut it = rest.iter();
            while let Some(x) = it.next() {
                let key = match x.as_str() {
                    "--here" => {
                        b.insert("here".into(), json!(true));
                        continue;
                    }
                    "--note" => "note",
                    "--when" => "when",
                    "--every" => "every",
                    "--list" => "list",
                    f if f.starts_with("--") => return Err(format!("no such option: {f}")),
                    _ if words.is_some() => {
                        return Err("what is to be done goes in one pair of quotes".into());
                    }
                    _ => {
                        words = Some(x);
                        continue;
                    }
                };
                let v = it.next().filter(|v| key == "note" || !v.trim().is_empty());
                let v = v.ok_or_else(|| format!("{x} needs a value"))?;
                b.insert(key.into(), json!(v));
            }
            if b.contains_key("here") && b.contains_key("list") {
                return Err("--here or --list NAME, not both".into());
            }
            let words = words.ok_or("say what is to be done: amail todo add \"what\"")?;
            b.insert("title".into(), json!(words));
            Ok(("todo-add", Value::Object(b)))
        }
        x => Err(format!("no such word: amail todo {x}")),
    }
}

/// `amail todo …`: the exit code.
pub fn program(as_name: Option<&str>, a: &[String]) -> i32 {
    if a.iter().any(|x| x == "--help" || x == "-h") || a.first().is_some_and(|x| x == "help") {
        println!("{USAGE}");
        return 0;
    }
    let (kind, body) = match question(a) {
        Ok(q) => q,
        Err(why) => {
            // (what was given stands in it: as one line of plain words)
            let why = sturnus_store::line(&plain_text(&why, 1200), 300);
            eprintln!("amail todo: {why}\n{USAGE}");
            return 2;
        }
    };
    let who = match sturnus_deck::matters::asker::asking_session(as_name, "the person's list") {
        Ok(n) => n,
        Err(why) => {
            eprintln!("{why}");
            return 2;
        }
    };
    let cwd = std::env::current_dir()
        .map(|d| d.to_string_lossy().into_owned())
        .unwrap_or_default();
    match answered::ask(
        kind,
        &who,
        &cwd,
        &body,
        answered::TAKEN_WITHIN,
        ANSWERED_WITHIN,
    ) {
        Ok(v) => {
            let text = v["text"].as_str().unwrap_or("");
            let plain = plain_text(text, answered::ANSWER_BYTES as usize);
            let code = v["code"].as_i64().unwrap_or(2) as i32;
            if code == 0 {
                println!("{plain}");
            } else {
                eprintln!("amail todo: {plain}");
            }
            code
        }
        Err(e @ (Failed::NoDeck | Failed::Late | Failed::Large | Failed::Home(_))) => {
            eprintln!("amail todo: {e}");
            3
        }
    }
}
