//! What the person wants their agents to work with: a model and an effort for each kind of agent, and a few lines in
//! words for all of them, everywhere and in one project (brief 61). Kept in the settings (`prefs`), given on the
//! command line of a new session; everywhere's also written into the agents' own settings, for a session opened by
//! hand in a terminal. A session gone on with keeps its own model: a preference is for what is new.
//!
//! In the settings: `prefs: {all: {claude: {model, effort}, codex: {…}, words}, projects: {ID: {the same,
//! folders}}}`, ID a matter's. (What an earlier version kept for Cursor there is neither used nor shown, and stays.)

use std::path::Path;
use std::sync::{LazyLock, Mutex};

use regex::Regex;
use serde_json::{Map, Value, json};
use sturnus_base::{py, py_len};

use crate::config::Config;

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

/// The settings of a scope: everywhere's (None), or a project's.
fn scope<'a>(cfg: &'a Value, project: Option<&str>) -> &'a Value {
    let prefs = py::get(cfg, "prefs");
    match project {
        None => py::get(prefs, "all"),
        Some(id) => py::get(py::get(prefs, "projects"), id),
    }
}

/// What a scope itself says for KIND.
pub fn said(cfg: &Value, project: Option<&str>, kind: &str) -> Pref {
    Pref::of_json(py::get(scope(cfg, project), kind))
}

/// What holds for a new session of KIND: the first of PROJECTS (the ids one project goes by: its own first, then
/// those merged into it) that says something, each word by itself; else everywhere's.
pub fn holds<'a>(cfg: &Value, projects: impl IntoIterator<Item = &'a str>, kind: &str) -> Pref {
    projects
        .into_iter()
        .map(|p| said(cfg, Some(p), kind))
        .chain(std::iter::once(said(cfg, None, kind)))
        .fold(Pref::default(), |have, next| have.or(&next))
}

/// The settings as the page shows them: a project made one with others says what `holds` for it, its own words first and
/// then theirs. PROJECTS: the ids each goes by, its own first.
pub fn shown(cfg: &Value, projects: &[Vec<String>]) -> Value {
    let mut of = Map::new();
    for ids in projects {
        let mut one = Map::new();
        for kind in KINDS {
            let said = ids.iter().map(|p| said(cfg, Some(p), kind));
            let p = said.fold(Pref::default(), |have, next| have.or(&next));
            if !p.is_empty() {
                one.insert(kind.into(), p.to_json());
            }
        }
        let words = |id: &String| py::text(py::get(scope(cfg, Some(id)), "words"));
        if let Some(words) = ids.iter().map(words).find(|w| !w.is_empty()) {
            one.insert("words".into(), words.into());
        }
        if let (Some(id), false) = (ids.first(), one.is_empty()) {
            of.insert(id.clone(), one.into());
        }
    }
    let mut all = scope(cfg, None).clone();
    if let Some(all) = all.as_object_mut() {
        all.shift_remove("cursor");
    }
    json!({"all": all, "projects": of})
}

/// Set what a scope says for KIND: everywhere (no PROJECT), or a project by the ids it goes by, its own first. (What the
/// ones made one with it said for KIND is said by it from then on.) What says nothing is taken out, and so is a
/// project of which nothing is left. Saved before it holds.
pub fn set(cfg: &Config, project: &[String], kind: &str, p: &Pref) -> std::io::Result<()> {
    let v = (!p.is_empty()).then(|| p.to_json());
    change(cfg, project, &[(kind, v)])
}

/// Set the words of a scope. A project's are kept with its FOLDERS: a session's start reads the settings and no
/// record, and finds its project by them (`words_for`).
pub fn set_words(
    cfg: &Config,
    project: &[String],
    text: &str,
    folders: &[String],
) -> std::io::Result<()> {
    let some = !text.is_empty();
    let words = ("words", some.then(|| json!(text)));
    let folders = ("folders", some.then(|| json!(folders)));
    if project.is_empty() {
        change(cfg, project, &[words])
    } else {
        change(cfg, project, &[words, folders])
    }
}

fn change(cfg: &Config, project: &[String], what: &[(&str, Option<Value>)]) -> std::io::Result<()> {
    let table = |v: Option<&Value>| match v {
        Some(Value::Object(o)) => o.clone(),
        _ => Map::new(),
    };
    let changed = |mut s: Map<String, Value>, own: bool| {
        for (k, v) in what {
            match v {
                Some(v) if own => s.insert(k.to_string(), v.clone()),
                _ => s.shift_remove(*k),
            };
        }
        s
    };
    cfg.part_saved("prefs", |prefs| {
        if project.is_empty() {
            let all = changed(table(prefs.get("all")), true);
            prefs.insert("all".into(), all.into());
            return;
        }
        let mut of = table(prefs.get("projects"));
        for (n, id) in project.iter().enumerate() {
            let one = changed(table(of.get(id)), n == 0);
            if one.is_empty() {
                of.shift_remove(id);
            } else {
                of.insert(id.clone(), one.into());
            }
        }
        prefs.insert("projects".into(), of.into());
    })
}

/// Everywhere's words, and those of the project whose folder holds one of PLACES (the first that is in one; of two
/// folders the one further in).
pub fn words_for(cfg: &Value, places: &[&str]) -> (String, String) {
    let clean = |v: &Value| clean_words(v.as_str().unwrap_or("")).unwrap_or_default();
    let of = |place: &str| {
        py::get(py::get(cfg, "prefs"), "projects")
            .as_object()?
            .values()
            .flat_map(|p| {
                let folders = py::get(p, "folders").as_array().into_iter().flatten();
                folders
                    .filter_map(Value::as_str)
                    .map(move |f| (f, py::get(p, "words")))
            })
            .filter(|(f, _)| f.len() > 1 && (place == *f || place.starts_with(&format!("{f}/"))))
            .max_by_key(|(f, _)| f.len())
            .map(|(_, w)| clean(w))
    };
    (
        clean(py::get(scope(cfg, None), "words")),
        places.iter().find_map(|p| of(p)).unwrap_or_default(),
    )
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
/// nothing to change) and put back, only when it is still what was read: looked at once more when what replaces it lies
/// ready beside it. A link stays one, and what it leads to is changed. One that was there and is gone is not made anew.
fn put_unchanged(
    file: &str,
    change: impl Fn(Option<&str>) -> std::io::Result<Option<String>>,
) -> std::io::Result<()> {
    // (one at a time of the deck's own; its agent keeps no lock, so an edit of its in the instant between the last look
    // and the putting back is not seen)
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
        let same = real(file).is_ok_and(|now| now == at) && read().is_ok_and(|now| now == was);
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

/// A statement of the top of a TOML text (before its first table): where its line begins, where it ends (past its
/// line's end), and, when it is `KEY = "text"`, the key and where the value stands, quotes and all.
#[derive(Debug, PartialEq)]
struct Line {
    from: usize,
    to: usize,
    key: String,
    value: Option<(usize, usize)>,
}

/// The statements before the first table of a TOML text, each once whatever it spans (a text in three quotes, a list
/// over many lines), and where they end. None: a text that is not closed.
fn top(t: &str) -> Option<(Vec<Line>, usize)> {
    let b = t.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        let from = i;
        // (white space, a comment, an empty line)
        while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        if b[i] == b'[' {
            return Some((out, from));
        }
        if matches!(b[i], b'\n' | b'\r' | b'#') {
            i = t[i..].find('\n').map_or(b.len(), |n| i + n + 1);
            continue;
        }
        let eq = i + t[i..].find('=')?;
        let key = t[i..eq].trim();
        // (a name may be spelt with escapes, and be the very one that is looked for)
        if key.contains('\\') {
            return None;
        }
        // (one pair of quotes round it is no part of it; any within them are)
        let bare = ['"', '\'']
            .iter()
            .find_map(|q| key.strip_prefix(*q)?.strip_suffix(*q));
        let key = bare.unwrap_or(key).to_string();
        i = eq + 1;
        while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
            i += 1;
        }
        let (start, mut depth, mut value) = (i, 0usize, None);
        while i < b.len() {
            match b[i] {
                b'"' | b'\'' => {
                    let q = b[i];
                    let three = [q, q, q];
                    let begin = i;
                    if b[i..].starts_with(&three) {
                        let close = std::str::from_utf8(&three).ok()?;
                        i += 3;
                        loop {
                            let n = i + t[i..].find(close)?;
                            // (an escaped quote does not close one of double quotes)
                            let slashes = b[..n].iter().rev().take_while(|c| **c == b'\\').count();
                            if q == b'"' && slashes % 2 == 1 {
                                i = n + 1;
                                continue;
                            }
                            i = n + 3;
                            // (up to two more quotes belong to the text)
                            while i < b.len() && b[i] == q {
                                i += 1;
                            }
                            break;
                        }
                    } else {
                        i += 1;
                        while b.get(i).is_some_and(|c| *c != q) {
                            if b[i] == b'\n' {
                                return None;
                            }
                            i += if q == b'"' && b[i] == b'\\' { 2 } else { 1 };
                        }
                        b.get(i)?;
                        i += 1;
                        if begin == start {
                            value = Some((begin, i));
                        }
                    }
                }
                b'[' | b'{' => {
                    depth += 1;
                    i += 1;
                }
                b']' | b'}' => {
                    depth = depth.checked_sub(1)?;
                    i += 1;
                }
                b'#' => i = t[i..].find('\n').map_or(b.len(), |n| i + n),
                b'\n' if depth == 0 => break,
                _ => i += 1,
            }
        }
        if depth > 0 {
            return None;
        }
        let to = (i + 1).min(b.len());
        out.push(Line {
            from,
            to,
            key,
            value,
        });
        i = to;
    }
    Some((out, t.len()))
}

/// The text a TOML string stands for, when it is a plain one (no escape).
fn plain(v: &str) -> Option<&str> {
    let q = v.chars().next()?;
    let inner = v.strip_prefix(q)?.strip_suffix(q)?;
    (q == '\'' || !inner.contains('\\')).then_some(inner)
}

/// The text of KEY at the top of the TOML text T.
fn toml_get(t: &str, key: &str) -> Option<String> {
    let (lines, _) = top(t)?;
    let l = lines.iter().find(|l| l.key == key)?;
    l.value
        .and_then(|(a, z)| plain(&t[a..z]))
        .map(str::to_string)
}

/// T with KEY = "V" at its top, all else as it is, byte for byte. None: it cannot be (T is not understood, KEY is
/// there twice, or is no plain text on one line).
fn toml_set(t: &str, key: &str, v: &str) -> Option<String> {
    let (lines, _) = top(t)?;
    let mine: Vec<&Line> = lines.iter().filter(|l| l.key == key).collect();
    let out = match mine[..] {
        [] => {
            // (after the last of the top's own, so that comments over a table stay with it)
            let at = lines.last().map_or(0, |l| l.to);
            let nl = if at > 0 && !t[..at].ends_with('\n') {
                "\n"
            } else {
                ""
            };
            format!("{}{nl}{key} = \"{v}\"\n{}", &t[..at], &t[at..])
        }
        [one] => {
            let (a, z) = one.value?;
            plain(&t[a..z])?;
            format!("{}\"{v}\"{}", &t[..a], &t[z..])
        }
        _ => return None,
    };
    (toml_get(&out, key).as_deref() == Some(v)).then_some(out)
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
            assert_eq!(
                words_for(&cfg, &places),
                ("All".to_string(), want.to_string()),
                "{places:?}"
            );
        }
        assert_eq!(words_for(&json!({}), &["/w"]), Default::default());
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
        }}});
        let ids = |of: &[&str]| of.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(
            shown(&cfg, &[ids(&["m1", "m2"]), ids(&["m3"]), ids(&["m4"])]),
            json!({"all": {"claude": {"model": "opus"}}, "projects": {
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
    fn a_project_s_word_goes_before_everywhere_s_each_by_itself() {
        let cfg = json!({"prefs": {
            "all": {"claude": {"model": "opus", "effort": "high"}},
            "projects": {"m1": {"claude": {"model": "fable"}}, "m2": {"claude": {"effort": "max"}, "codex": {"model": "x"}}},
        }});
        assert_eq!(holds(&cfg, [], "claude"), p("opus", "high"));
        assert_eq!(holds(&cfg, ["m1"], "claude"), p("fable", "high"));
        assert_eq!(holds(&cfg, ["m1", "m2"], "claude"), p("fable", "max"));
        assert_eq!(holds(&cfg, ["m2"], "codex"), p("x", ""));
        assert_eq!(holds(&json!({}), ["m2"], "codex"), p("", ""));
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
        let of = |places: &[&str]| words_for(&cfg, places).1;
        assert_eq!(words_for(&cfg, &[]), ("be brief".into(), String::new()));
        assert_eq!(of(&["/w/one/src"]), "one");
        assert_eq!(of(&["/w/old"]), "one");
        assert_eq!(of(&["/w/one/inner/x"]), "inner");
        assert_eq!(of(&["/w", "/w/one"]), "one");
        assert_eq!(of(&["/w/oneself"]), "");
        assert_eq!(words_for(&json!({}), &["/w/one"]), Default::default());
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
