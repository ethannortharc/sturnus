//! What git said of a repository, kept while nothing it was read from has changed. The deck asks the same questions of
//! each project every half minute (`Projects::git_facts`), and each question is a program started for it: with some
//! dozens of repositories that is five a second all day long, for answers that change with a commit. What is not kept
//! is what a `git status` says: the files of a worktree change without git.

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use crate::util::git_own;

/// Seconds an answer is kept at most, whatever the repository's own files say: git goes by files beside them too (the
/// person's settings, one a repository's settings include).
const LASTS: f64 = 600.0;

/// The same where git said no: there is no such thing, or it could not say so just then.
const NO_LASTS: f64 = 120.0;

/// Seconds a file must have lain as it is before its time tells of the next change: not every file system notes more
/// than whole seconds. And who changes several, one after another, is done by then.
const SETTLED: f64 = 3.0;

/// Files looked at, at most, to see whether something has changed.
const MOST: usize = 4000;

/// The answers of one repository.
#[derive(Default)]
pub struct Told {
    /// (how the files the answers come from stood when the last look at it began; None: that is not known)
    stood: Option<u64>,
    /// (the same, where it tells of the next change)
    mark: Option<u64>,
    now: f64,
    /// (what was asked -> when, and what git said; None where it said no)
    said: HashMap<String, (f64, Option<String>)>,
    /// (what was said of commits by their own names, which is so for ever: kept while it is asked for)
    of_commits: HashMap<String, String>,
    before: HashMap<String, String>,
    /// (the files that say where the history of a repository ends, and in which letters and how long it is told)
    ends: u64,
}

impl Told {
    /// About to be asked of the repository whose main checkout is ROOT, at the time NOW: what git said before stays if
    /// nothing has changed since.
    pub fn begin(&mut self, root: &str, now: f64) {
        let git = own(root);
        let stands = git.as_deref().and_then(stands);
        let mark = stands
            .filter(|(_, newest)| *newest <= now - SETTLED)
            .map(|(of, _)| of);
        if mark.is_none() || mark != self.mark {
            self.said.clear();
        }
        (self.stood, self.mark, self.now) = (stands.map(|(of, _)| of), mark, now);
        self.before = std::mem::take(&mut self.of_commits);
        let ends = git.map_or(0, |git| {
            let mut ends = Files::new();
            for name in ["shallow", "info/grafts", "config"] {
                ends.file(&git.join(name));
            }
            ends.of.finish()
        });
        if ends != self.ends || ends == 0 {
            self.before.clear();
            self.ends = ends;
        }
    }

    /// Whether the repository stands as it did when this look at it began: if not, what was read of it may be of two
    /// times.
    pub fn still(&self, root: &str) -> bool {
        own(root).as_deref().and_then(stands).map(|(of, _)| of) == self.stood
    }

    /// What git says to ARGS in the folder CWD, as `util::git` has it.
    pub fn git(&mut self, cwd: &str, args: &[&str]) -> Option<String> {
        let key = asked(cwd, args);
        if let Some((at, said)) = self.said.get(&key)
            && (0.0..if said.is_some() { LASTS } else { NO_LASTS }).contains(&(self.now - at))
        {
            return said.clone();
        }
        let (said, own) = git_own(cwd, args);
        if own && self.mark.is_some() {
            self.said.insert(key, (self.now, said.clone()));
        }
        said
    }

    /// The same where ARGS name commits by their whole names, and nothing else of the repository's.
    pub fn git_of(&mut self, cwd: &str, args: &[&str]) -> Option<String> {
        let key = asked(cwd, args);
        let said = match self.before.remove(&key) {
            Some(said) => said,
            None => match self.of_commits.get(&key) {
                Some(said) => return Some(said.clone()),
                None => git_own(cwd, args).0?,
            },
        };
        self.of_commits.insert(key, said.clone());
        Some(said)
    }
}

fn asked(cwd: &str, args: &[&str]) -> String {
    format!("{cwd}\0{}", args.join("\0"))
}

/// Whether NAME is a commit's whole name. (Git gives a branch with no commit yet the name of noughts.)
pub fn commit(name: &str) -> bool {
    matches!(name.len(), 40 | 64)
        && name.bytes().all(|c| c.is_ascii_hexdigit())
        && name.bytes().any(|c| c != b'0')
}

/// Git's own folder of the repository whose main checkout is ROOT: the one in it, or ROOT itself (a repository without a
/// checkout, a submodule's). None where it is neither.
fn own(root: &str) -> Option<PathBuf> {
    let git = Path::new(root).join(".git");
    if git.is_dir() {
        return Some(git);
    }
    let root = Path::new(root);
    (root.join("HEAD").is_file() && root.join("refs").is_dir()).then(|| root.into())
}

/// How the files stand that git's own folder GIT keeps its branches, tags, worktrees and settings in (which each is, how
/// long and when it was written), and when the last of them was written. None where they are too many.
fn stands(git: &Path) -> Option<(u64, f64)> {
    let mut files = Files::new();
    for name in ["HEAD", "config", "packed-refs", "shallow", "info/grafts"] {
        files.file(&git.join(name));
    }
    files.file(&git.join("reftable/tables.list"));
    files.folder(&git.join("refs"));
    for (name, at) in names(&git.join("worktrees")) {
        name.hash(&mut files.of);
        files.file(&at.join("HEAD"));
        files.file(&at.join("gitdir"));
        if files.n > MOST {
            break;
        }
    }
    (files.n <= MOST).then(|| (files.of.finish(), files.newest))
}

/// What is in the folder AT, by name: of more than are looked at, one more.
fn names(at: &Path) -> Vec<(std::ffi::OsString, PathBuf)> {
    let mut all: Vec<_> = std::fs::read_dir(at)
        .into_iter()
        .flatten()
        .flatten()
        .take(MOST + 1)
        .map(|e| (e.file_name(), e.path()))
        .collect();
    all.sort();
    all
}

struct Files {
    of: DefaultHasher,
    n: usize,
    newest: f64,
}

impl Files {
    fn new() -> Files {
        Files {
            of: DefaultHasher::new(),
            n: 0,
            newest: 0.0,
        }
    }

    fn file(&mut self, at: &Path) {
        self.n += 1;
        let Ok(m) = at.metadata() else {
            return 0.hash(&mut self.of);
        };
        let (written, set) = ((m.mtime(), m.mtime_nsec()), (m.ctime(), m.ctime_nsec()));
        (m.dev(), m.ino(), m.size(), written, set).hash(&mut self.of);
        for (s, ns) in [written, set] {
            self.newest = self.newest.max(s as f64 + ns as f64 / 1e9);
        }
    }

    fn folder(&mut self, at: &Path) {
        for (name, at) in names(at) {
            if self.n > MOST {
                return;
            }
            name.hash(&mut self.of);
            if at.is_dir() {
                self.n += 1;
                self.folder(&at);
            } else {
                self.file(&at);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(at: &Path, args: &[&str]) -> String {
        let mut c = std::process::Command::new("git");
        c.args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"]);
        let r = c.args(args).current_dir(at).output().unwrap();
        assert!(r.status.success(), "{args:?}: {r:?}");
        String::from_utf8(r.stdout).unwrap().trim().to_string()
    }

    fn repo() -> (tempfile::TempDir, String) {
        let d = tempfile::tempdir().unwrap();
        git(d.path(), &["init", "-q", "-b", "main"]);
        git(d.path(), &["commit", "-q", "--allow-empty", "-m", "one"]);
        let root = d.path().to_string_lossy().into_owned();
        (d, root)
    }

    /// Whether git is asked again for ARGS: what is kept of them is made another first.
    fn asked_again(told: &mut Told, root: &str, args: &[&str], now: f64) -> bool {
        told.said.clear();
        let was = told.git(root, args);
        for (_, said) in told.said.values_mut() {
            *said = Some("kept".into());
        }
        told.begin(root, now);
        let is = told.git(root, args);
        assert!(is == was || is.as_deref() == Some("kept"), "{is:?}");
        is == was
    }

    #[test]
    fn git_is_asked_again_once_something_of_the_repository_s_has_changed() {
        let (d, root) = repo();
        let heads = ["for-each-ref", "--format=%(refname) %(objectname)"];
        // (its files have lain a while: the time is said, not waited for)
        let now = sturnus_base::now() + 60.0;
        let mut told = Told::default();
        told.begin(&root, now);
        assert!(!asked_again(&mut told, &root, &heads, now + 30.0));
        // (what changes, by git's own hand: each is seen)
        let one = git(d.path(), &["rev-parse", "HEAD"]);
        let packed = |d: &Path| git(d, &["pack-refs", "--all"]);
        let side = d.path().join("side");
        let side = side.to_str().unwrap();
        let mut n = 1.0;
        for args in [
            &["commit", "-q", "--allow-empty", "-m", "two"][..],
            &["tag", "v1"],
            &["branch", "other/deep"],
            &["update-ref", "refs/heads/other/deep", &one],
            &["branch", "-D", "other/deep"],
            &["remote", "add", "origin", "https://example.invalid/x"],
            &["worktree", "add", "-q", "-b", "side", side],
            &["-C", side, "checkout", "-q", "--detach"],
            &["checkout", "-q", "--detach"],
            &["worktree", "remove", side],
        ] {
            n += 1.0;
            let at = now + 30.0 * n;
            told.begin(&root, at);
            assert!(!asked_again(&mut told, &root, &heads, at + 1.0), "{args:?}");
            git(d.path(), args);
            told.begin(&root, at + 1.0);
            assert!(told.said.is_empty(), "{args:?}");
            packed(d.path());
        }
        // (and with nothing changed, after ten minutes)
        for (after, again) in [(LASTS - 1.0, false), (LASTS, true)] {
            told.begin(&root, now + 1000.0);
            let at = now + 1000.0 + after;
            assert_eq!(asked_again(&mut told, &root, &heads, at), again);
        }
        // (a no is not kept as long)
        told.begin(&root, now + 5000.0);
        assert_eq!(told.git(&root, &["describe", "--tags", "nowhere"]), None);
        assert!(told.said.values().any(|(_, s)| s.is_none()));
        assert!(told.git(&root, &heads).is_some());
        told.said.values_mut().for_each(|(_, s)| *s = None);
        told.begin(&root, now + 5000.0 + NO_LASTS - 1.0);
        assert_eq!(told.git(&root, &heads), None);
        told.begin(&root, now + 5000.0 + NO_LASTS);
        assert!(told.git(&root, &heads).is_some());
    }

    #[test]
    fn what_was_written_a_moment_ago_does_not_tell_of_the_next_change() {
        let (_d, root) = repo();
        let mut told = Told::default();
        told.begin(&root, sturnus_base::now());
        assert_eq!(told.mark, None);
        assert!(told.git(&root, &["rev-parse", "HEAD"]).is_some());
        assert!(told.said.is_empty());
        // (nor a folder that is no repository's, or whose `.git` is a file: nothing is kept there)
        let file = tempfile::tempdir().unwrap();
        std::fs::write(file.path().join(".git"), "gitdir: /nowhere\n").unwrap();
        for at in [file.path().join("none"), file.path().to_path_buf()] {
            let at = at.to_str().unwrap();
            assert_eq!(own(at), None);
            for _ in 0..2 {
                told.begin(at, f64::MAX);
                assert!(told.mark.is_none() && told.before.is_empty() && told.still(at));
                told.of_commits.insert("asked".into(), "said".into());
            }
        }
    }

    #[test]
    fn what_was_done_while_it_was_read_is_noticed() {
        let (d, root) = repo();
        let mut told = Told::default();
        // (also where a file was written a moment before)
        for now in [sturnus_base::now(), sturnus_base::now() + 60.0] {
            told.begin(&root, now);
            assert!(told.still(&root));
            git(d.path(), &["commit", "-q", "--allow-empty", "-m", "two"]);
            assert!(!told.still(&root));
        }
    }

    #[test]
    fn a_repository_without_a_checkout_of_its_own_is_looked_at_where_it_lies() {
        let (d, _) = repo();
        let bare = d.path().join("bare.git");
        let at = bare.to_str().unwrap();
        git(d.path(), &["clone", "-q", "--bare", ".", at]);
        assert_eq!(own(at), Some(bare.clone()));
        let one = git(&bare, &["rev-parse", "HEAD"]);
        let heads = ["for-each-ref", "--format=%(refname) %(objectname)"];
        let ask = ["log", "-1", "--format=%s", one.as_str(), "--"];
        let now = sturnus_base::now() + 60.0;
        let mut told = Told::default();
        told.begin(at, now);
        assert!(!asked_again(&mut told, at, &heads, now + 1.0));
        git(&bare, &["branch", "other"]);
        told.begin(at, now + 2.0);
        assert!(told.said.is_empty());
        // (what is said of a commit: not kept where the history ends elsewhere since, nor where it is told in other
        // letters)
        for (file, of) in [
            ("shallow", format!("{one}\n")),
            ("config", "[i18n]\n\tlogOutputEncoding = UTF-8\n".into()),
        ] {
            assert_eq!(told.git_of(at, &ask).as_deref(), Some("one"));
            for said in told.of_commits.values_mut() {
                *said = "kept".into();
            }
            told.begin(at, now);
            assert_eq!(told.git_of(at, &ask).as_deref(), Some("kept"));
            std::fs::write(bare.join(file), of).unwrap();
            told.begin(at, now);
            assert_eq!(told.git_of(at, &ask).as_deref(), Some("one"), "{file}");
        }
    }

    #[test]
    fn what_is_said_of_a_commit_is_kept_while_it_is_asked_for() {
        let (d, root) = repo();
        let one = git(d.path(), &["rev-parse", "HEAD"]);
        assert!(commit(&one));
        assert!(!commit(&"0".repeat(40)) && !commit("main") && !commit(""));
        let ask = ["log", "-1", "--format=%s", one.as_str(), "--"];
        let mut told = Told::default();
        let now = sturnus_base::now();
        told.begin(&root, now);
        assert_eq!(told.git_of(&root, &ask).as_deref(), Some("one"));
        for said in told.of_commits.values_mut() {
            *said = "kept".into();
        }
        // (whatever else changed, and asked twice in one go)
        git(d.path(), &["commit", "-q", "--allow-empty", "-m", "two"]);
        told.begin(&root, now);
        for _ in 0..2 {
            assert_eq!(told.git_of(&root, &ask).as_deref(), Some("kept"));
        }
        // (one not there is asked for again: it may be fetched yet)
        let none = "1".repeat(40);
        assert_eq!(told.git_of(&root, &["log", "-1", &none, "--"]), None);
        assert_eq!(told.of_commits.len(), 1);
        // (one nobody asked for the last time is let go)
        told.begin(&root, now);
        told.begin(&root, now);
        assert_eq!(told.git_of(&root, &ask).as_deref(), Some("one"));
        // (nor kept where the history begins at another commit since)
        for said in told.of_commits.values_mut() {
            *said = "kept".into();
        }
        std::fs::write(d.path().join(".git/shallow"), format!("{one}\n")).unwrap();
        told.begin(&root, now);
        assert_eq!(told.git_of(&root, &ask).as_deref(), Some("one"));
    }
}
