//! What a session is told of the person's rules for their agents (brief 71), and `amail rules`, which says them to
//! whoever asks: made of the settings each time, as the person's own files of instructions are read. Of the mail home
//! only where a session is is read (`sturnus_mail::place`: the ids of its project and of its workspace, and the
//! workspaces' folders): any session can write there, so it chooses among the person's own words and brings none.

use serde_json::{Value, json};
use sturnus_base::py;
use sturnus_mail::place::{self, Place};
use sturnus_matters::Roots;

use super::{Near, standing};
use crate::api::Obj;

/// The settings that hold AT a place: where nobody said on which project and in which workspace it is, by its folder,
/// as the deck finds them for a new session.
fn near<'a>(cfg: &'a Value, at: &Place) -> Near<'a> {
    let deck = sturnus_mail::deck_last().unwrap_or_default();
    let here = Some(at.folder.as_str()).filter(|f| !f.is_empty());
    let here = here.map(py::realpath).unwrap_or_default();
    let places: Vec<String> = spaces(&deck)
        .flat_map(|(_, p)| p)
        .map(String::from)
        .collect();
    // (a worktree of the project lies anywhere)
    let project = Roots::new(None, &places).project(&here).unwrap_or_default();
    let (matter, space) = match &at.on {
        Some((matter, space)) => (matter.as_str(), space.clone()),
        None => ("", space_at(&deck, &here)),
    };
    Near::by_places(cfg, matter, &space, &[&project, &here])
}

/// The workspaces as the deck's view has them, `spaces`: each with its folders.
fn spaces(deck: &Obj) -> impl Iterator<Item = (&String, Vec<&str>)> {
    let all = deck.get("spaces").and_then(Value::as_object);
    all.into_iter().flatten().map(|(id, places)| {
        let places = places.as_array().into_iter().flatten();
        (id, places.filter_map(Value::as_str).collect())
    })
}

/// The workspace whose folder the folder F is in, the one furthest in ('' for none).
fn space_at(deck: &Obj, f: &str) -> String {
    let of = |(id, places): (&String, Vec<&str>)| {
        let near = places
            .into_iter()
            .filter(|p| f == *p || f.starts_with(&format!("{p}/")));
        Some((near.map(str::len).max()?, id.clone()))
    };
    let best = spaces(deck).filter_map(of).max();
    best.map_or(String::new(), |(_, id)| id)
}

/// Where the session ME is, asked in CWD.
fn whereabouts(me: &str, cwd: &str) -> Place {
    let entry = sturnus_mail::board_file(me).ok();
    let entry = entry.and_then(|f| sturnus_mail::get(&f));
    let entry = entry.and_then(|e| e.as_object().cloned());
    let deck = sturnus_mail::deck_last();
    Place::of(deck.as_ref(), me, "", &entry.unwrap_or_default(), None, cwd)
}

/// What a session of KIND called NAME ('': it is given no name), started in FOLDER on the project that goes by IDS and
/// in the workspace SPACE, is told of that in its environment: None where it is told the same rules without. (A
/// workspace may be newer than what the deck wrote last, the session have been put elsewhere since: what is asked here
/// is what the session itself will find.)
pub fn given(
    cfg: &Value,
    kind: &str,
    name: &str,
    folder: &str,
    ids: &[String],
    space: &str,
) -> Option<String> {
    let its = text(&Near::by_ids(cfg, ids, space), kind);
    let mut found = vec![Place::alone(folder)];
    if !name.is_empty() {
        found.push(whereabouts(name, folder));
    }
    let same = found.iter().all(|at| text(&near(cfg, at), kind) == its);
    let first = ids.first().map_or("", String::as_str);
    (!same).then(|| place::started(first, space, name, folder))
}

/// The rules that hold for a session of KIND that is AT a place, and the documents its project lists (brief 69), as it
/// is told them ('': none).
pub fn rules(kind: &str, at: &Place) -> String {
    text(&near(&crate::config::config(), at), kind)
}

/// What an agent of KIND is told where NEAR is, whole.
pub fn text(near: &Near, kind: &str) -> String {
    let all = [
        standing::told(near, kind),
        crate::material::told(&near.material()),
    ];
    let all = all.iter().map(|t| t.trim_start_matches('\n'));
    let all: Vec<&str> = all.filter(|t| !t.is_empty()).collect();
    all.join("\n")
}

pub const USAGE: &str = "usage: amail rules [--json]
The rules the person set for their agents on Sturnus's page, as they hold for the session that asks: where its work
is, else where it was opened. They say whether a change is reviewed, by which agent and model, in how many rounds;
what sub-agents are for and what they run on; the person's own lines. The nearest scope that says something holds:
the project's, else the workspace's, else everywhere's. --json gives the same to a script: {review, subs, words}. A
session is told them at its start and when they change. Only the person sets them, on that page.";

/// What `amail help all` has of it.
pub const HELP_MORE: &str = "
The person's rules for their agents (set on Sturnus's page; told at a session's start and when they change):
  amail rules [--json]        as they hold here: reviews (by which agent and model, how many rounds), sub-agents, the
                              person's own lines";

pub fn topic() -> sturnus_mail::help::Topic {
    sturnus_mail::help::Topic {
        name: "rules",
        about: "the person's rules for their agents, as they hold here".into(),
        words: &[],
        text: HELP_MORE.trim_start_matches('\n').to_string(),
        command: "",
    }
}

/// `amail [--as NAME] rules ARGS` as a program: prints, and gives the code to end with (0; 2 for what cannot be asked
/// so).
pub fn program(as_name: Option<&str>, args: &[String]) -> i32 {
    use std::io::Write;
    let cwd = std::env::current_dir()
        .map(|d| d.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (said, code) = run(as_name, &cwd, args);
    let _ = if code == 0 {
        writeln!(std::io::stdout(), "{said}")
    } else {
        writeln!(std::io::stderr(), "{said}")
    };
    code
}

/// What `amail rules ARGS` prints, asked in CWD by the session AS_NAME (else the one it runs in).
pub fn run(as_name: Option<&str>, cwd: &str, args: &[String]) -> (String, i32) {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let as_json = match args[..] {
        [] => false,
        ["--json"] => true,
        ["-h" | "--help"] => return (USAGE.into(), 0),
        _ => return (USAGE.into(), 2),
    };
    let me = sturnus_mail::whoami(as_name).ok().flatten();
    let me = me.unwrap_or_default();
    let cfg = crate::config::config();
    let near = near(&cfg, &whereabouts(&me, cwd));
    if as_json {
        let words = near.words();
        let of = json!({
            "review": standing::review(&near).to_json(),
            "subs": standing::subs(&near).to_json(),
            "words": {"all": words.all, "workspace": words.space, "project": words.project},
        });
        return (of.to_string(), 0);
    }
    // (they say what its own sub-agents run on to the agent that asks)
    let kind = sturnus_mail::kind_of_name(&me).unwrap_or(Value::Null);
    let said = standing::told(&near, kind.as_str().unwrap_or(""));
    let none = "No rules are set on Sturnus's page: go by the files of instructions here.";
    (if said.is_empty() { none.into() } else { said }, 0)
}
