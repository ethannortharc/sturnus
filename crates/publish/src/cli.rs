//! `amail publish …`: what a session asks of publish. It opens no record and sends nothing itself: what it asks goes
//! to the deck as a question in the mail home (`sturnus_mail::answered`, the kinds of `asked::ASKED`), and the deck
//! answers in English; what is printed is made plain (nothing a terminal would obey, nothing that shows nothing),
//! whoever wrote it. A file named with `--say-file` or `--text-file` is read here, by the session's own program, and
//! sent as text.
//!
//! `amail publish platform new ID` needs no deck: it writes a starting file into the person's own layer, never over
//! one that is there and never through a link, as `amail workflow new` does.

use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use sturnus_mail::answered::{self, Failed};

use super::asked::ANSWERED_WITHIN;
use super::platforms;
use super::{SAY_MOST, TEXT_MOST};

/// When a session should reach for publish, as it is told at its start while the plugin is on: its clause of the
/// sentence of triggers (`publish (…)`); how is said by `amail help publish`.
pub const BLURB: &str = "a project's news drafted for the person's platforms";

pub const USAGE: &str = "usage: amail publish platforms [ID]
       amail publish draft --title T (--say TEXT | --say-file FILE) [--link URL] [--files a.png,b.png] [--to hn,reddit]
       amail publish version PIECE --to PLATFORM [--title T] [--text-file FILE] [--summary T] [--where W] [--tags a,b]
                             [--files a.png,b.png]
       amail publish list | show PIECE [--version V]
       amail publish posted VERSION --url URL
       amail publish platform new ID [--from ID]
Publish keeps a project's news for the platforms: a piece (what to say, on the matter of the repository you are in),
and a version of it for each platform, written to that platform's rules (amail publish platforms says what each takes
and how to write there; a thread's posts are parted by a line of ---). --files names the pictures and video a version
goes out with, in the order they go out, as they are called among the project's pages and files, or by their ids (one
with a comma in its name by its id); amail file PATH --name NAME puts one there first. In an article a line that says
(Picture 2: what it shows), or （图 2：…）, is where the second goes. A session drafts: it makes a piece and writes
versions, always as drafts, never over one the person changed. The person makes a version final and sends it (by hand,
or by handing it to a session that fills the compose page in their browser and stops before the last button). When a
post is out, `posted` says where it is: only a proposal, which the person confirms on the deck's page. A session never
makes a version final and never makes a post, and no word of amail sets or reads a secret. Limits: 10 pieces and 60
versions a day from all sessions together. An answer too long to be given at once says what it left out: `show PIECE
--version V` gives one version whole, `platforms ID` one platform. `platform new` writes a starting file for a new
platform into the person's own folder.
Ends 0 done, 1 refused, 2 what cannot be asked so, 3 no deck answered.";

/// The plugin's commands as `amail help` has its own.
pub const HELP: &str = "  amail publish platforms [ID]
                              the platforms a project's news is drafted for: what each takes, how to write there
  amail publish draft --title T (--say TEXT | --say-file FILE) [--link URL] [--files a.png,b.png] [--to hn,reddit]
                              a piece on this repository's matter, with empty drafts for the platforms named
  amail publish version PIECE --to PLATFORM [--title T] [--text-file FILE] [--summary T] [--where W] [--tags a,b]
                              [--files a.png,b.png]
                              write a platform's version, always a draft (never over one the person changed), with
                              its pictures or video: files of the project's (amail file puts one there), in order
  amail publish list | show PIECE [--version V]
                              this matter's pieces, versions, posts and their numbers (--version: one version whole)
  amail publish posted VERSION --url URL
                              say where a post is: a proposal the person confirms on the deck's page
  amail publish platform new ID [--from ID]
                              a starting file for a new platform in the person's own folder";

/// A file a session named, read here: a plain file of at most MOST bytes, not through a link at its last step.
fn read_file(path: &str, most: u64) -> Result<String, String> {
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)
        .map_err(|e| format!("{path} cannot be read: {e}"))?;
    let m = f.metadata().map_err(|e| format!("{path}: {e}"))?;
    if !m.is_file() {
        return Err(format!("{path} is not a plain file"));
    }
    let mut b = Vec::new();
    f.take(most + 1)
        .read_to_end(&mut b)
        .map_err(|e| format!("{path}: {e}"))?;
    if b.len() as u64 > most {
        return Err(format!("{path} is more than can be sent"));
    }
    String::from_utf8(b).map_err(|_| format!("{path} is not UTF-8 text"))
}

/// The value after the flag K, and whether the flag is there with none.
fn flag<'a>(a: &'a [String], k: &str) -> Result<Option<&'a str>, String> {
    match a.iter().position(|x| x == k) {
        None => Ok(None),
        Some(i) => a
            .get(i + 1)
            .map(|v| Some(v.as_str()))
            .ok_or_else(|| format!("{k} needs a value")),
    }
}

/// Only the flags KNOWN (each with its value) are in A.
fn only(a: &[String], known: &[&str]) -> Result<(), String> {
    let mut i = 0;
    while i < a.len() {
        if !known.contains(&a[i].as_str()) {
            return Err(format!("{}: not a word of this command", a[i]));
        }
        i += 2;
    }
    Ok(())
}

fn list(v: &str) -> Vec<Value> {
    v.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| json!(s))
        .collect()
}

/// What is asked of the deck by `amail publish WHAT ARGS`: (the kind, the body), or why it cannot be asked so.
pub fn body_of(what: &str, a: &[String]) -> Result<(String, Value), String> {
    let mut b = Map::new();
    match what {
        "list" => {
            if !a.is_empty() {
                return Err(format!("amail publish {what} takes nothing more"));
            }
        }
        "platforms" => match a {
            [] => {}
            [id] => {
                b.insert("id".into(), json!(id));
            }
            _ => return Err("amail publish platforms [ID]".into()),
        },
        "show" => match a {
            [id] => {
                b.insert("piece".into(), json!(id));
            }
            [id, f, v] if f == "--version" => {
                b.insert("piece".into(), json!(id));
                b.insert("version".into(), json!(v));
            }
            _ => return Err("amail publish show PIECE [--version V]".into()),
        },
        "draft" => {
            only(
                a,
                &[
                    "--title",
                    "--say",
                    "--say-file",
                    "--link",
                    "--files",
                    "--to",
                ],
            )?;
            let title = flag(a, "--title")?.ok_or("--title is needed")?;
            let say = match (flag(a, "--say")?, flag(a, "--say-file")?) {
                (Some(s), None) => s.to_string(),
                (None, Some(f)) => read_file(f, (SAY_MOST * 4) as u64)?,
                _ => return Err("one of --say TEXT and --say-file FILE is needed".into()),
            };
            b.insert("title".into(), json!(title));
            b.insert("say".into(), json!(say));
            if let Some(l) = flag(a, "--link")? {
                b.insert("link".into(), json!(l));
            }
            if let Some(f) = flag(a, "--files")? {
                b.insert("files".into(), Value::Array(list(f)));
            }
            b.insert(
                "to".into(),
                Value::Array(flag(a, "--to")?.map(list).unwrap_or_default()),
            );
        }
        "version" => {
            let (piece, rest) = a
                .split_first()
                .ok_or("amail publish version PIECE --to PLATFORM …")?;
            only(
                rest,
                &[
                    "--to",
                    "--title",
                    "--text-file",
                    "--summary",
                    "--where",
                    "--tags",
                    "--files",
                ],
            )?;
            b.insert("piece".into(), json!(piece));
            b.insert(
                "to".into(),
                json!(flag(rest, "--to")?.ok_or("--to PLATFORM is needed")?),
            );
            for (k, f) in [
                ("title", "--title"),
                ("summary", "--summary"),
                ("where", "--where"),
            ] {
                if let Some(v) = flag(rest, f)? {
                    b.insert(k.into(), json!(v));
                }
            }
            if let Some(f) = flag(rest, "--text-file")? {
                b.insert("text".into(), json!(read_file(f, (TEXT_MOST * 4) as u64)?));
            }
            if let Some(t) = flag(rest, "--tags")? {
                b.insert("tags".into(), Value::Array(list(t)));
            }
            if let Some(f) = flag(rest, "--files")? {
                b.insert("files".into(), Value::Array(list(f)));
            }
        }
        "posted" => {
            let (version, rest) = a
                .split_first()
                .ok_or("amail publish posted VERSION --url URL")?;
            only(rest, &["--url"])?;
            b.insert("version".into(), json!(version));
            b.insert(
                "url".into(),
                json!(flag(rest, "--url")?.ok_or("--url URL is needed")?),
            );
        }
        _ => return Err(USAGE.into()),
    }
    Ok((format!("publish-{what}"), Value::Object(b)))
}

/// Whether the settings have publish on.
fn is_on() -> bool {
    super::builtin().on_in(&sturnus_deck::config::Config::load())
}

/// `amail publish platform new ID [--from ID]`: a starting file in the person's own folder. (what is printed, code)
pub fn platform_new(a: &[String]) -> (String, i32) {
    let Some((id, rest)) = a.split_first() else {
        return ("amail: publish platform new ID [--from ID]".into(), 2);
    };
    if !platforms::an_id(id) {
        return (
            "amail: publish platform new: an id is small letters, digits and -, 32 at most".into(),
            2,
        );
    }
    if let Err(e) = only(rest, &["--from"]) {
        return (format!("amail: publish platform new: {e}"), 2);
    }
    let dir = platforms::own_folder();
    let doc = match flag(rest, "--from") {
        Ok(Some(from)) => match platforms::one(&dir, from) {
            Some(p) if !p.raw.is_empty() => {
                let mut raw = p.raw.clone();
                raw.insert("id".into(), json!(id));
                Value::Object(raw)
            }
            _ => {
                return (
                    format!(
                        "amail: no platform \"{from}\" to start from (amail publish platforms)"
                    ),
                    1,
                );
            }
        },
        Ok(None) => platforms::starting_file(id),
        Err(e) => return (format!("amail: publish platform new: {e}"), 2),
    };
    {
        use std::os::unix::fs::DirBuilderExt;
        if let Err(e) = std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)
        {
            return (format!("amail: {} cannot be made: {e}", dir.display()), 1);
        }
    }
    let file = dir.join(format!("{id}.json"));
    let text = serde_json::to_string_pretty(&doc).unwrap_or_default() + "\n";
    let wrote = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(&file)
        .and_then(|mut f| f.write_all(text.as_bytes()));
    match wrote {
        Ok(()) => (
            format!(
                "written: {} (a starting file: fill in what it takes, how to write there, and how a session fills its compose page; it is read at the next look, and amail publish platforms says its faults)",
                file.display()
            ),
            0,
        ),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (
            format!(
                "amail: {} is there already: it is not written over",
                file.display()
            ),
            1,
        ),
        Err(e) => (
            format!("amail: {} cannot be written: {e}", file.display()),
            1,
        ),
    }
}

/// How long files handed in a moment ago (`amail file`) are waited for, before one of them is named: the deck takes in
/// two at each of its looks at the mail home.
const HANDED_WITHIN: Duration = Duration::from_secs(60);

/// Then, for one that was waited for and is said not to be there: how long it is asked again for. A hand-in is gone from
/// the mail home a moment before what was in it is written down.
const WRITTEN_WITHIN: Duration = Duration::from_secs(5);

/// The hand-ins in HANDED (the mail home's `files/`) that one of NAMES is of, waited for until the deck has taken them in,
/// WITHIN at most, so that a file is found by the command after the one that handed it in; whether there were any. What
/// others handed in is not waited for, nor what has lain there for longer: that is not on its way.
fn taken_in(handed: &std::path::Path, names: &[String], within: Duration) -> bool {
    let named: Vec<String> = names.iter().map(|n| super::asked::name_of(n)).collect();
    let young = |p: &std::path::Path| {
        std::fs::symlink_metadata(p)
            .ok()
            .filter(std::fs::Metadata::is_file)
            .and_then(|m| m.modified().ok())
            .is_some_and(|t| t.elapsed().is_ok_and(|d| d < within))
    };
    // (as `amail file` writes it: what it is called, or the file's own name where nothing else is said. Bytes whose words
    // are gone already are being taken in this moment: whose they are cannot be read any more, so they are waited for)
    let of_ours = |p: &std::path::Path| {
        if p.extension().is_some_and(|e| e == "data") {
            return !p.with_extension("json").exists();
        }
        let said: Option<Value> = sturnus_deck::util::read_own(p, 64 * 1024)
            .and_then(|b| serde_json::from_slice(&b).ok());
        said.is_some_and(|v| {
            ["name", "file"]
                .iter()
                .filter_map(|k| v[*k].as_str())
                .find(|n| !n.trim().is_empty())
                .is_some_and(|n| named.contains(&super::asked::name_of(n)))
        })
    };
    let ours: Vec<std::path::PathBuf> = std::fs::read_dir(handed)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let n = p.file_name().unwrap_or_default().to_string_lossy();
            !named.is_empty()
                && !n.starts_with('.')
                && (n.ends_with(".json") || n.ends_with(".data"))
                && young(p)
                && of_ours(p)
        })
        .collect();
    let end = Instant::now() + within;
    let there = |p: &std::path::PathBuf| p.exists() || p.with_extension("data").exists();
    while ours.iter().any(there) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(200));
    }
    !ours.is_empty()
}

/// `amail [--as NAME] publish ARGS` asked from the folder CWD: what it prints, and the code to end with.
pub fn run(as_name: Option<&str>, cwd: &str, args: &[String]) -> (String, i32) {
    let what = args.first().map(String::as_str).unwrap_or("");
    if args.iter().any(|a| matches!(a.as_str(), "-h" | "--help"))
        || what == "help"
        || what.is_empty()
    {
        return (USAGE.to_string(), if what.is_empty() { 2 } else { 0 });
    }
    if !is_on() {
        return (
            "amail: publish is switched off (the deck's Settings → Program & plugins): nothing is drafted"
                .into(),
            2,
        );
    }
    let rest = &args[1..];
    if what == "platform" {
        return match rest.split_first() {
            Some((w, more)) if w == "new" => platform_new(more),
            _ => ("amail: publish platform new ID [--from ID]".into(), 2),
        };
    }
    let (kind, body) = match body_of(what, rest) {
        Ok(x) => x,
        Err(why) => {
            return (
                format!(
                    "amail: publish {what}: {}\n{USAGE}",
                    sturnus_deck::know::index::plain_text(&why, 2000)
                ),
                2,
            );
        }
    };
    if sturnus_mail::deck().is_none() {
        return (format!("amail: {}", Failed::NoDeck), 3);
    }
    let me = sturnus_mail::whoami(as_name)
        .ok()
        .flatten()
        .unwrap_or_default();
    if me.is_empty() {
        return (
            "amail: no session's name here (amail whoami): publish is asked by a session".into(),
            2,
        );
    }
    let ask = || {
        answered::ask(
            &kind,
            &me,
            cwd,
            &body,
            answered::TAKEN_WITHIN,
            ANSWERED_WITHIN,
        )
    };
    let named = super::routes::list_of(body.as_object().unwrap_or(&Map::new()), "files");
    let waited = taken_in(
        &sturnus_mail::home().join("files"),
        &named.unwrap_or_default(),
        HANDED_WITHIN,
    );
    let mut answer = ask();
    let end = Instant::now() + WRITTEN_WITHIN;
    while waited && Instant::now() < end && answer.as_ref().is_ok_and(|v| v["lacks"] == true) {
        std::thread::sleep(Duration::from_millis(700));
        answer = ask();
    }
    match answer {
        Ok(v) => sturnus_deck::matters::team_cli::said_of(&v),
        Err(f @ Failed::Large) => (format!("amail: {f}"), 2),
        Err(f) => (format!("amail: {f}"), 3),
    }
}

/// `amail [--as NAME] publish ARGS` as a program.
pub fn program(as_name: Option<&str>, args: &[String]) -> i32 {
    let cwd = std::env::current_dir()
        .map(|d| d.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (said, code) = run(as_name, &cwd, args);
    if !said.is_empty() {
        let _ = if code <= 1 {
            writeln!(std::io::stdout(), "{said}")
        } else {
            writeln!(std::io::stderr(), "{said}")
        };
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn what_is_asked_is_made_of_the_words() {
        let (k, b) = body_of(
            "draft",
            &s(&["--title", "T", "--say", "S", "--to", "hn, reddit"]),
        )
        .unwrap();
        assert_eq!(k, "publish-draft");
        assert_eq!(b["to"], json!(["hn", "reddit"]));
        assert!(body_of("draft", &s(&["--title", "T"])).is_err());
        assert!(body_of("draft", &s(&["--title", "T", "--say", "S", "--ready"])).is_err());
        let (_, b) = body_of(
            "version",
            &s(&["p-0123456789", "--to", "hn", "--tags", "a,b"]),
        )
        .unwrap();
        assert_eq!(b["tags"], json!(["a", "b"]));
        assert_eq!(b.get("files"), None, "not named: they stay as they are");
        let (_, b) = body_of(
            "version",
            &s(&["p-0123456789", "--to", "hn", "--files", "1 a.png, 2 b.png"]),
        )
        .unwrap();
        assert_eq!(b["files"], json!(["1 a.png", "2 b.png"]));
        let (_, b) = body_of(
            "version",
            &s(&["p-0123456789", "--to", "hn", "--files", ""]),
        )
        .unwrap();
        assert_eq!(b["files"], json!([]), "named as none: they are taken off");
        assert!(body_of("posted", &s(&["v-0123456789"])).is_err());
        assert!(body_of("secret", &s(&[])).is_err());
    }

    #[test]
    fn what_was_just_handed_in_is_waited_for_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let waited = |within: u64, name: &str| {
            let t = Instant::now();
            let any = taken_in(dir.path(), &s(&[name]), Duration::from_millis(within));
            (any, t.elapsed())
        };
        let soon = Duration::from_millis(150);
        // (no folder of them, an empty one; what is still being written there, which begins with a dot)
        let t = Instant::now();
        assert!(!taken_in(
            &dir.path().join("none"),
            &s(&["Cover"]),
            HANDED_WITHIN
        ));
        assert!(t.elapsed() < soon);
        let said = r#"{"name": "Cover", "file": "cover-1.png"}"#;
        std::fs::write(dir.path().join(".x.json.part"), said).unwrap();
        std::fs::write(dir.path().join("notes.txt"), said).unwrap();
        std::fs::write(dir.path().join("other.json"), "no JSON").unwrap();
        let none = |(any, t): (bool, Duration)| !any && t < soon;
        assert!(none(waited(60_000, "Cover")));
        // one that nobody takes in: for as long as is said, and no longer; and one left there long ago, not at all
        let one = dir.path().join("x.json");
        let unnamed = r#"{"name": "", "file": "cover-1.png"}"#;
        for (name, said) in [("Cover", said), ("cover-1.png", unnamed)] {
            std::fs::write(&one, said).unwrap();
            let (any, w) = waited(700, name);
            assert!(
                any && w >= Duration::from_millis(700) && w < Duration::from_secs(5),
                "{name}: {w:?}"
            );
        }
        // what another file is called, or was called before it was given its name, or no name at all, waits for nothing
        std::fs::write(&one, said).unwrap();
        assert!(none(waited(60_000, "Film")));
        assert!(none(waited(60_000, "cover-1.png")));
        let t = Instant::now();
        assert!(!taken_in(dir.path(), &[], HANDED_WITHIN) && t.elapsed() < soon);
        // taken in, its copy first, its words, or both: not before both are gone; and one that grows old as it is waited
        // for is still on its way
        let copy = dir.path().join("x.data");
        std::fs::write(&copy, "x").unwrap();
        let (a, b) = (one.clone(), copy.clone());
        let deck = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            std::fs::remove_file(&a).unwrap();
            std::thread::sleep(Duration::from_millis(500));
            std::fs::remove_file(&b).unwrap();
        });
        let (any, w) = waited(60_000, "Cover");
        deck.join().unwrap();
        assert!(any && w >= Duration::from_millis(700), "{w:?}");
        // its words gone already and its bytes still there: being taken in at this moment, whatever it is called
        std::fs::write(&copy, "x").unwrap();
        let b = copy.clone();
        let deck = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            std::fs::remove_file(&b).unwrap();
        });
        let (any, w) = waited(60_000, "Cover");
        deck.join().unwrap();
        assert!(any && w >= Duration::from_millis(300), "{w:?}");
        std::fs::write(&one, said).unwrap();
        let long_ago = std::time::SystemTime::now() - Duration::from_secs(61);
        let f = std::fs::File::options().write(true).open(&one).unwrap();
        f.set_modified(long_ago).unwrap();
        assert!(none(waited(60_000, "Cover")));
    }
}
