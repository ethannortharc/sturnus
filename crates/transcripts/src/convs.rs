//! The conversations on disk: each a session that can be taken up again.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::sync::LazyLock;

use regex::bytes::Regex;
use serde_json::Value;

use crate::codex::codex_meta;
use crate::items::opening;
use crate::py::{
    self, Obj, TextFile, at, basename, float_repr, getmtime, glob, head, isdir, loads, loads_bytes,
    py_str, readline, squash, strptime, timegm, truthy, under_home,
};

/// An ISO time from a conversation file (UTC), as seconds.
pub fn stamp(ts: &Value) -> Option<i64> {
    strptime(head(&py_str(ts), 19), ':').map(timegm)
}

/// (how a person's own Claude Code conversation was entered; 'sdk-cli' is a run with no window)
pub const CLAUDE_OWN: &[&str] = &["cli", "claude-desktop"];
/// (the person's own name for it first)
pub const TITLE_LINES: &[(&str, &str)] = &[
    ("custom-title", "customTitle"),
    ("agent-name", "agentName"),
    ("ai-title", "aiTitle"),
];

fn has(raw: &[u8], w: &[u8]) -> bool {
    raw.windows(w.len()).any(|x| x == w)
}

/// What a Claude Code conversation is called: the name the person gave it, else the one Claude Code made up; else ''.
pub fn conv_title(path: &str) -> String {
    let mut rows: Vec<Vec<u8>> = vec![];
    let read = |rows: &mut Vec<Vec<u8>>| -> io::Result<()> {
        let mut f = BufReader::new(File::open(path)?);
        for _ in 0..60 {
            rows.push(readline(&mut f, 400_000)?);
        }
        let size = fs::metadata(path)?.len();
        let mut f = f.into_inner();
        f.seek(SeekFrom::Start(size.saturating_sub(300_000)))?;
        let mut rest = vec![];
        f.read_to_end(&mut rest)?;
        rows.extend(rest.split(|b| *b == b'\n').map(<[u8]>::to_vec));
        Ok(())
    };
    if read(&mut rows).is_err() {
        return String::new();
    }
    let mut best: HashMap<&str, String> = HashMap::new();
    for raw in rows {
        if !has(&raw, b"-title\"") && !has(&raw, b"\"agent-name\"") {
            continue;
        }
        let Some(Value::Object(d)) = loads_bytes(&raw) else {
            continue;
        };
        for (typ, key) in TITLE_LINES {
            if at(&d, "type").as_str() == Some(typ) && truthy(at(&d, key)) {
                best.insert(typ, py_str(at(&d, key)));
            }
        }
    }
    TITLE_LINES
        .iter()
        .find_map(|(t, _)| best.get(t).cloned())
        .unwrap_or_default()
}

/// The person's first words in a conversation, as one short line: what it is called when nothing names it.
pub fn first_ask(path: &str) -> String {
    opening(path, 400)
        .first()
        .map(|l| head(&squash(l.strip_prefix("用户: ").unwrap_or(l)), 60).to_owned())
        .unwrap_or_default()
}

/// A Claude Code conversation's file, by its first lines: (how it was entered — 'cli' at a terminal, 'sdk-cli' a
/// run with no window, 'side' a sub-agent's; None when it does not say —, its folder, when it began). An error when
/// the file cannot be read.
pub fn claude_head(f: &str) -> io::Result<(Value, Value, Value)> {
    let (mut entry, mut folder, mut began) = (Value::Null, Value::Null, Value::Null);
    let mut h = BufReader::new(File::open(f)?);
    for _ in 0..60 {
        let raw = readline(&mut h, 400_000)?;
        if raw.is_empty() || (truthy(&entry) && truthy(&folder) && truthy(&began)) {
            break;
        }
        let Some(Value::Object(d)) = loads_bytes(&raw) else {
            continue;
        };
        if truthy(at(&d, "isSidechain")) {
            entry = "side".into();
            break;
        }
        if !truthy(&entry) {
            entry = at(&d, "entrypoint").clone();
        }
        if !truthy(&folder) {
            folder = at(&d, "cwd").clone();
        }
        if !truthy(&began) {
            began = at(&d, "timestamp").clone();
        }
    }
    Ok((entry, folder, began))
}

static ENTRYPOINT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?-u)"entrypoint":[ \t\n\r\x0b\x0c]*"([^"]*)""#).unwrap());

/// `str(entry or '')`: what amail's own_entry is given.
fn entry_word(v: &Value) -> String {
    if truthy(v) { py_str(v) } else { String::new() }
}

/// Whether a Claude Code conversation's file says it was a run with no window, a program's call and not a person's:
/// it began as one, and nothing in its last lines was entered by a person (who may take such a conversation up at a
/// terminal later: it is theirs then). OWN_ENTRY is amail's `own_entry`.
pub fn claude_run(f: &str, own_entry: &dyn Fn(&str) -> bool) -> bool {
    if f.is_empty() {
        return false;
    }
    let Ok((entry, _, _)) = claude_head(f) else {
        return false;
    };
    if own_entry(&entry_word(&entry)) {
        return false;
    }
    let mut tail = vec![];
    let mut read = || -> io::Result<()> {
        let mut h = File::open(f)?;
        let size = fs::metadata(f)?.len();
        h.seek(SeekFrom::Start(size.saturating_sub(400_000)))?;
        h.read_to_end(&mut tail)?;
        Ok(())
    };
    if read().is_err() {
        return false;
    }
    ENTRYPOINT
        .captures_iter(&tail)
        .all(|e| !own_entry(&String::from_utf8_lossy(&e[1])))
}

/// Claude Code's conversations on disk that no session has yet and a person could take up again: entered at a
/// terminal or in the desktop app (not a run with no window, not a sub-agent's), with something asked in them, their
/// folder still there. KNOWN: the (kind, conversation) pairs the record has.
pub fn claude_convs(known: &HashSet<(String, String)>) -> Vec<Obj> {
    let cache = sturnus_base::paths::cache().to_string_lossy().into_owned();
    let mut out = vec![];
    for f in glob(&under_home(".claude/projects/*/*.jsonl")) {
        let name = basename(&f);
        let conv = name[..name.len() - 6].to_owned();
        if known.contains(&("claude".to_owned(), conv.clone())) {
            continue;
        }
        let Ok((entry, folder, began)) = claude_head(&f) else {
            continue;
        };
        let Ok(at) = getmtime(&f) else {
            continue;
        };
        if !CLAUDE_OWN.iter().any(|e| entry.as_str() == Some(e)) || !truthy(&folder) {
            continue;
        }
        // (a folder that is no text: the Python raises at startswith; here it is no folder)
        let Some(dir) = folder.as_str() else {
            continue;
        };
        if dir.starts_with(&cache) || !isdir(dir) {
            continue;
        }
        let ask = first_ask(&f);
        if !ask.is_empty() {
            let title = conv_title(&f);
            let mut c = Obj::new();
            c.insert("kind".into(), "claude".into());
            c.insert("conv".into(), conv.into());
            c.insert("path".into(), f.clone().into());
            c.insert("folder".into(), folder.clone());
            c.insert(
                "began".into(),
                stamp(&began)
                    .filter(|s| *s != 0)
                    .map_or(Value::from(at), Value::from),
            );
            c.insert("at".into(), at.into());
            c.insert(
                "title".into(),
                if title.is_empty() { ask } else { title }.into(),
            );
            out.push(c);
        }
    }
    out
}

/// A value as a key of a Python dict: equal keys as Python takes them equal (1, 1.0 and True are one key), None for
/// what cannot be one (a list, a dict).
fn hash_key(v: &Value) -> Option<String> {
    Some(match v {
        Value::Null => "None".into(),
        Value::Bool(b) => format!("n:{}", *b as u8),
        Value::Number(n) => match (n.as_i64(), n.as_u64(), n.as_f64()) {
            (Some(i), _, _) => format!("n:{i}"),
            (_, Some(u), _) => format!("n:{u}"),
            (_, _, Some(f)) if f.fract() == 0.0 && f.abs() < 9.2e18 => format!("n:{}", f as i64),
            (_, _, Some(f)) => format!("n:{}", float_repr(f)),
            _ => return None,
        },
        Value::String(s) => format!("s:{s}"),
        _ => return None,
    })
}

/// Codex's threads on disk likewise: a window's or the desktop app's, not a run with no window or a sub-agent's.
/// An error where the Python raises: Codex's index of names unreadable as text or holding a line that is JSON but no
/// object, a thread's id that is a list or a dict, a thread's file gone between being found and being timed.
pub fn codex_convs(known: &HashSet<(String, String)>) -> anyhow::Result<Vec<Obj>> {
    let mut names: HashMap<String, Value> = HashMap::new();
    // (read as text: a byte that is no UTF-8 raises out of the Python's loop; another error of reading ends it, and
    // what was read stands)
    if let Ok(mut f) = TextFile::open(&under_home(".codex/session_index.jsonl")) {
        loop {
            let l = match f.readline() {
                Ok(Some(l)) => l,
                Ok(None) => break,
                Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                    anyhow::bail!("UnicodeDecodeError: {e}")
                }
                Err(_) => break,
            };
            let Some(d) = loads(&l) else {
                continue;
            };
            let Some(d) = d.as_object() else {
                anyhow::bail!("AttributeError: a line of Codex's session index is no object");
            };
            let name = at(d, "thread_name");
            let name = if truthy(name) {
                name.clone()
            } else {
                Value::from("")
            };
            if let Some(k) = d.get("id").and_then(hash_key) {
                names.insert(k, name);
            }
        }
    }
    let mut out = vec![];
    for f in glob(&under_home(".codex/sessions/*/*/*/rollout-*.jsonl")) {
        let m = codex_meta(&f);
        let (conv, folder) = (at(&m, "id"), at(&m, "cwd"));
        if !truthy(conv) {
            continue;
        }
        let Some(key) = hash_key(conv) else {
            anyhow::bail!("TypeError: unhashable type: a thread's id");
        };
        if conv
            .as_str()
            .is_some_and(|c| known.contains(&("codex".to_owned(), c.to_owned())))
            || at(&m, "originator").as_str() == Some("codex_exec")
            || at(&m, "source").as_str().is_none_or(|s| s == "exec")
            || !truthy(folder)
            || !folder.as_str().is_some_and(isdir)
        {
            continue;
        }
        let title = match names.get(&key) {
            Some(n) if truthy(n) => n.clone(),
            _ => Value::from(first_ask(&f)),
        };
        if truthy(&title) {
            let at = getmtime(&f)?;
            let mut c = Obj::new();
            c.insert("kind".into(), "codex".into());
            c.insert("conv".into(), conv.clone());
            c.insert("path".into(), f.clone().into());
            c.insert("folder".into(), folder.clone());
            c.insert(
                "began".into(),
                stamp(py::at(&m, "timestamp"))
                    .filter(|s| *s != 0)
                    .map_or(Value::from(at), Value::from),
            );
            c.insert("at".into(), at.into());
            c.insert("title".into(), title);
            out.push(c);
        }
    }
    Ok(out)
}
