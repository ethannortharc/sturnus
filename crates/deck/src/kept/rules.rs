//! The page of the rules (brief 71): what the person's rules say at one place, and where each part of them comes from;
//! what is written in the files the agents read by themselves (`sturnus_rules`), and which of it says otherwise; and
//! those files changed.
//!
//! A place is named as the page's address has it: '' everywhere, `w:ID` a workspace, `p:ID` a project.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use serde_json::{Map, Value, json};
use sturnus_base::{now, paths, py, tx};
use sturnus_rules::edit::{self, Kept, Why};
use sturnus_rules::{Found, Homes, Named, Piece, What, found, speak};

use super::Keep;
use super::view::obj;
use crate::api::{Done, Obj};
use crate::catalog::{self, own_files};
use crate::prefs::standing::{self, Who};
use crate::prefs::{self, KINDS, Near, Pref, Scope, tell};
use crate::sessions::{at, has, text_at};
use crate::util::tilde;
use crate::web::Reply;

/// Seconds what was read of the files serves.
const READ_FOR: f64 = 20.0;
/// Characters a piece may be made, at most.
const TEXT_MOST: usize = 100_000;

/// What is written in the agents' files, as it was last read: in their own folders, and in each folder of a workspace
/// or a project.
pub(crate) struct Written {
    at: f64,
    everywhere: Found,
    folders: HashMap<String, Found>,
}

impl Written {
    fn pieces(&self) -> impl Iterator<Item = &Piece> {
        let folders = self.folders.values().flat_map(|f| &f.pieces);
        self.everywhere.pieces.iter().chain(folders)
    }
}

/// A place rules hold at.
#[derive(Default)]
struct Place {
    of: String,
    name: String,
    folders: Vec<String>,
    /// Of a project: the ids it goes by, its own first, and the workspace its folder is in ('' for none).
    ids: Vec<String>,
    space: String,
}

impl Place {
    fn scope(&self) -> Scope<'_> {
        match self.of.split_once(':') {
            Some(("w", id)) => Scope::Space(id),
            Some(_) => Scope::Project(&self.ids),
            None => Scope::All,
        }
    }

    /// The place this one lies in next ('' for everywhere).
    fn within(&self) -> String {
        match self.space.as_str() {
            "" => String::new(),
            id => format!("w:{id}"),
        }
    }

    fn near<'a>(&self, cfg: &'a Value) -> Near<'a> {
        match self.scope() {
            Scope::Space(id) => Near::by_ids(cfg, &[], id),
            _ => Near::by_ids(cfg, &self.ids, &self.space),
        }
    }

    /// What there is round it: what holds where this place says nothing itself.
    fn round<'a>(&self, cfg: &'a Value) -> Near<'a> {
        match self.scope() {
            Scope::All => Near::by_ids(&Value::Null, &[], ""),
            _ => Near::by_ids(cfg, &[], &self.space),
        }
    }
}

/// The agents' own folders, where they say these are.
fn homes() -> Homes {
    let (claude, codex) = own_files();
    let of = |file: &str| Path::new(file).parent().unwrap_or(Path::new("/")).into();
    Homes {
        home: paths::home(),
        claude: of(&claude),
        codex: of(&codex),
    }
}

/// The files as they were before they were changed from here.
fn before() -> Kept {
    Kept {
        dir: paths::sessions_db().with_file_name("rules"),
    }
}

/// The model the settings call MODEL of KIND's: any of that maker's where the name tells no more.
fn of_model(kind: &str, model: &str) -> Named {
    let maker = if kind == "codex" { "codex" } else { "claude" };
    let all = speak::named(model);
    let mine = all.into_iter().find(|n| n.maker == maker);
    mine.unwrap_or(Named {
        maker,
        ..Named::default()
    })
}

/// The rules that hold at a place, as what is written there is held against them.
struct Holds {
    /// Who may review.
    review: Vec<Named>,
    /// What sub-agents run on, of each maker something is set for.
    subs: Vec<Named>,
    /// What new sessions run on.
    new: Vec<(&'static str, Pref)>,
}

impl Holds {
    fn of(near: &Near) -> Holds {
        let review = standing::review(near);
        // (with nobody named to do it, whoever else is named there is no contradiction)
        let who = review
            .by
            .iter()
            .chain(review.by.as_ref().and(review.other.as_ref()));
        let subs = standing::subs(near);
        Holds {
            review: (who.filter(|w| w.kind != standing::ASK))
                .map(|w| of_model(&w.kind, &w.on.model))
                .collect(),
            subs: (KINDS.iter().filter(|k| !subs.of(k).model.is_empty()))
                .map(|k| of_model(k, &subs.of(k).model))
                .collect(),
            new: KINDS.map(|k| (k, near.pref(k))).to_vec(),
        }
    }

    /// Which of these rules P says otherwise than: it names a model for the same thing, and none of those that may be.
    /// (One that names the right one beside others does not: "X, no longer Y" says the same as "X".)
    fn otherwise(&self, p: &Piece) -> Vec<&'static str> {
        let none = |named: &[Named], of: &[Named]| {
            let mine: Vec<&Named> = (named.iter())
                .filter(|n| of.iter().any(|o| o.maker == n.maker))
                .collect();
            !mine.is_empty() && !mine.iter().any(|n| of.iter().any(|o| n.is(o)))
        };
        let mut out = vec![];
        let review = match p.what {
            // (Codex's own `/review` is of a concern where it is Codex that does them)
            What::Setting => none(&p.review, &self.review),
            _ => {
                let any = |n: &Named| self.review.iter().any(|o| n.is(o));
                !self.review.is_empty() && !p.review.is_empty() && !p.review.iter().any(any)
            }
        };
        if review {
            out.push("review");
        }
        let subs = match p.what {
            What::Agent => none(&speak::named(&p.model), &self.subs),
            _ => none(&p.subs, &self.subs),
        };
        if subs {
            out.push("subs");
        }
        let kind = if p.codex { "codex" } else { "claude" };
        let new = self.new.iter().find(|(k, _)| *k == kind).map(|(_, p)| p);
        if let Some(new) = new.filter(|_| p.what == What::Setting) {
            let other = match p.title.as_str() {
                "model" | "env.ANTHROPIC_MODEL" if !new.model.is_empty() => {
                    none(&speak::named(&p.model), &[of_model(kind, &new.model)])
                }
                "effortLevel" | "model_reasoning_effort" | "env.CLAUDE_CODE_EFFORT_LEVEL" => {
                    !new.effort.is_empty() && p.model != new.effort
                }
                _ => false,
            };
            if other {
                out.push("model");
            }
        }
        out
    }
}

/// A piece as the page lists it, that is OF a place; OFF: the rules it says otherwise than.
fn shown(p: &Piece, of: &str, off: &[&str]) -> Value {
    let said = |all: &[Named]| all.iter().map(Named::said).collect::<Vec<_>>();
    json!({
        "id": p.id, "of": of, "what": p.what.word(), "title": p.title, "first": p.first, "about": p.about,
        "mark": p.seen(), "sum": sum(p),
        "show": tilde(&p.file), "leads": tilde(&p.leads), "via": tilde(&p.via), "line": p.line, "at": p.at,
        "claude": p.claude, "codex": p.codex, "wanted": p.wanted, "listed": !p.index.is_empty(), "open": p.open,
        "review": said(&p.review), "subs": said(&p.subs), "model": p.model, "effort": p.effort, "off": off,
    })
}

/// What P says, in short: by that the page knows it again where its file has changed around it.
fn sum(p: &Piece) -> String {
    let mark = found::mark(format!("{}{}", p.head, p.text).as_bytes());
    mark[..10].into()
}

/// Whether TEXT has the name WORD in it, both in small letters: no part of a longer word of Latin letters.
fn has_name(text: &str, word: &str) -> bool {
    let part = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
    let edge = |c: Option<char>, by: Option<char>| !(part(c) && part(by));
    let (first, last) = (word.chars().next(), word.chars().last());
    text.match_indices(word).any(|(i, _)| {
        let (before, after) = (&text[..i], &text[i + word.len()..]);
        edge(first, before.chars().last()) && edge(last, after.chars().next())
    })
}

/// The name the agents' own list has for the model N: that version's, else the family's; as it is written, where the
/// list has neither.
fn listed_as(n: &Named) -> String {
    let all = match n.maker {
        "codex" => catalog::codex(),
        _ => catalog::claude(),
    };
    let ids: Vec<String> = all.iter().map(|m| py::text(py::get(m, "id"))).collect();
    let exact = ids.iter().find(|id| speak::named(id).contains(n));
    let family = ids.iter().find(|id| **id == n.family);
    match exact.or(family) {
        Some(id) => id.clone(),
        None if n.maker == "codex" => n.said(),
        None => n.family.clone(),
    }
}

/// What the files say of who reviews, for a place where no rule does: by the section or the note that is about reviews
/// and names a model, one whose title says so before others, the last written first.
fn guess(pieces: &[(String, &Piece)]) -> Value {
    let mut all: Vec<&(String, &Piece)> = (pieces.iter())
        .filter(|(_, p)| matches!(p.what, What::Text | What::Note) && !p.review.is_empty())
        .collect();
    all.sort_by(|(_, a), (_, b)| {
        let rank = |p: &Piece| (speak::speaks("review", &p.title), p.what == What::Text);
        rank(b).cmp(&rank(a)).then(b.at.total_cmp(&a.at))
    });
    let Some((of, p)) = all.first() else {
        return Value::Null;
    };
    // (a section's heading is part of what it says; the front matter of a note is not)
    let said = |p: &Piece| match p.what {
        What::Text => format!("{}{}", p.head, p.text),
        _ => p.text.clone(),
    };
    let n = &p.review[0];
    let (effort, fast) = speak::beside(&said(p), n);
    let by = Who {
        kind: n.maker.into(),
        on: Pref {
            model: listed_as(n),
            effort,
        },
        fast: fast.filter(|_| n.maker == "codex"),
    };
    let rounds = all.iter().map(|(_, p)| speak::rounds(&said(p)));
    let rounds = rounds.into_iter().find(|n| *n > 0).unwrap_or(0);
    json!({"by": by.to_json(), "rounds": rounds, "of": of, "piece": p.id, "title": p.title, "show": tilde(&p.file)})
}

impl Keep {
    /// Everywhere, each workspace, and each project with the folders and the workspace it is in.
    fn rule_places(&self) -> anyhow::Result<Vec<Place>> {
        let spaces = self.book.spaces()?;
        let mut out = vec![Place::default()];
        for s in spaces.iter().filter(|s| !has(s, "archived")) {
            let places = at(s, "places").as_array().into_iter().flatten();
            out.push(Place {
                of: format!("w:{}", text_at(s, "id")),
                name: text_at(s, "name").into(),
                folders: places.map(|p| py::text(py::get(p, "path"))).collect(),
                ..Place::default()
            });
        }
        let all = self.projects_all();
        for (p, ids) in all.projects.iter().zip(all.ids) {
            let folders = p["paths"].as_array().into_iter().flatten();
            let folders: Vec<String> = folders.map(py::text).collect();
            let near = |f: &String| sturnus_store::nearest(&spaces, f);
            out.push(Place {
                of: format!("p:{}", ids[0]),
                name: py::text(&p["title"]),
                space: folders.first().and_then(near).unwrap_or_default(),
                folders,
                ids,
            });
        }
        Ok(out)
    }

    /// What is written at all of PLACES: read ANEW, or as it was a moment ago.
    fn written(&self, places: &[Place], anew: bool) -> Arc<Written> {
        let mut folders: Vec<String> = places.iter().flat_map(|p| p.folders.clone()).collect();
        folders.sort();
        folders.dedup();
        let mut last = self.written.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(w) = last.as_ref().filter(|w| !anew && now() - w.at < READ_FOR)
            && folders.iter().all(|f| w.folders.contains_key(f))
        {
            return w.clone();
        }
        let homes = homes();
        let of = |f: &String| (f.clone(), found::folder(&homes, f, &folders));
        let w = Arc::new(Written {
            at: now(),
            folders: folders.iter().map(of).collect(),
            everywhere: found::everywhere(&homes),
        });
        *last = Some(w.clone());
        w
    }

    /// `/api/rules?of=PLACE`: what the page shows of one place (None: there is none of that name). `holds`: the rules as
    /// they hold there, `from` the place each part of them is said at, `own` what is said at this one itself, `round` the
    /// two as they would be if it said nothing; `words`:
    /// the person's own lines, of the widest place first; `told`: what a session of each agent is told, whole; `pieces`:
    /// what is written, this place's first and then what holds there from the wider ones; `scopes`: every place, with how
    /// many pieces are its own (`n`), how many rules (`set`), and how many of the pieces say otherwise (`off`).
    ///
    /// `&piece=ID`: that piece whole (None: it is not there any more).
    pub fn rules_page(&self, of: &str, piece: &str) -> anyhow::Result<Option<Value>> {
        let places = self.rule_places()?;
        let w = self.written(&places, false);
        if !piece.is_empty() {
            return Ok(w.pieces().find(|p| p.id == piece).map(whole));
        }
        // (a project made one with another is that one)
        let with = |p: &&Place| {
            p.ids
                .iter()
                .any(|id| Some(id.as_str()) == of.strip_prefix("p:"))
        };
        let place = places.iter().find(|p| p.of == of);
        let Some(place) = place.or(places.iter().find(with)) else {
            return Ok(None);
        };
        let cfg = self.cfg.all();
        // (the notes of each workspace, by what they say they are about)
        let mut notes: HashMap<&str, Vec<(&Piece, String)>> = HashMap::new();
        for p in places.iter().filter(|p| p.of.starts_with("w:")) {
            let all = p.folders.iter().filter_map(|f| w.folders.get(f));
            let all = all.flat_map(|f| &f.pieces).filter(|x| x.what == What::Note);
            let about = |x: &Piece| format!("{} {} {}", x.title, x.first, py::basename(&x.file));
            notes.insert(&p.of, all.map(|x| (x, about(x).to_lowercase())).collect());
        }
        // (what is a place's own: what stands in its folders; a project's also what its workspace's notes say of it)
        let own = |p: &Place| -> Vec<&Piece> {
            if p.of.is_empty() {
                return w.everywhere.pieces.iter().collect();
            }
            let found = p.folders.iter().filter_map(|f| w.folders.get(f));
            let mut out: Vec<&Piece> = vec![];
            for x in found.flat_map(|f| &f.pieces) {
                if !out.iter().any(|y| y.id == x.id) {
                    out.push(x);
                }
            }
            if let Some(notes) = notes.get(p.within().as_str()).filter(|_| !p.ids.is_empty()) {
                let base = p.folders.first().map(|f| py::basename(f));
                let mut called = vec![p.name.to_lowercase()];
                called.extend(base.map(|b| b.to_lowercase()));
                called.retain(|c| c.chars().count() > 1);
                let names =
                    |(_, about): &&(&Piece, String)| called.iter().any(|c| has_name(about, c));
                let more = notes.iter().filter(names).map(|(x, _)| *x);
                out.extend(more.filter(|x| !p.folders.iter().any(|f| in_folder(&w, f, x))));
            }
            out
        };
        let mut scopes = vec![];
        for p in &places {
            let holds = Holds::of(&p.near(&cfg));
            let mine = own(p);
            let off = mine
                .iter()
                .filter(|x| !holds.otherwise(x).is_empty())
                .count();
            scopes.push(json!({
                "id": p.of, "name": p.name, "in": p.within(), "show": p.folders.first().map(|f| tilde(f)),
                "n": mine.len(), "set": prefs::own(&cfg, p.scope()).len(), "off": off,
            }));
        }
        let near = place.near(&cfg);
        // (this place, then the ones round it)
        let round: Vec<&Place> = [place.of.clone(), place.within(), String::new()]
            .iter()
            .filter_map(|id| places.iter().find(|p| p.of == *id))
            .fold(vec![], |mut all, p| {
                if !all.iter().any(|x: &&Place| x.of == p.of) {
                    all.push(p);
                }
                all
            });
        let holding = Holds::of(&near);
        let mut pieces: Vec<(String, &Piece)> = vec![];
        for p in &round {
            for x in own(p) {
                if !pieces.iter().any(|(_, y)| y.id == x.id) {
                    pieces.push((p.of.clone(), x));
                }
            }
        }
        let owns: Vec<(&str, Map<String, Value>)> = round
            .iter()
            .map(|p| (p.of.as_str(), prefs::own(&cfg, p.scope())))
            .collect();
        let holds = |near: &Near| -> Value {
            let mut out = Map::from_iter(KINDS.map(|k| (k.to_string(), near.pref(k).to_json())));
            out.insert("review".into(), standing::review(near).to_json());
            out.insert("subs".into(), standing::subs(near).to_json());
            out.into()
        };
        let said = |what: &str| -> Vec<Value> {
            let all = owns.iter().rev();
            let all = all.filter_map(|(of, o)| Some(json!({"of": of, "text": o.get(what)?})));
            all.collect()
        };
        let index = place
            .folders
            .iter()
            .filter_map(|f| w.folders.get(f)?.index.as_ref());
        let index = index.max_by_key(|i| i.bytes);
        let unset = standing::review(&near).by.is_none();
        let last = before().last();
        Ok(Some(json!({
            "ok": true,
            "of": place.of, "name": place.name,
            "scopes": scopes,
            "holds": holds(&near),
            "from": from(&owns),
            "round": {"holds": holds(&place.round(&cfg)), "from": from(&owns[1..])},
            "own": owns[0].1,
            "words": said("words"),
            "words_most": prefs::WORDS_MOST,
            "rounds_most": standing::ROUNDS_MOST,
            "told": Map::from_iter(KINDS.map(|k| (k.to_string(), json!(tell::text(&near, k))))),
            "pieces": pieces.iter().map(|(of, p)| shown(p, of, &holding.otherwise(p))).collect::<Vec<_>>(),
            "guess": if unset { guess(&pieces) } else { Value::Null },
            "index": index.map(|i| json!({
                "show": tilde(&i.file), "lines": i.lines, "bytes": i.bytes,
                "lines_most": found::INDEX_LINES, "bytes_most": found::INDEX_BYTES,
            })),
            "undo": last.map(|l| json!({"at": l["at"], "what": l["what"]})),
        })))
    }

    /// The action `rules`: what is written in a file changed. `do`: `write` (`text`: the piece as it is to be, all of
    /// it), `drop`, `field` (`model`, `effort`, of the definition of a sub-agent), each of the piece `piece`, whose file
    /// is still as the page read it (`mark`); `undo`: the last of these taken back. The answer says which change it was
    /// (`at`: when it was made), and what the piece's file goes by from then on (`mark`).
    pub(crate) fn rules_act(&self, b: &Obj) -> anyhow::Result<Done> {
        let say = |t: &str| Ok((false, Reply::Msg(t.into())));
        if paths::dry() {
            return say(tx(
                "（试用）这里不会真的改文件",
                "(trial) no file is really changed here",
            ));
        }
        let made = now();
        let done = match text_at(b, "do") {
            "undo" => before().undo().map(|at| json!({"at": at})),
            what @ ("write" | "drop" | "field") => {
                let w = self.written(&self.rule_places()?, true);
                let Some(p) = w.pieces().find(|p| p.id == text_at(b, "piece")) else {
                    return say(tx("它已经不在那里了", "It is not there any more"));
                };
                let (text, model, effort) = (
                    text_at(b, "text"),
                    text_at(b, "model"),
                    text_at(b, "effort"),
                );
                if what == "write" && text.trim().is_empty() {
                    return say(tx("内容是空的", "There is no text"));
                }
                if text.chars().count() > TEXT_MOST {
                    return say(tx("太长了", "Too long"));
                }
                if !(prefs::word_ok("model", model) && prefs::word_ok("effort", effort)) {
                    return say(tx(
                        "这不像一个模型或强度的名字",
                        "That is no name of a model or an effort",
                    ));
                }
                let changes = match what {
                    _ if p.seen() != text_at(b, "mark") => Err(Why::Changed(p.file.clone())),
                    "write" => edit::write(p, text),
                    "drop" => edit::drop(p),
                    _ => edit::set(p, model, effort),
                };
                changes.and_then(|c| {
                    let new = c.iter().find(|x| x.file == p.file);
                    let new = new.and_then(|x| Some(found::mark(x.text.as_ref()?.as_bytes())));
                    before().make(&p.title, &c, made)?;
                    Ok(json!({"at": made, "mark": new.map(|m| p.seen_as(&m))}))
                })
            }
            other => {
                return say(tx(
                    &format!("不认识的操作 {other}"),
                    &format!("Unknown action {other}"),
                ));
            }
        };
        *self.written.lock().unwrap_or_else(|e| e.into_inner()) = None;
        match done {
            Ok(said) => Ok((true, Reply::Data(obj(said)))),
            Err(why) => say(&words(&why)),
        }
    }
}

/// Whether P is among what stands in the folder F itself.
fn in_folder(w: &Written, f: &str, p: &Piece) -> bool {
    let found = w.folders.get(f);
    found.is_some_and(|f| f.pieces.iter().any(|x| x.id == p.id))
}

/// A piece whole, with what it takes to change it.
fn whole(p: &Piece) -> Value {
    let real = if p.leads.is_empty() {
        &p.file
    } else {
        &p.leads
    };
    // (in a repository a change is there to be committed)
    let repo = super::repo_of(&py::dirname(real)).map(|(_, top, _)| tilde(&top));
    json!({
        "ok": true, "id": p.id, "mark": p.seen(), "sum": sum(p), "head": p.head, "text": p.text, "open": p.open,
        "repo": repo,
    })
}

/// The place each part of the rules is said at: OWNS, what is said at each, the nearest first. `{rule: {part: place}}`.
fn from(owns: &[(&str, Map<String, Value>)]) -> Value {
    fn says(v: &Value) -> bool {
        match v {
            Value::String(s) => !s.is_empty(),
            Value::Object(o) => o.values().any(says),
            Value::Null => false,
            _ => true,
        }
    }
    let mut out = Map::new();
    for rule in ["claude", "codex", "review", "subs"] {
        let mut parts = Map::new();
        for (of, own) in owns {
            let own = own.get(rule).and_then(Value::as_object);
            for (part, v) in own.into_iter().flatten().filter(|(_, v)| says(v)) {
                parts.entry(part.clone()).or_insert_with(|| json!(of));
                // (the model and the effort sub-agents run on may be said at two places)
                let each = v.as_object().filter(|_| rule == "subs");
                for (k, _) in each.into_iter().flatten().filter(|(_, v)| says(v)) {
                    let part = format!("{part}.{k}");
                    parts.entry(part).or_insert_with(|| json!(of));
                }
            }
        }
        out.insert(rule.into(), parts.into());
    }
    out.into()
}

/// Why a file was not changed, for the person.
fn words(why: &Why) -> String {
    match why {
        Why::Changed(f) => tx(
            &format!("没有改：{} 刚被别处改过。重新看一眼它现在的内容再改", tilde(f)),
            &format!("Nothing was changed: {} was written elsewhere just now. Look at it as it is now, then change it", tilde(f)),
        ).into(),
        Why::Shut(f) => tx(
            &format!("从这里改不了 {}：不是普通文本，或里面有藏起来的密钥。到文件里改", tilde(f)),
            &format!("{} cannot be changed from here: it is no plain text, or something secret in it is hidden. Change it in the file", tilde(f)),
        ).into(),
        Why::Nothing => tx("没有可以撤销的改动", "There is no change to take back").into(),
        Why::Failed(f, e) => tx(
            &format!("没写进 {}：{e}", tilde(f)),
            &format!("{} could not be written: {e}", tilde(f)),
        ).into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_found_as_a_word_of_its_own() {
        for (text, word, want) in [
            ("sturnus: the desk", "sturnus", true),
            ("the unsturnus thing", "sturnus", false),
            ("sturnus2", "sturnus", false),
            ("用sturnus看", "sturnus", true),
            ("准词的页面", "准词", true),
            ("my-sturnus-page", "sturnus", true),
            ("", "a", false),
        ] {
            assert_eq!(has_name(text, word), want, "{text} {word}");
        }
    }

    #[test]
    fn each_part_of_a_rule_is_the_nearest_place_s_that_says_it() {
        let of = |v: Value| v.as_object().cloned().unwrap_or_default();
        let owns = [
            (
                "p:1",
                of(
                    json!({"review": {"rounds": 1}, "subs": {"claude": {"model": "", "effort": "high"}}}),
                ),
            ),
            (
                "",
                of(
                    json!({"review": {"rounds": 3, "when": "each"}, "claude": {"model": "opus", "effort": ""}, "subs": {"claude": {"model": "opus", "effort": ""}}}),
                ),
            ),
        ];
        assert_eq!(
            from(&owns),
            json!({"claude": {"model": ""}, "codex": {}, "review": {"rounds": "p:1", "when": ""}, "subs": {"claude": "p:1", "claude.effort": "p:1", "claude.model": ""}})
        );
    }

    #[test]
    fn a_piece_says_otherwise_only_where_it_names_none_of_the_models_that_may_be() {
        let cfg = json!({"prefs": {"all": {
            "review": {"by": {"kind": "codex", "model": "gpt-6.2-sol"}, "other": {"kind": "claude", "model": "opus"}},
            "subs": {"claude": {"model": "claude-opus-5-6"}},
            "codex": {"model": "gpt-6.2-sol", "effort": "xhigh"},
        }}});
        let holds = Holds::of(&Near::by_ids(&cfg, &[], ""));
        let none = Holds::of(&Near::by_ids(&Value::Null, &[], ""));
        let piece =
            |what: What, title: &str, review: &str, subs: &str, model: &str, codex: bool| Piece {
                what,
                title: title.into(),
                review: speak::named(review),
                subs: speak::named(subs),
                model: model.into(),
                codex,
                claude: !codex,
                ..Piece::default()
            };
        for (p, want) in [
            (
                piece(What::Text, "", "gpt-6.3-astra", "", "", false),
                "review",
            ),
            (
                piece(What::Text, "", "gpt-6.3-astra gpt-6.2-sol", "", "", false),
                "",
            ),
            (
                piece(What::Text, "", "Opus 5.6", "sonnet", "", false),
                "subs",
            ),
            // (nothing is set for Codex's sub-agents)
            (piece(What::Text, "", "", "gpt-6-luna", "", false), ""),
            (
                piece(What::Agent, "w", "", "", "claude-sonnet-5-5", false),
                "subs",
            ),
            (piece(What::Agent, "w", "", "", "inherit", false), ""),
            (piece(What::Agent, "w", "", "", "opus", false), ""),
            (
                piece(
                    What::Setting,
                    "review_model",
                    "gpt-6-astra",
                    "",
                    "gpt-6-astra",
                    true,
                ),
                "review",
            ),
            (
                piece(What::Setting, "model", "", "", "gpt-6-astra", true),
                "model",
            ),
            (
                piece(
                    What::Setting,
                    "model_reasoning_effort",
                    "",
                    "",
                    "high",
                    true,
                ),
                "model",
            ),
            (piece(What::Setting, "model", "", "", "sonnet", false), ""),
        ] {
            assert_eq!(
                holds.otherwise(&p).join(" "),
                want,
                "{} {}",
                p.title,
                p.model
            );
            assert!(none.otherwise(&p).is_empty());
        }
    }
}
