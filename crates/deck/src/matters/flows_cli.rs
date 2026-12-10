//! `amail workflow …`: the workflows a team can follow, read straight from their files (new in 0.45.2). For a
//! session that is asked which there are, that writes one for the person, that checks one it wrote, or that removes
//! one and puts it back (new in 0.49: moved aside into `.removed`, never deleted; never one the program ships). Nothing
//! here starts a team: `amail team start` asks the deck for one (`team_cli`).

use serde_json::{Map, Value};
use sturnus_base::{paths, py};
use sturnus_teams::flows::{self, Files};

pub const USAGE: &str = "usage: amail workflow [list] [--removed] [--repo DIR]
       amail workflow show NAME [--repo DIR]
       amail workflow check NAME|FILE [--repo DIR]
       amail workflow new NAME [--from NAME] [--project] [--repo DIR]
       amail workflow remove NAME [--project] [--repo DIR]
       amail workflow restore NAME [--project] [--repo DIR]
A workflow is one file that says how a team works: its steps' skills, the model and tools of each step's agent,
rules told to every step, the inputs it asks for. The program ships some; the person's own are in
~/.config/sturnus/teams, a project's in .sturnus/teams of its repository. remove moves one of the person's own (or,
with --project, of this repository's) into workflows/.removed beside it, with the time in its name; restore puts the
newest removed one of that name back, never over a file that is there; list --removed lists them. What the program
ships is never removed. A team is put on it on the matter's team page, or with amail team start.";

/// What `amail help` says of it, after the mailbox's own commands.
pub const HELP_MORE: &str = "
Teams (a goal done by several sessions at once, each agent a session of its own, in a worktree of its own):
  amail workflow [list] / show NAME / check NAME|FILE / new NAME [--from NAME] [--project]
                              the workflows a team can follow: each one file that holds its steps' instructions,
                              each step's model and tools, its rules and what it asks for, used again and again.
                              `new` copies one to make your own, `check` says whether a file is right
  amail workflow remove NAME [--project] / restore NAME [--project] / list --removed
                              a workflow moved aside into .removed (never deleted, never one the program ships),
                              the newest removed one put back, the removed ones listed";

/// The files as this machine has them: the person's own beside the settings, the program's beside the program.
pub fn files() -> Files {
    Files {
        own: py::pjoin(&py::dirname(&paths::conf().to_string_lossy()), "teams"),
        here: crate::app_dir().to_string_lossy().into_owned(),
    }
}

/// The main checkout of the repository DIR is in ('' when it is in none): where a project's `.sturnus/teams` is.
pub fn repo_of(dir: &str) -> String {
    let (code, said) = sturnus_teams::git(
        dir,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    );
    let common = said.trim();
    if code != 0 || !common.starts_with('/') {
        return String::new();
    }
    match common.strip_suffix("/.git") {
        Some(top) if !top.is_empty() => top.to_string(),
        _ => String::new(), // (a bare repository has no checkout to keep them in)
    }
}

fn opt<'a>(a: &'a [String], k: &str) -> Option<&'a str> {
    a.iter()
        .position(|x| x == k)
        .and_then(|i| a.get(i + 1))
        .map(String::as_str)
}

/// The words of A that are neither a flag nor a flag's value.
fn words<'a>(a: &'a [String], with_value: &[&str], alone: &[&str]) -> Vec<&'a str> {
    let mut out = vec![];
    let mut i = 0;
    while i < a.len() {
        let x = a[i].as_str();
        if with_value.contains(&x) {
            i += 2;
        } else {
            if !alone.contains(&x) {
                out.push(x);
            }
            i += 1;
        }
    }
    out
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// The moment T by this machine's clock, to the minute.
pub(crate) fn when(t: f64) -> String {
    let d = py::localtime(t);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        d.year, d.mon, d.mday, d.hour, d.min
    )
}

fn list(v: &Value, k: &str) -> Vec<String> {
    v.get(k)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect()
}

/// How a step's agent is started, in words.
fn how_words(h: &Value) -> String {
    let mut out = vec![];
    for (k, label) in [
        ("model", "model"),
        ("effort", "effort"),
        ("mode", "permission mode"),
    ] {
        if !text(h, k).is_empty() {
            out.push(format!("{label} {}", text(h, k)));
        }
    }
    for (k, label) in [("allow", "allowed"), ("deny", "denied")] {
        let l = list(h, k);
        if !l.is_empty() {
            out.push(format!("{label}: {}", l.join(", ")));
        }
    }
    out.join("; ")
}

fn limits(c: &Value) -> String {
    let n = |k: &str| c.get(k).and_then(Value::as_i64).unwrap_or(0);
    format!(
        "at most {} pieces, {} tries a piece, {} round(s) of fixes, up to {} agents",
        n("max_pieces"),
        n("tries"),
        n("rounds"),
        n("n_max")
    )
}

fn name_of(c: &Value) -> String {
    let (zh, en) = (text(c, "name"), text(c, "name_en"));
    match (zh.is_empty(), en.is_empty()) {
        (false, false) if zh != en => format!("{en} ({zh})"),
        (true, false) => en.to_string(),
        _ => zh.to_string(),
    }
}

fn steps_of(c: &Value) -> Vec<(String, String)> {
    c.get("steps")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .map(|(k, h)| (k.clone(), how_words(h)))
        .filter(|(_, w)| !w.is_empty())
        .collect()
}

/// A name a new workflow file may have.
fn a_name(name: &str) -> bool {
    let mut cs = name.chars();
    cs.next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && name.len() <= 40
        && cs.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

/// `amail workflow ARGS`, over FILES, run in the folder CWD: what it prints, and the code to end with.
pub fn run(files: &Files, cwd: &str, args: &[String]) -> (String, i32) {
    let fail = |msg: String| (format!("amail: {msg}"), 2);
    let what = args.first().map(String::as_str).unwrap_or("list");
    if matches!(what, "help" | "-h" | "--help") {
        return (USAGE.to_string(), 0);
    }
    let a = if args.is_empty() { args } else { &args[1..] };
    let repo = match opt(args, "--repo") {
        Some(d) => {
            let d = py::realpath(&py::expanduser(d));
            let top = repo_of(&d);
            if top.is_empty() { d } else { top }
        }
        None => repo_of(cwd),
    };
    match what {
        "list" | "--repo" | "--removed" if args.iter().any(|x| x == "--removed") => {
            let mut out = vec![];
            for (project, layer) in [(false, "own"), (true, "project")] {
                if project && repo.is_empty() {
                    continue;
                }
                match files.removed(&repo, project) {
                    Ok(all) => {
                        for r in all {
                            out.push(format!(
                                "{}  {:8}  removed {}  {}",
                                r.name,
                                layer,
                                when(r.at),
                                r.file
                            ));
                        }
                    }
                    Err(shut) => out.push(format!(
                        "({layer}: its folder of removed workflows {})",
                        match shut {
                            sturnus_teams::inrepo::Shut::Link =>
                                "is a link, or lies under one: not read",
                            _ => "cannot be read",
                        }
                    )),
                }
            }
            if out.is_empty() {
                return ("(no workflow was removed here)".into(), 0);
            }
            out.push(
                "(amail workflow restore NAME [--project]: the newest removed one of that name put back)".into(),
            );
            (out.join("\n"), 0)
        }
        "remove" | "restore" => {
            let [name] = words(a, &["--repo"], &["--project"])[..] else {
                return fail(format!("workflow {what} NAME [--project]"));
            };
            let project = a.iter().any(|x| x == "--project");
            if project && repo.is_empty() {
                return fail(format!(
                    "workflow {what} --project: this folder is in no repository"
                ));
            }
            let done = if what == "remove" {
                files.remove(&repo, project, name, sturnus_base::now())
            } else {
                files.restore(&repo, project, name)
            };
            match done {
                Ok(path) if what == "remove" => {
                    // (of the person's own: the shipped one of that name, if there is one, is what a team gets now)
                    let now_used = (!project)
                        .then(|| files.workflow_in(&repo, "", name))
                        .flatten()
                        .map(|w| {
                            format!(
                                " A team asking for \"{name}\" by its name now gets the {} one.",
                                text(&Value::Object(w), "_from")
                            )
                        })
                        .unwrap_or_default();
                    (
                        format!(
                            "removed: moved to {path}.{now_used} `amail workflow restore {name}{}` puts it back.",
                            if project { " --project" } else { "" }
                        ),
                        0,
                    )
                }
                Ok(path) => (
                    format!(
                        "put back: {path}. `amail workflow check {name}` says whether it is right."
                    ),
                    0,
                ),
                Err(why) => (format!("amail: {why}"), 1),
            }
        }
        "list" | "--repo" => {
            let cards = files.workflows_at(&repo);
            if cards.is_empty() {
                return ("(no workflow is installed here)".into(), 0);
            }
            let wide = cards
                .iter()
                .map(|c| text(c, "id").chars().count())
                .max()
                .unwrap_or(0);
            let mut out = vec![];
            for c in &cards {
                let faults = list(c, "faults");
                let steps = steps_of(c)
                    .into_iter()
                    .map(|(k, w)| format!("{k}: {w}"))
                    .collect::<Vec<_>>()
                    .join(" | ");
                let sets = if let Some(f) = faults.first() {
                    format!("NOT RIGHT: {f}")
                } else if steps.is_empty() {
                    limits(c)
                } else {
                    steps
                };
                out.push(format!(
                    "{:wide$}  {:8}  {}  [{}]",
                    text(c, "id"),
                    text(c, "from"),
                    name_of(c),
                    sets
                ));
            }
            out.push("(amail workflow show NAME: what one settles and asks for)".into());
            (out.join("\n"), 0)
        }
        "show" => {
            let [name] = words(a, &["--repo"], &[])[..] else {
                return fail("workflow show NAME".into());
            };
            let Some(w) = files.workflow_at(&repo, name) else {
                return (
                    format!("amail: no workflow \"{name}\" here (amail workflow list)"),
                    1,
                );
            };
            let c = files.card_of(name, &w);
            let mut out = vec![format!("{name}  {}", name_of(&c))];
            for k in ["about_en", "about"] {
                if !text(&c, k).is_empty() {
                    out.push(format!("  {}", text(&c, k)));
                    break;
                }
            }
            out.push(format!(
                "  file: {} ({})",
                text(&Value::Object(w.clone()), "_file"),
                text(&c, "from")
            ));
            if text(&c, "from") == "project" {
                // (a project's is used when it is picked as the project's, never for its name alone)
                let other = files
                    .workflow_in(&repo, "", name)
                    .map_or_else(String::new, |o| {
                        format!(
                            "; there is a {} one of the same name too",
                            text(&Value::Object(o), "_from")
                        )
                    });
                out.push(format!(
                    "  this project's own: a team is given it when it is picked as the project's on the page{other}"
                ));
            }
            out.push("  steps:".into());
            for step in flows::STEPS {
                let skill = w
                    .get("skills")
                    .and_then(|s| s.get(step))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let at = files
                    .skill_file(&w, step)
                    .unwrap_or_else(|| "NOT FOUND".into());
                out.push(format!("    {step:6} {skill}  ({at})"));
            }
            let steps = steps_of(&c);
            if steps.is_empty() {
                out.push("  agents: started as any session is (the settings' launch words)".into());
            } else {
                out.push("  agents:".into());
                out.extend(steps.into_iter().map(|(k, w)| format!("    {k:6} {w}")));
            }
            out.push(format!("  limits: {}", limits(&c)));
            let rules = list(&c, "rules");
            if rules.is_empty() {
                out.push("  rules: none".into());
            } else {
                out.push("  rules (told to the agent of every step):".into());
                out.extend(rules.into_iter().map(|r| format!("    - {r}")));
            }
            let inputs = c
                .get("inputs")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if inputs.is_empty() {
                out.push(
                    "  inputs: none (a goal, a head count and a check, as every team has)".into(),
                );
            } else {
                out.push(
                    "  inputs (asked for with the goal; each is a blank {{name}} in the skills):"
                        .into(),
                );
                for i in &inputs {
                    let label = [text(i, "label_en"), text(i, "label")]
                        .into_iter()
                        .find(|l| !l.is_empty())
                        .unwrap_or("");
                    out.push(format!(
                        "    {}{}{}{}",
                        text(i, "name"),
                        if i.get("required").and_then(Value::as_bool).unwrap_or(false) {
                            " (needed)"
                        } else {
                            ""
                        },
                        if label.is_empty() {
                            String::new()
                        } else {
                            format!(": {label}")
                        },
                        if text(i, "default").is_empty() {
                            String::new()
                        } else {
                            format!(" [default: {}]", text(i, "default"))
                        },
                    ));
                }
            }
            let defaults = c.get("defaults").cloned().unwrap_or(Value::Null);
            if defaults.as_object().is_some_and(|d| !d.is_empty()) {
                out.push(format!("  offers: {defaults}"));
            }
            let faults = list(&c, "faults");
            if !faults.is_empty() {
                out.push("  NOT RIGHT (a team cannot be put on it):".into());
                out.extend(faults.into_iter().map(|f| format!("    - {f}")));
            }
            (out.join("\n"), 0)
        }
        "check" => {
            let [name] = words(a, &["--repo"], &[])[..] else {
                return fail("workflow check NAME|FILE".into());
            };
            let (w, label): (Option<Map<String, Value>>, String) =
                if name.contains('/') || name.ends_with(".json") {
                    // (a file anywhere: judged as the project's where it lies in the project's folder, else as the
                    // person's own would be)
                    let path = py::realpath(&py::pjoin(cwd, &py::expanduser(name)));
                    let project = !repo.is_empty()
                        && path.starts_with(&format!("{repo}/.sturnus/teams/workflows/"));
                    let w = std::fs::read_to_string(&path)
                        .ok()
                        .and_then(|t| sturnus_teams::py::loads(&t).ok());
                    let w = match w {
                        Some(Value::Object(mut w)) => {
                            w.insert(
                                "_from".into(),
                                Value::String(if project { "project" } else { "own" }.into()),
                            );
                            w.insert("_repo".into(), Value::String(repo.clone()));
                            Some(w)
                        }
                        _ => None,
                    };
                    (w, path)
                } else {
                    (files.workflow_at(&repo, name), name.to_string())
                };
            let Some(w) = w else {
                return (
                    format!(
                        "amail: {label}: not a workflow that can be read (a JSON object with \"skills\")"
                    ),
                    1,
                );
            };
            let mut faults = vec![];
            if !w.get("skills").is_some_and(Value::is_object) {
                faults.push(
                    "skills is not an object (plan, piece, back, accept: a skill file each)"
                        .to_string(),
                );
            }
            faults.extend(list(&files.card_of(name, &w), "faults"));
            if faults.is_empty() {
                (format!("{label}: right"), 0)
            } else {
                (
                    format!(
                        "{label}: not right\n{}",
                        faults
                            .iter()
                            .map(|f| format!("  - {f}"))
                            .collect::<Vec<_>>()
                            .join("\n")
                    ),
                    1,
                )
            }
        }
        "new" => {
            let [name] = words(a, &["--repo", "--from"], &["--project"])[..] else {
                return fail("workflow new NAME [--from NAME] [--project]".into());
            };
            if !a_name(name) {
                return fail(
                    "workflow new: a name is small letters, digits, _ and -, 40 at most".into(),
                );
            }
            let from = opt(a, "--from").unwrap_or("build");
            let Some(src) = files.workflow_at(&repo, from) else {
                return (
                    format!("amail: no workflow \"{from}\" to copy (amail workflow list)"),
                    1,
                );
            };
            let project = a.iter().any(|x| x == "--project");
            if project && repo.is_empty() {
                return fail("workflow new --project: this folder is in no repository".into());
            }
            let base = if project {
                py::pjoin(&py::pjoin(&repo, ".sturnus"), "teams")
            } else {
                files.own.clone()
            };
            let dir = py::pjoin(&base, "workflows");
            let file = py::pjoin(&dir, &format!("{name}.json"));
            let link =
                |p: &str| std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink());
            if project {
                // (in a repository nothing is written through a link: what a clone brings may point anywhere)
                let up = py::pjoin(&repo, ".sturnus");
                if let Some(p) = [&up, &base, &dir].into_iter().find(|p| link(p)) {
                    return (
                        format!("amail: {p} is a link: nothing is written through it"),
                        1,
                    );
                }
            }
            if std::fs::symlink_metadata(&file).is_ok() {
                return (format!("amail: {file} is there already"), 1);
            }
            // (made new or not at all: never an existing file, nor what a link of that name points to)
            let made = std::fs::create_dir_all(&dir)
                .and_then(|()| std::fs::read(text(&Value::Object(src.clone()), "_file")))
                .and_then(|bytes| {
                    use std::io::Write;
                    std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&file)
                        .and_then(|mut f| f.write_all(&bytes))
                });
            if let Err(e) = made {
                return (format!("amail: it could not be written: {e}"), 1);
            }
            (
                format!(
                    "{file}\na copy of \"{from}\": change its name, its rules, its steps' agents and inputs, and put skill files of its own in {}/skills where a step is to be told something else. `amail workflow check {name}` says whether it is right; the person picks it under Workflow when they put a team on a matter.",
                    base
                ),
                0,
            )
        }
        _ => (USAGE.to_string(), 2),
    }
}

/// `amail workflow …` as a program: prints, and gives the code to end with.
pub fn program(args: &[String]) -> i32 {
    let cwd = std::env::current_dir()
        .map(|d| d.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (said, code) = run(&files(), &cwd, args);
    if !said.is_empty() {
        if code == 0 {
            println!("{said}");
        } else {
            eprintln!("{said}");
        }
    }
    code
}
