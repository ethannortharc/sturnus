//! What the agents of this machine are connected to (`docs/design/briefs/69-connectors.md`): the services that come
//! with an agent's account (claude.ai's connectors, ChatGPT's apps), and the servers (MCP) that were added to an agent
//! here. A line for each service, whichever agent has it.
//!
//! It is told by the agents' own notes. Their makers promise nothing of how those are written: they are read
//! leniently, and what they do not say is not known, which is not the same as not connected. How Claude Code's
//! connections stand now is what its own `claude mcp list` answers (`told`, `ask`).
//!
//! **No sign-in is read.** The files with the keys are not opened. Of a server's settings only its host, or the name of
//! its program, is taken: its address may hold a key, and so may what its program is started with.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::Value;
use sturnus_base::{paths, py, toml, tx};
use sturnus_deck::models::plain_dir;

use crate::list::{self, Kind, Places, Tool};

/// Seconds `claude mcp list` is given. (It asks each server, over the network.)
const LONG: f64 = 45.0;
/// Servers and services that are looked at, and tools of one that are named.
const MOST: usize = 200;
const TOOLS: usize = 200;
/// What the names of claude.ai's connectors begin with in Claude Code.
const ACCOUNT: &str = "claude.ai ";
/// And those of the servers that its plugins brought.
const PLUGIN: &str = "plugin:";
/// Where Claude Code notes which servers wanted a sign-in when it last asked them (names and times, no sign-in).
const WANTS: &str = "mcp-needs-auth-cache.json";

/// How an agent's connection to a service stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stands {
    /// it answered, or did when the agent last spoke to it
    On,
    /// it wants the person to sign in
    Sign,
    /// it could not be reached
    Bad,
    /// it is set up; whether it answers is not known
    Set,
    /// it is switched off
    Off,
    /// it is not there
    #[default]
    None,
}

impl Stands {
    pub fn word(self) -> &'static str {
        match self {
            Stands::On => "on",
            Stands::Sign => "sign",
            Stands::Bad => "bad",
            Stands::Set => "set",
            Stands::Off => "off",
            Stands::None => "none",
        }
    }

    /// Of two connections of one agent to the same service, the one that serves it better: the higher.
    fn good(self) -> u8 {
        match self {
            Stands::On => 5,
            Stands::Set => 4,
            Stands::Sign => 3,
            Stands::Bad => 2,
            Stands::Off => 1,
            Stands::None => 0,
        }
    }
}

/// How one agent has a service.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Way {
    pub agent: &'static str,
    /// what the agent calls it
    pub named: String,
    pub stands: Stands,
    /// it came with the agent's account; else it was added to the agent on this machine
    pub account: bool,
    /// where a server that was added is: its host, or its program
    pub at: String,
    /// why it could not be reached, in the agent's words
    pub why: String,
    /// what the names of its tools begin with in the agent's calls
    pub calls: Vec<String>,
    /// its tools that only read, and those that do not say so of themselves, where they are known
    pub reads: Vec<String>,
    pub changes: Vec<String>,
}

/// What was said of one of Claude Code's servers: its name, how it stands, and why it could not be reached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    pub name: String,
    pub stands: Stands,
    pub why: String,
}

/// What there is.
#[derive(Debug, Default)]
pub struct Links {
    pub tools: Vec<Tool>,
    /// how the servers stand that Claude Code's plugins brought
    pub plugins: Vec<Way>,
    /// the agents that are on this machine, and of those, whose connections are known, which is where all that their
    /// notes hold was understood: that a service is not among them says that it is not connected
    pub here: Vec<&'static str>,
    pub known: Vec<&'static str>,
    /// what the agents' makers run for themselves, by name: not listed
    pub apart: Vec<String>,
}

impl Links {
    /// How the AGENT has the service that the material's kinds call OF (`sturnus_deck::material`); None where that is
    /// not known.
    pub fn stands(&self, agent: &str, of: &str) -> Option<Stands> {
        let ways = self.tools.iter().filter(|t| key(&t.name) == of);
        let mine = ways.flat_map(|t| &t.ways).filter(|w| w.agent == agent);
        let best = mine.map(|w| w.stands).max_by_key(|s| s.good());
        match best {
            Some(s) if s != Stands::None => Some(s),
            _ => self.known.contains(&agent).then_some(Stands::None),
        }
    }
}

/// Services by name (`key`): what they are called, and what is kept there.
const KNOWN: [(&str, &str, &str, &str); 14] = [
    (
        "google drive",
        "Google Drive",
        "云端的文件、文档和表格",
        "files, documents and spreadsheets",
    ),
    ("gmail", "Gmail", "邮件", "mail"),
    ("google calendar", "Google Calendar", "日历", "a calendar"),
    ("google contacts", "Google Contacts", "联系人", "contacts"),
    ("onenote", "OneNote", "笔记", "notes"),
    (
        "microsoft 365",
        "Microsoft 365",
        "Outlook、Teams 和 OneDrive",
        "Outlook, Teams and OneDrive",
    ),
    (
        "notion",
        "Notion",
        "笔记、文档和数据库",
        "notes, documents and databases",
    ),
    ("slack", "Slack", "团队聊天", "a team’s conversations"),
    ("figma", "Figma", "设计稿", "designs"),
    ("linear", "Linear", "任务和问题", "issues"),
    (
        "atlassian",
        "Atlassian",
        "Jira 和 Confluence",
        "Jira and Confluence",
    ),
    ("github", "GitHub", "代码仓库", "repositories"),
    ("vercel", "Vercel", "网站部署", "deployed websites"),
    (
        "openaideveloperdocs",
        "OpenAI Developer Docs",
        "OpenAI 的开发文档",
        "OpenAI’s documentation for developers",
    ),
];
/// What an agent's maker runs for itself, beside those whose id says so (`connector_openai_…`).
const APART: [&str; 2] = ["claude docs", "sites"];

/// A service's name as it is told from another's: its letters and numbers in small letters, whatever stands between
/// them one space.
pub fn key(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.trim_end().to_string()
}

/// NAME as the agents write it within the names of their tools: what is no letter, number, `_` (or KEPT) is a `_`.
fn within(name: &str, kept: &str) -> String {
    let one = |c: char| {
        if c.is_ascii_alphanumeric() || c == '_' || kept.contains(c) {
            c
        } else {
            '_'
        }
    };
    name.chars().map(one).collect()
}

/// What the tools of Claude Code's server NAME begin with. (Of claude.ai's connectors, several `_` are made one.)
fn claude_calls(name: &str) -> String {
    let mut n = within(name, "-");
    if name.starts_with(ACCOUNT) {
        while n.contains("__") {
            n = n.replace("__", "_");
        }
        n = n.trim_matches('_').to_string();
    }
    format!("mcp__{n}__")
}

/// How the servers stand by what `claude mcp list` wrote: a line each, `NAME: WHERE - ✔ Connected`. Lines of any
/// other form say nothing, and words that are not known here leave it at "set up".
pub fn told(lines: &[String]) -> Vec<Told> {
    const WORDS: [(&str, Stands); 8] = [
        ("connected", Stands::On),
        ("needs authentication", Stands::Sign),
        ("failed to connect", Stands::Bad),
        ("connection error", Stands::Bad),
        ("blocked", Stands::Bad),
        ("not checked", Stands::Set),
        ("pending approval", Stands::Set),
        ("disabled", Stands::Off),
    ];
    let one = |l: &String| {
        let (name, rest) = l.split_once(": ")?;
        // (the address, or what the program is started with, may hold a ` - ` too: how it stands is behind the first
        // that words of these follow)
        let mut said = rest.match_indices(" - ").map(|(i, _)| {
            let t = rest[i + 3..].trim_start_matches(|c: char| !c.is_alphanumeric());
            let small = t.to_lowercase();
            let s = WORDS.iter().find(|(w, _)| small.starts_with(w))?.1;
            let why = t.split_once('—').map_or("", |(_, w)| w.trim());
            Some((s, if s == Stands::Bad { why } else { "" }.to_string()))
        });
        let (stands, why) = said
            .find_map(|x| x)
            .or_else(|| rest.contains(" - ").then_some((Stands::Set, String::new())))?;
        Some(Told {
            name: name.trim().to_string(),
            stands,
            why,
        })
    };
    lines.iter().filter_map(one).take(MOST).collect()
}

/// `claude mcp list`, asked in a folder where there is nothing: a program that is a server is not started then, and no
/// project's servers are among them. It signs in as the person's sessions do.
pub fn ask() -> anyhow::Result<Vec<String>> {
    if paths::dry() {
        anyhow::bail!(tx(
            "（试用）这里不会真的去查",
            "(trial) nothing is really asked here"
        ));
    }
    let Some(claude) = sturnus_base::run::which("claude") else {
        anyhow::bail!(tx(
            "这台机器上没有找到 Claude Code",
            "Claude Code was not found on this machine"
        ));
    };
    let env = sturnus_agents::account_env(Some(&[
        ("DISABLE_AUTOUPDATER".into(), "1".into()),
        ("NO_COLOR".into(), "1".into()),
        ("TERM".into(), "dumb".into()),
    ]));
    let folder = plain_dir(&std::env::temp_dir(), &paths::cache());
    let argv = [claude, "mcp".into(), "list".into()];
    sturnus_agents::run_cli(&argv, "", &env, &folder, LONG)
}

/// The host of the address LINK. (Its other parts may hold a key.)
fn host(link: &str) -> String {
    let Ok(u) = py::urlsplit(link) else {
        return String::new();
    };
    let h = u.netloc.rsplit('@').next().unwrap_or("");
    h.to_string()
}

/// The program COMMAND by its name, or the script it is given with ARGS.
fn program(command: &str, args: &[String]) -> String {
    let script = args.iter().find(|a| list::program(a));
    let of = script.map_or(command, |s| s.as_str());
    let name = Path::new(of).file_name().map(|n| n.to_string_lossy());
    name.unwrap_or_default().into_owned()
}

fn words(v: Option<&Value>) -> Vec<String> {
    let all = v.and_then(Value::as_array).into_iter().flatten();
    all.filter_map(|x| x.as_str().map(str::to_string)).collect()
}

/// Claude Code's connections by its notes, and by what it was TOLD since; and whether those of the account are known.
fn claude(at: &Places, told: Option<&[Told]>) -> (Vec<Way>, bool) {
    let notes = list::json(&at.notes);
    let asked = list::json(&at.claude.join(WANTS));
    let wants = |name: &str| asked.get(name).is_some();
    let now = |name: &str| told?.iter().find(|t| t.name == name);
    // (that a connector is not among them says that it is gone only where any of the account's is: without a sign-in
    // to it, or without the network, none is)
    let whole = told.is_some_and(|l| l.iter().any(|t| t.name.starts_with(ACCOUNT)));
    let way = |name: &str, account: bool, stands: Stands| {
        let n = now(name);
        Way {
            agent: "claude",
            named: name.to_string(),
            account,
            stands: n.map_or(stands, |n| n.stands),
            why: n.map(|n| n.why.clone()).unwrap_or_default(),
            calls: vec![claude_calls(name)],
            ..Way::default()
        }
    };
    let ever = notes.get("claudeAiMcpEverConnected");
    let mut names = words(ever);
    // (in another form than the one that is read here, all of it or a part: what else it says is not known)
    let read = ever.and_then(Value::as_array).is_some_and(|all| {
        let named = |x: &Value| x.as_str().is_some_and(|n| n.starts_with(ACCOUNT));
        all.iter().all(named)
    });
    let added = notes.get("mcpServers");
    // (notes that are not there, or are just being written, say nothing, also not that there is no server)
    let mut all = notes.is_object() && added.is_none_or(|v| v.is_object() || v.is_null());
    names.extend(
        asked
            .as_object()
            .into_iter()
            .flatten()
            .map(|(k, _)| k.clone()),
    );
    names.extend(told.into_iter().flatten().map(|t| t.name.clone()));
    names.retain(|n| n.starts_with(ACCOUNT));
    names.sort();
    names.dedup();
    let mut out: Vec<Way> = names
        .iter()
        .map(|n| {
            let was = if whole {
                Stands::None
            } else if wants(n) {
                Stands::Sign
            } else {
                Stands::On
            };
            way(n, true, was)
        })
        .collect();
    for (name, s) in added.and_then(Value::as_object).into_iter().flatten() {
        let of = |k: &str| s.get(k).and_then(Value::as_str).unwrap_or_default();
        if of("url").is_empty() && of("command").is_empty() {
            // (no server, as far as can be told: it is one if Claude Code said so itself)
            all = false;
            if now(name).is_none() {
                continue;
            }
        }
        let was = if wants(name) {
            Stands::Sign
        } else {
            Stands::Set
        };
        out.push(Way {
            at: match of("url") {
                "" => program(of("command"), &words(s.get("args"))),
                url => host(url),
            },
            ..way(name, false, was)
        });
    }
    // (what Claude Code said of a server that its notes do not have, as they could be read here, holds too. In words
    // that are not known here it may be no server's line at all)
    let noted = |name: &str| added.is_some_and(|v| v.get(name).is_some());
    for t in told.into_iter().flatten() {
        if t.name.starts_with(ACCOUNT) || t.name.starts_with(PLUGIN) || noted(&t.name) {
            continue;
        }
        if t.stands == Stands::Set {
            all = false;
        } else {
            out.push(way(&t.name, false, t.stands));
        }
    }
    out.truncate(MOST);
    (out, (whole || read) && all)
}

/// How the servers of Claude Code's plugins stand: known only where it was TOLD, or where one wants a sign-in.
fn plugins(at: &Places, told: Option<&[Told]>) -> Vec<Way> {
    let wants = list::json(&at.claude.join(WANTS));
    let mut all: Vec<Told> = told.unwrap_or_default().to_vec();
    if told.is_none() {
        all.extend(wants.as_object().into_iter().flatten().map(|(k, _)| Told {
            name: k.clone(),
            stands: Stands::Sign,
            why: String::new(),
        }));
    }
    let mine = all.into_iter().filter(|t| t.name.starts_with(PLUGIN));
    mine.map(|t| Way {
        agent: "claude",
        named: t.name,
        stands: t.stands,
        why: t.why,
        ..Way::default()
    })
    .collect()
}

/// A server of Codex's settings.
#[derive(Debug, Default, PartialEq, Eq)]
struct Server {
    name: String,
    url: String,
    command: String,
    args: Vec<String>,
    off: bool,
}

/// The texts in V, a value in a TOML text that may go over several lines, each without its quotes.
fn quoted(v: &str) -> Vec<String> {
    let (mut out, mut rest) = (Vec::new(), v);
    while let Some(i) = rest.find(['"', '\'', '#']) {
        let (q, after) = (&rest[i..i + 1], &rest[i + 1..]);
        let ends = if q == "#" { "\n" } else { q };
        let Some((one, after)) = after.split_once(ends) else {
            break;
        };
        if q != "#" {
            out.push(one.to_string());
        }
        rest = after;
    }
    out
}

/// The servers in Codex's settings TEXT, and whether all it says of servers was understood: they are its tables
/// `[mcp_servers.NAME]`, as Codex itself writes them. TOML has other ways to write the same, which a person may use.
fn servers(text: &str) -> (Vec<Server>, bool) {
    const OF: &str = "mcp_servers";
    let text = text.trim_start_matches('\u{feff}');
    let Some(tables) = toml::tables(text) else {
        return (Vec::new(), false);
    };
    let (mut out, mut all) = (Vec::new(), true);
    let whole = |name: &str| (tables.iter()).any(|t| t.name[..] == [OF, name] && !t.one_of);
    for t in &tables {
        let name: Vec<&str> = t.name.iter().map(String::as_str).collect();
        match name[..] {
            [OF, name] if !t.one_of => {
                let s = server(name, t, text);
                all &= s.is_some();
                out.extend(s);
            }
            // (what one of them has beside, as `env`: without the server's own table it says no more than its name)
            [OF, of, _, ..] => all &= whole(of),
            [OF, ..] => all &= !t.one_of && t.lines.is_empty(),
            [] => {
                let first = |l: &toml::Line| toml::name(&text[l.from..]).map(|(n, _)| n[0] == OF);
                all &= t.lines.iter().all(|l| first(l) == Some(false));
            }
            _ => {}
        }
    }
    out.truncate(MOST);
    (out, all)
}

/// The server NAME by its table T of the settings TEXT. None: where it is cannot be told.
fn server(name: &str, t: &toml::Table, text: &str) -> Option<Server> {
    let mut s = Server {
        name: name.to_string(),
        ..Server::default()
    };
    for l in &t.lines {
        let whole = &text[l.whole.0..l.whole.1];
        let one = || Some(toml::plain(&text[l.value?.0..l.value?.1])?.to_string());
        match &*l.key {
            "url" => s.url = one()?,
            "command" => s.command = one()?,
            "args" => s.args = quoted(whole),
            "enabled" => s.off = whole.starts_with("false"),
            _ => {}
        }
    }
    (!s.url.is_empty() || !s.command.is_empty()).then_some(s)
}

/// The youngest of the notes Codex keeps of its account's apps.
fn youngest(folder: &Path) -> Option<PathBuf> {
    let all = std::fs::read_dir(folder).ok()?.flatten().map(|e| e.path());
    let mut all: Vec<(f64, PathBuf)> = all
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .take(MOST)
        .map(|p| (list::written(&p), p))
        .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all.pop().map(|(_, p)| p)
}

/// Codex's connections: of the account's apps each with what it is said to be for; whether those are known; and the
/// names of what is its maker's own.
fn codex(at: &Places) -> (Vec<(Way, String)>, bool, Vec<String>) {
    let notes = youngest(&at.codex.join("cache/codex_apps_tools")).map(|p| list::json(&p));
    let tools = notes
        .as_ref()
        .and_then(|n| n.get("tools"))
        .and_then(Value::as_array);
    let mut known = tools.is_some();
    let mut apps: BTreeMap<String, (Way, String)> = BTreeMap::new();
    let mut apart: Vec<String> = Vec::new();
    for t in tools.into_iter().flatten() {
        let of = |k: &str| t.get(k).and_then(Value::as_str).unwrap_or_default();
        let name = of("connector_name").trim();
        if name.is_empty() {
            // (in another form than the one that is read here: whose it is is not known)
            known = false;
            continue;
        }
        if of("connector_id").starts_with("connector_openai_") || APART.contains(&&*key(name)) {
            if !apart.iter().any(|a| a == name) {
                apart.push(name.to_string());
            }
            continue;
        }
        if !apps.contains_key(name) && apps.len() >= MOST {
            continue;
        }
        let (way, _) = apps.entry(name.to_string()).or_insert_with(|| {
            let says = t.pointer("/tool/_meta/connector_description");
            let says = says.and_then(Value::as_str).unwrap_or_default();
            let way = Way {
                agent: "codex",
                named: name.to_string(),
                stands: Stands::On,
                account: true,
                ..Way::default()
            };
            (way, says.to_string())
        });
        // (`codex_apps__gmail` and `_search_emails` are called together as `mcp__codex_apps__gmail_search_emails`)
        let space = of("tool_namespace");
        let space = space.strip_prefix("mcp__").unwrap_or(space);
        let begins = format!("mcp__{}_", within(space, ""));
        if !space.is_empty() && !way.calls.contains(&begins) {
            way.calls.push(begins);
        }
        let tool = of("tool_name").trim_matches('_').to_string();
        let reads = t.pointer("/tool/annotations/readOnlyHint") == Some(&Value::Bool(true));
        let list = if reads {
            &mut way.reads
        } else {
            &mut way.changes
        };
        if !tool.is_empty() && list.len() < TOOLS {
            list.push(tool);
        }
    }
    let mut out: Vec<(Way, String)> = apps.into_values().collect();
    let settings = at.codex.join("config.toml");
    let text = Some(&settings).filter(|p| !list::shut(p));
    let text = text.and_then(|p| list::head(p, 4 << 20));
    known &= text.is_some();
    let (servers, all) = servers(&text.unwrap_or_default());
    known &= all;
    for s in servers {
        // (a program of an app on this machine is that app's own part, not a service somewhere)
        let part = s.command.contains(".app/") || Path::new(&s.command).starts_with(&at.codex);
        if part {
            continue;
        }
        let (loose, plain) = (within(&s.name, "-"), within(&s.name, ""));
        let mut calls = vec![format!("mcp__{plain}__")];
        if loose != plain {
            calls.push(format!("mcp__{loose}__"));
        }
        let way = Way {
            agent: "codex",
            named: s.name,
            stands: if s.off { Stands::Off } else { Stands::Set },
            at: if s.url.is_empty() {
                program(&s.command, &s.args)
            } else {
                host(&s.url)
            },
            calls,
            ..Way::default()
        };
        out.push((way, String::new()));
    }
    (out, known, apart)
}

/// What there is at AT, by the agents' notes and by what Claude Code was TOLD since; with the services WANTED, by the
/// name the material's kinds have them under and the number of projects whose material lies there, which are listed
/// though no agent has them: how to connect one is said where it stands.
pub fn links(at: &Places, told: Option<&[Told]>, wanted: &[(&'static str, usize)]) -> Links {
    let mut out = Links::default();
    let (mine, known) = claude(at, told);
    let (theirs, known_too, apart) = codex(at);
    for (agent, folder, known) in [
        ("claude", &at.claude, known),
        ("codex", &at.codex, known_too),
    ] {
        if folder.is_dir() {
            out.here.push(agent);
            out.known.extend(known.then_some(agent));
        }
    }
    out.apart = apart;
    let mut by: BTreeMap<String, Tool> = BTreeMap::new();
    let all = mine.into_iter().map(|w| (w, String::new())).chain(theirs);
    for (way, says) in all {
        let name = way.named.strip_prefix(ACCOUNT).unwrap_or(&way.named);
        let k = key(name);
        if k.is_empty() {
            continue;
        }
        if APART.contains(&&*k) {
            if way.stands != Stands::None {
                out.apart.push(name.to_string());
            }
            continue;
        }
        let t = entry(&mut by, k, name);
        if t.text.is_empty() {
            t.text = says;
        }
        t.ways.push(way);
    }
    for (of, projects) in wanted {
        entry(&mut by, key(of), of).needs = *projects;
    }
    out.tools = by.into_values().collect();
    out.plugins = plugins(at, told);
    out.apart.sort();
    out.apart.dedup();
    out
}

/// The line of the service K among BY, which an agent calls NAME.
fn entry<'a>(by: &'a mut BTreeMap<String, Tool>, k: String, name: &str) -> &'a mut Tool {
    let known = KNOWN.iter().find(|x| x.0 == k);
    let place = k.replace(' ', "-");
    by.entry(k).or_insert_with(|| Tool {
        place,
        about: known.map(|x| (x.2, x.3)),
        ..Tool::new(Kind::Connector, known.map_or(name, |x| x.1))
    })
}
