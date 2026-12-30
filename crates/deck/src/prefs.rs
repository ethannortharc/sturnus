//! What the person wants of their agents: a model and an effort for each kind of agent, and a few lines in words for
//! all of them (brief 61); how their work is reviewed, and what sub-agents are for (brief 71, `standing`). Everywhere,
//! in a workspace, in a project: the nearest that says something holds. Kept in the settings (`prefs`), given on the
//! command line of a new session, and told to every session; everywhere's model also written into the agents' own
//! settings, for a session opened by hand in a terminal. A session gone on with keeps its own model: that preference
//! is for what is new.
//!
//! In the settings: `prefs: {all: {claude: {model, effort}, codex: {…}, words, review, subs}, spaces: {ID: {the same}},
//! projects: {ID: {the same, material, folders, with}}}`, ID a workspace's and a matter's. (What an earlier version
//! kept for Cursor there is neither used nor shown, and stays.) `material`: the documents kept elsewhere that a
//! project's agents are told of (brief 69, `crate::material`). `folders`, `with`: what a session's start goes by, which
//! reads the settings and no record (`in_line`): the folders of the project, and the ids of those made one with it that
//! something is said for.

pub mod standing;
pub mod tell;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{LazyLock, Mutex};

use regex::Regex;
use serde_json::{Map, Value, json};
use sturnus_base::toml::{get as toml_get, set as toml_set};
use sturnus_base::{py, py_len};
use sturnus_matters::{Matters, Rows};

use crate::config::Config;
use crate::material::{Lists, Material};

/// The kinds of agent a preference can be for.
pub const KINDS: [&str; 2] = ["claude", "codex"];
/// Characters of the words of one scope, at most.
pub const WORDS_MOST: usize = 2_000;

/// A model's name as it may stand on a command line: never one that reads as an option.
static MODEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\A[A-Za-z0-9][A-Za-z0-9._:/@+-]{0,99}(?:\[[A-Za-z0-9]{1,8}\])?\z").unwrap()
});
static EFFORT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\A[a-z]{2,16}\z").unwrap());

/// A model and an effort; '' for either: not said.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pref {
    pub model: String,
    pub effort: String,
}

impl Pref {
    pub fn is_empty(&self) -> bool {
        self.model.is_empty() && self.effort.is_empty()
    }

    /// This one, and OTHER for what it does not say.
    pub fn or(self, other: &Pref) -> Pref {
        Pref {
            model: if self.model.is_empty() {
                other.model.clone()
            } else {
                self.model
            },
            effort: if self.effort.is_empty() {
                other.effort.clone()
            } else {
                self.effort
            },
        }
    }

    /// `{model, effort}` as the page sends it or the settings keep it: what is no name of a model or of an effort is
    /// taken for not said.
    pub fn of_json(v: &Value) -> Pref {
        let word = |k: &str, re: &Regex| {
            v.get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|w| re.is_match(w))
                .unwrap_or("")
                .to_string()
        };
        Pref {
            model: word("model", &MODEL),
            effort: word("effort", &EFFORT),
        }
    }

    pub fn to_json(&self) -> Value {
        json!({"model": self.model, "effort": self.effort})
    }
}

/// Whether W is '' or a name a model can have (`what` "model"), or an effort.
pub fn word_ok(what: &str, w: &str) -> bool {
    w.is_empty()
        || match what {
            "model" => MODEL.is_match(w),
            _ => EFFORT.is_match(w),
        }
}

/// Whose settings: everywhere's; a workspace's, by its id; a project's, by the ids it goes by, its own first.
#[derive(Clone, Copy, Debug)]
pub enum Scope<'a> {
    All,
    Space(&'a str),
    Project(&'a [String]),
}

/// The settings that hold at one place, the nearest first: its project's own and those of the ones made one with it, its
/// workspace's, everywhere's.
pub struct Near<'a> {
    project: Vec<&'a Value>,
    space: &'a Value,
    all: &'a Value,
}

/// The words of the three scopes, '' where none are written.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Words {
    pub all: String,
    pub space: String,
    pub project: String,
}

fn part<'a>(cfg: &'a Value, of: &str, id: &str) -> &'a Value {
    py::get(py::get(py::get(cfg, "prefs"), of), id)
}

impl<'a> Near<'a> {
    fn new(cfg: &'a Value, project: Vec<&'a Value>, space: &str) -> Near<'a> {
        Near {
            project,
            space: part(cfg, "spaces", space),
            all: py::get(py::get(cfg, "prefs"), "all"),
        }
    }

    /// By the record: the ids the project goes by, its own first (none: no project's), and the workspace's ('': none's).
    pub fn by_ids(cfg: &'a Value, project: &[String], space: &str) -> Near<'a> {
        let project = project.iter().map(|id| part(cfg, "projects", id));
        Self::new(cfg, project.collect(), space)
    }

    /// By what is known where no record is read: the project the deck has a session under (MATTER), or, where it has it
    /// under none, the one whose folder holds one of PLACES.
    pub fn by_places(cfg: &'a Value, matter: &str, space: &str, places: &[&str]) -> Near<'a> {
        let project = match matter {
            "" => project_at(cfg, places),
            id => together_with(cfg, part(cfg, "projects", id)),
        };
        Self::new(cfg, project, space)
    }

    /// Each of them, the nearest first.
    pub fn each(&self) -> impl Iterator<Item = &'a Value> + '_ {
        (self.project.iter().copied()).chain([self.space, self.all])
    }

    /// The model and the effort for a new session of KIND, each word from the nearest that says it.
    pub fn pref(&self, kind: &str) -> Pref {
        self.each().fold(Pref::default(), |have, s| {
            have.or(&Pref::of_json(py::get(s, kind)))
        })
    }

    pub fn words(&self) -> Words {
        let clean = |w: Option<&str>| clean_words(w.unwrap_or("")).unwrap_or_default();
        Words {
            all: clean(words_in(self.all)),
            space: clean(words_in(self.space)),
            project: clean(self.project.iter().find_map(|p| words_in(p))),
        }
    }

    /// The material of the project: all of it, each once.
    pub fn material(&self) -> Vec<Material> {
        together(self.project.iter().copied())
    }
}

/// What a scope says itself, as the page shows it, the parts that say something: a project made one with others says
/// what they did where it says nothing.
pub fn own(cfg: &Value, scope: Scope) -> Map<String, Value> {
    static NONE: Value = Value::Null;
    let mut near = Near {
        project: vec![],
        space: &NONE,
        all: &NONE,
    };
    match scope {
        Scope::All => near.all = py::get(py::get(cfg, "prefs"), "all"),
        Scope::Space(id) => near.space = part(cfg, "spaces", id),
        Scope::Project(ids) => {
            near.project = ids.iter().map(|id| part(cfg, "projects", id)).collect()
        }
    }
    let mut out = Map::new();
    for kind in KINDS {
        let p = near.pref(kind);
        if !p.is_empty() {
            out.insert(kind.into(), p.to_json());
        }
    }
    let words = near.words();
    let words = [words.project, words.space, words.all];
    if let Some(w) = words.into_iter().find(|w| !w.is_empty()) {
        out.insert("words".into(), w.into());
    }
    let (review, subs) = (standing::review(&near), standing::subs(&near));
    for (k, v) in [("review", review.to_json()), ("subs", subs.to_json())] {
        if v != json!({}) {
            out.insert(k.into(), v);
        }
    }
    out
}

/// The settings as the page of the agents shows them: everywhere's, each workspace's of SPACES, and each project's, by
/// the ids it goes by (PROJECTS: its own first).
pub fn shown(cfg: &Value, projects: &[Vec<String>], spaces: &[String]) -> Value {
    let of = |all: Vec<(&String, Scope)>| -> Map<String, Value> {
        (all.into_iter())
            .map(|(id, scope)| (id.clone(), own(cfg, scope)))
            .filter(|(_, o)| !o.is_empty())
            .map(|(id, o)| (id, o.into()))
            .collect()
    };
    let projects = projects.iter().filter(|ids| !ids.is_empty());
    json!({
        "all": own(cfg, Scope::All),
        "spaces": of(spaces.iter().map(|id| (id, Scope::Space(id))).collect()),
        "projects": of(projects.map(|ids| (&ids[0], Scope::Project(ids))).collect()),
    })
}

/// Set what a scope says for KIND. (What the projects made one with a project said for KIND is said by it from then
/// on.) What says nothing is taken out, and so is a scope of which nothing is left. Saved before it holds.
pub fn set(cfg: &Config, scope: Scope, kind: &str, p: &Pref) -> std::io::Result<()> {
    let v = (!p.is_empty()).then(|| p.to_json());
    change(cfg, scope, &[(kind, v)])
}

/// Set the words of everywhere, or of a workspace (a project's: `set_words_of`).
pub fn set_words(cfg: &Config, scope: Scope, text: &str) -> std::io::Result<()> {
    let words = (!text.is_empty()).then(|| json!(text));
    change(cfg, scope, &[("words", words)])
}

/// Set the rule KEY (`review`, `subs`) of a scope to V, an empty table for none. A project's is found by its folders
/// too, before the deck knows a session's project: so with the record REC.
pub fn set_rule(
    cfg: &Config,
    rec: Option<&Matters>,
    scope: Scope,
    key: &str,
    v: Value,
) -> anyhow::Result<()> {
    let v = Some(v).filter(|v| *v != json!({}));
    let (Scope::Project(ids), Some(rec)) = (scope, rec) else {
        return Ok(change(cfg, scope, &[(key, v)])?);
    };
    let done = tell(cfg, rec, |projects, _| {
        read_here(cfg, projects, ids, key)?;
        for (n, id) in ids.iter().enumerate() {
            put(projects, id, key, v.clone().filter(|_| n == 0));
        }
        Ok::<(), std::io::Error>(())
    })?;
    Ok(done?)
}

/// Set the words of the project ID, one the record REC has. Those of the projects made one with it stay as they are
/// under them, for when they are parted again: words taken away are taken from all of them till then. False, and
/// nothing is set, for a text no session would be told: that of a project without a folder.
pub fn set_words_of(cfg: &Config, rec: &Matters, id: &str, text: &str) -> anyhow::Result<bool> {
    let done = tell(cfg, rec, |projects, now| {
        let ids = now.ids(id);
        if !text.is_empty() && now.folders(&ids).is_empty() {
            return Err(None::<std::io::Error>);
        }
        read_here(cfg, projects, &ids, "words").map_err(Some)?;
        let own = now.own(&ids);
        for id in &ids {
            let words = (*id == own).then(|| json!(text));
            put(projects, id, "words", words);
            if *id == own {
                break;
            }
        }
        Ok(())
    })?;
    match done {
        Ok(()) => Ok(true),
        Err(None) => Ok(false),
        Err(Some(e)) => Err(e.into()),
    }
}

/// The projects as the record has them at this moment: which of them were made one, and the folder of each.
pub struct Projects<'a> {
    rec: &'a Matters,
    rows: Rows,
}

impl Projects<'_> {
    pub fn of(rec: &Matters) -> anyhow::Result<Projects<'_>> {
        Ok(Projects {
            rows: rec.rows()?,
            rec,
        })
    }

    pub fn has(&self, id: &str) -> bool {
        self.rows.contains_key(id)
    }

    /// The ids a project goes by: first that of the one it was made one with (its own, where it was with none), then
    /// those of all others made one with that.
    pub fn ids(&self, id: &str) -> Vec<String> {
        let first = self.rec.real(&self.rows, id);
        let others = (self.rows.keys())
            .filter(|x| **x != first && self.rec.real(&self.rows, x) == first)
            .cloned();
        std::iter::once(first.clone()).chain(others).collect()
    }

    /// The `ids` of each project that others were made one with, by its own.
    pub fn joined(&self) -> HashMap<String, Vec<String>> {
        let mut out: HashMap<String, Vec<String>> = HashMap::new();
        for id in self.rows.keys() {
            let first = self.rec.real(&self.rows, id);
            if first != *id {
                let ids = out.entry(first.clone()).or_insert_with(|| vec![first]);
                ids.push(id.clone());
            }
        }
        out
    }

    /// The folder of the project ID itself, for one that has one.
    fn folder(&self, id: &str) -> Option<String> {
        let m = self.rows.get(id)?;
        let key = py::text(py::get(m, "key"));
        (py::get(m, "kind") == "repo" && !key.is_empty()).then_some(key)
    }

    /// What the project ID is called.
    pub fn title(&self, id: &str) -> String {
        let Some(m) = self.rows.get(id) else {
            return String::new();
        };
        match py::text(py::get(m, "title")) {
            none if none.is_empty() => py::basename(&py::text(py::get(m, "key"))),
            title => title,
        }
    }

    /// The folders of the projects IDS.
    pub fn folders(&self, ids: &[String]) -> Vec<String> {
        ids.iter().filter_map(|id| self.folder(id)).collect()
    }

    /// Of the ids a project goes by, the one that what is said for it anew is kept with: its own; for one without a
    /// folder that of the first that has one, whose sessions are still told of it when they are parted.
    pub fn own(&self, ids: &[String]) -> String {
        let own = ids.iter().find(|id| self.folder(id).is_some());
        own.or(ids.first()).cloned().unwrap_or_default()
    }
}

/// The ids of the project a session is on, its own first and then those made one with it, as the record REC has them:
/// the matter MID, else the one the folder CWD is in.
pub fn project_ids(rec: &Matters, mid: &str, cwd: &str) -> Vec<String> {
    let Ok(now) = Projects::of(rec) else {
        return vec![];
    };
    if !mid.is_empty() {
        return now.ids(mid);
    }
    let root = rec.roots.project(cwd).filter(|r| !r.is_empty());
    root.map_or(vec![], |root| now.ids(&Matters::mid("repo", &root)))
}

/// Change what the projects' sessions are told: CHANGE is given the projects' part of the settings as it stands, and
/// the projects as the record REC has them; it may refuse, and then nothing is changed. What is written is in line with
/// the record. One such change at a time, from its first reading to its writing: what was looked at is what is changed.
/// (It is made once more where the settings were written by hand meanwhile: `Config::part_saved`.)
pub fn tell<T, E>(
    cfg: &Config,
    rec: &Matters,
    mut change: impl FnMut(&mut Map<String, Value>, &Projects) -> Result<T, E>,
) -> anyhow::Result<Result<T, E>> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let now = Projects::of(rec)?;
    let done = cfg.part_tried("prefs", |prefs| {
        let projects = cfg.table("prefs.projects", prefs.get("projects"));
        let mut projects = projects.map_err(Err)?;
        let done = change(&mut projects, &now).map_err(Ok)?;
        follow(&mut projects, &now);
        if !projects.is_empty() || prefs.contains_key("projects") {
            prefs.insert("projects".into(), projects.into());
        }
        Ok(done)
    })?;
    match done {
        Ok(done) => Ok(Ok(done)),
        // (refused by CHANGE; or by what is written there)
        Err(Ok(no)) => Ok(Err(no)),
        Err(Err(e)) => Err::<_, std::io::Error>(e)?,
    }
}

/// An error where what the settings say of one of the projects IDS is not written as it is read here, all of it or what
/// stands under KEY: it was written by hand, the page does not show it, and what was set in its place would be all that
/// is left of it.
pub fn read_here(
    cfg: &Config,
    projects: &Map<String, Value>,
    ids: &[String],
    key: &str,
) -> std::io::Result<()> {
    for id in ids {
        let at = format!("prefs.projects.{id}");
        key_read(cfg, &cfg.table(&at, projects.get(id))?, &at, key)?;
    }
    Ok(())
}

/// The same of KEY in ONE, what the settings have at AT.
fn key_read(cfg: &Config, one: &Map<String, Value>, at: &str, key: &str) -> std::io::Result<()> {
    let right = match (key, one.get(key)) {
        (_, None | Some(Value::Null)) => true,
        ("words", Some(v)) => v.is_string(),
        ("material", Some(v)) => v.is_array(),
        (_, Some(v)) => v.is_object(),
    };
    right
        .then_some(())
        .ok_or_else(|| cfg.otherwise(&format!("{at}.{key}")))
}

/// What a session's start goes by brought in line with the record REC, after projects were made one or parted there: as
/// the settings' file has it now, which may say more than this deck has read of it. (Nothing is written where it is.)
pub fn in_line(cfg: &Config, rec: &Matters) -> anyhow::Result<()> {
    let done = tell(cfg, rec, |_, _| Ok::<(), std::convert::Infallible>(()))?;
    let Ok(()) = done;
    Ok(())
}

/// Whether something is said for a project that its sessions are told: words (or that there are none, over those of
/// one made one with it), material, or a rule.
fn is_told(project: &Value) -> bool {
    let rule = |k: &str| py::get(project, k).is_object();
    words_in(project).is_some() || !listed(project).is_empty() || rule("review") || rule("subs")
}

/// Of the projects made one, everything a start goes by stands with the one they go by: the folders of all of them, and
/// which of the others something is said for. What is said for each stays its own. A project the record does not have is
/// left as it is: a record begun anew comes to have it again.
fn follow(projects: &mut Map<String, Value>, now: &Projects) {
    let mut ones: Vec<Vec<String>> = vec![];
    for id in projects.keys().filter(|id| now.has(id)) {
        if !ones.iter().any(|ids| ids.contains(id)) {
            ones.push(now.ids(id));
        }
    }
    for ids in ones {
        // (that a project has no words is said only over another's words)
        let mut under = false;
        for id in ids.iter().rev() {
            match projects.get(id).and_then(words_in) {
                Some("") if !under => put(projects, id, "words", None),
                Some(w) if !w.is_empty() => under = true,
                _ => {}
            }
        }
        let told = |id: &String| projects.get(id).is_some_and(is_told);
        let with: Vec<&String> = ids[1..].iter().filter(|id| told(id)).collect();
        let folders = match told(&ids[0]) || !with.is_empty() {
            true => now.folders(&ids),
            false => vec![],
        };
        let some = |list: Value| Some(list).filter(|l| l != &json!([]));
        let (with, folders) = (some(json!(with)), some(json!(folders)));
        for (n, id) in ids.iter().enumerate() {
            put(projects, id, "folders", folders.clone().filter(|_| n == 0));
            put(projects, id, "with", with.clone().filter(|_| n == 0));
        }
    }
}

/// KEY of the project ID in the projects' part of the settings set to V, or taken out; and the project with it, when
/// nothing is left of it. What stands there and is no table (written by hand) stays as it is.
fn put(projects: &mut Map<String, Value>, id: &str, key: &str, v: Option<Value>) {
    let mut one = match projects.get(id) {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(o)) => o.clone(),
        Some(_) => return,
    };
    match v {
        Some(v) => one.insert(key.into(), v),
        None => one.shift_remove(key),
    };
    if one.is_empty() {
        projects.shift_remove(id);
    } else {
        projects.insert(id.into(), one.into());
    }
}

/// The words written in a project's settings: '' where it is said that there are none.
fn words_in(project: &Value) -> Option<&str> {
    project.get("words")?.as_str()
}

/// The material of a project by the ids it goes by: its own, then that of the ones made one with it, each once.
pub fn material(cfg: &Value, project: &[String]) -> Vec<Material> {
    together(project.iter().map(|id| part(cfg, "projects", id)))
}

fn together<'a>(projects: impl IntoIterator<Item = &'a Value>) -> Vec<Material> {
    let mut out: Vec<Material> = vec![];
    for m in projects.into_iter().flat_map(listed) {
        if !out.iter().any(|x| x.link == m.link) {
            out.push(m);
        }
    }
    out
}

/// What the projects' part of the settings lists for each of the projects IDS.
pub fn lists(projects: &Map<String, Value>, ids: &[String]) -> Lists {
    let of = |id: &String| projects.get(id).map(rows).unwrap_or_default();
    Lists(ids.iter().map(|id| (id.clone(), of(id))).collect())
}

/// Those of the lists that were changed written into that part.
pub fn put_lists(projects: &mut Map<String, Value>, lists: &Lists) {
    for (id, list) in &lists.0 {
        if *list != projects.get(id).map(rows).unwrap_or_default() {
            put(
                projects,
                id,
                "material",
                (!list.is_empty()).then(|| json!(list)),
            );
        }
    }
}

/// The rows of a project's list, as they are written in its settings.
fn rows(project: &Value) -> Vec<Value> {
    let rows = py::get(project, "material").as_array();
    rows.cloned().unwrap_or_default()
}

/// The ids of the projects that have material written in the settings.
pub fn with_material(cfg: &Value) -> Vec<&String> {
    let all = py::get(py::get(cfg, "prefs"), "projects").as_object();
    all.into_iter()
        .flatten()
        .filter(|(_, p)| !listed(p).is_empty())
        .map(|(id, _)| id)
        .collect()
}

/// The services the projects' material lies with, by the name the agents' connections have them under
/// (`material::Kind::of`), each with the number of those projects: some made one are one.
pub fn services(cfg: &Value) -> Vec<(&'static str, usize)> {
    let all = py::get(py::get(cfg, "prefs"), "projects").as_object();
    let mut firsts: HashMap<&str, &str> = HashMap::new();
    for (first, p) in all.into_iter().flatten() {
        let with = py::get(p, "with").as_array().into_iter().flatten();
        firsts.extend(
            with.filter_map(Value::as_str)
                .map(|id| (id, first.as_str())),
        );
    }
    let mut seen: Vec<(&'static str, &str)> = vec![];
    let mut out: Vec<(&'static str, usize)> = vec![];
    for id in with_material(cfg) {
        let first = firsts.get(id.as_str()).copied().unwrap_or(id);
        for m in listed(part(cfg, "projects", id)) {
            let of = crate::material::kind_of(&m.link).of;
            if of.is_empty() || seen.contains(&(of, first)) {
                continue;
            }
            seen.push((of, first));
            match out.iter_mut().find(|(o, _)| *o == of) {
                Some((_, n)) => *n += 1,
                None => out.push((of, 1)),
            }
        }
    }
    out
}

/// The material written in a project's settings: what is none is passed over.
fn listed(project: &Value) -> Vec<Material> {
    rows(project).iter().filter_map(Material::of_json).collect()
}

/// Each of WHAT (a key, and what it is to say, None: nothing) set for a scope: of a project's ids the first has it from
/// then on, and the others say nothing of it.
fn change(cfg: &Config, scope: Scope, what: &[(&str, Option<Value>)]) -> std::io::Result<()> {
    let (of, ids): (&str, &[String]) = match scope {
        Scope::All => ("all", &[]),
        Scope::Space(id) => ("spaces", &[id.to_string()]),
        Scope::Project(ids) => ("projects", ids),
    };
    cfg.part_tried("prefs", |prefs| {
        let at = format!("prefs.{of}");
        let mut all = cfg.table(&at, prefs.get(of))?;
        if of == "all" {
            for (k, v) in what {
                key_read(cfg, &all, &at, k)?;
                match v {
                    Some(v) => all.insert(k.to_string(), v.clone()),
                    None => all.shift_remove(*k),
                };
            }
            prefs.insert(of.into(), all.into());
            return Ok(());
        }
        for id in ids {
            let at = format!("{at}.{id}");
            let one = cfg.table(&at, all.get(id))?;
            for (k, _) in what {
                key_read(cfg, &one, &at, k)?;
            }
        }
        for (n, id) in ids.iter().enumerate() {
            for (k, v) in what {
                put(&mut all, id, k, v.clone().filter(|_| n == 0));
            }
        }
        if !all.is_empty() || prefs.contains_key(of) {
            prefs.insert(of.into(), all.into());
        }
        Ok(())
    })?
}

/// The settings of the project whose folder holds one of PLACES (the first that is in one; of two folders the one
/// further in), and after it of those made one with it. None of them where there is no such project.
fn project_at<'a>(cfg: &'a Value, places: &[&str]) -> Vec<&'a Value> {
    let Some(all) = py::get(py::get(cfg, "prefs"), "projects").as_object() else {
        return vec![];
    };
    let of = |place: &str| {
        all.values()
            .flat_map(|p| {
                let folders = py::get(p, "folders").as_array().into_iter().flatten();
                folders.filter_map(Value::as_str).map(move |f| (f, p))
            })
            .filter(|(f, _)| f.len() > 1 && (place == *f || place.starts_with(&format!("{f}/"))))
            .max_by_key(|(f, _)| f.len())
            .map(|(_, p)| p)
    };
    let first = places.iter().find_map(|p| of(p));
    first.map_or(vec![], |p| together_with(cfg, p))
}

/// The project FIRST, what the settings say of it, and after it that of those made one with it.
fn together_with<'a>(cfg: &'a Value, first: &'a Value) -> Vec<&'a Value> {
    let with = py::get(first, "with").as_array().into_iter().flatten();
    let with = with.filter_map(|id| Some(part(cfg, "projects", id.as_str()?)));
    std::iter::once(first).chain(with).collect()
}

/// The words of a scope as they are kept: line ends made one kind, nothing that is no text, at most `WORDS_MOST`
/// characters. Err: how many there are.
pub fn clean_words(text: &str) -> Result<String, usize> {
    let t: String = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|c| *c == '\n' || *c == '\t' || !c.is_control())
        .collect();
    let t = t.trim().to_string();
    match py_len(&t) {
        n if n > WORDS_MOST => Err(n),
        _ => Ok(t),
    }
}

// ---------- on a command line ----------

/// What of a command line says the model or the effort, for KIND: the word is an option that takes the next one
/// (`Next`), one that holds its value (`Own`), or neither.
enum Says {
    Next,
    Own,
    No,
}

/// Whether W (with NEXT after it) says the model (MODEL) or the effort (EFFORT) to an agent of KIND.
fn says(kind: &str, w: &str, next: Option<&str>, p: &Pref) -> Says {
    let long = |flag: &str| {
        if w == flag {
            Says::Next
        } else if w
            .strip_prefix(flag)
            .is_some_and(|rest| rest.starts_with('='))
        {
            Says::Own
        } else {
            Says::No
        }
    };
    let (model, effort) = (!p.model.is_empty(), !p.effort.is_empty());
    if model && !matches!(long("--model"), Says::No) {
        return long("--model");
    }
    if kind == "claude" {
        return if effort { long("--effort") } else { Says::No };
    }
    if kind != "codex" {
        return Says::No;
    }
    if model && w == "-m" {
        return Says::Next;
    }
    if model && w.starts_with("-m") && !w.starts_with("--") {
        return Says::Own; // (`-mNAME`)
    }
    let key = |v: &str| {
        let k = v.split('=').next().unwrap_or("").trim();
        (model && k == "model") || (effort && k == "model_reasoning_effort")
    };
    if (w == "-c" || w == "--config") && next.is_some_and(key) {
        return Says::Next;
    }
    match w
        .strip_prefix("--config=")
        .or_else(|| w.strip_prefix("-c").filter(|r| !r.is_empty()))
    {
        Some(v) if key(v) => Says::Own,
        _ => Says::No,
    }
}

/// ARGV, the command line of an agent of KIND with nothing yet of what it is told, made to run on P: what in it says
/// a model or an effort P says too is taken out (some of them refuse an option given twice, and which of two holds is
/// not left to how one reads its command line), and P's words come last.
pub fn given(argv: Vec<String>, kind: &str, p: &Pref) -> Vec<String> {
    if p.is_empty() || !KINDS.contains(&kind) {
        return argv;
    }
    let mut out = without(&argv, kind, p);
    if !p.model.is_empty() {
        out.extend([
            if kind == "codex" { "-m" } else { "--model" }.to_string(),
            p.model.clone(),
        ]);
    }
    if !p.effort.is_empty() {
        match kind {
            "claude" => out.extend(["--effort".to_string(), p.effort.clone()]),
            "codex" => out.extend([
                "-c".to_string(),
                format!("model_reasoning_effort=\"{}\"", p.effort),
            ]),
            _ => {}
        }
    }
    out
}

/// ARGV, the command line of an agent of KIND, with no word of an effort in it: for a model that takes none.
pub fn no_effort(argv: Vec<String>, kind: &str) -> Vec<String> {
    let any = Pref {
        effort: "any".into(),
        ..Pref::default()
    };
    without(&argv, kind, &any)
}

/// ARGV without what in it says a model or an effort, where P says one too.
fn without(argv: &[String], kind: &str, p: &Pref) -> Vec<String> {
    let mut out = Vec::with_capacity(argv.len() + 4);
    let mut i = 0;
    while i < argv.len() {
        match says(kind, &argv[i], argv.get(i + 1).map(String::as_str), p) {
            // (the program itself is no option)
            _ if i == 0 => out.push(argv[i].clone()),
            Says::Next => i += 1,
            Says::Own => {}
            Says::No => out.push(argv[i].clone()),
        }
        i += 1;
    }
    out
}

/// The model and the effort ARGV, a command line of an agent of KIND, says itself.
pub fn read(argv: &[String], kind: &str) -> Pref {
    let word = |p: Pref| {
        let mut said = String::new();
        let mut i = 1;
        while i < argv.len() {
            let next = argv.get(i + 1).map(String::as_str);
            let w = match says(kind, &argv[i], next, &p) {
                Says::No => None,
                Says::Next => {
                    i += 1;
                    let v = next.unwrap_or("");
                    // (`-c KEY=VALUE`; or the name itself)
                    Some(if matches!(argv[i - 1].as_str(), "-c" | "--config") {
                        v.split_once('=').map_or("", |(_, v)| v)
                    } else {
                        v
                    })
                }
                Says::Own => {
                    let w = argv[i].strip_prefix("--config=").unwrap_or(&argv[i]);
                    Some(match w.split_once('=') {
                        Some((_, v)) => v,
                        None => w.strip_prefix("-m").unwrap_or(""),
                    })
                }
            };
            if let Some(w) = w {
                said = w.trim().trim_matches(['"', '\'']).to_string();
            }
            i += 1;
        }
        said
    };
    let one = || "x".to_string();
    Pref {
        model: word(Pref {
            model: one(),
            effort: String::new(),
        }),
        effort: word(Pref {
            model: String::new(),
            effort: one(),
        }),
    }
}

// ---------- the agents' own settings ----------

/// Where a file really is: a settings file may be a link to one kept elsewhere, and it stays a link.
fn real(file: &str) -> std::io::Result<String> {
    if py::exists(file) {
        Ok(py::realpath(file))
    } else if std::fs::symlink_metadata(file).is_ok() {
        // (a link that leads nowhere just now: written over, it would be one no more)
        Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("{file}: a link that leads to no file"),
        ))
    } else {
        Ok(file.to_string())
    }
}

/// What Claude Code's settings say: its default model. (Its efforts are kept for each exact model, see brief 61: the
/// one for the model named, when that is an exact name.)
pub fn claude_own(file: &str) -> Pref {
    let Some(Value::Object(s)) = crate::catalog::own_json(Path::new(file)) else {
        return Pref::default();
    };
    let model = py::text(s.get("model").unwrap_or(&Value::Null));
    let effort = py::text(py::get(
        py::get(s.get("modelSettings").unwrap_or(&Value::Null), &model),
        "effortLevel",
    ));
    Pref { model, effort }
}

/// Claude Code's default model written into its settings, the rest of them as they are. Err, in words of the system.
pub fn claude_put(file: &str, model: &str) -> std::io::Result<()> {
    put_unchanged(file, |was| {
        let mut s = match was {
            None => Map::new(),
            Some(t) => match serde_json::from_str(t.trim_start_matches('\u{feff}')) {
                Ok(Value::Object(s)) => s,
                // (settings that cannot be read are not written over)
                _ => {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        format!("{file}: not a JSON object"),
                    ));
                }
            },
        };
        if s.get("model").and_then(Value::as_str) == Some(model) {
            return Ok(None);
        }
        s.insert("model".into(), json!(model));
        Ok(Some(py::json::dumps(&Value::Object(s), py::json::INDENT2)))
    })
}

/// FILE, which its agent writes too, read, changed by CHANGE (given its text, None when there is none; None from it:
/// nothing to change) and put back, only when it is still what was read, and CHANGE still makes the same of it: both are
/// asked once more when what replaces it lies ready beside it. A link stays one, and what it leads to is changed. One that
/// was there and is gone is not made anew, and one that was made read-only is not written over.
pub(crate) fn put_unchanged(
    file: &str,
    change: impl Fn(Option<&str>) -> std::io::Result<Option<String>>,
) -> std::io::Result<()> {
    // (one at a time of the deck's own; an agent keeps no lock for its settings, so an edit of its in the instant
    // between the last look and the putting back is not seen)
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut seen = false;
    for turn in 0..3 {
        let at = real(file)?;
        let read = || match std::fs::metadata(&at) {
            // (what is no file, a pipe for one, may never answer)
            Ok(m) if !m.is_file() => Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("{file}: not a file"),
            )),
            Ok(m) if m.permissions().readonly() => Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("{file}: it is read-only"),
            )),
            Ok(_) => std::fs::read_to_string(&at).map(Some),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        };
        let was = read()?;
        if seen && was.is_none() {
            break;
        }
        seen |= was.is_some();
        let Some(new) = change(was.as_deref())? else {
            return Ok(());
        };
        let tmp = beside(&at, turn, &new)?;
        let same = real(file).is_ok_and(|now| now == at)
            && read().is_ok_and(|now| now == was)
            && change(was.as_deref()).is_ok_and(|now| now == Some(new));
        let done = if same {
            std::fs::rename(&tmp, &at)
        } else {
            Ok(())
        };
        if !same || done.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        if same {
            return done;
        }
    }
    Err(std::io::Error::other(format!(
        "{file}: something else keeps writing it"
    )))
}

/// TEXT in a new file beside FILE, with the leave to read and write FILE has: its path.
fn beside(file: &str, turn: usize, text: &str) -> std::io::Result<String> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    if let Some(dir) = Path::new(file).parent() {
        std::fs::create_dir_all(dir)?;
    }
    let had = std::fs::metadata(file).ok().map(|m| m.permissions());
    let mode = had.as_ref().map_or(0o666, |p| p.mode() & 0o777);
    let tmp = format!(
        "{file}.sturnus-{}-{:.6}-{turn}",
        std::process::id(),
        sturnus_base::now()
    );
    // (only ever a file of its own: one that is there already, or a link, is not written into)
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&tmp)?;
    let done = f
        .write_all(text.as_bytes())
        .and_then(|()| had.map_or(Ok(()), |p| std::fs::set_permissions(&tmp, p)));
    if let Err(e) = done {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(tmp)
}

/// What Codex's settings say.
pub fn codex_own(file: &str) -> Pref {
    let t = crate::catalog::own_text(Path::new(file)).unwrap_or_default();
    let t = t.trim_start_matches('\u{feff}');
    Pref {
        model: toml_get(t, "model").unwrap_or_default(),
        effort: toml_get(t, "model_reasoning_effort").unwrap_or_default(),
    }
}

/// What P says written into Codex's settings (what it does not say is left as it is there).
pub fn codex_put(file: &str, p: &Pref) -> std::io::Result<()> {
    put_unchanged(file, |was| {
        let was = was.unwrap_or("");
        // (a mark at the start of the file is no part of its first key)
        let (mark, text) = match was.strip_prefix('\u{feff}') {
            Some(rest) => ("\u{feff}", rest),
            None => ("", was),
        };
        let mut t = text.to_string();
        for (key, v) in [("model", &p.model), ("model_reasoning_effort", &p.effort)] {
            if !v.is_empty() {
                t = toml_set(&t, key, v).ok_or_else(|| {
                    std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        format!("{file}: its lines could not be told apart"),
                    )
                })?;
            }
        }
        Ok((t != text).then(|| format!("{mark}{t}")))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(model: &str, effort: &str) -> Pref {
        Pref {
            model: model.into(),
            effort: effort.into(),
        }
    }

    fn line(kind: &str, words: &str, pref: &Pref) -> String {
        given(words.split(' ').map(String::from).collect(), kind, pref).join(" ")
    }

    #[test]
    fn the_words_told_are_everywhere_s_and_those_of_the_innermost_project() {
        let cfg = json!({"prefs": {"all": {"words": " All \r\n"}, "projects": {
            "m-out": {"folders": ["/w"], "words": "Out"},
            "m-in": {"folders": ["/else", "/w/app"], "words": "In"},
            "m-none": {"folders": ["/w/app/deep"], "model": "x"},
            "m-root": {"folders": ["/", ""], "words": "Root"},
        }}});
        for (places, want) in [
            (vec!["/w/app/src"], "In"),
            (vec!["/w/app"], "In"),
            (vec!["/w/apple"], "Out"),
            (vec!["/else/x", "/w"], "In"),
            // (the first place that is in a project says it, though that project has no words)
            (vec!["/w/app/deep", "/w"], ""),
            (vec!["", "/w"], "Out"),
            (vec!["/none"], ""),
        ] {
            let words = Near::by_places(&cfg, "", "", &places).words();
            assert_eq!(
                (words.all, words.project),
                ("All".into(), want.into()),
                "{places:?}"
            );
        }
        let none = json!({});
        assert_eq!(
            Near::by_places(&none, "", "", &["/w"]).words(),
            Words::default()
        );
    }

    /// For a model that takes none: every way a command line says an effort is taken out, and nothing else.
    #[test]
    fn a_command_line_says_no_effort() {
        for (kind, words, want) in [
            (
                "claude",
                "claude --effort high --model haiku",
                "claude --model haiku",
            ),
            (
                "claude",
                "claude --effort=high --name a-1",
                "claude --name a-1",
            ),
            (
                "codex",
                "codex -c model_reasoning_effort=high -m gpt-x -c k=1",
                "codex -m gpt-x -c k=1",
            ),
            ("codex", "codex --yolo", "codex --yolo"),
        ] {
            let argv = words.split(' ').map(String::from).collect();
            assert_eq!(no_effort(argv, kind).join(" "), want);
        }
    }

    #[test]
    fn a_command_line_says_a_model_and_an_effort_once() {
        for (kind, words, pref, want) in [
            (
                "claude",
                "claude",
                p("opus", "xhigh"),
                "claude --model opus --effort xhigh",
            ),
            (
                "claude",
                "claude --model haiku --resume c1",
                p("opus", ""),
                "claude --resume c1 --model opus",
            ),
            (
                "claude",
                "claude --model=haiku --effort low",
                p("opus", ""),
                "claude --effort low --model opus",
            ),
            (
                "claude",
                "claude --effort=low --verbose",
                p("", "max"),
                "claude --verbose --effort max",
            ),
            // (a word of the person's that only begins like one of ours is theirs)
            (
                "claude",
                "claude --models x --effortless",
                p("opus", "max"),
                "claude --models x --effortless --model opus --effort max",
            ),
            (
                "claude",
                "claude --model haiku",
                p("", ""),
                "claude --model haiku",
            ),
            (
                "codex",
                "codex resume t1",
                p("gpt-6.3-astra", "max"),
                "codex resume t1 -m gpt-6.3-astra -c model_reasoning_effort=\"max\"",
            ),
            (
                "codex",
                "codex -m a -c model=\"b\" --config model_reasoning_effort=low -c tools.x=1 --model=c -mz --search",
                p("d", "high"),
                "codex -c tools.x=1 --search -m d -c model_reasoning_effort=\"high\"",
            ),
            (
                "codex",
                "codex -c model_reasoning_effort=low",
                p("d", ""),
                "codex -c model_reasoning_effort=low -m d",
            ),
            (
                "codex",
                "codex -cmodel=b --config=model=c -c model_provider=x",
                p("d", ""),
                "codex -c model_provider=x -m d",
            ),
            ("shell", "zsh -l", p("b", "high"), "zsh -l"),
        ] {
            assert_eq!(line(kind, words, &pref), want, "{words}");
        }
    }

    #[test]
    fn what_a_command_line_says_is_read_as_it_is_written() {
        for (kind, words, want) in [
            ("claude", "claude", p("", "")),
            (
                "claude",
                "claude --model opus --effort=max",
                p("opus", "max"),
            ),
            (
                "claude",
                "claude --model=opus[1m] --model haiku",
                p("haiku", ""),
            ),
            (
                "codex",
                "codex -m a -c model_reasoning_effort=\"high\"",
                p("a", "high"),
            ),
            (
                "codex",
                "codex -ma --config=model_reasoning_effort=low -c tools.x=1",
                p("a", "low"),
            ),
            ("codex", "codex -cmodel='b' -c model_provider=x", p("b", "")),
        ] {
            let argv: Vec<String> = words.split(' ').map(String::from).collect();
            assert_eq!(read(&argv, kind), want, "{words}");
        }
        // (what is given is what is read)
        let given = given(
            vec!["codex".into(), "-m".into(), "z".into()],
            "codex",
            &p("a", "max"),
        );
        assert_eq!(read(&given, "codex"), p("a", "max"));
    }

    #[test]
    fn projects_made_one_are_shown_as_one() {
        // (with what an earlier version kept for Cursor, which is not shown)
        let cfg = json!({"prefs": {"all": {"claude": {"model": "opus"}, "cursor": {"model": "z"}}, "projects": {
            "m1": {"claude": {"effort": "max"}, "cursor": {"model": "z"}},
            "m2": {"claude": {"model": "fable", "effort": "low"}, "words": "theirs", "folders": ["/w"]},
            "m3": {"words": "alone"},
        }, "spaces": {"w1": {"subs": {"when": "never"}, "words": ""}, "w9": {"words": "gone"}}}});
        let ids = |of: &[&str]| of.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(
            shown(
                &cfg,
                &[ids(&["m1", "m2"]), ids(&["m3"]), ids(&["m4"])],
                &ids(&["w1", "w2"])
            ),
            json!({"all": {"claude": {"model": "opus", "effort": ""}},
            "spaces": {"w1": {"subs": {"when": "never"}}},
            "projects": {
                "m1": {"claude": {"model": "fable", "effort": "max"}, "words": "theirs"},
                "m3": {"words": "alone"},
            }})
        );
    }

    #[test]
    fn only_a_name_goes_on_a_command_line() {
        for ok in [
            "opus",
            "claude-opus-5-6",
            "gpt-6.3-astra",
            "opus[1m]",
            "openai/gpt-6:free",
            "",
        ] {
            assert!(word_ok("model", ok), "{ok}");
        }
        for no in [
            "-m", "--model", "a b", "x\"", "a;b", "[1m]", "a\nb", "$(x)", "é",
        ] {
            assert!(!word_ok("model", no), "{no}");
        }
        assert!(
            word_ok("effort", "xhigh")
                && !word_ok("effort", "x-high")
                && !word_ok("effort", "High")
        );
        assert_eq!(
            Pref::of_json(&json!({"model": " opus ", "effort": 3})),
            p("opus", "")
        );
        assert_eq!(
            Pref::of_json(&json!({"model": "--resume", "effort": "low"})),
            p("", "low")
        );
    }

    #[test]
    fn the_nearest_word_holds_each_by_itself() {
        let cfg = json!({"prefs": {
            "all": {"claude": {"model": "opus", "effort": "high"}},
            "spaces": {"w1": {"claude": {"model": "haiku"}, "codex": {"model": "y", "effort": "low"}}},
            "projects": {"m1": {"claude": {"model": "fable"}}, "m2": {"claude": {"effort": "max"}, "codex": {"model": "x"}}},
        }});
        for (ids, space, kind, want) in [
            (&[][..], "", "claude", p("opus", "high")),
            (&["m1"], "", "claude", p("fable", "high")),
            (&["m1", "m2"], "", "claude", p("fable", "max")),
            (&["m2"], "", "codex", p("x", "")),
            (&[], "w1", "claude", p("haiku", "high")),
            (&["m2"], "w1", "claude", p("haiku", "max")),
            (&["m2"], "w1", "codex", p("x", "low")),
            (&["m9"], "w9", "claude", p("opus", "high")),
        ] {
            let ids: Vec<String> = ids.iter().map(|x| x.to_string()).collect();
            assert_eq!(
                Near::by_ids(&cfg, &ids, space).pref(kind),
                want,
                "{ids:?} {space} {kind}"
            );
        }
        let none = json!({});
        assert_eq!(
            Near::by_ids(&none, &["m2".into()], "w1").pref("codex"),
            p("", "")
        );
    }

    const TOML: &str = "# mine\nmodel = \"gpt-6.2-astra\"  # pinned\nnotify = [\n  \"a\", # ]\n  \"b\",\n]\nintro = \"\"\"\n[not a table]\nmodel = \"no\"\n\"\"\"\napproval_policy = 'never'\n\n# the server\n[mcp_servers.x]\nmodel = \"theirs\"\n";

    #[test]
    fn codex_s_settings_change_by_the_one_word() {
        assert_eq!(toml_get(TOML, "model").as_deref(), Some("gpt-6.2-astra"));
        assert_eq!(toml_get(TOML, "approval_policy").as_deref(), Some("never"));
        assert_eq!(toml_get(TOML, "model_reasoning_effort"), None);
        assert_eq!(
            toml_set(TOML, "model", "gpt-6.3-astra").unwrap(),
            TOML.replacen("gpt-6.2-astra", "gpt-6.3-astra", 1)
        );
        // (a new one stands with the top's own, not in a table below)
        assert_eq!(
            toml_set(TOML, "model_reasoning_effort", "max").unwrap(),
            TOML.replacen(
                "approval_policy = 'never'\n",
                "approval_policy = 'never'\nmodel_reasoning_effort = \"max\"\n",
                1
            )
        );
        assert_eq!(toml_set("", "model", "a").unwrap(), "model = \"a\"\n");
        assert_eq!(
            toml_set("x = 1", "model", "a").unwrap(),
            "x = 1\nmodel = \"a\"\n"
        );
        assert_eq!(
            toml_set("[t]\nmodel = \"b\"\n", "model", "a").unwrap(),
            "model = \"a\"\n[t]\nmodel = \"b\"\n"
        );
        assert_eq!(
            toml_set("\"model\" = 'b'\r\nx = 2\r\n", "model", "a").unwrap(),
            "\"model\" = \"a\"\r\nx = 2\r\n"
        );
        // (a name with quotes in it is another name)
        let odd = "'\"model\"' = \"theirs\"\n";
        assert_eq!(
            toml_set(odd, "model", "a").unwrap(),
            format!("{odd}model = \"a\"\n")
        );
        for no in [
            "model = \"a\"\nmodel = \"b\"\n",
            "model = 3\n",
            "model = \"\"\"a\"\"\"\n",
            "model = \"a\\\"b\"\n",
            "x = \"never closed\nmodel = \"a\"\n",
            "x = [ 1,\n",
            "\"mod\\u0065l\" = \"a\"\n",
        ] {
            assert_eq!(toml_set(no, "model", "c"), None, "{no}");
        }
    }

    #[test]
    fn the_agents_own_files_keep_the_rest_and_a_link_stays_one() {
        let dir = std::env::temp_dir().join(format!("sturnus-prefs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let at = |n: &str| dir.join(n).to_string_lossy().into_owned();
        std::fs::write(at("real.toml"), TOML).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(at("real.toml"), std::fs::Permissions::from_mode(0o600)).unwrap();
        std::os::unix::fs::symlink(at("real.toml"), at("config.toml")).unwrap();
        codex_put(&at("config.toml"), &p("gpt-6.3-astra", "xhigh")).unwrap();
        assert_eq!(codex_own(&at("config.toml")), p("gpt-6.3-astra", "xhigh"));
        assert!(
            std::fs::symlink_metadata(at("config.toml"))
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            std::fs::metadata(at("real.toml"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        assert!(
            std::fs::read_to_string(at("real.toml"))
                .unwrap()
                .contains("[mcp_servers.x]\nmodel = \"theirs\"")
        );

        let s = at("settings.json");
        claude_put(&s, "opus").unwrap(); // (none there yet)
        std::fs::write(&s, "{\"hooks\": {\"Stop\": []}, \"model\": \"fable\", \"modelSettings\": {\"claude-opus-5-6\": {\"effortLevel\": \"xhigh\"}}}").unwrap();
        assert_eq!(claude_own(&s), p("fable", ""));
        claude_put(&s, "claude-opus-5-6").unwrap();
        assert_eq!(claude_own(&s), p("claude-opus-5-6", "xhigh"));
        assert_eq!(
            sturnus_base::get(Path::new(&s))
                .unwrap()
                .as_object()
                .unwrap()
                .keys()
                .collect::<Vec<_>>(),
            ["hooks", "model", "modelSettings"]
        );
        std::fs::write(&s, "{ not json").unwrap();
        assert!(claude_put(&s, "opus").is_err());
        assert_eq!(std::fs::read_to_string(&s).unwrap(), "{ not json");
        // (a file that begins with a mark: no second `model` over the first)
        let b = at("marked.toml");
        std::fs::write(&b, "\u{feff}model = \"a\"\nx = 1\n").unwrap();
        assert_eq!(codex_own(&b), p("a", ""));
        codex_put(&b, &p("b", "")).unwrap();
        assert_eq!(
            std::fs::read_to_string(&b).unwrap(),
            "\u{feff}model = \"b\"\nx = 1\n"
        );
        // (a link that leads nowhere stays one, and nothing is made in its place)
        std::os::unix::fs::symlink(at("none.toml"), at("away.toml")).unwrap();
        assert!(codex_put(&at("away.toml"), &p("b", "")).is_err());
        assert!(
            std::fs::symlink_metadata(at("away.toml"))
                .unwrap()
                .is_symlink()
        );
        // (a pipe is not waited on, and not replaced)
        let pipe = std::ffi::CString::new(at("pipe.toml")).unwrap();
        // SAFETY: a path of the test's own, as a C string.
        assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o600) }, 0);
        assert!(codex_put(&at("pipe.toml"), &p("b", "")).is_err());
        assert!(!std::fs::metadata(at("pipe.toml")).unwrap().is_file());
        // (nothing is left beside them)
        let left = |f: std::fs::DirEntry| f.file_name().to_string_lossy().contains("sturnus-");
        assert!(!std::fs::read_dir(&dir).unwrap().flatten().any(left));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_file_something_else_writes_meanwhile_is_read_again() {
        let file = std::env::temp_dir().join(format!("sturnus-meanwhile-{}", std::process::id()));
        let file = file.to_string_lossy().into_owned();
        std::fs::write(&file, "0").unwrap();
        // (written over once between its reading and its putting back: the change is made to what stands there then)
        let n = std::cell::Cell::new(0);
        let once = |was: Option<&str>| {
            let was = was.unwrap_or("").to_string();
            if n.replace(n.get() + 1) == 0 {
                std::fs::write(&file, "theirs")?;
            }
            Ok(Some(was + "+ours"))
        };
        put_unchanged(&file, once).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "theirs+ours");
        // (every time: left as it is, and said)
        let each = |_: Option<&str>| {
            std::fs::write(&file, n.replace(n.get() + 1).to_string())?;
            Ok(Some("ours".to_string()))
        };
        assert!(put_unchanged(&file, each).is_err());
        assert_ne!(std::fs::read_to_string(&file).unwrap(), "ours");
        // (gone meanwhile: whoever took it away is not gone against)
        let gone = |_: Option<&str>| {
            let _ = std::fs::remove_file(&file);
            Ok(Some("ours".to_string()))
        };
        assert!(put_unchanged(&file, gone).is_err() && !py::exists(&file));
    }

    #[test]
    fn a_project_s_words_are_found_by_its_folders() {
        let cfg = json!({"prefs": {"all": {"words": "be brief"}, "projects": {
            "m1": {"words": "one", "folders": ["/w/one", "/w/old"]},
            "m2": {"words": "inner", "folders": ["/w/one/inner"]},
            "m3": {"claude": {"model": "opus"}},
        }}});
        let of = |places: &[&str]| Near::by_places(&cfg, "", "", places).words().project;
        let nowhere = Near::by_places(&cfg, "", "", &[]).words();
        assert_eq!(
            (nowhere.all.as_str(), nowhere.project.as_str()),
            ("be brief", "")
        );
        assert_eq!(of(&["/w/one/src"]), "one");
        assert_eq!(of(&["/w/old"]), "one");
        assert_eq!(of(&["/w/one/inner/x"]), "inner");
        assert_eq!(of(&["/w", "/w/one"]), "one");
        assert_eq!(of(&["/w/oneself"]), "");
        // (a project the deck has a session under says it, whatever folder that is in)
        let of = |id: &str| Near::by_places(&cfg, id, "", &["/w/one"]).words().project;
        assert_eq!(
            (of("m2"), of("m3"), of("m-none")),
            ("inner".into(), String::new(), String::new())
        );
    }

    #[test]
    fn the_services_a_material_lies_with_are_counted_by_projects() {
        let of = |links: &[&str]| -> Value {
            let all: Vec<Value> = links
                .iter()
                .map(|l| json!({"link": l, "what": "x"}))
                .collect();
            json!({"folders": ["/w"], "material": all})
        };
        let (doc, folder) = (
            "https://docs.google.com/document/d/1",
            "https://drive.google.com/drive/folders/1",
        );
        let cfg = json!({"prefs": {"projects": {
            "m1": of(&[doc, folder, "https://example.com/a"]),
            "m2": of(&[folder, "https://www.notion.so/a"]),
            "m3": of(&["https://example.com/a"]),
            "m4": {"words": "no material"},
        }}});
        let mut got = services(&cfg);
        got.sort_unstable();
        assert_eq!(got, [("google drive", 2), ("notion", 1)]);
        assert!(services(&json!({})).is_empty());
    }

    #[test]
    fn the_words_are_text_and_not_too_many() {
        assert_eq!(clean_words("  a\r\nb\u{7}\u{1b}[2m \n").unwrap(), "a\nb[2m");
        assert_eq!(
            clean_words(&"字".repeat(WORDS_MOST))
                .unwrap()
                .chars()
                .count(),
            WORDS_MOST
        );
        assert_eq!(
            clean_words(&"x".repeat(WORDS_MOST + 1)),
            Err(WORDS_MOST + 1)
        );
    }
}
