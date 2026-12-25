//! The overview (`GET /api/overview`): everything under way in one panel, a row for each matter the desk shows.
//!
//! A matter is **software** (it has source, and so an architecture: its package says it, and git says where its code
//! stands) or **other** (notes, research, an errand: its files are listed when it has a folder, else it is a line of
//! status). The person may say which; a package makes a matter software; else the deck reads it from the folder, once
//! a day at most (`seen`, `sort_of`).
//!
//! Nothing here asks a model. What is read from git is little (`brief`: where the head stands, what is not committed,
//! not pushed, not released) and kept two minutes; a project the person holds (`pk_hold`), and every project while
//! packages are switched off (`pack_on`), is not read at all: its row is what the record alone says.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Instant;

use serde_json::{Map, Value, json};
use sturnus_base::paths::is_shut_real;
use sturnus_base::py;

use super::auto::day_of;
use super::behind::behind_within;
use super::facts::{Asking, version};
use super::routes::{done_of, open_of};
use super::{Kept, Pack, Shown, text_of};
use crate::config::{pack_all_per_day, pack_auto, pack_on, pack_per_day};
use crate::prefs;

/// The days of the person's words each row carries (the last one today).
pub const DAYS: usize = 56;
/// A matter with a word of the person's, or a move of one of its sessions, in this long is under way.
pub const UNDER_WAY: f64 = 30.0 * 86400.0;
/// How long the deck's own sorting of a folder stands before the folder is read again.
pub const SORT_KEPT: f64 = 86400.0;
/// How long what git said of a repository for a row is kept.
pub const BRIEF_KEPT: f64 = 120.0;
/// How long a folder's list of files is kept.
pub const FILES_KEPT: f64 = 300.0;
/// One answer's readings of folders and of git take this long together at most; what was not reached is read for the
/// next answer.
pub const WITHIN: f64 = 8.0;
/// The newest files a row names.
pub const RECENT: usize = 6;
/// The files a folder's whole list names at most.
pub const LISTED: usize = 400;
/// The files of material of a folder that are named, and asked their time, at most (the first so many, as git lists
/// them): what comes after is counted by kind and no more.
pub const NAMED: usize = 20_000;
/// How long what a folder's files said of their times is kept for the rows.
pub const FILES_SAID: f64 = 60.0;
/// A reading of one folder that came to nothing after this long marks the folder as slow.
pub const SLOW_AFTER: f64 = 2.0;
/// The folders whose readings are kept at most, of each kind of reading.
const FOLDERS: usize = 256;

/// Files that say a folder holds a program to be built or installed, wherever in its first two levels.
const MANIFESTS: [&str; 15] = [
    "Cargo.toml",
    "package.json",
    "pyproject.toml",
    "setup.py",
    "go.mod",
    "Package.swift",
    "build.gradle",
    "build.gradle.kts",
    "pom.xml",
    "CMakeLists.txt",
    "Gemfile",
    "composer.json",
    "pubspec.yaml",
    "deno.json",
    "project.pbxproj",
];

/// The endings of source files.
const CODE: [&str; 33] = [
    "rs", "py", "js", "mjs", "cjs", "ts", "tsx", "jsx", "swift", "go", "java", "kt", "c", "h",
    "cc", "cpp", "hpp", "m", "mm", "cs", "rb", "php", "sh", "zsh", "lua", "zig", "dart", "scala",
    "vue", "svelte", "sql", "gd", "ex",
];

/// Endings of plain text that is no material (a log, settings, data, a change, a style sheet): with the source's
/// (`CODE`), what a matter's files show as text (`reads_as_text`).
const READS: [&str; 14] = [
    "log", "json", "jsonl", "yaml", "yml", "toml", "ini", "conf", "cfg", "xml", "diff", "patch",
    "css", "scss",
];

/// Whether a file of this ending is plain text though it is no material: source, or one of `READS`. (A matter's
/// files show such a file as text; it is sent as plain text like any other, never as what its ending names.)
pub fn reads_as_text(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    is_code(path)
        || name
            .rsplit_once('.')
            .is_some_and(|(_, end)| READS.contains(&end.to_ascii_lowercase().as_str()))
}

/// The type a browser is told a file of plain text is.
pub const PLAIN: &str = "text/plain; charset=utf-8";

/// The endings files are known by, once for the deck: each with its kind (`text`, `pdf`, `sheet`, `doc`, `slides`,
/// `image`, `book`, `html`) and the type a browser is told it is when it is sent as it is ("" where it is not: what is
/// not text, a picture or a PDF goes as bytes to be saved). The overview's material is of these kinds but `html`
/// (`material`); a matter's files take their kind and their type from here (`crate::files`).
pub const ENDINGS: &[(&str, &str, &str)] = &[
    ("md", "text", PLAIN),
    ("markdown", "text", PLAIN),
    ("txt", "text", PLAIN),
    ("rst", "text", PLAIN),
    ("org", "text", PLAIN),
    ("tex", "text", PLAIN),
    ("pdf", "pdf", "application/pdf"),
    ("xls", "sheet", ""),
    ("xlsx", "sheet", ""),
    ("csv", "sheet", PLAIN),
    ("tsv", "sheet", PLAIN),
    ("numbers", "sheet", ""),
    ("doc", "doc", ""),
    ("docx", "doc", ""),
    ("pages", "doc", ""),
    ("rtf", "doc", ""),
    ("ppt", "slides", ""),
    ("pptx", "slides", ""),
    ("key", "slides", ""),
    ("png", "image", "image/png"),
    ("jpg", "image", "image/jpeg"),
    ("jpeg", "image", "image/jpeg"),
    ("gif", "image", "image/gif"),
    ("svg", "image", "image/svg+xml"),
    ("webp", "image", "image/webp"),
    ("heic", "image", ""),
    ("epub", "book", ""),
    ("mobi", "book", ""),
    ("ipynb", "book", ""),
    ("html", "html", ""),
    ("htm", "html", ""),
];

/// What a file's ending says of it (`ENDINGS`): its kind and the type it is sent as, or None for an ending not known.
pub fn ending(path: &str) -> Option<(&'static str, &'static str)> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let (_, end) = name.rsplit_once('.')?;
    let end = end.to_ascii_lowercase();
    ENDINGS
        .iter()
        .find(|(e, _, _)| *e == end)
        .map(|(_, kind, sent)| (*kind, *sent))
}

/// The kind of material a file is, by its ending: `text`, `pdf`, `sheet`, `doc`, `slides`, `image`, `book`; None for
/// what is no material (source, data, a page of HTML, anything else).
pub fn material(path: &str) -> Option<&'static str> {
    ending(path)
        .map(|(kind, _)| kind)
        .filter(|kind| *kind != "html")
}

fn is_code(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.')
        .is_some_and(|(_, end)| CODE.contains(&end.to_ascii_lowercase().as_str()))
}

/// What a folder's list of files shows of what it is: `{"files", "code", "docs", "manifest"}` (how many files, how
/// many of them source, how many material other than pictures, and the first file found that says a program is built
/// here, "" for none).
pub fn seen(paths: &[&str]) -> Value {
    let (mut code, mut docs, mut manifest) = (0, 0, "");
    for p in paths {
        if is_code(p) {
            code += 1;
        } else if material(p).is_some_and(|k| k != "image") {
            docs += 1;
        }
        let name = p.rsplit('/').next().unwrap_or(p);
        if manifest.is_empty() && p.matches('/').count() <= 2 {
            manifest = MANIFESTS
                .iter()
                .find(|m| **m == name)
                .copied()
                .unwrap_or("");
        }
    }
    json!({"files": paths.len(), "code": code, "docs": docs, "manifest": manifest})
}

/// How a folder that showed SEEN is sorted: `software` when a program is built in it, or a fair share of it is source
/// (five files and one in seven, or twenty and no fewer than its documents); else `other`.
pub fn sort_of(seen: &Value) -> &'static str {
    let n = |k: &str| seen[k].as_i64().unwrap_or(0);
    let (files, code, docs) = (n("files"), n("code"), n("docs"));
    if !text_of(seen.get("manifest")).is_empty()
        || (code >= 5 && code * 7 >= files)
        || (code >= 20 && code >= docs)
    {
        "software"
    } else {
        "other"
    }
}

/// What was read of a folder, by its path, with when it was read.
type Lately<T> = LazyLock<Mutex<HashMap<String, (f64, T)>>>;
static LISTS: Lately<Listing> = LazyLock::new(Mutex::default);
static BRIEFS: Lately<Value> = LazyLock::new(Mutex::default);
static FILES: Lately<Value> = LazyLock::new(Mutex::default);
/// The folders whose git did not answer in time, with when: not asked again for `BRIEF_KEPT`.
static SLOW: Lately<()> = LazyLock::new(Mutex::default);
/// The folders of which git did not say in time how far their package is behind, with when: kept apart from `SLOW`,
/// since a folder quick to say where it stands may be slow to measure against an old commit.
static SLOW_LAG: Lately<()> = LazyLock::new(Mutex::default);

/// What is kept of ROOT in CACHE, when it was read less than KEPT ago.
fn kept_of<T: Clone>(cache: &Lately<T>, root: &str, now: f64, kept: f64) -> Option<T> {
    let c = cache.lock().unwrap_or_else(|e| e.into_inner());
    c.get(root)
        .filter(|(at, _)| now >= *at && now - at < kept)
        .map(|(_, v)| v.clone())
}

/// V kept of ROOT in CACHE: what is older than ten times KEPT is let go, and so is the oldest while there are more
/// than `FOLDERS`.
fn keep<T>(cache: &Lately<T>, root: &str, now: f64, kept: f64, v: T) {
    let mut c = cache.lock().unwrap_or_else(|e| e.into_inner());
    c.retain(|_, (at, _)| now >= *at && now - *at < 10.0 * kept);
    c.insert(root.to_string(), (now, v));
    while c.len() > FOLDERS {
        let Some(oldest) = c
            .iter()
            .min_by(|a, b| a.1.0.total_cmp(&b.1.0))
            .map(|(k, _)| k.clone())
        else {
            break;
        };
        c.remove(&oldest);
    }
}

/// A reading of ROOT that came to nothing after BEGAN: when it took `SLOW_AFTER` or longer, the folder is not asked
/// the same again for `BRIEF_KEPT` (CACHE: which reading), so that the rows after it get their turn at the next
/// answer.
fn gave_up(cache: &Lately<()>, root: &str, now: f64, began: Instant) {
    if began.elapsed().as_secs_f64() >= SLOW_AFTER {
        keep(cache, root, now, BRIEF_KEPT, ());
    }
}

fn canonical(p: &str) -> String {
    std::fs::canonicalize(p)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| p.to_string())
}

/// Whether ROOT is there, is a folder macOS does not ask the person about just now, and is the top of a repository.
/// None: git did not say in time.
fn is_top(asking: &Asking, root: &str) -> Option<bool> {
    if is_shut_real(root) || !std::path::Path::new(root).is_dir() {
        return Some(false);
    }
    match asking.ask(root, &["rev-parse", "--show-toplevel"]) {
        Some(top) => Some(canonical(&top) == canonical(root)),
        None if asking.late() => None,
        None => Some(false),
    }
}

/// What a folder's list of files came to: what it shows of the folder (`seen`), its files of material by kind
/// (`kinds`, all of them counted) and by name (`named`: the first `NAMED` as git lists them).
#[derive(Clone)]
struct Listing {
    seen: Value,
    kinds: Vec<(&'static str, i64)>,
    named: Arc<Vec<String>>,
}

/// The files of the repository at ROOT, as git lists them (the tracked, and the new ones nothing ignores), kept
/// `FILES_KEPT`: only what they come to is kept, and the names of the files of material. None: there is no such
/// repository, or git did not say in time.
fn listed(asking: &Asking, root: &str, now: f64) -> Option<Listing> {
    if let Some(l) = kept_of(&LISTS, root, now, FILES_KEPT) {
        return Some(l);
    }
    if kept_of(&SLOW, root, now, BRIEF_KEPT).is_some() {
        return None;
    }
    let began = Instant::now();
    let said = match is_top(asking, root) {
        Some(true) => asking.ask(
            root,
            &[
                "ls-files",
                "-z",
                "--cached",
                "--others",
                "--exclude-standard",
            ],
        ),
        Some(false) => return None,
        None => None,
    };
    let Some(said) = said else {
        gave_up(&SLOW, root, now, began);
        return None;
    };
    let paths: Vec<&str> = said
        .split('\0')
        .filter(|p| !p.is_empty() && !p.split('/').any(|c| c == ".."))
        .collect();
    let (mut kinds, mut named): (Vec<(&'static str, i64)>, Vec<String>) = (vec![], vec![]);
    for p in &paths {
        let Some(kind) = material(p) else { continue };
        match kinds.iter_mut().find(|(k, _)| *k == kind) {
            Some(k) => k.1 += 1,
            None => kinds.push((kind, 1)),
        }
        if named.len() < NAMED {
            named.push(p.to_string());
        }
    }
    let l = Listing {
        seen: seen(&paths),
        kinds,
        named: Arc::new(named),
    };
    keep(&LISTS, root, now, FILES_KEPT, l.clone());
    Some(l)
}

/// Whether DIR of ROOT ("" for ROOT itself) is a folder of the repository's own all the way down: no link stands
/// for it or for a folder above it (KNOWN: what was asked before).
fn own_dir(root: &std::path::Path, dir: &str, known: &mut HashMap<String, bool>) -> bool {
    if dir.is_empty() {
        return true;
    }
    if let Some(k) = known.get(dir) {
        return *k;
    }
    let up = dir.rsplit_once('/').map_or("", |(up, _)| up);
    let own = own_dir(root, up, known)
        && std::fs::symlink_metadata(root.join(dir)).is_ok_and(|m| m.is_dir());
    known.insert(dir.to_string(), own);
    own
}

/// When the file REL of ROOT last changed and how large it is, asked of the file itself: no link is followed, neither
/// the file's own nor one that stands for a folder above it (KNOWN: `own_dir`'s); None for what is no file any more.
fn stat(root: &str, rel: &str, known: &mut HashMap<String, bool>) -> Option<(f64, u64)> {
    let root = std::path::Path::new(root);
    if !own_dir(root, rel.rsplit_once('/').map_or("", |(d, _)| d), known) {
        return None;
    }
    let m = std::fs::symlink_metadata(root.join(rel)).ok()?;
    if !m.is_file() {
        return None;
    }
    let at = m
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs_f64();
    Some((at, m.len()))
}

/// The material in the folder ROOT whose list came to L: `{"n", "kinds": [[kind, n], …], "recent": [{path, at,
/// kind}], "cut"}`, the kinds by how many, the `RECENT` newest that are not pictures; with ALL, `list` too: the
/// `LISTED` newest of every kind, each with its size (`more`: how many the list leaves out). A file git still lists
/// that is no file any more is not counted, of those that were asked: `cut` says that not all were (there are more
/// files of material than the `NAMED` whose time is asked, or, with `late`, the reading's time was over before all of
/// those were), so that `n` holds names nothing was asked of and the newest shown are the newest of those asked.
fn materials(asking: &Asking, root: &str, l: &Listing, all: bool) -> Value {
    let mut kinds = l.kinds.clone();
    let mut found: Vec<(f64, u64, &str, &str)> = vec![];
    let mut known = HashMap::new();
    let (mut stopped, mut seen) = (false, 0);
    for p in l.named.iter() {
        let Some(kind) = material(p) else { continue };
        // (the files are asked one by one: a reading whose time is over asks no more, and says so)
        if asking.over() {
            stopped = true;
            break;
        }
        seen += 1;
        match stat(root, p, &mut known) {
            Some((at, size)) => found.push((at, size, kind, p)),
            None => {
                if let Some(k) = kinds.iter_mut().find(|(k, _)| *k == kind) {
                    k.1 -= 1;
                }
            }
        }
    }
    kinds.retain(|k| k.1 > 0);
    kinds.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    found.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.3.cmp(b.3)));
    let n: i64 = kinds.iter().map(|k| k.1).sum();
    let recent: Vec<Value> = found
        .iter()
        .filter(|f| f.2 != "image")
        .take(RECENT)
        .map(|f| json!({"path": f.3, "at": f.0, "kind": f.2}))
        .collect();
    // (`seen`: how many files were asked their time; `found`: how many of those are there, pictures among them)
    let mut out = json!({"n": n, "kinds": kinds.iter().map(|k| json!([k.0, k.1])).collect::<Vec<_>>(),
                         "recent": recent, "cut": stopped || n > found.len() as i64,
                         "seen": seen, "found": found.len()});
    if stopped {
        out["late"] = json!(true);
    }
    if all {
        out["list"] = found
            .iter()
            .take(LISTED)
            .map(|f| json!({"path": f.3, "at": f.0, "kind": f.2, "size": f.1}))
            .collect();
        out["more"] = json!((n - found.len().min(LISTED) as i64).max(0));
    }
    out
}

/// `materials` for a row (without the list), kept `FILES_SAID`: a folder's files are not asked their time at every
/// answer. None: git did not say in time which files there are.
fn files_of(asking: &Asking, root: &str, now: f64) -> Option<Value> {
    if let Some(v) = kept_of(&FILES, root, now, FILES_SAID) {
        return Some(v);
    }
    let l = listed(asking, root, now)?;
    // (no file is asked its time by a reading whose time is over)
    if asking.over() {
        return None;
    }
    let v = materials(asking, root, &l, false);
    // (a reading that stopped for want of time is not kept: the next answer asks again)
    if v.get("late").is_none() {
        keep(&FILES, root, now, FILES_SAID, v.clone());
    }
    Some(v)
}

/// Where the code at ROOT stands, in a few commands, kept `BRIEF_KEPT`: `{"there", "branch", "dirty" (entries of
/// git's status: what is changed and not committed, a new folder counted once), "upstream" (whether the branch
/// follows one), "ahead" (commits the upstream has not; null with none, and when the branch it follows is gone:
/// `gone`), "last" (when the head was committed), "tag" (the newest the head holds; "" for none, null when git did
/// not say), "since_tag" (commits after it), "version" (what the code says)}`. None: git did not say in time.
fn brief(asking: &Asking, root: &str, now: f64) -> Option<Value> {
    if let Some(v) = kept_of(&BRIEFS, root, now, BRIEF_KEPT) {
        return Some(v);
    }
    if kept_of(&SLOW, root, now, BRIEF_KEPT).is_some() {
        return None;
    }
    let began = Instant::now();
    let Some(v) = brief_now(asking, root) else {
        gave_up(&SLOW, root, now, began);
        return None;
    };
    keep(&BRIEFS, root, now, BRIEF_KEPT, v.clone());
    Some(v)
}

fn brief_now(asking: &Asking, root: &str) -> Option<Value> {
    if !is_top(asking, root)? {
        return Some(json!({"there": false}));
    }
    let status = asking.ask(
        root,
        &[
            "status",
            "--porcelain=v2",
            "--branch",
            "--ignore-submodules=dirty",
        ],
    )?;
    let (mut branch, mut upstream, mut ahead, mut dirty) = (String::new(), false, Value::Null, 0);
    for l in status.lines() {
        if let Some(b) = l.strip_prefix("# branch.head ") {
            branch = if b == "(detached)" {
                String::new()
            } else {
                b.to_string()
            };
        } else if l.starts_with("# branch.upstream ") {
            upstream = true;
        } else if let Some(ab) = l.strip_prefix("# branch.ab ") {
            let a = ab.split_whitespace().next().unwrap_or("");
            ahead = json!(a.trim_start_matches('+').parse::<i64>().unwrap_or(0));
        } else if !l.starts_with('#') && !l.is_empty() {
            dirty += 1;
        }
    }
    let last = asking
        .ask(root, &["log", "-1", "--no-show-signature", "--format=%ct"])
        .and_then(|t| t.trim().parse::<f64>().ok())
        .unwrap_or(0.0);
    let tag = asking.ask(
        root,
        &[
            "for-each-ref",
            "--merged",
            "HEAD",
            "--sort=-creatordate",
            "--count=1",
            "--format=%(refname:lstrip=2)",
            "refs/tags",
        ],
    );
    let since_tag = match &tag {
        Some(tag) if !tag.is_empty() => asking
            .ask(
                root,
                &[
                    "rev-list",
                    "--count",
                    "--end-of-options",
                    &format!("refs/tags/{tag}..HEAD"),
                ],
            )
            .and_then(|n| n.trim().parse::<i64>().ok())
            .map_or(Value::Null, |n| json!(n)),
        _ => Value::Null,
    };
    // (nor is the version read from the folder's files by a reading whose time is over)
    if asking.late() || asking.over() {
        return None;
    }
    let said = version(root).map_or(String::new(), |v| text_of(v.get("text")));
    // (a branch that names an upstream git gives no count for follows one that is gone: a pruned remote branch)
    let gone = upstream && ahead.is_null();
    Some(
        json!({"there": true, "branch": branch, "dirty": dirty, "upstream": upstream, "ahead": ahead, "gone": gone,
               "last": last, "tag": tag, "since_tag": since_tag, "version": said}),
    )
}

impl Pack {
    /// What a row says of the package KEPT of M: its name and first words, its three main languages, what it counts,
    /// where it is deployed, its open issues, how far it is behind the code and where its keeping current stands.
    /// Git is asked within ASK's time, and not at all with None (QUIET: the project is held, or packages are off;
    /// else its folder is not here, or is not the repository's own top): `behind` is null then, as whenever it is
    /// not known, and `late` says that git was not waited for.
    fn pack_brief(
        &self,
        m: &Shown,
        kept: &Kept,
        now: f64,
        quiet: bool,
        ask: Option<&Asking>,
    ) -> anyhow::Result<Value> {
        let d = &kept.doc;
        let mut langs: Vec<&Value> = d["about"]["langs"]
            .as_array()
            .map(|a| a.iter().collect())
            .unwrap_or_default();
        langs.sort_by(|a, b| {
            let s = |x: &Value| x["share"].as_f64().unwrap_or(0.0);
            s(b).total_cmp(&s(a))
        });
        let parts = d["parts"].as_array().map_or(&[][..], Vec::as_slice);
        let interfaces: usize = parts
            .iter()
            .map(|p| p["gives"].as_array().map_or(0, Vec::len))
            .sum();
        let deploys: Vec<Value> = d["deploys"]
            .as_array()
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .map(|x| {
                let t = |k: &str| json!(text_of(x.get(k)));
                json!({"id": t("id"), "title": t("title"), "kind": t("kind"), "url": t("url"),
                       "version": t("version"), "at": t("at"), "host": t("host"), "open": t("open")})
            })
            .collect();
        let state_of = |list: &str, state: &str| {
            d[list]
                .as_array()
                .map_or(0, |a| a.iter().filter(|x| x["state"] == state).count())
        };
        let mut kinds: Vec<(String, i64)> = vec![];
        for i in d["issues"].as_array().into_iter().flatten() {
            if i["state"] == "open" || i["state"] == "doing" {
                let k = text_of(i.get("kind"));
                match kinds.iter_mut().find(|(x, _)| *x == k) {
                    Some(e) => e.1 += 1,
                    None => kinds.push((k, 1)),
                }
            }
        }
        let (mut late, mut auto, mut slow) = (
            Value::Null,
            json!({"state": if quiet { "quiet" } else { "" }}),
            false,
        );
        if m.kind == "repo"
            && !quiet
            && let Some(ask) = ask
        {
            // (a folder of which git did not say this in time is not asked it again for a while: it would take the
            // time of the rows after it at every answer)
            let b = if kept_of(&SLOW_LAG, &m.key, now, BRIEF_KEPT).is_some() {
                json!({"rev": text_of(d["about"].get("rev")), "known": false, "late": true})
            } else {
                let began = Instant::now();
                let b = behind_within(ask, &m.key, d, now, false);
                if b["late"] == true {
                    gave_up(&SLOW_LAG, &m.key, now, began);
                }
                b
            };
            if b["known"] == true {
                late = json!(b["commits"].as_i64().unwrap_or(0));
            }
            slow = b["late"] == true;
            let st = self.standing(m, &b, now)?;
            auto = json!({"state": st.state, "today": st.today, "why": st.why, "next": st.next});
        }
        Ok(json!({
            "name": text_of(d["about"].get("title")),
            "intro": text_of(d["about"].get("intro")),
            "rev": text_of(d["about"].get("rev")),
            "langs": langs.iter().take(3).map(|l| json!({"name": l["name"], "share": l["share"]})).collect::<Vec<_>>(),
            "counts": {"parts": parts.len(), "interfaces": interfaces,
                       "features": done_of(&d["features"]), "needs": done_of(&d["needs"])},
            "needs": {"done": state_of("needs", "done"), "doing": state_of("needs", "doing"),
                      "todo": state_of("needs", "todo"), "shelved": state_of("needs", "shelved")},
            "issues": open_of(&d["issues"]),
            "issue_kinds": kinds.iter().map(|k| json!([k.0, k.1])).collect::<Vec<_>>(),
            "deploys": deploys,
            "newest": kept.newest,
            "behind": late,
            "late": slow,
            "auto": auto,
        }))
    }

    /// What the deck spent on keeping packages current today: `{"steps", "asked", "answered"}` (steps that asked a
    /// model, and the characters asked and answered), with the limits that hold (`per_day`, `all_per_day`). The
    /// characters are those of the steps whose event is in the record: an asking with no event (it could not be
    /// written, or its model is still answering) is among the steps and not among the characters.
    fn spend(&self, now: f64) -> anyhow::Result<Value> {
        let cfg = self.cfg.all();
        let (start, _) = day_of(now);
        let asked = self.store.asked_since(start)?;
        Ok(json!({
            "steps": self.today_all(now)?,
            "asked": asked.iter().map(|a| a.asked).sum::<f64>(),
            "answered": asked.iter().map(|a| a.answered).sum::<f64>(),
            "per_day": pack_per_day(&cfg),
            "all_per_day": pack_all_per_day(&cfg),
        }))
    }

    /// `GET /api/overview`: `{"ok", "now", "on", "mode", "spend", "late", "rows"}`, a row for each matter the desk
    /// shows, in the desk's order: what the desk says of it (`st`, `at`, `said_at`, `text`, `last`, `words`,
    /// `sessions`, `bar`), the person's words to it day by day (`days`, `DAYS` of them, with `w7` and `w30`), whether
    /// it is `under` way, whether it has a `folder` and whether that is `there` (null: not asked, of a project that
    /// is held and of every one while packages are off), how it is sorted (`sort`, and by whom: `you`, `package`,
    /// `folder`, `none` for a matter with no folder, `unread` for a folder not read yet), whether the person holds
    /// it (`held`), its life's stage, and by its sort what its package says (`pack`), where its code stands (`git`)
    /// or which files it has (`files`), and what it holds of pages and files (`kept`: `{pages, files, at}`, the
    /// newest `at` of them; zeros with none; `material`: how many documents kept elsewhere are listed for it). `late` of a row: git did not say in time what the row was to show, and what
    /// is missing is not known (not nothing); `late` of the answer: so it is for one row at least. `weeks`: the day
    /// each of the eight weeks of `days` began on, `[month, day]` by the deck's calendar.
    pub fn overview(&self) -> anyhow::Result<Value> {
        let now = self.now();
        let cfg = self.cfg.all();
        let mut on = pack_on(&cfg);
        let weeks: Vec<Value> = sturnus_matters::day_starts(now, DAYS)
            .iter()
            .step_by(7)
            .map(|s| {
                let d = py::localtime(*s);
                json!([d.mon, d.mday])
            })
            .collect();
        let record = self.record();
        let live = Value::Object(self.matters.matters_live());
        let desk = record.desk(&live, &self.matters.matters_tasks(), Some(now))?;
        let days = record.days(now, DAYS)?;
        let (have, held, sorts) = (
            self.store.matters()?,
            self.store.holds()?,
            self.store.sorts()?,
        );
        // (what each matter holds of pages and files: one question to the record for all the rows)
        let kept = crate::files::kept_all(&record)?;
        // (how many documents kept elsewhere are listed for each, by the few projects that have some: of projects made
        // one, all that is listed for any of them)
        let mut docs: HashMap<String, Vec<String>> = HashMap::new();
        let with = prefs::with_material(&cfg);
        if !with.is_empty() {
            let all = record.rows()?;
            for id in with {
                let of = docs.entry(record.real(&all, id)).or_default();
                of.push(id.clone());
            }
        }
        let keys: HashMap<String, Shown> = self
            .shown()?
            .into_iter()
            .map(|m| (m.id.clone(), m))
            .collect();
        let all = Asking::within(WITHIN);
        let (mut rows, mut late) = (vec![], false);
        for card in desk["cards"].as_array().into_iter().flatten() {
            let id = text_of(card.get("id"));
            let Some(m) = keys.get(&id) else { continue };
            // (one reading's time for all the rows; each row says for itself whether it was cut short)
            let asking = all.part();
            let has = have.contains(&id);
            // (asked anew at each row with a folder: the person may have held the project, or switched packages off,
            // while the rows before it were read. Nothing of it is read then)
            let mut is_held = held.contains(&id);
            if m.kind == "repo" {
                on = on && pack_on(&self.cfg.all());
                is_held = is_held || self.store.held(&id)?;
            }
            let quiet = is_held || !on;
            let folder = m.kind == "repo";
            // (a matter's folder may lie on another machine, or be gone: nothing is asked of one that is not here.
            // Of a project that is held, and of every one while packages are off, not even that is asked)
            let there = match (folder, quiet) {
                (false, _) => Some(false),
                (true, true) => None,
                (true, false) => {
                    Some(!is_shut_real(&m.key) && std::path::Path::new(&m.key).is_dir())
                }
            };
            let here = there == Some(true);
            let when = card["at"].as_f64().unwrap_or(0.0);
            let under = card["st"] != "idle" || now - when < UNDER_WAY;
            let series = days.get(&id).cloned().unwrap_or_else(|| vec![0; DAYS]);
            let last_n = |n: usize| series.iter().rev().take(n).sum::<i64>();

            // ---- how it is sorted ----
            let stored = sorts.get(&id).cloned();
            let (mut sort, mut by) = match &stored {
                Some((s, b, _, _)) if b == "you" => (s.clone(), "you"),
                _ if has => ("software".to_string(), "package"),
                _ if !folder => ("other".to_string(), "none"),
                Some((s, _, at, _)) if now >= *at && now - at < SORT_KEPT => (s.clone(), "folder"),
                // (an old reading stands until the folder is read again; a folder never read is taken for what a
                // repository mostly is)
                Some((s, _, _, _)) => (s.clone(), "stale"),
                None => ("software".to_string(), "unread"),
            };
            // (a folder is read anew for a matter under way; one never read is read once, so that it stands in the
            // right list. Neither for a project that is held or while packages are off: `here` is false then)
            let mut slow = false;
            if here && (by == "unread" || (by == "stale" && under)) {
                match listed(&asking, &m.key, now) {
                    Some(l) => {
                        sort = sort_of(&l.seen).to_string();
                        self.store.sort(&id, &sort, "folder", &l.seen, now)?;
                        by = "folder";
                    }
                    None => {
                        slow = slow
                            || asking.late()
                            || kept_of(&SLOW, &m.key, now, BRIEF_KEPT).is_some()
                    }
                }
            }
            if by == "stale" {
                by = "folder";
            }

            // ---- by its sort ----
            // (where the code stands: of a software project under way, and of one with a package whether under way
            // or not, since only a folder that is the repository's own top is asked how far its package is behind)
            let code = if here && sort == "software" && (under || has) {
                let b = brief(&asking, &m.key, now);
                slow = slow || b.is_none();
                b
            } else {
                None
            };
            let top = code.as_ref().is_some_and(|b| b["there"] == true);
            let pack = match (has, self.store.get(&id)?) {
                (true, Some(k)) => {
                    // (a package of a matter sorted otherwise is still a repository's: its folder is asked by itself.
                    // One that did not say in time is left alone for a while like any slow reading, and the row
                    // says it was not read)
                    let top = top
                        || (here && sort != "software" && {
                            if kept_of(&SLOW_LAG, &m.key, now, BRIEF_KEPT).is_some() {
                                slow = true;
                                false
                            } else {
                                let began = Instant::now();
                                let top = is_top(&asking, &m.key);
                                if top.is_none() {
                                    gave_up(&SLOW_LAG, &m.key, now, began);
                                    slow = true;
                                }
                                top == Some(true)
                            }
                        });
                    let p = self.pack_brief(m, &k, now, quiet, top.then_some(&asking))?;
                    slow = slow || p["late"] == true;
                    p
                }
                _ => Value::Null,
            };
            let git = if under {
                code.unwrap_or(Value::Null)
            } else {
                Value::Null
            };
            let files = if here && sort == "other" && under {
                let f = files_of(&asking, &m.key, now);
                slow = slow || f.as_ref().is_none_or(|f| f["late"] == true);
                f.unwrap_or(Value::Null)
            } else {
                Value::Null
            };
            late = late || slow;
            let life = self.store.life(&id)?;
            let mut row = Map::new();
            for k in [
                "id", "kind", "title", "st", "at", "said_at", "text", "last", "words", "sessions",
                "bar",
            ] {
                row.insert(k.into(), card[k].clone());
            }
            row.extend(
                json!({
                    "key": m.key, "folder": folder, "there": there, "under": under, "days": series,
                    "w7": last_n(7), "w30": last_n(30),
                    "sort": sort, "sort_by": by, "held": is_held, "has": has, "late": slow,
                    "life": {"stage": life["stage"], "outcome": life["outcome"], "set": life["set"]},
                    "pack": pack, "git": git, "files": files,
                    "kept": kept.get(&id).cloned()
                        .unwrap_or_else(|| json!({"pages": 0, "files": 0, "at": 0})),
                    "material": docs.get(&id).map_or(0, |of| prefs::material(&cfg, of).len()),
                })
                .as_object()
                .cloned()
                .unwrap_or_default(),
            );
            rows.push(Value::Object(row));
        }
        // (packages switched off while the rows were read: the answer says so, and shows nothing read of any row,
        // those read before the switch too)
        on = on && pack_on(&self.cfg.all());
        if !on {
            late = false;
            for r in &mut rows {
                if r["folder"] != true {
                    continue;
                }
                for k in ["there", "git", "files"] {
                    r[k] = Value::Null;
                }
                r["late"] = json!(false);
                if r["pack"].is_object() {
                    r["pack"]["behind"] = Value::Null;
                    r["pack"]["late"] = json!(false);
                    r["pack"]["auto"] = json!({"state": "quiet"});
                }
            }
        }
        Ok(json!({
            "ok": true, "now": now, "on": on, "mode": pack_auto(&cfg), "spend": self.spend(now)?,
            "late": late, "weeks": weeks, "rows": rows,
        }))
    }

    /// `GET /api/overview?files=ID`: every file of material in the folder of the matter ID, the newest first:
    /// `{"ok", "id", "files"}` (`materials` with its list). None: no such matter. `files` is null for a matter with
    /// no folder, one the person holds, while packages are switched off, or when git did not say in time.
    pub fn overview_files(&self, id: &str) -> anyhow::Result<Option<Value>> {
        let Some(m) = self.matter(id)? else {
            return Ok(None);
        };
        let now = self.now();
        let quiet = self.store.held(&m.id)? || !pack_on(&self.cfg.all());
        let files = if m.kind == "repo" && !quiet {
            let asking = Asking::within(WITHIN);
            listed(&asking, &m.key, now)
                .map_or(Value::Null, |l| materials(&asking, &m.key, &l, true))
        } else {
            Value::Null
        };
        Ok(Some(json!({"ok": true, "id": m.id, "files": files})))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_software_when_a_program_is_built_in_it_or_a_fair_share_of_it_is_source() {
        let sorted = |paths: &[&str]| sort_of(&seen(paths));
        // (a manifest in the first two levels says so by itself)
        assert_eq!(sorted(&["README.md", "Cargo.toml"]), "software");
        assert_eq!(sorted(&["notes/a.md", "tools/x/package.json"]), "software");
        assert_eq!(sorted(&["a.md", "one/two/three/package.json"]), "other");
        assert_eq!(
            sorted(&["a.md", "App.xcodeproj/project.pbxproj"]),
            "software"
        );
        // (notes with a script or two are notes)
        let mut notes: Vec<String> = (0..40).map(|i| format!("notes/{i}.md")).collect();
        notes.extend(["bin/sync.sh".to_string(), "bin/export.py".to_string()]);
        let v: Vec<&str> = notes.iter().map(String::as_str).collect();
        assert_eq!(sorted(&v), "other");
        assert_eq!(
            seen(&v),
            json!({"files": 42, "code": 2, "docs": 40, "manifest": ""})
        );
        // (five source files and one file in seven)
        assert_eq!(
            sorted(&["a.py", "b.py", "c.py", "d.py", "e.py", "x.md", "y.md"]),
            "software"
        );
        // (many scripts beside more documents: still not a program)
        let mut ops: Vec<String> = (0..20).map(|i| format!("scripts/{i}.sh")).collect();
        ops.extend((0..200).map(|i| format!("docs/{i}.md")));
        let v: Vec<&str> = ops.iter().map(String::as_str).collect();
        assert_eq!(sorted(&v), "other");
        // (and beside fewer documents, one)
        let mut tools: Vec<String> = (0..20).map(|i| format!("scripts/{i}.sh")).collect();
        tools.extend((0..12).map(|i| format!("docs/{i}.md")));
        tools.extend((0..200).map(|i| format!("data/{i}.json")));
        let v: Vec<&str> = tools.iter().map(String::as_str).collect();
        assert_eq!(sorted(&v), "software");
        assert_eq!(sorted(&[]), "other");
    }

    #[test]
    fn a_file_is_material_by_its_ending() {
        for (path, kind) in [
            ("a/b/读书笔记.md", Some("text")),
            ("Report.PDF", Some("pdf")),
            ("x.xlsx", Some("sheet")),
            ("x.docx", Some("doc")),
            ("deck.key", Some("slides")),
            ("p.HEIC", Some("image")),
            ("b.epub", Some("book")),
            ("main.rs", None),
            ("data.json", None),
            ("Makefile", None),
            (".md", Some("text")),
            ("folder.md/file", None),
            ("site/index.html", None),
            ("x.HTM", None),
        ] {
            assert_eq!(material(path), kind, "{path}");
        }
    }

    /// A folder with more files of material than are named: all are counted, the list is of those named, and it is
    /// said (`cut`) that the newest shown are the newest of those.
    #[test]
    fn a_folder_with_more_material_than_is_named_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        for f in ["a.md", "b.md"] {
            std::fs::write(root.join(f), "x").unwrap();
        }
        let root = root.to_string_lossy().into_owned();
        // (git listed three texts and a paper; the names of two texts were kept)
        let l = Listing {
            seen: json!({}),
            kinds: vec![("text", 3), ("pdf", 1)],
            named: Arc::new(vec!["a.md".to_string(), "b.md".to_string()]),
        };
        let asking = Asking::within(5.0);
        let v = materials(&asking, &root, &l, true);
        assert_eq!(
            (&v["n"], &v["kinds"], &v["cut"], &v["more"]),
            (
                &json!(4),
                &json!([["text", 3], ["pdf", 1]]),
                &json!(true),
                &json!(2)
            ),
            "{v}"
        );
        assert_eq!(v["list"].as_array().unwrap().len(), 2);
        // (every file named: nothing is left out)
        let l = Listing {
            kinds: vec![("text", 2)],
            ..l
        };
        let v = materials(&asking, &root, &l, false);
        assert_eq!((&v["n"], &v["cut"]), (&json!(2), &json!(false)), "{v}");
        assert_eq!(v.get("late"), None);
        // (a reading whose time is over asks no file its time, and says so: what it gives is not all there is)
        let over = Asking::within(0.0);
        let v = materials(&over, &root, &l, true);
        assert_eq!(
            (&v["n"], &v["cut"], &v["late"], &v["list"]),
            (&json!(2), &json!(true), &json!(true), &json!([])),
            "{v}"
        );
        assert!(over.late());
    }

    /// The rows of one answer share its time, and each says for itself whether it was cut short: a row read after a
    /// slow one is not late because that one was. (Found in the second review: one flag for all the rows, so a
    /// folder that answered in full was shown as not read.)
    #[test]
    fn a_part_of_a_reading_ends_with_the_whole_and_is_late_for_itself() {
        let all = Asking::within(5.0);
        let slow = all.part();
        slow.cut_short();
        let next = all.part();
        assert!(slow.late() && !next.late() && !all.late());
        assert!(!next.over() && !next.late());
        // (a part of a reading whose time is over has none left)
        let ended = Asking::within(0.0);
        let part = ended.part();
        assert!(part.over() && part.late());
        assert_eq!(part.ask("/", &["--version"]), None);
    }

    /// A folder of which git did not say something in time is not asked the same again for a while, each kind of
    /// reading by itself: one slow to say how far its package is behind is still asked where its code stands.
    #[test]
    fn a_slow_reading_is_not_asked_again_at_once_and_only_that_reading() {
        let root = "/nowhere/overview-test/slow";
        let now = 1_765_000_000.0;
        let began = Instant::now() - std::time::Duration::from_secs_f64(SLOW_AFTER + 0.5);
        // (one that gave up quickly is asked again at the next answer)
        gave_up(&SLOW_LAG, root, now, Instant::now());
        assert!(kept_of(&SLOW_LAG, root, now, BRIEF_KEPT).is_none());
        gave_up(&SLOW_LAG, root, now, began);
        assert!(kept_of(&SLOW_LAG, root, now + 1.0, BRIEF_KEPT).is_some());
        assert!(kept_of(&SLOW, root, now + 1.0, BRIEF_KEPT).is_none());
        assert!(kept_of(&SLOW_LAG, root, now + BRIEF_KEPT + 1.0, BRIEF_KEPT).is_none());
    }
}
