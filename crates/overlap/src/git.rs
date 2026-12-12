//! What git is asked for one reading of a repository, and how.
//!
//! As the deck asks git everywhere (`crates/deck/src/package/facts.rs`): nothing that changes the repository, nothing
//! that reaches a network, no optional lock (`--no-optional-locks`: not even the index is refreshed in passing), no
//! file-system monitor, nothing fetched that a partial clone left with its remote and no replacement object taken
//! (`AS_STORED`), no prompt for a password, no folder that is shut looked at; each command a time of its own (`EACH`)
//! and all of a reading together `WITHIN` (`Asking`). What of the deck's own environment would send git to another
//! repository than the one asked about is left out (`ELSEWHERE`). Names are read as git writes them with `-z`, never
//! as lines.
//!
//! **The conflict question writes nothing into the repository, not even a file's time.** A merge that is written
//! (`git merge-tree --write-tree`) stores its result, and where that result is an object the repository has already
//! (one side's own tree, when the other added nothing to it), git sets that object's or its pack's time anew: it
//! "freshens" it, in an alternate too, so an object directory of our own does not keep that off. So the merge is only
//! judged and never written: `--quiet` (git 2.50: `merge-ort`'s `mergeability_only`, which writes no tree and no merged
//! file of the merge itself), and that only in the states in which git's own code holds to it:
//!
//! - where the two commits have exactly one merge base: with several, git merges the bases first, and that inner
//!   merge is written whatever it is told;
//! - without git's search for renames (`-X no-renames`): where that search finds that both sides renamed one file,
//!   or that a renamed file meets another at its new name, git merges the contents and writes the merged file
//!   whatever it is told (`merge-ort.c`, `process_renames`: `record_object = true`; the second review proved it on a
//!   repository that had the merged file already). A merge judged without renames is another merge than the person's
//!   own wherever a rename would be found, so the question is asked only where none can be: where neither side has
//!   both added a path and taken one away since the merge base (`moved`, read from the commits' trees alone). There
//!   the answer is the same with the search and without it.
//!
//! What git answers is whether the two would conflict, not in which files. Where one commit is the other's ancestor
//! nothing is asked: that merge cannot
//! conflict. As a second line, an object directory of the plugin's own is still given (made in the temporary folder
//! for one reading and removed after it: `GIT_OBJECT_DIRECTORY`, with the repository's objects as an alternate to read
//! from), so that what a git wrote after all would land there. The question is not asked of a git older than
//! `MERGE_TREE_GIT` (asked by `git version`), nor where the repository's or the person's configuration names a merge
//! driver of its own (`merge.<name>.driver`, a program git would run for a file whose attributes name it: no program
//! of a repository's is run here), nor with `merge.renormalize` (which would pass both sides through the repository's
//! content filters). `GIT_CONFIG`, which `git config` alone reads, is kept out of git's environment, so that the
//! question about a driver reads the configuration the merge would. Its answer is believed only as git gives it:
//! code 0, no conflict; code 1, a conflict; anything else, nothing known.
//!
//! **A content filter is run for almost no file.** What is changed and not committed is read from the index's own
//! record of each file (`diff-index --cached`, `diff-files`, `ls-files --others`), not by `git status`: to tell whether
//! a file whose time changed has really changed, `status` passes it through the content filter its attributes name
//! (Git LFS's `clean`), and would do so for every such file at every reading, since nothing here refreshes the index.
//! `diff-files` takes a changed time or size for a change and reads no content, with one exception that is git's own:
//! a file whose time is not older than the index's (written in the same second as the index, as just after a commit)
//! cannot be told by its time, and git compares its content, through the filter, until something writes the index
//! later. The price of reading by the record: a file that was only touched counts as changed until something
//! refreshes the index (any `git status` typed in that folder does).

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use sturnus_base::paths::is_shut_real;
use sturnus_base::py;
use sturnus_base::run::{Env, Ran, Run};

use super::{
    ASKED_KEPT, Checkout, EACH, FILES_MOST, MERGE_EACH, MERGE_TREE_GIT, Overlap, PAIRS_ASKED, Pair,
    VERSION_KEPT, Who, pairs_of,
};

/// What every command's git is told besides: to read the objects as they are stored here, fetching none and taking
/// none for another (as `package/facts.rs`'s), to ask nobody for a password, and to take no optional lock.
const AS_STORED: [(&str, &str); 5] = [
    ("GIT_NO_LAZY_FETCH", "1"),
    ("GIT_ALLOW_PROTOCOL", ""),
    ("GIT_NO_REPLACE_OBJECTS", "1"),
    ("GIT_TERMINAL_PROMPT", "0"),
    ("GIT_OPTIONAL_LOCKS", "0"),
];

/// What of the deck's own environment names another repository, index or object store than the one asked about.
const ELSEWHERE: [&str; 14] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_NAMESPACE",
    "GIT_QUARANTINE_PATH",
    "GIT_EXEC_PATH",
    "GIT_ATTR_SOURCE",
    "GIT_CONFIG_PARAMETERS",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG",
    "GIT_EXTERNAL_DIFF",
];

/// Before every command's own words: no optional lock, no file-system monitor, no maintenance begun in passing, and
/// no content filter for a merge.
const FIRST: [&str; 9] = [
    "--no-optional-locks",
    "-c",
    "core.fsmonitor=false",
    "-c",
    "gc.auto=0",
    "-c",
    "maintenance.auto=false",
    "-c",
    "merge.renormalize=false",
];

/// The deck's environment, as far as it is text, without what names another repository or has git write a trace of
/// itself (`GIT_TRACE…`), and with what git is always told and MORE over it.
fn env(more: &[(&str, &str)]) -> Env {
    let mut env: Env = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .filter(|(k, _)| !ELSEWHERE.contains(&k.as_str()) && !k.starts_with("GIT_TRACE"))
        .collect();
    env.extend(
        AS_STORED
            .iter()
            .chain(more)
            .map(|(k, v)| (k.to_string(), v.to_string())),
    );
    env
}

/// Whether H is a commit's whole name, as git writes one (and so nothing else: no option, no other revision).
pub fn whole(h: &str) -> bool {
    (h.len() == 40 || h.len() == 64) && h.bytes().all(|b| b.is_ascii_hexdigit())
}

/// One reading's commands: each in its own time, all of them within the reading's, none once STOP says so.
pub struct Asking<'a> {
    git: &'a str,
    until: Instant,
    late: Cell<bool>,
    stop: &'a dyn Fn() -> bool,
}

impl<'a> Asking<'a> {
    /// A reading with the program GIT, of WITHIN seconds at most.
    pub fn new(git: &'a str, within: f64, stop: &'a dyn Fn() -> bool) -> Asking<'a> {
        Asking {
            git,
            until: Instant::now() + std::time::Duration::from_secs_f64(within.max(0.0)),
            late: Cell::new(false),
            stop,
        }
    }

    /// Whether a command was not asked, or not answered, for want of time.
    pub fn late(&self) -> bool {
        self.late.get()
    }

    /// What git did with ARGS in CWD (its code and what it wrote), MORE in its environment, in EACH seconds at most
    /// and no more than the reading has left. None where it was not asked: the reading's time is over, it was told
    /// to stop, or CWD lies in a folder that is shut.
    pub fn ran(&self, cwd: &str, args: &[&str], more: &[(&str, &str)], each: f64) -> Option<Ran> {
        if is_shut_real(cwd) || (self.stop)() {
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
        let may = left.min(each);
        let mut argv = vec![self.git.to_string(), "-C".into(), cwd.to_string()];
        argv.extend(FIRST.iter().map(|a| a.to_string()));
        argv.extend(args.iter().map(|a| a.to_string()));
        let began = Instant::now();
        let r = Run::new(argv).timeout(may).env(env(more)).no_stdin().go();
        if r.returncode != 0 && began.elapsed().as_secs_f64() >= may {
            self.late.set(true);
        }
        Some(r)
    }

    /// What git printed for ARGS in CWD when it went well.
    pub fn ask(&self, cwd: &str, args: &[&str]) -> Option<String> {
        self.ran(cwd, args, &[], EACH)
            .filter(|r| r.returncode == 0)
            .map(|r| r.stdout)
    }
}

/// git's version as `git version` says it: (major, minor).
pub fn version_of(said: &str) -> Option<(u32, u32)> {
    let v = said.trim().strip_prefix("git version ")?;
    let mut n = v.split(|c: char| !c.is_ascii_digit());
    Some((n.next()?.parse().ok()?, n.next()?.parse().ok()?))
}

/// One checkout of the repository, as `git worktree list` says it: its folder (made real), the commit it stands on
/// (its whole name, '' none), its branch ('' none), and whether it is the bare repository itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tree {
    pub path: String,
    pub head: String,
    pub branch: String,
    pub bare: bool,
}

/// The checkouts of the repository at ROOT, the main one first: by `-z` (git 2.36 and later), else line by line.
pub fn worktrees(a: &Asking, root: &str) -> Option<Vec<Tree>> {
    let (said, sep) = match a.ask(root, &["worktree", "list", "--porcelain", "-z"]) {
        Some(s) => (s, '\0'),
        None if a.late() => return None,
        None => (a.ask(root, &["worktree", "list", "--porcelain"])?, '\n'),
    };
    let mut out: Vec<Tree> = vec![];
    for field in said.split(sep) {
        if let Some(p) = field.strip_prefix("worktree ") {
            // (made real as the sessions' folders are; one in a folder that is shut is left as it is written, and so
            // stands for no session's)
            let path = if is_shut_real(p) {
                p.to_string()
            } else {
                py::realpath(p)
            };
            out.push(Tree {
                path,
                ..Tree::default()
            });
        } else if let Some(t) = out.last_mut() {
            if let Some(h) = field.strip_prefix("HEAD ") {
                t.head = if whole(h) {
                    h.to_string()
                } else {
                    String::new()
                };
            } else if let Some(b) = field.strip_prefix("branch ") {
                t.branch = b.strip_prefix("refs/heads/").unwrap_or("").to_string();
            } else if field == "bare" {
                t.bare = true;
            }
        }
    }
    (!out.is_empty()).then_some(out)
}

/// The branch work is merged into and the commit it stands on: main, else master, else the one the main checkout is
/// on (as `kept::git::main_branch` says it), else the main checkout's commit; ('', '') where there is none.
pub fn main_of(a: &Asking, root: &str, trees: &[Tree]) -> (String, String) {
    for b in ["main", "master"] {
        let at = a.ask(
            root,
            &[
                "rev-parse",
                "--verify",
                "-q",
                &format!("refs/heads/{b}^{{commit}}"),
            ],
        );
        if let Some(c) = at.map(|c| c.trim().to_string()).filter(|c| whole(c)) {
            return (b.to_string(), c);
        }
    }
    match trees.first() {
        Some(t) if !t.branch.is_empty() => (t.branch.clone(), t.head.clone()),
        Some(t) => ("HEAD".into(), t.head.clone()),
        None => (String::new(), String::new()),
    }
}

/// The names of a `-z` list of paths. One that cannot be told from another as it was read is left out: what git
/// writes is read as text (`run::text_of`), which reads a carriage return as a line feed and bytes that are no UTF-8
/// as U+FFFD, so a name with either in it may stand for more than one file.
pub fn names(said: &str) -> impl Iterator<Item = &str> {
    said.split('\0')
        .filter(|n| !n.is_empty() && !n.contains(['\n', '\u{FFFD}']))
}

/// What the checkout T changes against where it left the main branch MAIN (its name, its commit): what its commits
/// changed since the merge base (on the main branch itself, or where there is none, nothing), and what is changed and
/// not committed; and of those, the ones not committed. A rename counts as both names. None where git did not say.
pub fn files_of(
    a: &Asking,
    root: &str,
    t: &Tree,
    main: &(String, String),
) -> Option<(BTreeSet<String>, BTreeSet<String>)> {
    let mut files = BTreeSet::new();
    if !t.head.is_empty() {
        let base = if t.branch == main.0 || main.1.is_empty() || t.head == main.1 {
            t.head.clone()
        } else {
            match a.ask(root, &["merge-base", &t.head, &main.1]) {
                Some(b) if whole(b.trim()) => b.trim().to_string(),
                _ if a.late() => return None,
                // (no history in common with the main branch: what is not committed alone)
                _ => t.head.clone(),
            }
        };
        if base != t.head {
            let said = a.ask(
                root,
                &[
                    "diff",
                    "--name-only",
                    "-z",
                    "--no-renames",
                    "--no-ext-diff",
                    "--no-textconv",
                    &base,
                    &t.head,
                    "--",
                ],
            )?;
            files.extend(names(&said).take(FILES_MOST).map(String::from));
        }
    }
    // (what is changed and not committed, by the index's own record of each file: a changed time or size is a change,
    // and no content is read for it, so no content filter is run (the module's head has the one exception). Staged
    // against the commit, or all of the index where there is no commit yet; what the
    // index says differs from the folder; and the new files git does not ignore)
    let staged = if t.head.is_empty() {
        a.ask(&t.path, &["ls-files", "-z", "--cached"])?
    } else {
        a.ask(
            &t.path,
            &[
                "diff-index",
                "--cached",
                "--name-only",
                "-z",
                "--no-renames",
                "--no-ext-diff",
                "--no-textconv",
                "--ignore-submodules=dirty",
                &t.head,
                "--",
            ],
        )?
    };
    let unstaged = a.ask(
        &t.path,
        &[
            "diff-files",
            "--name-only",
            "-z",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
            "--ignore-submodules=dirty",
            "--",
        ],
    )?;
    let new = a.ask(
        &t.path,
        &["ls-files", "-z", "--others", "--exclude-standard"],
    )?;
    let mut loose: BTreeSet<String> = BTreeSet::new();
    for said in [&staged, &unstaged, &new] {
        let room = FILES_MOST.saturating_sub(loose.len());
        loose.extend(names(said).take(room).map(String::from));
    }
    for f in &loose {
        if files.len() >= FILES_MOST {
            break;
        }
        files.insert(f.clone());
    }
    Some((files, loose))
}

/// Whether a merge driver of its own is named where git reads the configuration of the repository at ROOT (its own,
/// the person's, the machine's): None where git did not say.
pub fn drivers(a: &Asking, root: &str) -> Option<bool> {
    let r = a.ran(
        root,
        &["config", "--get-regexp", r"^merge\..*\.driver$"],
        &[],
        EACH,
    )?;
    match r.returncode {
        0 => Some(!r.stdout.trim().is_empty()),
        1 => Some(false),
        _ => None,
    }
}

/// The folder of the repository's own objects (its common folder's `objects`), where it is one.
pub fn objects_of(a: &Asking, root: &str) -> Option<String> {
    let common = a.ask(
        root,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    let objects = py::pjoin(common.trim(), "objects");
    (!is_shut_real(&objects) && std::path::Path::new(&objects).is_dir()).then_some(objects)
}

/// A folder as `GIT_ALTERNATE_OBJECT_DIRECTORIES` takes one: as it is, or quoted as C quotes a string where it holds
/// the list's `:` or begins with a quote.
fn alternate(p: &str) -> String {
    if !p.contains(':') && !p.starts_with('"') {
        return p.to_string();
    }
    let mut q = String::from("\"");
    for c in p.chars() {
        match c {
            '"' => q.push_str("\\\""),
            '\\' => q.push_str("\\\\"),
            c => q.push(c),
        }
    }
    q.push('"');
    q
}

/// Whether the commit SIDE has both added a path and taken one away since the commit BASE (whole names): what a
/// rename is made of, and so the only state in which git's search for renames can find one on that side. Read from
/// the two commits' trees alone (no file's content is read, nothing is written); None where git did not say.
pub fn moved(a: &Asking, root: &str, base: &str, side: &str) -> Option<bool> {
    let said = a.ask(
        root,
        &[
            "diff-tree",
            "-r",
            "-z",
            "--name-status",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
            // (a submodule the repository's settings hide from a diff, `submodule.<name>.ignore`, is a path like
            // any other to a merge)
            "--ignore-submodules=none",
            "--diff-filter=AD",
            base,
            side,
            "--",
        ],
    )?;
    // (`-z --name-status`: a status, a NUL, a name, a NUL)
    let (mut added, mut gone) = (false, false);
    for status in said.split('\0').step_by(2) {
        match status {
            "A" => added = true,
            "D" => gone = true,
            _ => {}
        }
        if added && gone {
            return Some(true);
        }
    }
    Some(false)
}

/// Whether the commits X and Y (whole names) would conflict if they were merged now, judged without the merge being
/// written (the module's head): Some(false) where they are one commit, where one is the other's ancestor, or where
/// git says the merge is clean; Some(true) where git says it conflicts; None where it is not asked (no merge base, or
/// more than one; a side that has both added a path and taken one away since it) or git did not say. OWN is an
/// object directory of ours, OBJECTS the repository's, read as an alternate.
pub fn conflict(
    a: &Asking,
    root: &str,
    own: &str,
    objects: &str,
    x: &str,
    y: &str,
) -> Option<bool> {
    if !whole(x) || !whole(y) {
        return None;
    }
    if x == y {
        return Some(false);
    }
    let said = a.ask(root, &["merge-base", "--all", x, y])?;
    let mut bases = said.lines().map(str::trim).filter(|l| !l.is_empty());
    let base = bases.next().filter(|b| whole(b))?;
    if bases.next().is_some() {
        return None;
    }
    if base == x || base == y {
        return Some(false);
    }
    if moved(a, root, base, x)? || moved(a, root, base, y)? {
        return None;
    }
    let alt = alternate(objects);
    let r = a.ran(
        root,
        &[
            "merge-tree",
            "--write-tree",
            "--quiet",
            "-X",
            "no-renames",
            x,
            y,
        ],
        &[
            ("GIT_OBJECT_DIRECTORY", own),
            ("GIT_ALTERNATE_OBJECT_DIRECTORIES", &alt),
        ],
        MERGE_EACH,
    )?;
    match r.returncode {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

impl Overlap {
    /// One reading of the repository at ROOT for the checkouts WORKS (a folder, the sessions standing in it): the
    /// pairs of its checkouts that change the same files, each with the conflict question answered where it could be.
    /// None where the reading came to nothing (git did not answer the list of checkouts, the time ran out, the plugin
    /// was switched off): what was shown before stays until the next reading.
    pub fn read(&self, root: &str, works: &BTreeMap<String, Vec<Who>>) -> Option<Vec<Pair>> {
        let stop = || self.is_off();
        let a = Asking::new(&self.git, self.within, &stop);
        if is_shut_real(root) {
            return None;
        }
        let trees = worktrees(&a, root)?;
        let main = main_of(&a, root, &trees);
        if a.late() {
            return None;
        }
        let teams = self.teams();
        let mut outs: Vec<Checkout> = vec![];
        for (i, t) in trees.iter().enumerate() {
            let Some(who) = works.get(&t.path).filter(|_| !t.bare) else {
                continue;
            };
            // (a piece of a team: a branch a team made, `team-<8 hex>` and more, of a team the record has)
            let team = t
                .branch
                .get(..13)
                .filter(|b| sturnus_teams::NAME.is_match(&t.branch) && teams.contains(*b))
                .map(String::from);
            match files_of(&a, root, t, &main) {
                Some((files, loose)) => outs.push(Checkout {
                    path: t.path.clone(),
                    branch: t.branch.clone(),
                    head: t.head.clone(),
                    main: i == 0,
                    team,
                    sessions: who.clone(),
                    files,
                    loose,
                }),
                None if a.late() || self.is_off() => return None,
                // (a checkout git could not read, its folder gone: left out)
                None => continue,
            }
        }
        // (in one order whatever order git lists them in: the main checkout, then by their folders)
        outs.sort_by(|x, y| (!x.main, &x.path).cmp(&(!y.main, &y.path)));
        let mut pairs = pairs_of(&outs);
        if !pairs.is_empty() {
            self.ask_conflicts(&a, root, &mut pairs);
        }
        (!self.is_off()).then_some(pairs)
    }

    /// git's version, asked at most once in `VERSION_KEPT` seconds (in ROOT).
    fn version(&self, a: &Asking, root: &str) -> Option<(u32, u32)> {
        let now = self.now();
        if let Some((at, v)) = self.seen().version
            && now >= at
            && now - at < VERSION_KEPT
        {
            return v;
        }
        let v = a.ask(root, &["version"]).and_then(|s| version_of(&s));
        if v.is_some() || !a.late() {
            self.seen().version = Some((now, v));
        }
        v
    }

    /// The conflict question for PAIRS (no more than `PAIRS_ASKED` of them): whether each pair's two commits would
    /// conflict now, or nothing known. What git answered for two commits is kept (`Seen::asked`: the answer is theirs
    /// for good), so a pair is asked once while neither side commits. The object directory of the plugin's own is
    /// made when the first question of a reading is asked and removed after the reading.
    fn ask_conflicts(&self, a: &Asking, root: &str, pairs: &mut [Pair]) {
        if self.version(a, root).is_none_or(|v| v < MERGE_TREE_GIT) {
            return;
        }
        if drivers(a, root) != Some(false) {
            return;
        }
        let Some(objects) = objects_of(a, root) else {
            return;
        };
        let mut own: Option<tempfile::TempDir> = None;
        for p in pairs.iter_mut().take(PAIRS_ASKED) {
            if p.a.head.is_empty() || p.b.head.is_empty() {
                continue;
            }
            let (x, y) = if p.a.head <= p.b.head {
                (p.a.head.clone(), p.b.head.clone())
            } else {
                (p.b.head.clone(), p.a.head.clone())
            };
            if let Some(c) = self.seen().asked.get(&(x.clone(), y.clone())).copied() {
                p.conflict = Some(c);
                continue;
            }
            if own.is_none() {
                match tempfile::Builder::new()
                    .prefix("sturnus-overlap-")
                    .tempdir()
                {
                    Ok(d) => own = Some(d),
                    Err(e) => {
                        tracing::warn!("overlap: no folder of its own for git's objects: {e}");
                        return;
                    }
                }
            }
            let Some(dir) = own.as_ref() else { return };
            let own_path = dir.path().to_string_lossy().into_owned();
            p.conflict = conflict(a, root, &own_path, &objects, &x, &y);
            if let Some(c) = p.conflict {
                let mut seen = self.seen();
                if seen.asked.len() >= ASKED_KEPT {
                    seen.asked.clear();
                }
                seen.asked.insert((x, y), c);
            }
        }
        if let Some(dir) = own
            && let Err(e) = dir.close()
        {
            tracing::warn!("overlap: git's objects of a reading could not be taken away: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_is_read_as_git_writes_it() {
        assert_eq!(
            version_of("git version 2.50.1 (Apple Git-155)\n"),
            Some((2, 50))
        );
        assert_eq!(version_of("git version 2.38.0.windows.1"), Some((2, 38)));
        assert_eq!(version_of("git version 1.9"), Some((1, 9)));
        assert_eq!(version_of("hub version 2.50"), None);
        assert_eq!(version_of("git version x"), None);
        assert!((2, 49) < crate::MERGE_TREE_GIT && (2, 50) >= crate::MERGE_TREE_GIT);
    }

    #[test]
    fn a_name_that_may_stand_for_two_files_is_left_out() {
        // (as git's bytes are read: a carriage return as a line feed, bytes that are no UTF-8 as U+FFFD)
        let said = "src/a.rs\0dir/n e w.txt\0x\ny\0bad-\u{FFFD}.txt\0\0文档/说明.md\0";
        let got: Vec<&str> = names(said).collect();
        assert_eq!(got, ["src/a.rs", "dir/n e w.txt", "文档/说明.md"]);
    }

    #[test]
    fn an_alternate_with_the_list_s_colon_is_quoted() {
        assert_eq!(alternate("/r/.git/objects"), "/r/.git/objects");
        assert_eq!(alternate("/a:b/objects"), "\"/a:b/objects\"");
        assert_eq!(alternate("\"q\\/o"), "\"\\\"q\\\\/o\"");
    }

    #[test]
    fn the_environment_names_no_other_repository() {
        let e = env(&[("GIT_OBJECT_DIRECTORY", "/own")]);
        assert_eq!(
            e.get("GIT_OBJECT_DIRECTORY").map(String::as_str),
            Some("/own")
        );
        for k in ELSEWHERE.iter().filter(|k| **k != "GIT_OBJECT_DIRECTORY") {
            assert!(!e.contains_key(*k), "{k}");
        }
        assert!(!e.keys().any(|k| k.starts_with("GIT_TRACE")));
        assert_eq!(e.get("GIT_OPTIONAL_LOCKS").map(String::as_str), Some("0"));
        assert_eq!(e.get("GIT_ALLOW_PROTOCOL").map(String::as_str), Some(""));
    }
}
