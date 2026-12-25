//! Who used which tool: from the steps the record keeps of every conversation (`said`, a line a step: the agent's
//! tool and the beginning of what it was given). A command counts for the tool whose own file it started, by the
//! file's path (`calls`, `shell`): not by a name alone, which another project's program may have too, and not where the
//! path is only spoken of. What the record does not say is left out: this may be less than all, not more.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use sturnus_store::Book;

use crate::calls;
use crate::list::{self, Kind, Tool};
use crate::shell::Did;

/// One step that used a tool.
#[derive(Clone, Debug, PartialEq)]
pub struct Use {
    pub kept: String,
    pub seg: i64,
    pub at: f64,
    /// the step as the record has it
    pub step: String,
    /// what of the tool was used, each once: a program of it by name, `read` its instructions; none: itself
    pub what: Vec<String>,
    /// which it is of the steps alike in the same second of the same conversation, and how many those are
    pub nth: (usize, usize),
}

/// Characters the record keeps of what a step was given (`sturnus_transcripts::items`): Claude Code's, Codex's.
const KEPT: (usize, usize) = (120, 160);

/// The tools as they are looked for in a step.
pub struct Known {
    home: String,
    skills: HashMap<String, usize>,
    /// the folder of each skill, and the file of each script, by every path it is known to have
    folders: HashMap<String, usize>,
    scripts: HashMap<String, usize>,
    /// a skill's programs, by the skill's place
    files: HashMap<usize, Vec<String>>,
    /// (a plugin's name without its market, its place), the longer names first
    plugins: Vec<(String, usize)>,
    /// (what the names of a connection's tools begin with, its place), the longer first
    links: Vec<(String, usize)>,
    /// the last names of those paths that do not say what they are (`skills`, `scripts`)
    odd: Vec<String>,
    /// where a path that is none of these leads
    leads: Mutex<HashMap<String, Option<String>>>,
}

fn led(path: &str) -> Option<String> {
    std::fs::canonicalize(path)
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
}

/// Whether TEXT names what most tools lie in.
fn says(text: &str) -> bool {
    text.contains("skills") || text.contains("scripts")
}

/// STEP as the record writes it: the agent's tool, and what that was given.
fn parts(step: &str) -> Option<(&str, &str)> {
    let (by, given) = step.split_once('(')?;
    Some((by, given.strip_suffix(')').unwrap_or(given)))
}

impl Known {
    /// TOOLS, for commands of someone whose home is HOME.
    pub fn of(tools: &[Tool], home: &str) -> Known {
        let mut k = Known {
            home: home.to_string(),
            skills: HashMap::new(),
            folders: HashMap::new(),
            scripts: HashMap::new(),
            files: HashMap::new(),
            plugins: Vec::new(),
            links: Vec::new(),
            odd: Vec::new(),
            leads: Mutex::default(),
        };
        for (i, t) in tools.iter().enumerate() {
            let paths = t
                .places
                .iter()
                .flat_map(|p| [Some(p.path.clone()), led(&p.path)].into_iter().flatten());
            match t.kind {
                Kind::Skill => {
                    k.skills.insert(t.name.clone(), i);
                    k.files.insert(i, t.files.clone());
                    k.folders.extend(paths.map(|p| (p, i)));
                }
                Kind::Script => k.scripts.extend(paths.map(|p| (p, i))),
                Kind::Plugin => {
                    let name = t.name.split_once('@').map_or(&*t.name, |(n, _)| n);
                    k.plugins.push((name.to_string(), i));
                }
                Kind::Connector => {
                    let calls = t.ways.iter().flat_map(|w| &w.calls);
                    k.links.extend(calls.map(|c| (c.clone(), i)));
                }
            }
        }
        k.plugins.sort_by_key(|(n, _)| std::cmp::Reverse(n.len()));
        k.links.sort_by_key(|(n, _)| std::cmp::Reverse(n.len()));
        let odd = k.folders.keys().chain(k.scripts.keys());
        k.odd = odd
            .filter(|p| !says(p))
            .filter_map(|p| p.rsplit('/').next().filter(|n| !n.is_empty()))
            .map(str::to_string)
            .collect();
        k.odd.sort();
        k.odd.dedup();
        k
    }

    fn plugin(&self, name: &str) -> Option<usize> {
        self.plugins
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, i)| *i)
    }

    /// The tool whose file PATH is.
    fn at(&self, path: &str) -> Option<usize> {
        self.scripts.get(path).copied().or_else(|| {
            Path::new(path)
                .ancestors()
                .skip(1)
                .find_map(|a| self.folders.get(a.to_str()?).copied())
        })
    }

    /// The same, by where PATH leads when it is none of those known.
    fn whose(&self, path: &str) -> Option<usize> {
        self.at(path).or_else(|| {
            let mut leads = self.leads.lock().unwrap_or_else(|e| e.into_inner());
            let to = leads.entry(path.to_string()).or_insert_with(|| led(path));
            to.as_deref().and_then(|to| self.at(to))
        })
    }

    /// The skill whose own instructions the file PATH is, not another's that lie within its folder.
    fn instructs(&self, path: &str) -> Option<usize> {
        let of = |p: &str| self.folders.get(p.strip_suffix("/SKILL.md")?).copied();
        let i = self.whose(path)?;
        (of(path).or_else(|| of(&led(path)?)) == Some(i)).then_some(i)
    }

    /// Whether STEP is worth a closer look: it names what a tool of these is called by or lies in.
    pub fn may(&self, step: &str) -> bool {
        step.starts_with("Skill(")
            || step.starts_with("mcp__plugin_")
            || (!self.links.is_empty() && step.contains("mcp__"))
            || says(step)
            || self.odd.iter().any(|n| step.contains(&**n))
    }

    /// The tool that a call by the name BY, given GIVEN, is a call of, with what of it; None where the call is no
    /// tool's own (a command may still start one).
    fn called<'a>(&self, by: &'a str, given: &'a str) -> Option<(usize, &'a str)> {
        if by == "Skill" {
            let name = given.trim();
            return match name.split_once(':') {
                None => self.skills.get(name).map(|i| (*i, "")),
                Some((group, one)) => self.plugin(group).map(|i| (i, one)).or_else(|| {
                    let i = self
                        .skills
                        .get(one)
                        .filter(|_| group == "anthropic-skills")?;
                    Some((*i, ""))
                }),
            };
        }
        let Some(rest) = by.strip_prefix("mcp__plugin_") else {
            return self.linked(by);
        };
        let of = |n: &str| rest.strip_prefix(n).is_some_and(|r| r.starts_with('_'));
        let (_, i) = self.plugins.iter().find(|(n, _)| of(n))?;
        Some((*i, rest.rsplit_once("__").map_or("", |(_, tool)| tool)))
    }

    /// The connection whose tool is called by the name BY, with the tool's own name.
    fn linked<'a>(&self, by: &'a str) -> Option<(usize, &'a str)> {
        let of = |(begins, i): &(String, usize)| Some((*i, by.strip_prefix(&**begins)?));
        self.links
            .iter()
            .find_map(of)
            .filter(|(_, n)| !n.is_empty())
    }

    /// The tool whose program was started, by DID, with the program's name.
    fn ran<'a>(&self, did: &'a Did) -> Option<(usize, &'a str)> {
        let Did::Ran(path) = did else { return None };
        let name = path.rsplit('/').next().unwrap_or_default();
        // (its tests are run by who works on it)
        if !list::program(name) || name.starts_with("test_") {
            return None;
        }
        self.whose(path).map(|i| (i, name))
    }

    /// The tools STEP used, each with what of it.
    pub fn used(&self, step: &str) -> Vec<(usize, Vec<String>)> {
        let Some((by, given)) = parts(step) else {
            return Vec::new();
        };
        let mut out: Vec<(usize, Vec<String>)> = Vec::new();
        let mut put = |i: usize, what: &str| {
            let at = out.iter().position(|(o, _)| *o == i).unwrap_or_else(|| {
                out.push((i, Vec::new()));
                out.len() - 1
            });
            if !what.is_empty() && !out[at].1.iter().any(|w| w == what) {
                out[at].1.push(what.to_string());
            }
        };
        if !calls::runs(by) {
            if let Some((i, what)) = self.called(by, given) {
                put(i, what);
            }
            return out;
        }
        let most = if by == "Bash" { KEPT.0 } else { KEPT.1 };
        let cut = given.chars().count() >= most;
        // (Codex calls the tools of its connections within its scripts)
        if given.contains("mcp__") {
            for name in calls::tools(by, given, cut) {
                if let Some((i, what)) = self.linked(&name) {
                    put(i, what);
                }
            }
        }
        for line in calls::did(by, given, &self.home, cut).lines {
            for d in &line.did {
                if let Some((i, name)) = self.ran(d) {
                    put(i, name);
                    continue;
                }
                match d {
                    // (a line the record has only the beginning of may end within the program's name, or before it,
                    // with the tool's folder named for it)
                    Did::Ran(path) if cut => {
                        if let Some((i, what)) = self.begun(path) {
                            put(i, what);
                        }
                    }
                    // (Codex reads a skill's instructions as any file. Claude Code loads them by the skill's name: a
                    // file it reads there is one that is being looked at, or worked on)
                    Did::Read(path) if by != "Bash" => {
                        if let Some(i) = self.instructs(path) {
                            put(i, "read");
                        }
                    }
                    _ => {}
                }
            }
        }
        out
    }

    /// The tool whose folder PATH is; or in whose folder it lies, with its only program whose name begins as PATH ends.
    fn begun(&self, path: &str) -> Option<(usize, &str)> {
        if let Some(i) = self.folders.get(path) {
            return Some((*i, ""));
        }
        let name = path.rsplit('/').next().filter(|n| !list::program(n))?;
        let i = self.at(path)?;
        let mut files = self.files.get(&i)?.iter().filter(|f| f.starts_with(name));
        match (files.next(), files.next()) {
            (Some(f), None) => Some((i, f)),
            _ => None,
        }
    }

    /// Whether the tool I failed in a call by the name BY, given GIVEN (all of it), that ended badly (BAD) or well: a
    /// command ends as its last part does, and that need not be the tool's. None where the end does not say it.
    pub fn failed(&self, i: usize, by: &str, given: &str, bad: bool) -> Option<bool> {
        if !calls::runs(by) {
            // (that a skill's instructions were loaded says nothing of the work done by them)
            return self
                .called(by, given)
                .is_some_and(|(of, _)| of == i && (bad || by != "Skill"))
                .then_some(bad);
        }
        let its = |d: &Did| self.ran(d).is_some_and(|(of, _)| of == i);
        // (of what a script ran beside it, or may have run, the end may be as well)
        let ran = calls::did(by, given, &self.home, false);
        let line = ran.lines.first().filter(|_| ran.alone)?;
        let told = if bad {
            line.blames(its)
        } else {
            line.clears(its)
        };
        told.then_some(bad)
    }
}

/// The steps since SINCE that used one of the tools KNOWN, by its place among them, the oldest first.
pub fn uses(book: &Book, known: &Known, since: f64) -> anyhow::Result<HashMap<usize, Vec<Use>>> {
    // (taken out first, and looked at once the record is let go: who writes to it is not kept waiting)
    let mut steps: Vec<(f64, String, i64, i64, String)> = Vec::new();
    book.read(|c| {
        let mut st = c.prepare(
            "SELECT text, at, kept, seg, n FROM said WHERE who = 'tool' AND at >= ? ORDER BY at",
        )?;
        let mut rows = st.query([since])?;
        while let Some(r) = rows.next()? {
            let step = r.get_ref(0)?.as_str().unwrap_or("");
            if known.may(step) {
                steps.push((r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, step.to_string()));
            }
        }
        Ok(())
    })?;
    steps.sort_by(|a, b| {
        a.0.total_cmp(&b.0)
            .then_with(|| (&a.1, a.2, a.3).cmp(&(&b.1, b.2, b.3)))
    });
    let mut alike: HashMap<(u64, &str, i64, &str), usize> = HashMap::new();
    let mut found = Vec::new();
    for (at, kept, seg, _, step) in &steps {
        let used = known.used(step);
        if used.is_empty() {
            continue;
        }
        let key = (at.to_bits(), &**kept, *seg, &**step);
        let n = alike.entry(key).or_default();
        found.push((key, *n, used));
        *n += 1;
    }
    let mut out: HashMap<usize, Vec<Use>> = HashMap::new();
    for (key, nth, used) in found {
        let (at, kept, seg, step) = key;
        for (i, what) in used {
            out.entry(i).or_default().push(Use {
                kept: kept.to_string(),
                seg,
                at: f64::from_bits(at),
                step: step.to_string(),
                what,
                nth: (nth, alike[&key]),
            });
        }
    }
    Ok(out)
}
