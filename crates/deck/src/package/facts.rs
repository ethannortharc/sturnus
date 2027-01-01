//! What git says of a repository, read live for its package's page: the main checkout's head, the version its files
//! say, the worktrees, the remotes and their branches as this repository last saw them, the tags, and how many commits.
//!
//! Every command changes nothing and reaches no network: no `fetch`, `pull`, `push`, `ls-remote`, `remote update` or
//! `gc`, and each runs with `--no-optional-locks` (what `GIT_OPTIONAL_LOCKS=0` does: not even the index is refreshed
//! in passing). They run as the deck's other git commands do (`util::git`: six seconds at most each), and one reading
//! takes `WITHIN` seconds at most in all: what git has not said by then is left out, and the answer says so (`late`).
//! An answer is kept for a minute per folder.
//!
//! A repository may come from anywhere, so nothing in it is taken on trust:
//!
//! - **Its names** (branches, tags, remotes, the folders of its worktrees) may hold anything a name can: one that
//!   begins with `-` is never read as an option (`--end-of-options`, and branches by their whole names, `refs/…`); a
//!   worktree's folder with line ends in its name is one field (`worktree list -z`), and only what is a commit's
//!   whole name is passed on as one.
//! - **Its files** that say a version are read only as plain files of its own, up to a size (`version`).
//! - **Programs its own configuration names** are not run by these commands: no file-system monitor
//!   (`-c core.fsmonitor=false`: none is asked and none is started), no signature checked (`--no-show-signature`,
//!   where `log.showSignature` and `gpg.program` would have one run), no submodule gone into
//!   (`--ignore-submodules=dirty`), and nothing fetched that a partial clone has left with its remote (`AS_STORED`:
//!   that would run the remote's program, or reach the network after all). Nor does a setting of its own change how
//!   an answer is written (`i18n.logOutputEncoding`, `column.ui`, `log.showSignature`), and no replacement object of
//!   its own (`refs/replace/`) makes a commit's name mean another commit (`AS_STORED`).
//!   One thing stays git's own: to tell whether a file whose time changed has really changed, `status` passes it
//!   through the filter its attributes name (`filter.<name>.clean`, as git-lfs's is) when the repository's or the
//!   person's configuration defines one — as every `git status` in that folder does, the person's own and their
//!   agents'. Counting without it would call files changed that are not.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use sturnus_base::paths::is_shut_real;
use sturnus_base::py_slice;

use crate::util::{git_status, git_with, gone};

/// Seconds an answer is kept for.
pub const KEPT: f64 = 60.0;
/// Tags in an answer, the newest.
pub const TAGS: usize = 12;
/// Branches of a remote in an answer.
pub const BRANCHES: usize = 20;
/// Worktrees that stand on no branch whose commits are counted, at most.
pub const LOOSE: usize = 64;
/// The largest file that is read for the version it says.
pub const VERSION_BYTES: u64 = 1 << 20;

/// Seconds one reading may take in all.
pub const WITHIN: f64 = 20.0;
/// Seconds one command may take (as `util::git`'s).
const EACH: f64 = 6.0;

static CACHE: LazyLock<Mutex<HashMap<String, (f64, Value)>>> = LazyLock::new(Mutex::default);

/// One reading's commands: each takes no lock it can do without and asks no file-system monitor, and all of them
/// together no longer than the reading may. `late`: one was not asked, or not answered, for want of time. (Also how
/// `behind` and `auto` ask git.)
pub(super) struct Asking {
    until: Instant,
    late: Cell<bool>,
    /// Asked before each command: once it says so, no further command of this reading is begun (`unless`).
    stop: Option<Rc<dyn Fn() -> bool>>,
    /// that it said so
    stopped: Cell<bool>,
}

impl Asking {
    /// A reading that may take WITHIN seconds in all.
    pub(super) fn within(within: f64) -> Asking {
        Asking {
            until: Instant::now() + Duration::from_secs_f64(within.max(0.0)),
            late: Cell::new(false),
            stop: None,
            stopped: Cell::new(false),
        }
    }

    /// This reading, given up once STOP says so: a command that is running ends, and none is begun after it. (A
    /// step's reading of its commits, which the person's hold or switch ends.)
    pub(super) fn unless(mut self, stop: impl Fn() -> bool + 'static) -> Asking {
        self.stop = Some(Rc::new(stop));
        self
    }

    /// Whether a command was not asked, or not answered, for want of time.
    pub(super) fn late(&self) -> bool {
        self.late.get()
    }

    /// Readings of their own that end when this one does, each for one folder and on whichever thread: one says for
    /// itself whether it was cut short, so that a folder that answered slowly does not make the ones read after it late.
    pub(super) fn beside(&self) -> impl Fn() -> Asking + Sync + use<> {
        let until = self.until;
        move || Asking {
            until,
            late: Cell::new(false),
            stop: None,
            stopped: Cell::new(false),
        }
    }

    /// Whether this reading was told to stop (`unless`): what it did not get to is not known, and none of it is an
    /// answer, nor to be kept as one.
    pub(super) fn stopped(&self) -> bool {
        if !self.stopped.get() && self.stop.as_ref().is_some_and(|stop| stop()) {
            self.stopped.set(true);
        }
        self.stopped.get()
    }

    /// That a command of this reading was not answered in time (said by a test, which waits for none).
    #[cfg(test)]
    pub(super) fn cut_short(&self) {
        self.late.set(true);
    }

    /// Whether the reading's time is over: what is not begun because of it was cut short.
    pub(super) fn over(&self) -> bool {
        let over = Instant::now() >= self.until;
        if over {
            self.late.set(true);
        }
        over
    }

    /// What git printed for ARGS in ROOT, trimmed; None when it failed or there was no time left for it, and for a
    /// folder that is shut (`paths::shut`: a check that must open no folder macOS asks the person about): git is
    /// not run there by any reading of a package's, a step's or the overview's.
    pub(super) fn ask(&self, root: &str, args: &[&str]) -> Option<String> {
        self.by(root, args, |root, all, may| {
            git_with(root, all, may, &AS_STORED)
        })
    }

    /// How many entries of the worktree at PATH are changed and not committed, and whether git went through all of it
    /// (`git_status`); None when it did not say. (A submodule is not gone into: one at another commit than the one
    /// recorded counts, what is changed inside it does not.)
    fn changed(&self, path: &str) -> Option<(usize, bool)> {
        let args = ["status", "--porcelain", "--ignore-submodules=dirty"];
        self.by(path, &args, |root, all, may| {
            git_status(root, all, may, &AS_STORED)
        })
        .map(|(said, whole)| (lines(&said).len(), whole))
    }

    /// `ask`, by RUN: what it makes of the repository, git's whole arguments and the seconds it may take.
    fn by<T>(
        &self,
        root: &str,
        args: &[&str],
        run: impl Fn(&str, &[&str], f64) -> Option<T>,
    ) -> Option<T> {
        if is_shut_real(root) || self.stopped() {
            return None;
        }
        let left = self
            .until
            .saturating_duration_since(Instant::now())
            .as_secs_f64();
        if left <= 0.0 {
            self.late.set(true);
            return None;
        }
        let mut all = vec![
            "--no-optional-locks",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "i18n.logOutputEncoding=UTF-8",
        ];
        all.extend_from_slice(args);
        let (began, may) = (Instant::now(), left.min(EACH));
        let said = run(root, &all, may);
        if said.is_none() && began.elapsed().as_secs_f64() >= may {
            self.late.set(true);
        }
        said
    }
}

/// What every command's git is told besides: to read the objects as they are stored here, fetching none and taking
/// none for another. A repository that says it is a partial clone (`extensions.partialClone`) has objects that are
/// with its remote, and git fetches one the moment a command needs it — `status` a tree, `for-each-ref` a tag's own
/// object —, by the program the repository's configuration names for the remote (`remote.<name>.uploadpack`,
/// `core.sshCommand`) or over the network. `GIT_NO_LAZY_FETCH` says not to (git 2.44 and later); `GIT_ALLOW_PROTOCOL`,
/// set and empty, lets no transport be used at all, whatever `protocol.*.allow` the repository sets, and is known to
/// older gits too. What is not here is then not said. A replacement object (`git replace`, kept under
/// `refs/replace/`) makes git read another object wherever a commit's name is given, so that the commits a package
/// was checked against would mean another tree: `GIT_NO_REPLACE_OBJECTS` says to take none.
pub(super) const AS_STORED: [(&str, &str); 3] = [
    ("GIT_NO_LAZY_FETCH", "1"),
    ("GIT_ALLOW_PROTOCOL", ""),
    ("GIT_NO_REPLACE_OBJECTS", "1"),
];

/// Whether H is a commit's whole name, as git writes one (and so nothing else: no option, no other revision).
fn whole_name(h: &str) -> bool {
    h.len() >= 40 && h.bytes().all(|b| b.is_ascii_hexdigit())
}

fn lines(s: &str) -> Vec<&str> {
    s.lines().filter(|l| !l.is_empty()).collect()
}

fn float(s: &str) -> f64 {
    s.trim().parse().unwrap_or(0.0)
}

fn int(s: &str) -> i64 {
    s.trim().parse().unwrap_or(0)
}

fn canonical(p: &str) -> String {
    std::fs::canonicalize(p)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| p.to_string())
}

/// What git says of the repository whose root is ROOT, kept a minute (FRESH: asked anew). NOW: the deck's clock, from
/// which the last thirty days are counted. A folder that is not there, or is no repository's root:
/// `{"root", "there": false}`.
pub fn facts(root: &str, now: f64, fresh: bool) -> Value {
    if !fresh {
        let cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, v)) = cache.get(root)
            && now >= *at
            && now - at < KEPT
        {
            return v.clone();
        }
    }
    let v = read(root, now);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    // (answers long out of date, of folders no longer asked about, are let go)
    cache.retain(|_, (at, _)| now >= *at && now - *at < 10.0 * KEPT);
    cache.insert(root.to_string(), (now, v.clone()));
    v
}

/// What git says now, asked anew (`facts` without the minute's keeping).
pub fn read(root: &str, now: f64) -> Value {
    read_within(root, now, WITHIN)
}

/// `read`, taking WITHIN seconds at most.
pub fn read_within(root: &str, now: f64, within: f64) -> Value {
    let asking = Asking::within(within);
    let ask = |root: &str, args: &[&str]| asking.ask(root, args);
    // (a folder that is shut is not looked at, not even whether it is there)
    if is_shut_real(root) || !std::path::Path::new(root).is_dir() {
        return json!({"root": root, "there": false});
    }
    match ask(root, &["rev-parse", "--show-toplevel"]) {
        Some(top) if canonical(&top) == canonical(root) => {}
        _ if asking.late.get() => return json!({"root": root, "there": false, "late": true}),
        _ => return json!({"root": root, "there": false}),
    }
    let mut out = Map::new();
    out.insert("root".into(), json!(root));
    out.insert("there".into(), json!(true));

    // ---- the main checkout's head ----
    // (the branch by its whole name, cut here: asked for the short one, git writes `heads/main` where a tag is named
    // `main` too)
    let branch = ask(root, &["symbolic-ref", "-q", "HEAD"])
        .and_then(|b| b.strip_prefix("refs/heads/").map(str::to_string))
        .unwrap_or_default();
    let last = ask(
        root,
        &[
            "log",
            "-1",
            "--no-show-signature",
            "--abbrev=7",
            "--format=%h%x00%ct%x00%s",
        ],
    )
    .unwrap_or_default();
    let last: Vec<&str> = last.splitn(3, '\0').collect();
    let (hash, at, subject) = if last.len() == 3 {
        (last[0], float(last[1]), py_slice(last[2], 0, 160))
    } else {
        ("", 0.0, "")
    };
    out.insert(
        "head".into(),
        json!({"branch": branch, "hash": hash, "at": at, "subject": subject}),
    );
    if let Some(v) = version(root) {
        out.insert("version".into(), v);
    }

    // ---- the worktrees ----
    // (each of git's lines ended by a NUL, so that a folder with line ends in its name is one field and cannot write
    // lines of its own. A git from before 2.36 has no `-z`: it is asked the old way, where such a folder spoils its
    // own entry and no more, as a head is taken only when it is a commit's whole name)
    let (listed, end) = match ask(root, &["worktree", "list", "--porcelain", "-z"]) {
        Some(l) => (l, '\0'),
        None => (
            ask(root, &["worktree", "list", "--porcelain"]).unwrap_or_default(),
            '\n',
        ),
    };
    let mut works: Vec<(String, String, String)> = vec![]; // (path, branch, full head)
    for line in listed.split(end) {
        if let Some(p) = line.strip_prefix("worktree ") {
            works.push((p.to_string(), String::new(), String::new()));
        } else if let Some(w) = works.last_mut() {
            if let Some(b) = line.strip_prefix("branch ") {
                w.1 = b.strip_prefix("refs/heads/").unwrap_or(b).to_string();
            } else if let Some(h) = line.strip_prefix("HEAD ").filter(|h| whole_name(h)) {
                w.2 = h.to_string();
            }
        }
    }
    let fulls: Vec<&str> = works
        .iter()
        .map(|w| w.2.as_str())
        .filter(|h| !h.is_empty())
        .collect();
    let mut short: HashMap<String, String> = HashMap::new();
    if !fulls.is_empty() {
        // (each head once, by its whole name and as git shortens it)
        let mut args = vec![
            "log",
            "--no-walk=unsorted",
            "--no-show-signature",
            "--abbrev=7",
            "--format=%H%x00%h",
            "--end-of-options",
        ];
        args.extend(&fulls);
        let said = ask(root, &args).unwrap_or_default();
        for l in lines(&said) {
            if let Some((f, s)) = l.split_once('\0') {
                short.insert(f.to_string(), s.to_string());
            }
        }
    }
    // (the commits worktrees stand at with no branch: what was made there is on no branch)
    let loose: Vec<String> = works
        .iter()
        .filter(|w| w.1.is_empty() && short.contains_key(&w.2))
        .map(|w| w.2.clone())
        .take(LOOSE)
        .collect();
    let me = canonical(root);
    let works: Vec<Value> = works
        .iter()
        .map(|(path, branch, head)| {
            // (a worktree in a folder that is shut is not looked at, by git or otherwise: how it stands is not
            // known, and is not said to be clean)
            if is_shut_real(path) {
                return json!({"path": path, "branch": branch, "head": short.get(head).cloned().unwrap_or_default(),
                              "dirty": 0, "main": false, "unsure": true});
            }
            let real = canonical(path);
            let (dirty, whole) = (std::path::Path::new(path).is_dir())
                .then(|| asking.changed(path))
                .flatten()
                .unwrap_or((0, false));
            let mut work = json!({"path": real, "branch": branch, "head": short.get(head).cloned().unwrap_or_default(),
                                  "dirty": dirty, "main": real == me});
            // (its folder is not there, which git still names; or git did not go through all of it)
            if gone(path) {
                work["gone"] = json!(true);
            } else if !whole {
                work["unsure"] = json!(true);
            }
            work
        })
        .collect();
    out.insert("works".into(), json!(works));

    // ---- the remotes, and their branches as this repository last saw them ----
    let mut upstream: Vec<(String, String)> = vec![]; // (local branch, the remote branch it follows)
    let mut locals: Vec<(String, String)> = vec![]; // (local branch, the commit it is at)
    let heads = ask(
        root,
        &[
            "for-each-ref",
            "--format=%(refname:lstrip=2)%00%(upstream)%00%(objectname:short=7)",
            "refs/heads",
        ],
    )
    .unwrap_or_default();
    for l in lines(&heads) {
        let f: Vec<&str> = l.split('\0').collect();
        let (name, up) = (f[0], f.get(1).copied().unwrap_or(""));
        locals.push((
            name.to_string(),
            f.get(2).copied().unwrap_or("").to_string(),
        ));
        if !up.is_empty() {
            upstream.push((name.to_string(), up.to_string()));
        }
    }
    // (the local main branch's first, where several follow the same one)
    upstream.sort_by_key(|(l, _)| *l != branch);
    let followed = upstream
        .iter()
        .find(|(l, _)| *l == branch)
        .map(|(_, u)| u.clone());
    let mut remotes = vec![];
    for name in lines(&ask(root, &["remote"]).unwrap_or_default()) {
        let raw = ask(root, &["remote", "get-url", "--end-of-options", name]).unwrap_or_default();
        let (url, host) = clean_url(&raw);
        let prefix = format!("refs/remotes/{name}/");
        let said = ask(
            root,
            &[
                "for-each-ref",
                "--format=%(refname)%00%(objectname:short=7)%00%(committerdate:unix)%00%(symref)",
                &format!("refs/remotes/{name}"),
            ],
        )
        .unwrap_or_default();
        let mut found: Vec<(String, String, String, f64)> = vec![]; // (ref, name, head, at)
        for l in lines(&said) {
            let f: Vec<&str> = l.split('\0').collect();
            if f.len() < 4 || !f[3].is_empty() {
                continue; // (HEAD, which names another)
            }
            let Some(short) = f[0].strip_prefix(&prefix) else {
                continue;
            };
            if short == "HEAD" {
                continue;
            }
            found.push((f[0].into(), short.into(), f[1].into(), float(f[2])));
        }
        found.sort_by(|a, b| {
            let first =
                |x: &(String, String, String, f64)| followed.as_deref() != Some(x.0.as_str());
            first(a)
                .cmp(&first(b))
                .then(b.3.total_cmp(&a.3))
                .then(a.1.cmp(&b.1))
        });
        found.truncate(BRANCHES);
        let branches: Vec<Value> = found
            .iter()
            .map(|(full, short, head, at)| {
                // (how a local branch stands against it: commits it has that this one has not, and the other way round;
                // none when they share no history. Both by their whole names: a branch is not taken for a tag of the
                // same name, nor for an option)
                let against = |local: &str| -> Option<(i64, i64)> {
                    let mine = format!("refs/heads/{local}");
                    ask(root, &["merge-base", "--end-of-options", &mine, full])?;
                    let n = ask(
                        root,
                        &[
                            "rev-list",
                            "--left-right",
                            "--count",
                            "--end-of-options",
                            &format!("{mine}...{full}"),
                        ],
                    )?;
                    let n: Vec<&str> = n.split_whitespace().collect();
                    (n.len() == 2).then(|| (int(n[0]), int(n[1])))
                };
                // (the local branch it is held against. The one that follows it. Else its namesake, when one of the
                // two is the other further on, or they are the same: the same line of work, with commits not pushed
                // or not pulled. Else — its namesake has gone its own way, or there is none — a branch that stands at
                // this very commit: one pushed under another name (`public` as a remote's `main`). Else its namesake)
                let follows = upstream.iter().find(|(_, u)| u == full).map(|(l, _)| l);
                let namesake = locals.iter().map(|l| &l.0).find(|l| *l == short);
                let (local, n) = match follows {
                    Some(l) => (l.clone(), against(l)),
                    None => {
                        let of_name = namesake.map(|l| (l.clone(), against(l)));
                        let here = locals
                            .iter()
                            .find(|l| !l.1.is_empty() && l.1 == *head)
                            .map(|l| &l.0);
                        match (of_name, here) {
                            (Some((l, Some((a, b)))), _) if a == 0 || b == 0 => (l, Some((a, b))),
                            (_, Some(l)) => (l.clone(), against(l)),
                            (Some((l, n)), None) => (l, n),
                            (None, None) => (String::new(), None),
                        }
                    }
                };
                let mut b = json!({"name": short, "head": head, "at": at, "local": local});
                if let Some((ahead, behind)) = n {
                    b["ahead"] = json!(ahead);
                    b["behind"] = json!(behind);
                }
                b
            })
            .collect();
        remotes.push(json!({"name": name, "url": url, "host": host, "branches": branches}));
    }
    // ---- what is on this machine alone: the commits no remote's branch holds ----
    // (of the local branches, and of worktrees that stand on no branch. Counted of itself, not from which branch is
    // held against which above: a branch never pushed has no remote's branch to be held against, and one whose remote
    // namesake is said to be as another local branch is may still have commits that are nowhere else. With no remote
    // the question is not asked: all of it is here alone.)
    if !remotes.is_empty() {
        // (a commit's whole name, as each of `loose` is, is no option)
        let count = |but: &[&str], of: &[&str]| -> Option<i64> {
            let mut args = vec!["rev-list", "--count", "--not", "--remotes"];
            args.extend_from_slice(but);
            args.push("--not");
            args.extend_from_slice(of);
            ask(root, &args).and_then(|t| t.parse().ok())
        };
        let stood: Vec<&str> = loose.iter().map(String::as_str).collect();
        let mut every = vec!["--branches"];
        every.extend(&stood);
        if let Some(all) = count(&[], &every) {
            let mut named: Vec<Value> = vec![];
            // (those of them on no branch either)
            let on_none = if all > 0 && !stood.is_empty() {
                count(&["--branches"], &stood).unwrap_or(0)
            } else {
                0
            };
            if all > 0 {
                // (which branches: the one stood on first, a score of them at most)
                let mut order: Vec<&String> = locals.iter().map(|l| &l.0).collect();
                order.sort_by_key(|l| **l != branch);
                for l in order.into_iter().take(BRANCHES) {
                    let full = format!("refs/heads/{l}");
                    match count(&[], &["--end-of-options", &full]) {
                        Some(n) if n > 0 => named.push(json!([l, n])),
                        _ => {}
                    }
                }
            }
            out.insert(
                "only_here".into(),
                json!({"commits": all, "branches": named, "loose": on_none}),
            );
        }
    }
    out.insert("remotes".into(), json!(remotes));

    // ---- the tags, and the commits ----
    let said = ask(
        root,
        &[
            "for-each-ref",
            "--sort=-creatordate",
            "--format=%(refname:lstrip=2)%00%(creatordate:unix)%00%(objectname:short=7)%00%(*objectname:short=7)",
            "refs/tags",
        ],
    )
    .unwrap_or_default();
    let all_tags = lines(&said);
    let tags: Vec<Value> = all_tags
        .iter()
        .take(TAGS)
        .map(|l| {
            let f: Vec<&str> = l.split('\0').collect();
            let g = |i: usize| f.get(i).copied().unwrap_or("");
            // (an annotated tag: the commit it names)
            let hash = if g(3).is_empty() { g(2) } else { g(3) };
            json!({"name": g(0), "at": float(g(1)), "hash": hash})
        })
        .collect();
    out.insert("tags".into(), json!(tags));
    out.insert("tags_n".into(), json!(all_tags.len()));
    // (the newest tag the head has in it, by its whole name; asked of `for-each-ref`, whose answer no setting of the
    // person's lays out otherwise, as `column.ui` does `git tag`'s)
    let merged = ask(
        root,
        &[
            "for-each-ref",
            "--merged",
            "HEAD",
            "--sort=-creatordate",
            "--count=1",
            "--format=%(refname)",
            "refs/tags",
        ],
    )
    .unwrap_or_default();
    if let Some(tag) = lines(&merged)
        .first()
        .filter(|t| t.starts_with("refs/tags/"))
    {
        let span = format!("{tag}..HEAD");
        if let Some(n) = ask(root, &["rev-list", "--count", "--end-of-options", &span]) {
            out.insert("since_tag".into(), json!(int(&n)));
        }
    }
    let count = |more: &[&str]| -> i64 {
        let mut args = vec!["rev-list", "--count"];
        args.extend_from_slice(more);
        args.push("HEAD");
        ask(root, &args).map_or(0, |n| int(&n))
    };
    let month = format!("--max-age={}", (now - 30.0 * 86400.0) as i64);
    let first = ask(
        root,
        &[
            "log",
            "--max-parents=0",
            "--no-show-signature",
            "--format=%ct",
            "HEAD",
        ],
    )
    .unwrap_or_default()
    .lines()
    .map(float)
    .filter(|t| *t > 0.0)
    .fold(0.0, |a: f64, t| if a == 0.0 { t } else { a.min(t) });
    out.insert(
        "commits".into(),
        json!({"all": count(&[]), "d30": count(&[&month]), "first": first, "last": at}),
    );
    if asking.late.get() {
        out.insert("late".into(), json!(true));
    }
    Value::Object(out)
}

/// The version a repository's files say, and which file says it: the first line of `VERSION`; else `version = "…"`
/// under `[workspace.package]` or `[package]` of `Cargo.toml`; else `"version"` of `package.json`. 40 characters at
/// most. None when none says one. Each is read only when it is a plain file of the repository's own and no larger than
/// `VERSION_BYTES`: a repository may come from anywhere, and a link in it may lead to what is not its own, or to what
/// never ends.
pub fn version(root: &str) -> Option<Value> {
    let read = |name: &str| {
        crate::util::read_own(&std::path::Path::new(root).join(name), VERSION_BYTES)
            .and_then(|b| String::from_utf8(b).ok())
    };
    let said = |text: &str, from: &str| -> Option<Value> {
        let t: String = text.trim().chars().take(40).collect();
        (!t.is_empty()).then(|| json!({"text": t, "from": from}))
    };
    if let Some(v) = read("VERSION").and_then(|t| said(t.lines().next().unwrap_or(""), "VERSION")) {
        return Some(v);
    }
    if let Some(t) = read("Cargo.toml") {
        let (mut section, mut found) = (String::new(), HashMap::new());
        for line in t.lines() {
            let l = line.trim();
            if l.starts_with('[') {
                section = l.split('#').next().unwrap_or("").trim().replace(' ', "");
                continue;
            }
            if section != "[workspace.package]" && section != "[package]" {
                continue;
            }
            let Some(rest) = l.strip_prefix("version") else {
                continue;
            };
            let Some(rest) = rest.trim_start().strip_prefix('=') else {
                continue; // (`version.workspace = true`)
            };
            let rest = rest.trim();
            let Some(q) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') else {
                continue;
            };
            if let Some(end) = rest[1..].find(q) {
                found
                    .entry(section.clone())
                    .or_insert(rest[1..1 + end].to_string());
            }
        }
        for s in ["[workspace.package]", "[package]"] {
            if let Some(v) = found.get(s).and_then(|v| said(v, "Cargo.toml")) {
                return Some(v);
            }
        }
    }
    let package: Option<Value> = read("package.json").and_then(|t| serde_json::from_str(&t).ok());
    package
        .as_ref()
        .and_then(|p| p.get("version"))
        .and_then(Value::as_str)
        .and_then(|v| said(v, "package.json"))
}

/// A remote's address as it may be shown, and its host. Whatever is before an `@` in an `http(s)://` address's
/// authority (a name and a password, or a token) is taken out; any other address with a scheme keeps its user name
/// and loses only a password after it; an `ssh` form (`git@host:path`, `ssh://user@host/path`) keeps its user name,
/// which is no secret. A local path has no host.
pub fn clean_url(raw: &str) -> (String, String) {
    let raw = raw.trim();
    if let Some((scheme, rest)) = raw.split_once("://") {
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (authority, path) = rest.split_at(end);
        let (user, hostport) = match authority.rfind('@') {
            Some(i) => (&authority[..i], &authority[i + 1..]),
            None => ("", authority),
        };
        let web = scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https");
        let user = if web {
            ""
        } else {
            user.split(':').next().unwrap_or("")
        };
        let host = if let Some(h) = hostport.strip_prefix('[') {
            h.split(']').next().unwrap_or("")
        } else {
            hostport.split(':').next().unwrap_or("")
        };
        let at = if user.is_empty() { "" } else { "@" };
        return (
            format!("{scheme}://{user}{at}{hostport}{path}"),
            host.to_string(),
        );
    }
    // (`user@host:path`, as scp writes it: a colon before any slash)
    if let Some(colon) = raw.find(':')
        && !raw[..colon].contains('/')
        && colon > 0
    {
        let before = &raw[..colon];
        let host = before.rsplit('@').next().unwrap_or(before);
        return (raw.to_string(), host.to_string());
    }
    (raw.to_string(), String::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_shown_without_what_is_secret_in_it() {
        let cases = [
            (
                "https://someone:s3cret@git.example.net/x/y.git",
                "https://git.example.net/x/y.git",
                "git.example.net",
            ),
            (
                "http://tok3n@git.example.net:8080/x",
                "http://git.example.net:8080/x",
                "git.example.net",
            ),
            (
                "HTTPS://a:b@c@git.example.net/x",
                "HTTPS://git.example.net/x",
                "git.example.net",
            ),
            (
                "https://git.example.net/x",
                "https://git.example.net/x",
                "git.example.net",
            ),
            (
                "ssh://git@git.example.net:2222/x/y.git",
                "ssh://git@git.example.net:2222/x/y.git",
                "git.example.net",
            ),
            (
                "ssh://git:pw@git.example.net/x",
                "ssh://git@git.example.net/x",
                "git.example.net",
            ),
            (
                "git@git.example.net:x/y.git",
                "git@git.example.net:x/y.git",
                "git.example.net",
            ),
            (
                "git.example.net:x/y.git",
                "git.example.net:x/y.git",
                "git.example.net",
            ),
            ("/srv/repos/thing", "/srv/repos/thing", ""),
            ("../thing", "../thing", ""),
            ("file:///srv/repos/thing", "file:///srv/repos/thing", ""),
            ("https://[::1]:8443/x", "https://[::1]:8443/x", "::1"),
        ];
        for (raw, url, host) in cases {
            assert_eq!(clean_url(raw), (url.to_string(), host.to_string()), "{raw}");
        }
    }
}
