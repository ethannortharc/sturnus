//! The tools of this machine, as their files say: the skills of Claude Code and Codex, Claude Code's plugins, and the
//! scripts beside the person's own skills. Heads of files only, each a plain file no longer read than `HEAD`; nothing in
//! a folder that is shut (`paths::is_shut_real`); no place a tool says a key lies at.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::Value;
use sha1::{Digest, Sha1};
use sturnus_base::paths;

use crate::front::{self, Act, Front, Key};
use crate::links::{Stands, Way};

/// Bytes of a file's beginning that are read for what it says of itself.
pub const HEAD: u64 = 65536;
/// Bytes of a list the agents keep (plugins, settings, counts) that are read.
const LIST: u64 = 64 << 20;
/// Names within one folder taken at most; skills, of all their places together, and bytes of those that are read.
pub const MOST: usize = 500;
const SKILLS: usize = 1500;
const READ: u64 = 24 << 20;
/// Skills and commands of a plugin that are read, of all plugins together, and bytes of each.
const INSIDE: usize = 120;
const WITHIN: usize = 3000;
const LITTLE: u64 = 16384;
const FILES: usize = 20;
/// Skills whose files came within this many seconds of one another came together, and that many or more of them were
/// installed: nobody writes three in two minutes.
const TOGETHER: (f64, usize) = (120.0, 3);

/// Where the agents keep what is looked at.
#[derive(Clone, Debug)]
pub struct Places {
    pub home: PathBuf,
    pub claude: PathBuf,
    /// Claude Code's own notes, its counts of use among them (`~/.claude.json`)
    pub notes: PathBuf,
    pub codex: PathBuf,
    pub agents: PathBuf,
}

impl Places {
    /// On this machine, as the agents themselves are told (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`).
    pub fn real() -> Places {
        let env = |k: &str| {
            std::env::var_os(k)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let conf = env("CLAUDE_CONFIG_DIR");
        Places {
            home: paths::home(),
            notes: conf
                .clone()
                .unwrap_or_else(paths::home)
                .join(".claude.json"),
            claude: conf.unwrap_or_else(|| paths::user(".claude")),
            codex: env("CODEX_HOME").unwrap_or_else(|| paths::user(".codex")),
            agents: paths::user(".agents"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Skill,
    Plugin,
    Script,
    /// a service an agent is connected to (`links`)
    Connector,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Skill => "skill",
            Kind::Plugin => "plugin",
            Kind::Script => "script",
            Kind::Connector => "connector",
        }
    }
}

/// Where a tool lies for an agent ('' for whoever runs it): its place, and where that leads when it is a link.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub agent: &'static str,
    pub path: String,
    pub leads: String,
}

/// A skill or a command within a plugin.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inside {
    pub command: bool,
    pub name: String,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Tool {
    pub kind: Kind,
    /// what it goes by; for a script, the folder beside where two have its name
    pub name: String,
    /// that its file was not read: it cannot be, or there were too many before it. What it says is not known then
    pub unread: bool,
    /// for a script, what tells its place from any other of the name: by a name alone one would stand for another
    /// once the first is gone. For a connector, its name as an address can have it
    pub place: String,
    pub text: String,
    /// for a connector that is known by its name, what is kept there: in Chinese, in English
    pub about: Option<(&'static str, &'static str)>,
    /// whether it is the person's own, by its files
    pub own: bool,
    /// where it was installed from, as far as is known
    pub from: String,
    pub version: String,
    pub places: Vec<Place>,
    /// its own instructions (a `SKILL.md`; a script itself is not shown)
    pub doc: Option<PathBuf>,
    /// the programs it has, by name
    pub files: Vec<String>,
    pub keys: Vec<Key>,
    pub acts: Vec<Act>,
    pub inside: Vec<Inside>,
    pub mcp: bool,
    /// a plugin that is switched off
    pub off: bool,
    /// how each agent has the service, or how the servers of a plugin stand
    pub ways: Vec<Way>,
    /// projects whose material lies with the service
    pub needs: usize,
    /// Claude Code's own count: times, and when last
    pub count: Option<(u64, f64)>,
}

impl Tool {
    pub(crate) fn new(kind: Kind, name: &str) -> Tool {
        Tool {
            kind,
            name: name.to_string(),
            unread: false,
            place: String::new(),
            text: String::new(),
            about: None,
            own: false,
            from: String::new(),
            version: String::new(),
            places: Vec::new(),
            doc: None,
            files: Vec::new(),
            keys: Vec::new(),
            acts: Vec::new(),
            inside: Vec::new(),
            mcp: false,
            off: false,
            ways: Vec::new(),
            needs: 0,
            count: None,
        }
    }

    pub fn id(&self) -> String {
        match self.kind {
            Kind::Skill | Kind::Plugin => format!("{}:{}", self.kind.word(), self.name),
            Kind::Connector => format!("{}:{}", self.kind.word(), self.place),
            Kind::Script => {
                let name = self.name.split('@').next().unwrap_or_default();
                format!("{}:{name}~{}", self.kind.word(), self.place)
            }
        }
    }

    pub fn agents(&self) -> Vec<&'static str> {
        let of: Vec<&'static str> = match self.kind {
            Kind::Connector => {
                let there = |w: &&Way| !matches!(w.stands, Stands::Off | Stands::None);
                self.ways.iter().filter(there).map(|w| w.agent).collect()
            }
            _ => self.places.iter().map(|p| p.agent).collect(),
        };
        let mut out: Vec<&'static str> = Vec::new();
        for a in of {
            if !a.is_empty() && !out.contains(&a) {
                out.push(a);
            }
        }
        out
    }
}

/// A name that can stand in an address and in a line of the record.
fn plain(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= 100
        && !name.starts_with('.')
        && !name.chars().any(|c| {
            c.is_whitespace() || c.is_control() || matches!(c, '/' | '\\' | '"' | '<' | '>')
        })
}

/// The beginning of the plain file AT, MOST bytes of it at most. (What is a pipe or a folder is not opened.)
pub fn head(at: &Path, most: u64) -> Option<String> {
    if !std::fs::metadata(at).ok()?.is_file() {
        return None;
    }
    let mut got = Vec::new();
    std::fs::File::open(at)
        .ok()?
        .take(most)
        .read_to_end(&mut got)
        .ok()?;
    Some(String::from_utf8_lossy(&got).into_owned())
}

pub(crate) fn json(at: &Path) -> Value {
    shut(at)
        .then_some(Value::Null)
        .or_else(|| serde_json::from_str(&head(at, LIST)?).ok())
        .unwrap_or(Value::Null)
}

pub(crate) fn shut(at: &Path) -> bool {
    paths::is_shut_real(&at.to_string_lossy())
}

/// The names in FOLDER, in order, each with its path.
fn names(folder: &Path) -> Vec<(String, PathBuf)> {
    if shut(folder) {
        return Vec::new();
    }
    let mut out: Vec<(String, PathBuf)> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.file_name().to_str()?.to_string(), e.path())))
        .filter(|(n, p)| plain(n) && !shut(p))
        .collect();
    out.sort();
    out.truncate(MOST);
    out
}

pub(crate) fn written(at: &Path) -> f64 {
    std::fs::metadata(at)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0.0, |d| d.as_secs_f64())
}

/// A program by its name's end.
pub fn program(name: &str) -> bool {
    [
        ".py", ".sh", ".js", ".mjs", ".cjs", ".ts", ".rb", ".pl", ".swift",
    ]
    .iter()
    .any(|e| name.len() > e.len() && name.ends_with(e))
}

/// The programs of the skill in FOLDER: beside its `SKILL.md`, and in its `scripts` (not its tests).
fn programs(folder: &Path) -> Vec<String> {
    let mut out: Vec<String> = names(folder)
        .into_iter()
        .chain(names(&folder.join("scripts")))
        .filter(|(n, p)| {
            program(n) && !n.starts_with(['_']) && !n.starts_with("test_") && p.is_file()
        })
        .map(|(n, _)| n)
        .collect();
    out.sort();
    out.dedup();
    out.truncate(FILES);
    out
}

/// A skill as one agent has it.
struct Had {
    name: String,
    folder: PathBuf,
    agent: &'static str,
    /// where its folder really is, when it is a link
    leads: Option<PathBuf>,
    at: f64,
    from: String,
    /// that it came together with others of its folder
    along: bool,
}

/// The skill NAME in FOLDER, as the AGENT has it.
fn one(name: String, folder: PathBuf, agent: &'static str, from: &str) -> Option<Had> {
    let doc = folder.join("SKILL.md");
    (!shut(&doc) && doc.is_file()).then(|| Had {
        at: written(&doc),
        leads: std::fs::symlink_metadata(&folder)
            .is_ok_and(|m| m.file_type().is_symlink())
            .then(|| std::fs::canonicalize(&folder).ok())
            .flatten(),
        name,
        folder,
        agent,
        from: from.to_string(),
        along: false,
    })
}

/// The skills in FOLDER, FROM somewhere or of this machine, as the AGENT has them: LEFT more at most, which is counted
/// down.
fn had(folder: &Path, agent: &'static str, from: &str, left: &mut usize) -> Vec<Had> {
    let mut out: Vec<Had> = names(folder)
        .into_iter()
        .filter_map(|(name, at)| one(name, at, agent, from))
        .take(*left)
        .collect();
    *left -= out.len();
    let here = out.iter().filter(|h| h.leads.is_none());
    let mut times: Vec<f64> = here.map(|h| h.at).collect();
    times.sort_by(f64::total_cmp);
    for h in &mut out {
        let first = times.partition_point(|t| *t < h.at - TOGETHER.0);
        h.along = times.partition_point(|t| *t <= h.at + TOGETHER.0) - first >= TOGETHER.1;
    }
    out
}

/// The skills, one to a name.
fn skills(at: &Places) -> (Vec<Tool>, Vec<PathBuf>) {
    let bases = [
        (at.claude.join("skills"), "claude"),
        (at.codex.join("skills"), "codex"),
        (at.agents.join("skills"), "codex"),
    ];
    let real: Vec<PathBuf> = bases
        .iter()
        .filter(|(b, _)| !shut(b))
        .filter_map(|(b, _)| std::fs::canonicalize(b).ok())
        .collect();
    let locked = json(&at.agents.join(".skill-lock.json"));
    let locked = locked.get("skills").and_then(Value::as_object);
    let mut own_folders: Vec<PathBuf> = Vec::new();
    let mut out: BTreeMap<String, (Tool, bool, bool)> = BTreeMap::new();
    let (mut left, mut read) = (SKILLS, READ);
    // (what lies in the folders themselves, of both agents, before what claude.ai keeps on this machine, a folder for
    // each account: there may be more of those than are read, and of two of one name the one here tells what it is)
    let mut all: Vec<Had> = Vec::new();
    for (base, agent) in &bases {
        all.extend(had(base, agent, "", &mut left));
    }
    for (base, agent) in &bases {
        for (_, account) in names(&base.join("synced")) {
            all.extend(had(&account, agent, "claude.ai", &mut left));
        }
    }
    for h in &all {
        let out_of_here = h
            .leads
            .as_ref()
            .filter(|to| !real.iter().any(|b| to.starts_with(b)));
        let from = locked
            .and_then(|l| l.get(&h.name))
            .map(|l| word(l, "source"));
        let came = !h.from.is_empty() || from.is_some() || (out_of_here.is_none() && h.along);
        if let Some(folder) = out_of_here.and_then(|to| to.parent())
            && !own_folders.iter().any(|f| f == folder)
        {
            own_folders.push(folder.to_path_buf());
        }
        let (t, linked, installed) = out.entry(h.name.clone()).or_insert_with(|| {
            let doc = h.folder.join("SKILL.md");
            // (never only a part of what is read of one: it would seem to say less than it does)
            let text = (read >= HEAD).then(|| head(&doc, HEAD)).flatten();
            read -= read.min(text.as_ref().map_or(0, |t| t.len() as u64));
            let Front {
                description,
                keys,
                acts,
                ..
            } = text.as_deref().map(front::front).unwrap_or_default();
            let t = Tool {
                unread: text.is_none(),
                text: description,
                keys,
                acts,
                files: programs(&h.folder),
                doc: Some(doc),
                ..Tool::new(Kind::Skill, &h.name)
            };
            (t, false, false)
        });
        *linked |= out_of_here.is_some();
        *installed |= came;
        if t.from.is_empty() {
            t.from = if h.from.is_empty() {
                from.unwrap_or_default()
            } else {
                h.from.clone()
            };
        }
        t.places.push(Place {
            agent: h.agent,
            path: h.folder.to_string_lossy().into_owned(),
            leads: h
                .leads
                .as_ref()
                .map(|l| l.to_string_lossy().into_owned())
                .unwrap_or_default(),
        });
    }
    let tools = out
        .into_values()
        .map(|(mut t, linked, installed)| {
            t.own = linked || !installed;
            t
        })
        .collect();
    (tools, own_folders)
}

/// The skill T, with what it says of itself where that was not read when all were looked at.
pub fn read(t: &Tool) -> Tool {
    let mut t = t.clone();
    let doc = t.doc.as_ref().filter(|_| t.unread);
    if let Some(text) = doc.and_then(|d| head(d, HEAD)) {
        let says = front::front(&text);
        (t.text, t.keys, t.acts, t.unread) = (says.description, says.keys, says.acts, false);
    }
    t
}

fn word(v: &Value, k: &str) -> String {
    v.get(k)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// Claude Code's plugins, a tool each.
fn plugins(at: &Places) -> Vec<Tool> {
    let folder = at.claude.join("plugins");
    let list = json(&folder.join("installed_plugins.json"));
    let settings = json(&at.claude.join("settings.json"));
    let mut markets: HashMap<String, Value> = HashMap::new();
    let mut within = WITHIN;
    let mut out = Vec::new();
    for (id, had) in list
        .get("plugins")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .take(MOST)
    {
        // (one installed for several folders is there once for each: the first tells of all)
        let had = had.as_array().and_then(|l| l.first()).unwrap_or(had);
        let place = PathBuf::from(word(had, "installPath"));
        if !plain(id) || !place.is_absolute() || shut(&place) {
            continue;
        }
        let (name, market) = id.split_once('@').unwrap_or((id, ""));
        let says = json(&place.join(".claude-plugin/plugin.json"));
        let mut t = Tool {
            text: word(&says, "description"),
            from: market.to_string(),
            version: word(had, "version"),
            places: vec![Place {
                agent: "claude",
                path: place.to_string_lossy().into_owned(),
                leads: String::new(),
            }],
            mcp: says.get("mcpServers").is_some() || place.join(".mcp.json").is_file(),
            off: settings.pointer("/enabledPlugins").and_then(|e| e.get(id))
                == Some(&Value::Bool(false)),
            ..Tool::new(Kind::Plugin, id)
        };
        if t.text.is_empty() && plain(market) {
            // (a plugin may leave its description to the market it is from)
            let of = markets.entry(market.to_string()).or_insert_with(|| {
                json(
                    &folder
                        .join("marketplaces")
                        .join(market)
                        .join(".claude-plugin/marketplace.json"),
                )
            });
            t.text = of
                .get("plugins")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .find(|p| p.get("name").and_then(Value::as_str) == Some(name))
                .map(|p| word(p, "description"))
                .unwrap_or_default();
        }
        let skills = names(&place.join("skills"))
            .into_iter()
            .map(|(n, p)| (false, n, p.join("SKILL.md")));
        let commands = names(&place.join("commands"))
            .into_iter()
            .filter_map(|(n, p)| Some((true, n.strip_suffix(".md")?.to_string(), p)));
        for (command, name, doc) in skills.chain(commands) {
            if t.inside.len() == INSIDE || within == 0 {
                break;
            }
            if shut(&doc) || t.inside.iter().any(|i| i.name == name) {
                continue;
            }
            within -= 1;
            if let Some(text) = head(&doc, LITTLE) {
                t.inside.push(Inside {
                    command,
                    name,
                    text: front::front(&text).description,
                });
            }
        }
        out.push(t);
    }
    out
}

/// What the program TEXT says of itself at its top: the first lines of its comment, or of its Python docstring.
pub fn said_at_top(text: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    let mut quote = "";
    for line in text.lines().take(60) {
        let line = line.trim();
        if !quote.is_empty() {
            let (l, end) = match line.split_once(quote) {
                Some((l, _)) => (l.trim(), true),
                None => (line, false),
            };
            if l.is_empty() && !out.is_empty() {
                break;
            }
            out.extend(Some(l).filter(|l| !l.is_empty()));
            if end {
                break;
            }
            continue;
        }
        if out.is_empty() {
            if line.is_empty() || line.starts_with("#!") || line.contains("coding:") {
                continue;
            }
            if let Some(q) = ["\"\"\"", "'''"].into_iter().find(|q| line.starts_with(q)) {
                let rest = &line[q.len()..];
                if let Some((l, _)) = rest.split_once(q) {
                    return l.trim().to_string();
                }
                out.extend(Some(rest.trim()).filter(|l| !l.is_empty()));
                quote = q;
                continue;
            }
        }
        let Some(l) = line.strip_prefix("//").or(line.strip_prefix('#')) else {
            break;
        };
        let l = l.trim_start_matches(['/', '!', '#']).trim();
        if l.is_empty() && !out.is_empty() {
            break;
        }
        out.extend(Some(l).filter(|l| !l.is_empty()));
    }
    out.join(" ")
}

/// The scripts beside the person's own skills: FOLDERS are where those lie. Only those that say at their top what they
/// are for: a folder of skills may be a project's, and its other scripts are that project's own business.
fn scripts(folders: &[PathBuf]) -> Vec<Tool> {
    let mut found: Vec<(String, PathBuf, String)> = Vec::new();
    let mut read = MOST;
    for folder in folders.iter().filter_map(|f| f.parent()) {
        for (name, p) in names(&folder.join("scripts")) {
            if !program(&name) || name.starts_with("test_") || read == 0 {
                continue;
            }
            read -= 1;
            if let Some(text) = head(&p, HEAD).map(|t| said_at_top(&t))
                && !text.is_empty()
            {
                found.push((name, p, text));
            }
        }
    }
    let mut out: Vec<Tool> = Vec::new();
    for (name, p, text) in &found {
        // (two folders may each have one of that name: they are told apart by as much of where they lie as it takes)
        let alike: Vec<&PathBuf> = found
            .iter()
            .filter(|f| f.0 == *name)
            .map(|f| &f.1)
            .collect();
        let shown = (1..12)
            .find(|n| alike.iter().all(|o| *o == p || lies(o, *n) != lies(p, *n)))
            .filter(|_| alike.len() > 1)
            .map_or(name.clone(), |n| format!("{name}@{}", lies(p, n)));
        let path = p.to_string_lossy().into_owned();
        let place = Sha1::digest(path.as_bytes());
        out.push(Tool {
            place: place.iter().take(4).map(|b| format!("{b:02x}")).collect(),
            text: text.clone(),
            own: true,
            places: vec![Place {
                agent: "",
                path,
                leads: String::new(),
            }],
            ..Tool::new(Kind::Script, &shown)
        });
    }
    out
}

/// The last N names of the folder the script P's folder lies in.
fn lies(p: &Path, n: usize) -> String {
    let all: Vec<_> = p.iter().rev().skip(2).take(n).collect();
    let all: Vec<_> = all.iter().rev().map(|x| x.to_string_lossy()).collect();
    all.join("/")
}

/// Every tool there is at AT, the skills first.
pub fn tools(at: &Places) -> Vec<Tool> {
    let (mut out, folders) = skills(at);
    out.extend(plugins(at));
    out.extend(scripts(&folders));
    // (Claude Code counts a skill by its name, and one within a plugin, or of claude.ai's, by both names. What it counts
    // of a plugin itself is each time a hook of it ran, which is no one's use of it)
    let notes = json(&at.notes);
    let counted = notes.get("skillUsage").and_then(Value::as_object);
    let count = |is: &dyn Fn(&str) -> bool| -> Option<(u64, f64)> {
        let (mut n, mut last) = (0, 0.0f64);
        for (_, c) in counted?.iter().filter(|(k, _)| is(k)) {
            n += c.get("usageCount").and_then(Value::as_u64).unwrap_or(0);
            last = last.max(c.get("lastUsedAt").and_then(Value::as_f64).unwrap_or(0.0) / 1000.0);
        }
        (n > 0).then_some((n, last))
    };
    for t in &mut out {
        let name = t.name.split_once('@').map_or(&*t.name, |(n, _)| n);
        t.count = match t.kind {
            Kind::Skill => {
                count(&|k| k == name || k.strip_prefix("anthropic-skills:") == Some(name))
            }
            Kind::Plugin => count(&|k| k.split_once(':').is_some_and(|(p, _)| p == name)),
            Kind::Script | Kind::Connector => None,
        };
    }
    let mut seen = HashSet::new();
    out.retain(|t| seen.insert(t.id()));
    out
}
