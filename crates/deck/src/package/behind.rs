//! How far a package is behind its repository: the commits after the package's `rev` on the main folder's HEAD, the
//! files they changed, and which parts those files are (by the parts' `code` and `also`: `sturnus_package::place`).
//! Asked of git the way `facts` asks it (`Asking`: no optional lock, no file-system monitor, nothing fetched, each
//! command and the whole reading bounded in time), and kept a minute for a root, its `rev`, its head and the places its
//! parts name.
//!
//! A `rev` is a text a package says, and so goes to git only when it is 7 to 40 hexadecimal characters, and then as
//! `<rev>^{commit}` after `--end-of-options`; once git has said which commit it is, its whole name is used, which no
//! option is.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use serde_json::{Map, Value, json};
use sturnus_base::paths::is_shut_real;

use super::facts::{Asking, WITHIN};

/// Seconds an answer is kept for.
pub const KEPT: f64 = 60.0;
/// Names of changed files that are read, at most.
pub const NAMES: usize = 4000;
/// Files that are no part's named in an answer, at most.
pub const LOOSE: usize = 12;

/// Answers kept, at most: the oldest is let go.
const ENTRIES: usize = 256;

type Key = (String, String, String, String);

static CACHE: LazyLock<Mutex<HashMap<Key, (f64, Value)>>> = LazyLock::new(Mutex::default);

/// Whether a package's `rev` may be given to git: 7 to 40 hexadecimal characters.
pub fn plain_rev(rev: &str) -> bool {
    (7..=40).contains(&rev.len()) && rev.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The whole name of the commit REV is in ROOT, when REV may be given to git (`plain_rev`) and the repository has it.
pub(super) fn commit_of(ask: &Asking, root: &str, rev: &str) -> Option<String> {
    if !plain_rev(rev) {
        return None;
    }
    let spec = format!("{rev}^{{commit}}");
    let full = ask.ask(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            &spec,
        ],
    )?;
    (full.len() >= 40 && full.bytes().all(|b| b.is_ascii_hexdigit())).then_some(full)
}

/// The main folder's HEAD: its whole name and its short one.
pub(super) fn head_of(ask: &Asking, root: &str) -> Option<(String, String)> {
    let said = ask.ask(
        root,
        &[
            "log",
            "-1",
            "--no-show-signature",
            "--abbrev=7",
            "--format=%H%x00%h",
            "HEAD",
        ],
    )?;
    let (full, short) = said.split_once('\0')?;
    (full.len() >= 40 && full.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| (full.to_string(), short.to_string()))
}

/// The names of the files that differ between the commits FROM and TO (whole names), as git names them: a rename by
/// its new name. The first `NAMES` of them, and how many there are. None: git did not say (it failed, or there was no
/// time), which is not "no file".
pub(super) fn changed(
    ask: &Asking,
    root: &str,
    from: &str,
    to: &str,
) -> Option<(Vec<String>, usize)> {
    let said = ask.ask(
        root,
        &[
            "diff",
            "--name-only",
            "-z",
            "-M",
            "--no-ext-diff",
            "--no-textconv",
            "--ignore-submodules=all",
            from,
            to,
            "--",
        ],
    )?;
    let all = said.split('\0').filter(|n| !n.is_empty());
    let n = all.clone().count();
    Some((all.take(NAMES).map(str::to_string).collect(), n))
}

/// The places a package's parts name (`code`, `also`), as one text: part of what an answer is kept by, so that a
/// package whose parts moved is measured anew.
fn places(doc: &Value) -> String {
    let mut out = String::new();
    for p in doc["parts"].as_array().into_iter().flatten() {
        out.push_str(p["id"].as_str().unwrap_or(""));
        out.push('\u{1}');
        out.push_str(p["code"].as_str().unwrap_or(""));
        for a in p["also"].as_array().into_iter().flatten() {
            out.push('\u{1}');
            out.push_str(a.as_str().unwrap_or(""));
        }
        out.push('\u{2}');
    }
    out
}

/// How far the package DOC is behind the repository whose root is ROOT, kept a minute (FRESH: asked anew; NOW: the
/// deck's clock):
///
/// `{"rev", "known", "head", "commits", "files", "parts": {part: files}, "loose": [up to 12 names], "loose_n", "since",
/// "cut", "late"}`: `rev` as the package writes it; `known: false` (and nothing else but `late`) when the repository
/// has no such commit, or `rev` is no commit's name, or ROOT is no repository, or git did not say how many commits or
/// which files (what git did not say is not "nothing changed"); `commits`: those HEAD has and `rev` has not; `files`:
/// those that differ between `rev` and HEAD; `parts`: how many of them are each part's own; `loose`: those that are no
/// part's; `since`: when the oldest of the commits was made; `cut` only when there were more files than `NAMES` and
/// `parts` and `loose` were counted of the first `NAMES`; `late` only when git was not waited for.
pub fn behind(root: &str, doc: &Value, now: f64, fresh: bool) -> Value {
    behind_within(&Asking::within(WITHIN), root, doc, now, fresh)
}

/// `behind`, asked within what is left of ASK's time: the overview's rows share one reading's time between them.
pub(super) fn behind_within(ask: &Asking, root: &str, doc: &Value, now: f64, fresh: bool) -> Value {
    let rev = doc["about"]["rev"].as_str().unwrap_or("").to_string();
    let unknown = |ask: &Asking| {
        let mut v = json!({"rev": rev, "known": false});
        if ask.late() {
            v["late"] = json!(true);
        }
        v
    };
    // (a folder that is shut is not looked at, not even whether it is there)
    if !plain_rev(&rev) || is_shut_real(root) || !std::path::Path::new(root).is_dir() {
        return unknown(ask);
    }
    let Some((head, short)) = head_of(ask, root) else {
        return unknown(ask);
    };
    let key: Key = (root.into(), rev.clone(), head.clone(), places(doc));
    if !fresh {
        let cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, v)) = cache.get(&key)
            && now >= *at
            && now - at < KEPT
        {
            return v.clone();
        }
    }
    let v = measure(ask, root, doc, &rev, &head, &short);
    let stopped = ask.stopped();
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    cache.retain(|_, (at, _)| now >= *at && now - *at < 10.0 * KEPT);
    if v.get("late").is_none() && !stopped {
        cache.insert(key, (now, v.clone()));
        while cache.len() > ENTRIES {
            let Some(oldest) = cache
                .iter()
                .min_by(|a, b| a.1.0.total_cmp(&b.1.0))
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            cache.remove(&oldest);
        }
    }
    v
}

fn measure(ask: &Asking, root: &str, doc: &Value, rev: &str, head: &str, short: &str) -> Value {
    let unknown = || {
        let mut v = json!({"rev": rev, "known": false});
        if ask.late() {
            v["late"] = json!(true);
        }
        v
    };
    let Some(from) = commit_of(ask, root, rev) else {
        return unknown();
    };
    let span = format!("{from}..{head}");
    let Some(commits) = ask
        .ask(root, &["rev-list", "--count", &span])
        .and_then(|n| n.trim().parse::<i64>().ok())
    else {
        return unknown();
    };
    let mut cut = false;
    let mut out = Map::new();
    out.insert("rev".into(), json!(rev));
    out.insert("known".into(), json!(true));
    out.insert("head".into(), json!(short));
    out.insert("commits".into(), json!(commits));
    let (mut files, mut parts, mut loose, mut loose_n, mut since) = (0, Map::new(), vec![], 0, 0.0);
    if commits > 0 {
        let Some((names, n)) = changed(ask, root, &from, head) else {
            return unknown();
        };
        files = n;
        cut = n > names.len();
        let mut count: HashMap<String, i64> = HashMap::new();
        let mut order: Vec<String> = vec![];
        for name in &names {
            match sturnus_package::place(doc, name) {
                Some(p) => {
                    if !count.contains_key(&p) {
                        order.push(p.clone());
                    }
                    *count.entry(p).or_default() += 1;
                }
                None => {
                    loose_n += 1;
                    if loose.len() < LOOSE {
                        loose.push(name.clone());
                    }
                }
            }
        }
        // (in the order of the package's parts)
        let rank: HashMap<&str, usize> = doc["parts"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .filter_map(|(i, p)| Some((p["id"].as_str()?, i)))
            .collect();
        order.sort_by_key(|p| rank.get(p.as_str()).copied().unwrap_or(usize::MAX));
        for p in order {
            let n = count[&p];
            parts.insert(p, json!(n));
        }
        since = ask
            .ask(root, &["log", "--no-show-signature", "--format=%ct", &span])
            .unwrap_or_default()
            .lines()
            .filter_map(|t| t.trim().parse::<f64>().ok())
            .fold(0.0, |a: f64, t| if a == 0.0 { t } else { a.min(t) });
    }
    out.insert("files".into(), json!(files));
    out.insert("parts".into(), Value::Object(parts));
    out.insert("loose".into(), json!(loose));
    out.insert("loose_n".into(), json!(loose_n));
    out.insert("since".into(), json!(since));
    if cut {
        out.insert("cut".into(), json!(true));
    }
    if ask.late() {
        out.insert("late".into(), json!(true));
    }
    Value::Object(out)
}
