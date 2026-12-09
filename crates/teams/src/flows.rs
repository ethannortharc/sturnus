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
    use sha2::{Digest, Sha256};
    let d = Sha256::digest(Value::Object(said.clone()).to_string().as_bytes());
    d.iter().take(8).map(|b| format!("{b:02x}")).collect()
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

fn a_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c == '_' || c == '.' || c == '-' || c.is_alphanumeric())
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

fn real(p: &str, dir: bool) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| {
        if dir {
            m.file_type().is_dir()
        } else {
            m.file_type().is_file()
        }
    })
}

/// The file NAME of KIND in one layer. A repository's own is taken only when it and every folder down to it are
/// there themselves: what a repository brings is read from the repository, never from where a link in it points (a
/// repository cloned from elsewhere can hold links to anything this person can read). The person's own folder may
/// be a link, as their settings often are.
fn file_at(layer: &str, base: &str, kind: &str, name: &str) -> Option<String> {
    if layer != "project" {
        return file_in(&[base.to_string()], kind, name);
    }
    if base.is_empty() || !a_name(name) {
        return None;
    }
    let (dir, up) = (join(base, kind), base.strip_suffix("/teams").unwrap_or(""));
    let p = join(&dir, name);
    (real(up, true) && real(base, true) && real(&dir, true) && real(&p, false)).then_some(p)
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
            let Some(p) = file_at(from, &base, "workflows", &format!("{name}.json")) else {
                continue;
            };
            let Some(Value::Object(mut w)) = std::fs::read(&p)
                .ok()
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
            w.insert("_file".into(), Value::String(p));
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
            let d = if base.is_empty() {
                String::new()
            } else {
                join(&base, "workflows")
            };
            if d.is_empty() || !std::path::Path::new(&d).is_dir() {
                continue;
            }
            let mut names: Vec<String> = std::fs::read_dir(&d)
                .map(|r| {
                    r.flatten()
                        .filter_map(|e| e.file_name().to_str().map(str::to_string))
                        .filter_map(|f| f.strip_suffix(".json").map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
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

    /// The text of each step's skill as its file has it now (step -> text), and the steps that have no file.
    pub fn texts(&self, w: &Map<String, Value>) -> (Map<String, Value>, Vec<&'static str>) {
        let (mut texts, mut missing) = (Map::new(), vec![]);
        for step in STEPS {
            let text = self
                .skill_file(w, step)
                .and_then(|p| crate::py::read_text(&p).ok());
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
        let mut out: Vec<String> = missing
            .iter()
            .map(|step| format!("no skill file for the step {step}"))
            .collect();
        let all: usize = texts
            .values()
            .filter_map(Value::as_str)
            .map(|t| t.chars().count())
            .sum();
        if all > TEXTS_MAX {
            out.push(format!(
                "its skills are too long together ({TEXTS_MAX} characters at most)"
            ));
        }
        out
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
            .find_map(|(layer, base)| file_at(layer, &base, "skills", &name))
    }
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
        assert_eq!(sum(&kept).len(), 16);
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
}
