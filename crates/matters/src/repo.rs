//! What a repository itself says of its way, read with git.

use std::collections::HashMap;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::{Map, Value, json};

use crate::py::{isdir, strip};
use crate::words::re;

/// `git -C CWD ARGS…` as the Python runs it (no optional locks, the C locale): its output stripped, or None when it
/// failed, could not be started or took longer than TIMEOUT seconds (it is then ended).
pub fn git(cwd: &str, args: &[&str], timeout: f64) -> Option<String> {
    let mut child = Command::new("git")
        .arg("-C")
        .arg(cwd)
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let mut err = child.stderr.take()?;
    let reader = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = out.read_to_end(&mut b);
        b
    });
    let drain = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = err.read_to_end(&mut b);
    });
    let end = Instant::now() + Duration::from_secs_f64(timeout);
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(5)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let out = reader.join().ok()?;
    let _ = drain.join();
    // (read as text=True reads it: line ends made \n. What is no text is read as well as it can be: the Python stops
    // there with an error)
    let text = String::from_utf8_lossy(&out)
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    status
        .filter(|s| s.success())
        .map(|_| strip(&text).to_string())
}

// (a tag or a branch as git is handed it: one that begins with a letter or a digit. A name can be anything a clone
// brings — `--output=/some/file` is a valid tag — and git would take that one for an option)
pub static REF: LazyLock<Regex> = LazyLock::new(|| re(r"\A(?:[A-Za-z0-9][\w.+/@-]{0,119})\z"));
static HASH: LazyLock<Regex> = LazyLock::new(|| re(r"\A(?:[0-9a-f]{40}|[0-9a-f]{64})\z"));

/// How a repository is read: `git(cwd, args)` (the module's own `git`, with its six seconds, unless another is given).
pub type Git = Box<dyn Fn(&str, &[&str]) -> Option<String> + Send + Sync>;

fn isdigits(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
}

fn digits(s: &str) -> i64 {
    s.parse().unwrap_or(0)
}

/// git's output, a row a line, each cut at `\x1f` into its fields. The output was stripped whole (as `git` gives it),
/// and `\x1f` is white space to that strip: the empty fields at the end of the last row went with it. That row is
/// given back its N fields. (Fixed in 0.45.1: a lightweight tag on a commit with no message, or such a commit, was
/// left out when it came last.)
fn rows(out: &str, n: usize) -> Vec<Vec<&str>> {
    let lines = crate::py::splitlines(out);
    let last = lines.len().saturating_sub(1);
    lines
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            let mut x: Vec<&str> = r.split('\x1f').collect();
            if i == last && x.len() < n {
                x.resize(n, "");
            }
            x
        })
        .collect()
}

/// What a repository itself says of its way: its releases (tags), and what is done and not released (the commits
/// of its main branch since the last tag on it). Read at most once in two minutes for each. Names go to git in full
/// (refs/tags/…, refs/heads/…) and after --end-of-options; a tag whose name is not a plain one is left out.
pub struct Repo {
    pub git: Git,
    /// (root -> (when it was read, what it said))
    pub cache: Mutex<HashMap<String, (f64, Value)>>,
}

impl Default for Repo {
    fn default() -> Self {
        Repo::new(None)
    }
}

impl Repo {
    pub fn new(git_: Option<Git>) -> Repo {
        Repo {
            git: git_.unwrap_or_else(|| Box::new(|cwd, args| git(cwd, args, 6.0))),
            cache: Mutex::new(HashMap::new()),
        }
    }

    pub fn log(&self, root: &str, span: &str, count: usize, more: &[&str]) -> Vec<Value> {
        let max = format!("--max-count={count}");
        let mut args = vec!["log", max.as_str(), "--format=%H\x1f%h\x1f%ct\x1f%s"];
        args.extend_from_slice(more);
        args.extend_from_slice(&["--end-of-options", span]);
        let out = (self.git)(root, &args).unwrap_or_default();
        rows(&out, 4)
            .into_iter()
            .filter_map(|x| {
                (x.len() == 4 && isdigits(x[2]))
                    .then(|| json!({"id": x[0], "h": x[1], "at": digits(x[2]), "text": x[3]}))
            })
            .collect()
    }

    /// A repository's tags, the newest first, by their plain names (those reachable from MERGED, when given).
    pub fn tags(&self, root: &str, count: usize, merged: Option<&str>) -> Vec<Value> {
        let n = format!("--count={}", count * 3);
        let m = merged.map(|m| format!("--merged={m}"));
        let mut args = vec![
            "for-each-ref",
            "--sort=-creatordate",
            n.as_str(),
            "--format=%(refname)\x1f%(creatordate:unix)\x1f%(subject)",
        ];
        if let Some(m) = &m {
            args.push(m);
        }
        args.push("refs/tags");
        let out = (self.git)(root, &args).unwrap_or_default();
        let mut tags = Vec::new();
        for x in rows(&out, 3) {
            // (the name in full: a short one is spelled another way when a branch has the same)
            if x.len() == 3
                && isdigits(x[1])
                && let Some(name) = x[0].strip_prefix("refs/tags/")
                && REF.is_match(name)
                && tags.len() < count
            {
                tags.push(json!({"name": name, "at": digits(x[1]), "text": x[2]}));
            }
        }
        tags
    }

    pub fn count(&self, root: &str, span: &str) -> i64 {
        match (self.git)(root, &["rev-list", "--count", "--end-of-options", span]) {
            Some(n) if isdigits(&n) => digits(&n),
            _ => 0,
        }
    }

    /// The release a branch stands on: the tag nearest to its head among those it holds (not the one made last: a
    /// tag put on an older commit afterwards is not what the head stands on). None when it holds none.
    pub fn stands(&self, root: &str, main: &str) -> Option<Value> {
        let head = format!("refs/heads/{main}");
        let name = (self.git)(
            root,
            &[
                "describe",
                "--tags",
                "--abbrev=0",
                "--end-of-options",
                &head,
            ],
        )
        .unwrap_or_default();
        if !name.is_empty() && !REF.is_match(&name) {
            // (the nearest has a name git cannot safely be handed: the latest plain one it holds)
            return self.tags(root, 1, Some(&head)).into_iter().next();
        }
        if name.is_empty() {
            return None;
        }
        let full = format!("refs/tags/{name}");
        for r in crate::py::splitlines(
            (self.git)(
                root,
                &[
                    "for-each-ref",
                    "--format=%(refname)\x1f%(creatordate:unix)",
                    &full,
                ],
            )
            .unwrap_or_default()
            .as_str(),
        )
        .into_iter()
        {
            let x: Vec<&str> = r.split('\x1f').collect();
            if x.len() == 2 && x[0] == full && isdigits(x[1]) {
                return Some(json!({"name": name, "at": digits(x[1])}));
            }
        }
        None
    }

    /// FRESH: read now, whatever was read a moment ago (what is told the person as a fact is not told from a
    /// two-minute-old reading).
    pub fn of(&self, root: &str, now: Option<f64>, fresh: bool) -> Value {
        let now = now.filter(|n| *n != 0.0).unwrap_or_else(sturnus_base::now);
        if let Some((at, v)) = self
            .cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(root)
            && !fresh
            && now - at < 120.0
        {
            return v.clone();
        }
        let mut out = Map::new();
        for (k, v) in [
            ("tags", json!([])),
            ("ahead", json!([])),
            ("ahead_n", json!(0)),
            ("branch", json!("")),
            ("since", json!("")),
            ("since_at", json!(0)),
            ("there", json!(isdir(root))),
        ] {
            out.insert(k.into(), v);
        }
        if out["there"] == json!(true) {
            let has = |b: &str| {
                !b.is_empty()
                    && REF.is_match(b)
                    && (self.git)(
                        root,
                        &["rev-parse", "--verify", "-q", &format!("refs/heads/{b}")],
                    )
                    .is_some_and(|s| !s.is_empty())
            };
            // (the main branch: main or master; else the one the place it was cloned from calls its head; else the one checked out)
            let mut main = ["main", "master"]
                .into_iter()
                .find(|b| has(b))
                .map(String::from)
                .unwrap_or_default();
            if main.is_empty() {
                let head = (self.git)(
                    root,
                    &["symbolic-ref", "--short", "-q", "refs/remotes/origin/HEAD"],
                )
                .unwrap_or_default();
                let head = head.strip_prefix("origin/").unwrap_or(&head).to_string();
                main = if has(&head) {
                    head
                } else {
                    (self.git)(root, &["symbolic-ref", "--short", "-q", "HEAD"]).unwrap_or_default()
                };
            }
            if !REF.is_match(&main) {
                main = String::new();
            }
            let tags = self.tags(root, 6, None);
            out.insert("branch".into(), json!(main));
            out.insert("tags".into(), json!(tags));
            if !main.is_empty() && !tags.is_empty() {
                // (the release the main branch stands on, however many tags were made elsewhere since: what came after it is not released)
                if let Some(last) = self.stands(root, &main) {
                    let name = crate::py::text(&last["name"]);
                    out.insert("since".into(), json!(name));
                    out.insert("since_at".into(), last["at"].clone());
                    let span = format!("refs/tags/{name}..refs/heads/{main}");
                    let ahead = self.log(root, &span, 40, &[]);
                    let n = (ahead.len() as i64).max(self.count(root, &span)); // (how many there are, not how many are listed)
                    out.insert("ahead".into(), json!(ahead));
                    out.insert("ahead_n".into(), json!(n));
                }
            }
        }
        let out = Value::Object(out);
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(root.to_string(), (now, out.clone()));
        out
    }

    /// The commits of the main branch made from one second up to another (a <= made < b): (the newest COUNT of them,
    /// how many there are, whether more than could be looked at). Every commit is looked at by its own time: git's
    /// `--since` stops walking at the first older one, and a commit whose clock was set back hides newer ones behind it.
    pub fn since(&self, root: &str, a: i64, b: i64, count: usize) -> (Vec<Value>, usize, bool) {
        let main = crate::py::text(&self.of(root, None, false)["branch"]);
        if main.is_empty() {
            return (Vec::new(), 0, false);
        }
        let rows = self.log(root, &format!("refs/heads/{main}"), 3000, &[]);
        let mine: Vec<usize> = (0..rows.len())
            .filter(|&i| rows[i]["at"].as_i64().is_some_and(|t| a <= t && t < b))
            .collect();
        let more = rows.len() >= 3000 && mine.last() == Some(&(rows.len() - 1));
        (
            mine.iter().take(count).map(|&i| rows[i].clone()).collect(),
            mine.len(),
            more,
        )
    }

    /// What a release added: the commits from the tag before it up to it; (the tag before, the commits).
    pub fn release(&self, root: &str, tag: &str) -> (String, Vec<Value>) {
        let prev = (self.git)(
            root,
            &[
                "describe",
                "--tags",
                "--abbrev=0",
                "--end-of-options",
                &format!("refs/tags/{tag}^"),
            ],
        )
        .unwrap_or_default();
        let prev = if REF.is_match(&prev) {
            prev
        } else {
            String::new()
        };
        let span = if prev.is_empty() {
            format!("refs/tags/{tag}")
        } else {
            format!("refs/tags/{prev}..refs/tags/{tag}")
        };
        let log = self.log(root, &span, 60, &[]);
        (prev, log)
    }

    /// A commit as the page shows it: its message and the files it changed. Named by its whole hash and nothing
    /// else: a shorter one could be the name of a tag.
    pub fn show(&self, root: &str, h: &str) -> Option<Value> {
        if !HASH.is_match(h) {
            return None;
        }
        let c = format!("{h}^{{commit}}");
        let head = (self.git)(
            root,
            &[
                "show",
                "--no-patch",
                "--format=%h\x1f%ct\x1f%an\x1f%s\x1f%b",
                "--end-of-options",
                &c,
            ],
        )?;
        let x: Vec<&str> = head.split('\x1f').collect();
        let mut files = Vec::new();
        let numstat = (self.git)(
            root,
            &["show", "--numstat", "--format=", "--end-of-options", &c],
        )
        .unwrap_or_default();
        for r in crate::py::splitlines(&numstat).into_iter().take(200) {
            let f: Vec<&str> = r.split('\t').collect();
            if f.len() == 3 {
                let n = |s: &str| {
                    if isdigits(s) {
                        json!(digits(s))
                    } else {
                        Value::Null
                    }
                };
                files.push(json!({"add": n(f[0]), "del": n(f[1]), "path": f[2]}));
            }
        }
        let field = |i: usize| x.get(i).copied().unwrap_or("");
        let body: String = x
            .get(4)
            .map_or(String::new(), |b| strip(b).chars().take(4000).collect());
        Some(
            json!({"id": h, "h": field(0), "at": if isdigits(field(1)) { json!(digits(field(1))) } else { Value::Null },
                    "by": field(2), "text": field(3), "body": body, "files": files}),
        )
    }
}
