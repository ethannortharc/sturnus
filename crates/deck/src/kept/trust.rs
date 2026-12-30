//! Whether the agents trust the folder a session is opened in: told to them before its terminal opens, so that it is
//! ready to work and does not stand at a question first. (New after 0.66.1, brief 77.)
//!
//! The question ("do you trust this folder?") is Claude Code's and Codex's own. Each keeps a list of its own of what
//! the person said yes to, and looks for one place in it:
//!
//! - **Claude Code** in `.claude.json` (in the home folder, or where `CLAUDE_CONFIG_DIR` says): `projects["PLACE"]` with
//!   `hasTrustDialogAccepted`. Its documentation names this field as the way to say it by hand.
//! - **Codex** in its `config.toml`: `[projects."PLACE"]` with `trust_level = "trusted"`. In no repository it asks only
//!   where the folder has settings of its own for it (`.codex`).
//!
//! PLACE is the main checkout of the repository, for its worktrees and for the folders in it too; in no repository,
//! the folder itself (`At` says it to the letter). A folder above that is trusted does not speak for a repository in it:
//! that is why a person whose projects lie side by side in one folder was asked anew for each of them. Where git has no
//! checkout to name (beside the worktrees of a bare repository, in the folder that holds it), the agent asks.
//!
//! - **What the person opens, they trust** (`By::Person`: from the page, at the command line, set by the clock; a
//!   session gone on with). One switch takes that back: `config::trust_folders`.
//! - **What a session opens by itself is trusted only where the person has said so before** (`By::Session`): one of the
//!   two lists has it. A trusted repository's own settings are followed, and may run commands (its hooks): one an agent
//!   has just fetched from somewhere is not the agent's to trust. There its agent asks, as before. The record keeps
//!   whose word a session was opened at, for as long as it has the session (`by::asked`).
//! - **What the person said no to stays so** (Codex's `trust_level = "untrusted"`), for the other agent too: to the
//!   folder, to its checkout or to its repository. A yes to one worktree does not take a no to the repository away. Where
//!   Codex's settings cannot be read or told apart there may be one: then nothing is noted, for neither.
//! - **Never the home folder, nor one that holds it**: that would be everything the person has. (Claude Code keeps no
//!   trust of the home folder in any case: it asks there each time.)
//! - **Nothing here holds a session up** for longer than git and Claude Code's lock are waited for (`GIT_SECS`, `WAIT`).
//!   What cannot be read, told apart or written is left as it is; the agent then asks in its terminal, as it did before.
//! - **What the person's files say stays as it is, byte for byte**, but for the one thing noted.

use std::io::{Error, ErrorKind, Result};
use std::ops::Range;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Value, json};
use sturnus_base::{paths, py, toml};

use super::git::where_sure;
use crate::catalog::{own_files, own_json};
use crate::prefs::put_unchanged;
use crate::util::gone;

/// Who opens a session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum By {
    Person,
    /// A session, at its own word (`amail session start`, `amail pass`, a team it put on something).
    Session,
}

/// The folder CWD noted as trusted in the list of the agent KIND, which is about to be started there, as far as BY may
/// say so and the person wants it (WANTED: asked again when it is written). What could not be noted is told in the log.
pub(super) fn note(wanted: &dyn Fn() -> bool, kind: &str, cwd: &str, by: By) {
    // (a deck to try things on changes nothing of the person's)
    if !["claude", "codex"].contains(&kind) || paths::dry() || !wanted() {
        return;
    }
    if let Err(e) = noted(wanted, kind, cwd, by) {
        tracing::warn!("trust: {kind} asks about {cwd} itself: {e}");
    }
}

fn noted(wanted: &dyn Fn() -> bool, kind: &str, cwd: &str, by: By) -> Result<()> {
    let Some(at) = At::of(cwd)? else {
        return Ok(());
    };
    let (claude, codex) = (claude_file(), own_files().1);
    let is = || claude_says(&claude, &at.claude);
    // Whether it may be noted, by all the person has said until now: TEXT is what Codex's settings say.
    // (the whole repository: a yes to one worktree of it is not one to all that Claude Code's list would speak for)
    let may = |text: &str| -> Result<bool> {
        Ok(wanted()
            && !at.refused(text)?
            && (by == By::Person || is() || codex_says(text, at.whole())?.0 == Some(true)))
    };
    if !may(&text_of(&codex)?)? {
        return Ok(());
    }
    // (asked again as it is written: a lock may have been waited for, and the person may have changed their mind)
    match kind {
        "claude" if !is() => claude_put(&claude, &at.claude, &|| may(&text_of(&codex)?)),
        "codex" if at.codex_asks() => {
            codex_put(&codex, &at.codex, &|text| Ok(!at.told(text)? && may(text)?))
        }
        _ => Ok(()),
    }
}

/// What stands in the FILE of an agent's own; nothing where there is none. Err: it cannot be read, or is a link to one
/// that is not there just now.
fn text_of(file: &str) -> Result<String> {
    match std::fs::metadata(file) {
        Err(e) if e.kind() == ErrorKind::NotFound && gone(file) => return Ok(String::new()),
        Ok(m) if !m.is_file() => return Err(odd(file, "not a file")),
        _ => {}
    }
    std::fs::read_to_string(file).map_err(|e| Error::new(e.kind(), format!("{file}: {e}")))
}

/// Where a folder is, for the agents' lists; each spelt as the disk has it. (In no repository all four are the folder.)
struct At {
    here: String,
    /// The top of its checkout: a worktree's own.
    top: String,
    /// What Claude Code goes by: the repository's main checkout; for a worktree the folder that holds its repository's
    /// `.git`, or, where that has another name (a bare repository, a submodule), the git folder itself. (Seen: it names
    /// the place in its question.)
    claude: String,
    /// What Codex goes by, after its own word for `here` and for `top`: for a worktree the folder beside its
    /// repository's git folder that has it as its own (`main_of`); where none has, the worktree.
    codex: String,
    repo: bool,
}

/// How long git is waited for, which says where a folder is in some thousandths of a second.
const GIT_SECS: u32 = 3;

impl At {
    /// None: its place is the home folder, or holds it. Err: it cannot be told (git does not say).
    fn of(cwd: &str) -> Result<Option<At>> {
        // (the system's own answer, not `py::realpath`: on a disk that does not tell capitals apart it gives back the
        // name as it is on the disk, as the agents' own does)
        let real = |p: &str| -> Result<String> {
            let p = std::fs::canonicalize(p)?.into_os_string().into_string();
            p.map_err(|_| odd(cwd, "its name is no text"))
        };
        let here = real(cwd)?;
        let its = match where_sure(&here, GIT_SECS).map_err(|why| odd("git", &why))? {
            Some([common, top, own]) => {
                let top = real(&top)?;
                if !Path::new(&here).starts_with(&top) {
                    return Err(odd("git", &format!("its checkout is said to be {top}")));
                }
                let (claude, codex) = match own != common && is_worktree(&own, &top) {
                    false => (top.clone(), top.clone()),
                    true => (
                        real(common.strip_suffix("/.git").unwrap_or(&common))?,
                        main_of(&common).map_or(Ok(top.clone()), |main| real(&main))?,
                    ),
                };
                At {
                    here,
                    top,
                    claude,
                    codex,
                    repo: true,
                }
            }
            None => At {
                top: here.clone(),
                claude: here.clone(),
                codex: here.clone(),
                here,
                repo: false,
            },
        };
        let home = real(&paths::home().to_string_lossy())?;
        let holds = |p: &String| Path::new(&home).starts_with(p);
        Ok((!holds(&its.claude) && !holds(&its.codex)).then_some(its))
    }

    /// Whether Codex asks about a folder it knows nothing of.
    fn codex_asks(&self) -> bool {
        self.repo || Path::new(&self.here).join(".codex").is_dir()
    }

    /// Whether Codex's settings TEXT have anything of it, so that a word more would not be heard: Codex goes by the first
    /// that is there of the folder, its checkout and its repository, be it one that says nothing of trust.
    fn told(&self, text: &str) -> Result<bool> {
        for p in [&self.here, &self.top, &self.codex] {
            if codex_says(text, p)?.1 {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// What stands for the whole of it in Codex's settings: what Codex goes by, but where that is one worktree alone.
    fn whole(&self) -> &str {
        match self.codex == self.top {
            true => &self.claude,
            false => &self.codex,
        }
    }

    /// Whether they have a no to it: to the folder, its checkout or its repository, whatever a nearer word says. (That
    /// one is for the nearer place; Claude Code's list speaks for the whole repository.)
    fn refused(&self, text: &str) -> Result<bool> {
        for p in [&self.here, &self.top, &self.codex, &self.claude] {
            if codex_says(text, p)?.0 == Some(false) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// The folder in which the git folder COMMON lies, where that one has it as its own: it is its `.git`, or what the file
/// `.git` there names (a bare repository kept as `.bare` beside its worktrees, say).
fn main_of(common: &str) -> Option<String> {
    let main = Path::new(common).parent()?;
    let git = main.join(".git");
    let its = match git.is_dir() {
        true => git,
        false => main.join(
            std::fs::read_to_string(git)
                .ok()?
                .trim()
                .strip_prefix("gitdir:")?
                .trim(),
        ),
    };
    let same = its.canonicalize().ok()? == Path::new(common).canonicalize().ok()?;
    same.then(|| main.to_string_lossy().into_owned())
}

/// Whether the git folder OWN is one that its repository keeps for the worktree TOP. (A `.git` file that names it is soon
/// written: a folder that only says it is a worktree of a repository is no reason to trust that one.)
fn is_worktree(own: &str, top: &str) -> bool {
    let said = std::fs::read_to_string(Path::new(own).join("gitdir")).unwrap_or_default();
    let at = Path::new(own).join(said.trim_end());
    let real = at.parent().and_then(|p| p.canonicalize().ok());
    at.ends_with(".git") && real.is_some_and(|p| p == Path::new(top))
}

fn odd(file: &str, why: &str) -> Error {
    Error::new(ErrorKind::InvalidData, format!("{file}: {why}"))
}

// ---------- Claude Code ----------

/// Where Claude Code keeps what it knows of its projects.
fn claude_file() -> String {
    match std::env::var("CLAUDE_CONFIG_DIR") {
        Ok(conf) if !conf.is_empty() => py::pjoin(&conf, ".claude.json"),
        _ => py::expanduser("~/.claude.json"),
    }
}

fn claude_says(file: &str, place: &str) -> bool {
    own_json(Path::new(file))
        .is_some_and(|s| s["projects"][place]["hasTrustDialogAccepted"] == json!(true))
}

/// The one field set for PLACE, under the lock Claude Code itself takes for every change of this file: its sessions
/// write into it all the time, each what it has just read with its own change in it. MAY: whether it may be, asked once
/// the lock is had. One that was never run here has no such file, and is not given one.
fn claude_put(file: &str, place: &str, may: &dyn Fn() -> Result<bool>) -> Result<()> {
    if !Path::new(file).exists() {
        return Ok(());
    }
    let held = Held::take(format!("{file}.lock"), WAIT)?;
    put_unchanged(file, |was| {
        let new = match was {
            Some(was) if may()? => with_accepted(was, place).map_err(|why| odd(file, why))?,
            _ => None,
        };
        // (a machine that slept in between comes back to a lock that was cleared away: the file is another's to write)
        match new.is_none() || held.still() {
            true => Ok(new),
            false => Err(odd(file, "its lock was lost")),
        }
    })
}

/// Claude Code's TEXT with PLACE trusted, all else as it is, byte for byte. None: it says so already. Err: it is not JSON,
/// or has something else where its projects stand, which is not this program's to mend.
fn with_accepted(text: &str, place: &str) -> std::result::Result<Option<String>, &'static str> {
    let read = |t: &str| -> std::result::Result<Value, &'static str> {
        serde_json::from_str(t.trim_start_matches('\u{feff}')).map_err(|_| "not JSON")
    };
    let mut want = read(text)?;
    let way = ["projects", place, "hasTrustDialogAccepted"];
    let line = |deep: usize| format!("\n{}", "  ".repeat(deep));
    let mut at = text
        .find('{')
        .filter(|_| want.is_object())
        .ok_or("no object")?;
    let mut out = None;
    for (deep, key) in way.iter().enumerate() {
        let (all, end) = members(text, at).ok_or("no object")?;
        // (of two that have one name the last is the one that is read)
        if let Some((_, its)) = all.iter().rfind(|(name, _)| name == key) {
            if deep + 1 < way.len() {
                at = its.start;
                continue;
            }
            if &text[its.clone()] == "true" {
                return Ok(None);
            }
            out = Some([&text[..its.start], "true", &text[its.end..]].concat());
        } else {
            // (with all that belongs below it, laid out as Claude Code does)
            let mut its = "true".to_string();
            for n in (deep + 1..way.len()).rev() {
                its = format!("{{{}{}: {its}{}}}", line(n + 1), json!(way[n]), line(n));
            }
            let its = format!("{}{}: {its}", line(deep + 1), json!(key));
            out = Some(match all.last() {
                Some((_, last)) => [&text[..last.end], ",", &its, &text[last.end..]].concat(),
                None => [&text[..=at], &its, &line(deep), &text[end..]].concat(),
            });
        }
        break;
    }
    let out = out.ok_or("no object")?;
    want[way[0]][way[1]][way[2]] = json!(true);
    if read(&out)? != want {
        return Err("it could not be told apart");
    }
    Ok(Some(out))
}

type Members = Vec<(String, Range<usize>)>;

/// What stands in the object that begins at AT in TEXT, which is JSON: each name with the place of its value, and where the
/// object ends. None: no object begins there.
fn members(text: &str, at: usize) -> Option<(Members, usize)> {
    let b = text.as_bytes();
    let on = |i: usize| {
        let rest = b.get(i..).unwrap_or_default();
        i + rest.iter().take_while(|c| c.is_ascii_whitespace()).count()
    };
    // (behind the last quote of the words that begin at I)
    let words = |mut i: usize| -> Option<usize> {
        i += 1;
        while *b.get(i)? != b'"' {
            i += if b[i] == b'\\' { 2 } else { 1 };
        }
        Some(i + 1)
    };
    let mut i = on((*b.get(at)? == b'{').then_some(at + 1)?);
    let mut all = Vec::new();
    while *b.get(i)? != b'}' {
        let to = words(i)?;
        let name = serde_json::from_str(text.get(i..to)?).ok()?;
        let from = on(on(to) + 1);
        let (mut end, mut deep) = (from, 0);
        loop {
            match *b.get(end)? {
                b'"' => {
                    end = words(end)?;
                    continue;
                }
                b'{' | b'[' => deep += 1,
                b'}' | b']' if deep > 0 => deep -= 1,
                b'}' | b',' if deep == 0 => break,
                _ => {}
            }
            end += 1;
        }
        all.push((name, from..from + text.get(from..end)?.trim_end().len()));
        i = if b[end] == b',' { on(end + 1) } else { end };
    }
    Some((all, i))
}

/// How long the lock of another is waited for. (It is held for some thousandths of a second; one left behind by a
/// process that was ended is Claude Code's to clear away, after ten.)
const WAIT: Duration = Duration::from_millis(1500);

/// A lock as Claude Code takes it: a folder that is there while one writes. Kept with what tells it from another of the
/// same name: one that was cleared away and taken anew is not this one's to let go.
struct Held(String, Option<Which>);

type Which = (u64, u64, Option<SystemTime>);

fn which(dir: &str) -> Option<Which> {
    let m = std::fs::symlink_metadata(dir).ok()?;
    Some((m.dev(), m.ino(), m.created().ok()))
}

impl Held {
    fn take(dir: String, wait: Duration) -> Result<Held> {
        let until = Instant::now() + wait;
        loop {
            match std::fs::create_dir(&dir) {
                Ok(()) => {
                    let id = which(&dir);
                    return Ok(Held(dir, id));
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists && Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(15));
                }
                Err(e) => return Err(Error::new(e.kind(), format!("{dir}: {e}"))),
            }
        }
    }

    /// Whether it is this one's still.
    fn still(&self) -> bool {
        self.1.is_some() && which(&self.0) == self.1
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if self.still() {
            let _ = std::fs::remove_dir(&self.0);
        }
    }
}

// ---------- Codex ----------

/// What Codex's settings TEXT say of PLACE: that it is trusted, that it is not (any other word), or nothing; and whether
/// they have anything of it at all. Err: they cannot be told apart, say it twice, or have it in a way that is not read
/// here (their projects in one line).
fn codex_says(text: &str, place: &str) -> Result<(Option<bool>, bool)> {
    let not = || odd("config.toml", "its lines could not be told apart");
    let text = text.trim_start_matches('\u{feff}');
    let (mut said, mut its) = (None, false);
    for t in toml::tables(text).ok_or_else(not)? {
        let table: Vec<&str> = t.name.iter().map(String::as_str).collect();
        match table[..] {
            ["projects", ..] if t.one_of => return Err(not()),
            ["projects", p, ..] if p == place => its = true,
            _ => {}
        }
        for l in &t.lines {
            let (name, _) = toml::name(&text[l.from..]).ok_or_else(not)?;
            let whole: Vec<&str> = (table.iter().copied())
                .chain(name.iter().map(String::as_str))
                .collect();
            match whole[..] {
                ["projects", p, "trust_level"] if p == place && said.is_none() => {
                    let v = l.value.and_then(|(a, z)| toml::plain(&text[a..z]));
                    said = Some(v == Some("trusted"));
                }
                ["projects", p, "trust_level"] if p == place => return Err(not()),
                ["projects"] => return Err(not()),
                ["projects", p] if p == place => return Err(not()),
                ["projects", p, ..] if p == place => its = true,
                _ => {}
            }
        }
    }
    Ok((said, its || said.is_some()))
}

/// A table for PLACE put behind all that Codex's settings say. MAY: whether it may be, as they now are. One that was
/// never set up here has no folder for them, and is not given one.
fn codex_put(file: &str, place: &str, may: &dyn Fn(&str) -> Result<bool>) -> Result<()> {
    if !Path::new(file).parent().is_some_and(Path::is_dir) {
        return Ok(());
    }
    put_unchanged(file, |was| match was.unwrap_or("") {
        was if may(was)? => with_trusted(was, place),
        _ => Ok(None),
    })
}

/// The settings TEXT with PLACE trusted, all else as it is, byte for byte. None: they say something of it already.
fn with_trusted(text: &str, place: &str) -> Result<Option<String>> {
    match codex_says(text, place)? {
        (Some(_), _) => return Ok(None),
        // (a second table of one name would be no settings any more, and Codex would not start)
        (None, true) => return Err(odd("config.toml", "it has something else of the place")),
        _ => {}
    }
    let cannot = || odd("config.toml", "a name that is not written here");
    // (in the quotes that need no escapes; a name for which there are none is left to Codex)
    let q = match place {
        p if p.chars().any(char::is_control) => return Err(cannot()),
        p if !p.contains(['"', '\\']) => '"',
        p if !p.contains('\'') => '\'',
        _ => return Err(cannot()),
    };
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let gap = match text {
        "" => String::new(),
        t if t.ends_with('\n') => end.to_string(),
        _ => end.repeat(2),
    };
    let out = format!("{text}{gap}[projects.{q}{place}{q}]{end}trust_level = \"trusted\"{end}");
    match codex_says(&out, place)?.0 {
        Some(true) => Ok(Some(out)),
        _ => Err(cannot()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    #[test]
    fn what_codex_s_settings_say_of_a_place() {
        let says = |t: &str| codex_says(t, "/w/a b").ok().map(|(word, _)| word);
        for (t, want) in [
            ("", None),
            (
                "model = \"m\"\n[projects.\"/w\"]\ntrust_level = \"trusted\"\n",
                None,
            ),
            (
                "[projects.\"/w/a b\"]\ntrust_level = \"trusted\"\n",
                Some(true),
            ),
            (
                "\u{feff}[projects.'/w/a b'] # mine\r\ntrust_level = 'trusted'\r\n",
                Some(true),
            ),
            (
                "[projects]\n\"/w/a b\".trust_level = \"trusted\"\n",
                Some(true),
            ),
            ("projects.\"/w/a b\".trust_level = \"trusted\"", Some(true)),
            (
                "[projects.\"/w/a b\"]\ntrust_level = \"untrusted\"\n",
                Some(false),
            ),
            (
                "[projects.\"/w/a b\"]\ntrust_level = \"some day\"\n",
                Some(false),
            ),
            // (another's, written in one line, is no matter)
            (
                "[projects]\n\"/w/c\" = { trust_level = \"trusted\" }\n",
                None,
            ),
            (
                "[projects]\n\"/x='''\" = {trust_level=\"trusted\"}\n\"/w/a b\".trust_level = \"untrusted\"\n# '''\n",
                Some(false),
            ),
            // (words that only look like it)
            (
                "note = '''\n[projects.\"/w/a b\"]\ntrust_level = \"trusted\"\n'''\n",
                None,
            ),
        ] {
            assert_eq!(says(t), Some(want), "{t}");
        }
        // (something of the place, and nothing of trust: no second table of its name is put there)
        for t in [
            "[projects.\"/w/a b\"]\nother = 1\n",
            "[projects.\"/w/a b\".more]\nother = 1\n",
            "projects.\"/w/a b\".other = 1\n",
            "[projects]\n\"/w/a b\".other = 1\n",
            "[projects]\n\"/w/a b\".more.other = 1\n",
            "[projects]\n\"/w/a b\".trust_level.other = 1\n",
        ] {
            assert_eq!(codex_says(t, "/w/a b").unwrap(), (None, true), "{t}");
            assert!(with_trusted(t, "/w/a b").is_err(), "{t}");
            // (another's is no matter)
            let out = with_trusted(t, "/w/a").unwrap().unwrap();
            assert_eq!(codex_says(&out, "/w/a").unwrap().0, Some(true), "{out}");
        }
        for t in [
            "projects = { \"/w/c\" = { trust_level = \"trusted\" } }\n",
            "[projects]\n\"/w/a b\" = { trust_level = \"trusted\" }\n",
            "[[projects]]\nx = 1\n",
            "[projects.\"/w/\\u0061 b\"]\ntrust_level = \"untrusted\"\n",
            "[half",
            // (said twice: no settings, and which is meant is not known)
            "[projects.\"/w/a b\"]\ntrust_level = \"untrusted\"\ntrust_level = \"trusted\"\n",
            "[projects.\"/w/a b\"]\ntrust_level = \"untrusted\"\n[projects.\"/w/a b\"]\ntrust_level = \"trusted\"\n",
        ] {
            assert_eq!(says(t), None, "{t}");
            assert!(with_trusted(t, "/w/a b").is_err(), "{t}");
        }
    }

    #[test]
    fn a_place_is_put_behind_all_that_codex_s_settings_say() {
        for (t, want) in [
            ("", "[projects.\"/w/a\"]\ntrust_level = \"trusted\"\n"),
            (
                "model = \"m\" # é",
                "model = \"m\" # é\n\n[projects.\"/w/a\"]\ntrust_level = \"trusted\"\n",
            ),
            (
                "[x]\r\ny = 1\r\n",
                "[x]\r\ny = 1\r\n\r\n[projects.\"/w/a\"]\r\ntrust_level = \"trusted\"\r\n",
            ),
        ] {
            assert_eq!(with_trusted(t, "/w/a").unwrap().unwrap(), want);
        }
        // (a name is written so that it is read back as that name, or not at all)
        for name in ["/w/a.b/ü 中", "/w/say \"a\"", "/w/back\\slash", "/w/it's"] {
            let out = with_trusted("", name).unwrap().unwrap();
            assert_eq!(codex_says(&out, name).unwrap().0, Some(true), "{out}");
            assert_eq!(with_trusted(&out, name).unwrap(), None);
        }
        for name in ["/w/a\nb", "/w/it's \"a\"", "/w/\u{7f}"] {
            assert!(with_trusted("", name).is_err(), "{name:?}");
        }
        // one that says something of the place already is not written over, nor is a folder made for one never set up
        let dir = tempfile::tempdir().unwrap();
        let at = |x: &str| dir.path().join(x).to_string_lossy().into_owned();
        let no = "[projects.\"/w/a\"]\ntrust_level = \"untrusted\"\n";
        std::fs::write(at("config.toml"), no).unwrap();
        let put = |file: &str| codex_put(&at(file), "/w/a", &|_| Ok(true)).unwrap();
        put("config.toml");
        assert_eq!(std::fs::read_to_string(at("config.toml")).unwrap(), no);
        put("none/config.toml");
        assert!(!Path::new(&at("none")).exists());
        // (set up, and nothing set yet: its settings begin with this, where they may)
        std::fs::create_dir(at("new")).unwrap();
        codex_put(&at("new/config.toml"), "/w/a", &|_| Ok(false)).unwrap();
        assert!(!Path::new(&at("new/config.toml")).exists());
        put("new/config.toml");
        let new = std::fs::read_to_string(at("new/config.toml")).unwrap();
        assert_eq!(new, "[projects.\"/w/a\"]\ntrust_level = \"trusted\"\n");
    }

    /// A file as Claude Code writes it, in a folder of its own.
    fn claude_s(text: &str) -> (tempfile::TempDir, String) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(".claude.json");
        std::fs::write(&file, text).unwrap();
        std::fs::set_permissions(&file, PermissionsExt::from_mode(0o600)).unwrap();
        (dir, file.to_string_lossy().into_owned())
    }

    fn put(file: &str, place: &str) -> Result<()> {
        claude_put(file, place, &|| Ok(true))
    }

    fn names(dir: &tempfile::TempDir) -> Vec<String> {
        let all = std::fs::read_dir(dir.path()).unwrap().flatten();
        let mut all: Vec<String> = all
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        all.sort();
        all
    }

    const KEPT: &str = "{\n  \"numStartups\": 12,\n  \"tips\": {},\n  \"cost\": 0.1234567890123456,\n  \"small\": 1e-7,\n  \"id\": 18446744073709551617,\n  \"name\": \"小明 \\ud83d\\ude00 \\\"}, x\\\"\",\n  \"projects\": {\n    \"/w/a\": {\n      \"allowedTools\": [\n        \"Bash(echo \\\"}\\\")\"\n      ],\n      \"hasTrustDialogAccepted\": false,\n      \"lastCost\": 3.0000000000000004\n    },\n    \"/w/b\": {\n      \"hasTrustDialogAccepted\": true\n    }\n  },\n  \"last\": null\n}";

    #[test]
    fn claude_code_s_list_is_changed_in_one_field() {
        let one = "\n    },\n    \"/w/new \\\"one\\\"\": {\n      \"hasTrustDialogAccepted\": true\n    }\n  },\n  \"last\"";
        for (place, was, now) in [
            ("/w/a", "\": false", "\": true"),
            ("/w/new \"one\"", "\n    }\n  },\n  \"last\"", one),
            ("/w/b", "", ""),
        ] {
            let (dir, file) = claude_s(KEPT);
            let (before, is) = (std::fs::metadata(&file).unwrap(), was.is_empty());
            assert_eq!(claude_says(&file, place), is);
            claude_put(&file, place, &|| Ok(false)).unwrap();
            assert_eq!(std::fs::read_to_string(&file).unwrap(), KEPT);
            put(&file, place).unwrap();
            assert!(claude_says(&file, place));
            // (everything else as it was, byte for byte)
            let want = if is {
                KEPT.to_string()
            } else {
                KEPT.replacen(was, now, 1)
            };
            assert_eq!(std::fs::read_to_string(&file).unwrap(), want);
            let after = std::fs::metadata(&file).unwrap();
            assert_eq!(after.mode() & 0o777, 0o600);
            // (one that says so already is not written at all)
            assert_eq!(after.ino() == before.ino(), is);
            assert_eq!(names(&dir), [".claude.json"]);
        }
        // laid out in some other way, or with no projects yet
        let its = "{\n      \"hasTrustDialogAccepted\": true\n    }";
        for (was, now) in [
            (
                "{}",
                format!("{{\n  \"projects\": {{\n    \"/w/a\": {its}\n  }}\n}}"),
            ),
            (
                "\u{feff}{\r\n\"z\" : 1\r\n}\r\n",
                format!("\u{feff}{{\r\n\"z\" : 1,\n  \"projects\": {{\n    \"/w/a\": {its}\n  }}\r\n}}\r\n"),
            ),
            (
                "{\"projects\":{ }, \"a\":[{\"projects\":1}]}",
                format!("{{\"projects\":{{\n    \"/w/a\": {its}\n  }}, \"a\":[{{\"projects\":1}}]}}"),
            ),
            (
                "{\"projects\":{\"/w/\\u0061\":{\"x\":[1,{}],\"hasTrustDialogAccepted\" : null }}}",
                "{\"projects\":{\"/w/\\u0061\":{\"x\":[1,{}],\"hasTrustDialogAccepted\" : true }}}".into(),
            ),
            // (two of one name: the last is read)
            (
                "{\"projects\":{\"/w/a\":{\"hasTrustDialogAccepted\":true},\"/w/a\":{\"hasTrustDialogAccepted\":false}}}",
                "{\"projects\":{\"/w/a\":{\"hasTrustDialogAccepted\":true},\"/w/a\":{\"hasTrustDialogAccepted\":true}}}".into(),
            ),
        ] {
            assert_eq!(with_accepted(was, "/w/a").unwrap().unwrap(), now, "{was}");
            assert_eq!(with_accepted(&now, "/w/a").unwrap(), None, "{was}");
        }
    }

    #[test]
    fn what_is_not_as_claude_code_writes_it_is_left_alone() {
        for text in [
            "",
            "{\"projects\": ",
            "[]",
            "[{\"projects\": {}}]",
            "\"{}\"",
            "{\"projects\": []}",
            "{\"projects\": {\"/w/a\": 1}}",
            "{\"projects\": {\"/w/a\": \"{}\"}}",
        ] {
            let (dir, file) = claude_s(text);
            assert!(put(&file, "/w/a").is_err(), "{text}");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
            assert_eq!(names(&dir), [".claude.json"]);
        }
        // one the person made read-only stays as it is, be it Claude Code's or Codex's
        let (dir, file) = claude_s(KEPT);
        std::fs::set_permissions(&file, PermissionsExt::from_mode(0o444)).unwrap();
        assert!(put(&file, "/w/a").is_err());
        assert!(codex_put(&file, "/w/a", &|_| Ok(true)).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), KEPT);
        assert_eq!(names(&dir), [".claude.json"]);
        // one that was never run here is given no file, and no lock is left
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(".claude.json");
        put(&file.to_string_lossy(), "/w/a").unwrap();
        assert!(names(&dir).is_empty());
    }

    #[test]
    fn a_lock_another_holds_is_waited_for_and_never_broken() {
        let (dir, file) = claude_s(KEPT);
        let lock = format!("{file}.lock");
        std::fs::create_dir(&lock).unwrap();
        let took = Held::take(lock.clone(), Duration::from_millis(40));
        assert!(took.is_err_and(|e| e.kind() == ErrorKind::AlreadyExists));
        assert_eq!(names(&dir), [".claude.json", ".claude.json.lock"]);
        // let go while it is waited for: written then
        let other = std::thread::spawn({
            let lock = lock.clone();
            move || {
                std::thread::sleep(Duration::from_millis(120));
                std::fs::remove_dir(lock).unwrap();
            }
        });
        put(&file, "/w/a").unwrap();
        other.join().unwrap();
        assert!(claude_says(&file, "/w/a"));
        assert_eq!(names(&dir), [".claude.json"]);
        // one that was cleared away meanwhile and is another's now is left to them
        let anew = || {
            std::fs::remove_dir(&lock).unwrap();
            std::thread::sleep(Duration::from_millis(20));
            std::fs::create_dir(&lock).unwrap();
        };
        let held = Held::take(lock.clone(), WAIT).unwrap();
        anew();
        drop(held);
        assert_eq!(names(&dir), [".claude.json", ".claude.json.lock"]);
        // (and nothing is written by it any more, be it lost as the last thing before that)
        std::fs::remove_dir(&lock).unwrap();
        let (was, n) = (std::fs::read(&file).unwrap(), std::cell::Cell::new(0));
        for lost in [1, 2] {
            n.set(0);
            let put = claude_put(&file, "/w/new", &|| {
                n.set(n.get() + 1);
                if n.get() == lost {
                    anew();
                }
                Ok(true)
            });
            assert!(put.is_err() && n.get() >= lost, "{lost}");
            assert_eq!(std::fs::read(&file).unwrap(), was);
            assert_eq!(names(&dir), [".claude.json", ".claude.json.lock"]);
            std::fs::remove_dir(&lock).unwrap();
        }
    }
}
