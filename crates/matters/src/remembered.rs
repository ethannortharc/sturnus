//! What the agents carry from one session to the next, read where they keep it; and the one change made there.

use std::collections::HashSet;
use std::io::Write;
use std::sync::{LazyLock, Mutex, PoisonError};

use anyhow::{Result, bail};
use regex::Regex;
use serde_json::{Map, Value, json};
use sturnus_store::Book;

use crate::py::{
    basename, clip, dirname, dumps, isdir, json, lexists, mtime, pjoin, read_replace, realpath,
    splitlines, strip,
};
use crate::words::{Counter, esc, re};

// (a memory file's name: no path in it, nothing hidden)
pub static MEM_NAME: LazyLock<Regex> =
    LazyLock::new(|| re(r"\A(?:[A-Za-z0-9_][\w .()+,@-]{0,150}\.md)\z"));
static MEM_LOCK: Mutex<()> = Mutex::new(());
static FRONT: LazyLock<Regex> = LazyLock::new(|| re(r"(?s)\A---\s*\n(.*?)\n---\s*\n?"));
static KV: LazyLock<Regex> = LazyLock::new(|| re(r"\A\s*([A-Za-z_]+):\s*(.*)$"));
static BLOCK: LazyLock<Regex> = LazyLock::new(|| re(r"\A(?:[>|][+-]?)\z"));
static PROJ: LazyLock<Regex> = LazyLock::new(|| re(r"\A(?:[A-Za-z0-9-]+)\z"));
static ENC: LazyLock<Regex> = LazyLock::new(|| re(r"[^A-Za-z0-9]"));
static SECTION: LazyLock<Regex> = LazyLock::new(|| re(r"(?m)^##\s+(.+)$"));
static RID: LazyLock<Regex> = LazyLock::new(|| re(r"\A(?:f:([A-Za-z0-9-]+)/(.+?)(\.off)?)\z"));
static TOOL: LazyLock<Regex> = LazyLock::new(|| re(r"\A([A-Za-z_][\w.:-]{0,79})\("));

/// A file that is itself a file: not a link to one, not a pipe, not a folder.
pub fn plain_file(path: &str) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file())
}

/// What the agents carry from one session to the next, read where they keep it: Claude Code's memory files (one a
/// fact, with what kind it is and the folder it holds for), the standing instructions (CLAUDE.md, Codex's AGENTS.md),
/// and the skills. Read only, but for one thing the person may do here: put a memory file aside, or back. Only plain
/// files in real folders are read or touched: a link, a pipe or a folder in a file's place is passed over.
pub struct Remembered {
    pub claude: String,
    pub codex: String,
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

fn listdir(d: &str) -> std::io::Result<Vec<String>> {
    let mut names: Vec<String> = Vec::new();
    for e in std::fs::read_dir(d)? {
        if let Some(n) = e?.file_name().to_str() {
            names.push(n.to_string());
        }
    }
    Ok(names)
}

/// `glob.glob(os.path.join(base, '*', 'SKILL.md'))`, sorted: each folder of BASE (a hidden one not) that has a SKILL.md
/// in it, a link too.
fn skill_files(base: &str) -> Vec<String> {
    let mut out: Vec<String> = listdir(base)
        .unwrap_or_default()
        .into_iter()
        .filter(|n| !n.starts_with('.') && isdir(&pjoin(base, n)))
        .map(|n| pjoin(&pjoin(base, &n), "SKILL.md"))
        .filter(|f| lexists(f))
        .collect();
    out.sort();
    out
}

impl Remembered {
    pub fn new(claude: Option<&str>, codex: Option<&str>) -> Remembered {
        let pick = |given: Option<&str>, var: &str, home: &str| {
            given
                .filter(|s| !s.is_empty())
                .map(String::from)
                .or_else(|| env(var))
                .unwrap_or_else(|| crate::py::expanduser(home))
        };
        Remembered {
            claude: pick(claude, "CLAUDE_CONFIG_DIR", "~/.claude"),
            codex: pick(codex, "CODEX_HOME", "~/.codex"),
        }
    }

    /// A folder as Claude Code names its record of it.
    pub fn enc(path: &str) -> String {
        ENC.replace_all(path, "-").into_owned()
    }

    /// A file's front matter, flat: {name, description, type, originSessionId, …}, and where its text begins. A value
    /// written over several lines (description: >-) is those lines as one.
    pub fn front(path: &str, limit: usize) -> (Map<String, Value>, String) {
        if !plain_file(path) {
            return (Map::new(), String::new());
        }
        let Ok(text) = read_replace(path, limit) else {
            return (Map::new(), String::new());
        };
        let Some(m) = FRONT.captures(&text) else {
            return (Map::new(), text);
        };
        let (mut out, lines) = (Map::new(), splitlines(m.get(1).map_or("", |g| g.as_str())));
        let mut n = 0;
        while n < lines.len() {
            let kv = KV.captures(lines[n]);
            n += 1;
            let Some(kv) = kv else { continue };
            let (key, mut val) = (kv[1].to_string(), strip(&kv[2]).to_string());
            if BLOCK.is_match(&val) {
                // (a block: the lines set in under it)
                let mut block = Vec::new();
                while n < lines.len()
                    && (strip(lines[n]).is_empty() || lines[n].starts_with([' ', '\t']))
                {
                    block.push(strip(lines[n]).to_string());
                    n += 1;
                }
                val = block
                    .into_iter()
                    .filter(|x| !x.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ");
            }
            if !val.is_empty() && !out.contains_key(&key) {
                out.insert(
                    key,
                    Value::String(val.trim_matches('"').trim_matches('\'').to_string()),
                );
            }
        }
        let end = m.get(0).map_or(0, |g| g.end());
        (out, text[end..].to_string())
    }

    /// Each folder of memory files that is a real folder under Claude Code's own: (the record's name, the folder).
    pub fn memory_dirs(&self) -> Vec<(String, String)> {
        let base = realpath(&pjoin(&self.claude, "projects"));
        let temp: Vec<String> = crate::temp_dirs()
            .iter()
            .map(|t| Self::enc(t.trim_end_matches('/')))
            .collect();
        let mut out = Vec::new();
        let Ok(mut names) = listdir(&base) else {
            return out;
        };
        names.sort();
        for proj in names {
            let d = pjoin(&pjoin(&base, &proj), "memory");
            // (a temporary folder's record: a trial's)
            if !PROJ.is_match(&proj)
                || temp
                    .iter()
                    .any(|t| proj == *t || proj.starts_with(&format!("{t}-")))
            {
                continue;
            }
            if isdir(&d) && realpath(&d) == d {
                // (not a link, nor reached through one)
                out.push((proj, d));
            }
        }
        out
    }

    /// Every memory file and every section of the standing instructions: [{id, name, text, type, scope, scope_name,
    /// agent, on, at, origin, file}]. FOLDERS: {a folder: what the person calls it}, to say which folder a record is
    /// for (two folders that Claude Code names alike are told apart no further: neither name is given).
    pub fn rules(&self, folders: Option<&Map<String, Value>>) -> Vec<Value> {
        let (mut by, mut twice): (Map<String, Value>, HashSet<String>) =
            (Map::new(), HashSet::new());
        for (p, n) in folders.into_iter().flatten() {
            let e = Self::enc(p);
            if by.get(&e).is_some_and(|x| x[0] != json!(p)) {
                twice.insert(e.clone());
            }
            by.entry(e).or_insert_with(|| json!([p, n]));
        }
        let mut out = Vec::new();
        for (proj, d) in self.memory_dirs() {
            let none = json!(["", ""]);
            let fl = if twice.contains(&proj) {
                &none
            } else {
                by.get(&proj).unwrap_or(&none)
            };
            let (folder, label) = (crate::py::text(&fl[0]), crate::py::text(&fl[1]));
            let mut files = listdir(&d).unwrap_or_default();
            files.sort();
            for f in files {
                let name = f.strip_suffix(".off").unwrap_or(&f).to_string();
                let path = pjoin(&d, &f);
                if !MEM_NAME.is_match(&name)
                    || name.to_lowercase() == "memory.md"
                    || !plain_file(&path)
                {
                    continue;
                }
                let (fm, _) = Self::front(&path, 4000);
                let get = |k: &str| crate::py::text(fm.get(k).unwrap_or(&Value::Null));
                let kind = get("type");
                let at = std::fs::symlink_metadata(&path).map_or(0.0, |m| mtime(&m));
                let fname = if get("name").is_empty() {
                    name[..name.len() - 3].to_string()
                } else {
                    get("name")
                };
                let base = basename(&folder);
                let scope_name = if !label.is_empty() {
                    label.clone()
                } else if !base.is_empty() {
                    base
                } else {
                    proj.trim_matches('-')
                        .rsplit('-')
                        .next()
                        .unwrap_or("")
                        .to_string()
                };
                out.push(json!({"id": format!("f:{proj}/{f}"), "name": clip(&fname, 80), "text": clip(&get("description"), 400),
                    "type": if ["user", "feedback", "project", "reference"].contains(&kind.as_str()) { kind.as_str() } else { "other" },
                    "scope": if folder.is_empty() { proj.clone() } else { folder.clone() }, "scope_name": scope_name, "agent": "claude",
                    "on": !f.ends_with(".off"), "at": at, "origin": get("originSessionId"), "file": true}));
            }
        }
        for (agent, path) in [
            ("claude", pjoin(&self.claude, "CLAUDE.md")),
            ("codex", pjoin(&self.codex, "AGENTS.md")),
        ] {
            if !plain_file(&path) {
                continue;
            }
            let (Ok(text), Ok(m)) = (read_replace(&path, 60000), std::fs::metadata(&path)) else {
                continue;
            };
            let at = mtime(&m);
            // (re.split with the heading as a group: the text before, then each heading and the text under it)
            let mut parts: Vec<&str> = Vec::new();
            let mut last = 0;
            for c in SECTION.captures_iter(&text) {
                let (all, head) = (c.get(0).expect("a match"), c.get(1).expect("a heading"));
                parts.push(&text[last..all.start()]);
                parts.push(head.as_str());
                last = all.end();
            }
            parts.push(&text[last..]);
            let mut i = 1;
            while i + 1 < parts.len() {
                let body = splitlines(parts[i + 1])
                    .into_iter()
                    .filter(|l| {
                        !strip(l).is_empty()
                            && !l
                                .trim_start_matches(crate::py::isspace)
                                .starts_with(['|', '#'])
                            && !l.trim_start_matches(crate::py::isspace).starts_with("```")
                    })
                    .map(strip)
                    .collect::<Vec<_>>()
                    .join(" ");
                out.push(json!({"id": format!("i:{agent}:{}", i / 2), "name": clip(parts[i], 80), "text": clip(&body, 400), "type": "instruction",
                    "scope": "", "scope_name": "", "agent": agent, "on": true, "at": at, "origin": "", "file": false}));
                i += 2;
            }
        }
        out
    }

    /// Write a file in a folder by a name of its own making first: nothing that stands there is followed or half-written.
    fn put(d: &str, name: &str, data: &[u8]) -> Result<()> {
        use std::os::unix::fs::OpenOptionsExt;
        const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789_";
        let (tmp, mut f) = loop {
            let mut b = [0u8; 8];
            getrandom::fill(&mut b).map_err(|e| anyhow::anyhow!("no random bytes: {e}"))?;
            let tmp = pjoin(
                d,
                &format!(
                    ".sturnus-{}",
                    b.iter()
                        .map(|x| CHARS[*x as usize % CHARS.len()] as char)
                        .collect::<String>()
                ),
            );
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&tmp)
            {
                Ok(f) => break (tmp, f),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        };
        let done = f.write_all(data).and_then(|_| f.flush()).and_then(|_| {
            drop(f);
            std::fs::rename(&tmp, pjoin(d, name))
        });
        if let Err(e) = done {
            let _ = std::fs::remove_file(&tmp);
            return Err(e.into());
        }
        Ok(())
    }

    /// Put a memory file aside (its lines are taken out of the folder's index, where the agent finds it, and kept;
    /// then it is renamed) or back (renamed, and its lines put into the index as it then is). Only a memory file in a
    /// real folder under Claude Code's own, by the id the list gave it; one at a time; nothing that stands in the way
    /// is written over, and the index keeps every other line as it was, to the byte. Returns whether it was done.
    /// ON: true (back) or false (aside); anything else is neither.
    pub fn rule_set(&self, rid: &str, on: &Value) -> Result<bool> {
        let Some(m) = RID.captures(rid) else {
            return Ok(false);
        };
        let Value::Bool(on) = *on else {
            return Ok(false);
        };
        let (proj, name) = (m[1].to_string(), m[2].to_string());
        if !MEM_NAME.is_match(&name) || name.to_lowercase() == "memory.md" {
            return Ok(false);
        }
        let Some(d) = self
            .memory_dirs()
            .into_iter()
            .find(|(p, _)| *p == proj)
            .map(|(_, x)| x)
        else {
            return Ok(false);
        };
        let (live, aside, index, kept) = (
            pjoin(&d, &name),
            pjoin(&d, &format!("{name}.off")),
            pjoin(&d, "MEMORY.md"),
            pjoin(&d, ".aside.json"),
        );
        // (a line of the index that is this file's)
        let mine = regex::bytes::Regex::new(&format!(
            r"\A(?-u:\s)*[-*+](?-u:\s)*\[(?-u:[^\]\n])*\]\((?:\./)?{}\)",
            esc(&name)
        ))?;
        let _held = MEM_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let here = listdir(&d)?;
        let want = if on {
            format!("{name}.off")
        } else {
            name.clone()
        };
        if !here.contains(&want)
            || !plain_file(if on { &aside } else { &live })
            || lexists(if on { &live } else { &aside })
        {
            return Ok(false); // (not there by that very name, not a plain file, or the other name is taken)
        }
        let read = if plain_file(&kept) {
            std::fs::read(&kept)
                .ok()
                .and_then(|b| String::from_utf8(b).ok())
                .and_then(|t| crate::py::loads(&t))
        } else {
            Some(json!({}))
        };
        let mut lines: Map<String, Value> = Map::new();
        if let Some(Value::Object(o)) = read {
            for (k, v) in o {
                if let Value::Array(a) = v {
                    lines.insert(
                        k,
                        Value::Array(a.into_iter().filter(Value::is_string).collect()),
                    );
                }
            }
        }
        let index_now = || -> Result<(Option<Vec<u8>>, Option<i128>)> {
            if !plain_file(&index) {
                return Ok((None, None));
            }
            let data = std::fs::read(&index)?;
            let stamp = std::fs::symlink_metadata(&index).map(|m| {
                use std::os::unix::fs::MetadataExt;
                i128::from(m.mtime()) * 1_000_000_000 + i128::from(m.mtime_nsec())
            })?;
            Ok((Some(data), Some(stamp)))
        };
        // (the index read, changed and put back, begun again when something else wrote it meanwhile)
        let rewrite = |change: &dyn Fn(&[u8]) -> Vec<u8>| -> Result<Option<Vec<u8>>> {
            for _ in 0..4 {
                let (data, stamp) = index_now()?;
                let Some(data) = data else { return Ok(None) };
                let new = change(&data);
                if new == data {
                    return Ok(Some(data));
                }
                if index_now()?.1 == stamp {
                    Self::put(&d, "MEMORY.md", &new)?;
                    return Ok(Some(new));
                }
            }
            bail!("the index kept changing")
        };
        let ours = |l: &[u8]| mine.is_match(l);
        if on {
            std::fs::hard_link(&aside, &live)?; // (never over a file that came to stand there meanwhile)
            std::fs::remove_file(&aside)?;
            let back: Vec<String> =
                lines
                    .get(&name)
                    .and_then(Value::as_array)
                    .map_or(Vec::new(), |a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(String::from))
                            .collect()
                    });
            let add = |data: &[u8]| -> Vec<u8> {
                let has = crate::py::byte_lines(data).into_iter().any(ours);
                if has || back.is_empty() {
                    return data.to_vec();
                }
                let nl: &[u8] = if data.windows(2).any(|w| w == b"\r\n") {
                    b"\r\n"
                } else {
                    b"\n"
                };
                let mut out = data.to_vec();
                if !data.is_empty() && !data.ends_with(b"\n") && !data.ends_with(b"\r") {
                    out.extend_from_slice(nl);
                }
                for x in &back {
                    out.extend_from_slice(x.trim_end_matches(['\r', '\n']).as_bytes());
                    out.extend_from_slice(nl);
                }
                out
            };
            if rewrite(&add)?.is_some() || back.is_empty() {
                lines.shift_remove(&name); // (kept until they are back in an index)
            }
            Self::put(
                &d,
                ".aside.json",
                dumps(&Value::Object(lines), json::INDENT1).as_bytes(),
            )?;
        } else {
            let (data, _) = index_now()?;
            let gone: Vec<Value> = crate::py::byte_lines(data.as_deref().unwrap_or(b""))
                .into_iter()
                .filter(|l| ours(l))
                .map(|l| Value::String(String::from_utf8_lossy(l).into_owned()))
                .collect();
            if !gone.is_empty() {
                // (kept first: whatever happens after, the lines are not lost)
                lines.insert(name.clone(), Value::Array(gone));
                Self::put(
                    &d,
                    ".aside.json",
                    dumps(&Value::Object(lines.clone()), json::INDENT1).as_bytes(),
                )?;
            }
            rewrite(&|data: &[u8]| {
                crate::py::byte_lines(data)
                    .into_iter()
                    .filter(|l| !ours(l))
                    .flatten()
                    .copied()
                    .collect()
            })?;
            std::fs::hard_link(&live, &aside)?;
            std::fs::remove_file(&live)?;
        }
        Ok(true)
    }

    /// The skills the agents can use: [{name, text, agent, scope}], the machine's own and those a repository carries
    /// (a repository's only when its file is a plain file inside it: a link could show any file of the machine).
    pub fn skills(&self, repos: &[String]) -> Vec<Value> {
        let mut out = Vec::new();
        let mut bases = vec![
            ("claude", pjoin(&self.claude, "skills"), String::new()),
            ("codex", pjoin(&self.codex, "skills"), String::new()),
        ];
        bases.extend(
            repos
                .iter()
                .map(|r| ("claude", pjoin(&pjoin(r, ".claude"), "skills"), r.clone())),
        );
        for (agent, base, scope) in bases {
            for f in skill_files(&base) {
                if !scope.is_empty()
                    && (!plain_file(&f)
                        || !realpath(&f).starts_with(&format!("{}/", realpath(&scope))))
                {
                    continue;
                }
                let (fm, body) = Self::front(&f, 4000);
                let get = |k: &str| crate::py::text(fm.get(k).unwrap_or(&Value::Null));
                let name = if get("name").is_empty() {
                    basename(&dirname(&f))
                } else {
                    get("name")
                };
                let text = if get("description").is_empty() {
                    body
                } else {
                    get("description")
                };
                out.push(json!({"name": clip(&name, 60), "text": clip(&text, 300), "agent": agent, "scope": scope, "scope_name": basename(&scope)}));
            }
        }
        out
    }
}

/// How often each tool was used since SINCE, by the steps in the record (those that are a tool's call, by its name):
/// [[name, count]], the most used first.
pub fn tools_used(book: &Book, since: f64) -> Result<Vec<Value>> {
    let mut n = Counter::default();
    book.read(|c| {
        let mut st = c.prepare("SELECT text FROM said WHERE who = 'tool' AND at >= ?")?;
        let mut rows = st.query([since])?;
        while let Some(r) = rows.next()? {
            let text: String = r.get(0)?;
            if let Some(m) = TOOL.captures(&text) {
                n.add(&m[1], 1);
            }
        }
        Ok(())
    })?;
    Ok(n.most_common(40)
        .into_iter()
        .map(|(k, v)| json!([k, v]))
        .collect())
}
