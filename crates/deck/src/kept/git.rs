//! A session's own worktree, and what it has changed. (`sturnus` 1291 to 1418: `repo_of`, `main_branch`,
//! `worktree_add`, `git_status`, `worktree_gone`, `worktree_done`, `changes`.)

use std::io::Write;
use std::path::Path;

use serde_json::json;
use sturnus_base::{py, py_len, py_slice, tx};

use sturnus_base::run::Failed;

use crate::api::Obj;
use crate::util::{Ran, Run, git, tilde};

/// `run(['git', '-C', top, …], timeout=N)`
fn run_git(top: &str, args: &[&str], timeout: f64) -> Ran {
    git_run(top, args, timeout).go()
}

fn git_run(top: &str, args: &[&str], timeout: f64) -> Run {
    let mut argv = vec!["git".to_string(), "-C".to_string(), top.to_string()];
    argv.extend(args.iter().map(|a| a.to_string()));
    Run::new(argv).timeout(timeout)
}

/// `(r.stderr or r.stdout).strip()[:n]`
fn said(r: &Ran, n: usize) -> &str {
    let words = if r.stderr.is_empty() {
        &r.stdout
    } else {
        &r.stderr
    };
    py_slice(py::strip(words), 0, n)
}

/// `os.urandom(2).hex()`
fn four() -> String {
    let mut b = [0u8; 2];
    let _ = getrandom::fill(&mut b);
    format!("{:02x}{:02x}", b[0], b[1])
}

/// What git is asked about a folder's repository.
const WHERE: [&str; 4] = [
    "rev-parse",
    "--path-format=absolute",
    "--git-common-dir",
    "--show-toplevel",
];

/// The git repository a folder is in: (its main checkout's folder, this checkout's top, its common git folder), or
/// None.
pub fn repo_of(folder: &str) -> Option<(String, String, String)> {
    if folder.is_empty() || !py::isdir(folder) {
        return None;
    }
    repo_said(&git(folder, &WHERE).unwrap_or_default())
}

/// `repo_of`, as git's answer OUT to WHERE has it.
fn repo_said(out: &str) -> Option<(String, String, String)> {
    let rows = py::splitlines(out);
    if rows.len() != 2 {
        return None;
    }
    let (common, top) = (py::realpath(rows[0]), py::realpath(rows[1]));
    let root = if common.ends_with("/.git") {
        py::dirname(&common).to_string()
    } else {
        top.clone()
    };
    Some((root, top, common))
}

/// Whether FOLDER is in a git repository, for who must not go wrong about it (one session of its own in the folder another
/// works in, say). Err, why it is not known: by its files there is one (a `.git` in it or above it), and git, asked
/// twice, did not say so: it is not found, took too long, will not read that one, or is too old for the question.
pub fn in_repo(folder: &str) -> Result<bool, String> {
    if repo_of(folder).is_some() {
        return Ok(true);
    }
    // (looked for as git does: from the folder itself up, within its file system)
    let real = py::realpath(folder);
    let disk = |d: &Path| std::os::unix::fs::MetadataExt::dev(&d.metadata().ok()?).into();
    let on: Option<u64> = disk(Path::new(&real));
    let by_files = Path::new(&real)
        .ancestors()
        .take_while(|d| disk(d) == on)
        .any(|d| d.join(".git").symlink_metadata().is_ok());
    if !by_files {
        return Ok(false);
    }
    match git_run(folder, &WHERE, 6.0).try_go() {
        Ok(r) if r.returncode == 0 => match repo_said(py::strip(&r.stdout)) {
            Some(_) => Ok(true),
            None => Err(tx(
                "这个 git 太旧，要 2.31 或更新的",
                "this git is too old: 2.31 or newer is needed",
            )
            .into()),
        },
        Ok(r) => Err(said(&r, 200).lines().next().unwrap_or("git").into()),
        Err(e) => Err(slow(&e, 6)),
    }
}

/// Why git, given SECS, did not come to its end, in words.
fn slow(e: &Failed, secs: u32) -> String {
    match e {
        Failed::Start(why) => why.clone(),
        Failed::Timeout(_) => tx(
            &format!("git 用了 {secs} 秒还没做完"),
            &format!("git was not done after {secs} seconds"),
        )
        .into(),
    }
}

/// The branch work is merged into: main, else master, else the one the main checkout is on.
pub fn main_branch(root: &str) -> String {
    for b in ["main", "master"] {
        let known = git(
            root,
            &["rev-parse", "--verify", "-q", &format!("refs/heads/{b}")],
        );
        if known.is_some_and(|k| !k.is_empty()) {
            return b.into();
        }
    }
    head_of(root).unwrap_or_else(|| "HEAD".into())
}

/// `git(top, 'symbolic-ref', '--short', '-q', 'HEAD')`, when it names a branch.
fn head_of(top: &str) -> Option<String> {
    git(top, &["symbolic-ref", "--short", "-q", "HEAD"]).filter(|b| !b.is_empty())
}

/// A worktree and a branch of its own for a session, off the main branch, at
/// <repository>/.claude/worktrees/<name> (kept out of the repository's own view: its local excludes say so when its
/// ignore rules do not), with the files of the main checkout that `.worktreeinclude` names and git ignores brought over
/// (`worktree_add_carried`, which says what was). Ok: (its folder, its branch); Err: why, and what is left of it.
pub fn worktree_add(folder: &str, want: &str) -> Result<(String, String), String> {
    worktree_add_carried(folder, want).map(|(path, branch, _)| (path, branch))
}

/// `worktree_add`, with what was brought over (`sturnus_base::carry`; None: there is no `.worktreeinclude`, and nothing
/// to say). The worktree is new until a session is started in it (`carry::made_new`): the first one runs the person's
/// setup command for the repository before its agent (`kept::setup`).
pub fn worktree_add_carried(
    folder: &str,
    want: &str,
) -> Result<(String, String, Option<sturnus_base::carry::Carried>), String> {
    let Some((root, _, common)) = repo_of(folder) else {
        return Err(tx(
            "这个目录不在 git 仓库里，开不了 worktree",
            "This folder is in no git repository, so no worktree can be made",
        )
        .into());
    };
    let named = sturnus_terms::slug(want, "");
    let named = if named.is_empty() {
        format!("session-{}", four())
    } else {
        named
    };
    let lower = py::lower(&named);
    let name = py_slice(&lower, 0, 40).trim_matches(|c| c == '-' || c == '.' || c == '_');
    let name = if name.is_empty() {
        format!("session-{}", four())
    } else {
        name.to_string()
    };
    let main = main_branch(&root);
    let (path, branch) = claimed(&root, &name, &main).map_err(|why| {
        tx(
            &format!("worktree 没开成：{why}"),
            &format!("The worktree could not be made: {why}"),
        )
        .to_string()
    })?;
    if run_git(&root, &["check-ignore", "-q", &path], 10.0).returncode != 0 {
        // (an error of the system here is passed over: `contextlib.suppress(OSError)`)
        let info = py::pjoin(&common, "info");
        if py::makedirs(Path::new(&info), 0o777).is_ok()
            && let Ok(mut f) = std::fs::OpenOptions::new()
                .append(true)
                .create(true)
                .open(py::pjoin(&info, "exclude"))
        {
            let _ = f.write_all(b"\n.claude/worktrees/\n");
        }
    }
    let ended = git_run(&root, &["worktree", "add", &path, &branch], MAKES as f64).try_go();
    if !ended.as_ref().is_ok_and(|r| r.returncode == 0) {
        return Err(not_made(&root, &path, &branch, &main, &ended));
    }
    // (from the main checkout, wherever the worktree was asked for: a session's own worktree is no main checkout)
    let carried = sturnus_base::carry::carry(&root, &path);
    sturnus_base::carry::made_new(&path);
    Ok((path, branch, carried))
}

/// A new branch off MAIN in the repository ROOT for a worktree of its own, called NAME, or NAME-2, NAME-3 … where a
/// branch or a worktree's folder has that name: (the folder for the worktree, the branch). Making the branch is what
/// takes the name: git makes one of a name once, whoever else asks for it in the same moment (another deck, a session
/// at its own work, the person), so what is there by that name afterwards is this worktree's, and may be taken away
/// when it fails.
fn claimed(root: &str, name: &str, main: &str) -> Result<(String, String), String> {
    let (mut branch, mut n) = (name.to_string(), 1);
    loop {
        let its = format!("refs/heads/{branch}");
        let path = py::pjoin(
            &py::pjoin(&py::pjoin(root, ".claude"), "worktrees"),
            &branch,
        );
        if tip(root, &its).is_none() && !py::exists(&path) {
            match git_run(root, &["branch", &branch, main], CLAIMS as f64).try_go() {
                Ok(r) if r.returncode == 0 => return Ok((path, branch)),
                // (another took the name since it was looked at: the next one)
                Ok(_) if tip(root, &its).is_some() => {}
                Ok(r) => return Err(said(&r, 200).into()),
                Err(e) => return Err(slow(&e, CLAIMS)),
            }
        }
        n += 1;
        branch = format!("{name}-{n}");
    }
}

/// Seconds git has for a new branch.
const CLAIMS: u32 = 10;

/// Seconds git has for a worktree: its files written out, and the repository's own hook.
const MAKES: u32 = 60;

/// The commit REV names in the repository ROOT, when there is one.
fn tip(root: &str, rev: &str) -> Option<String> {
    git(root, &["rev-parse", "--verify", "-q", rev]).filter(|t| !t.is_empty())
}

/// Why git did not make the worktree PATH on BRANCH, the branch just made off MAIN for it (`claimed`), and what is left
/// of the two, in words. Git makes the folder and then runs the repository's own hook (`post-checkout`), whose bad end
/// is its answer: the two are taken away again as `taken_back` does it. Left as they are: those git took too long over
/// (a hook it started may be at work there still), and those of git's own end, for it takes away by itself what it made:
/// what is there then may be another's, which put its worktree there in the same moment.
fn not_made(
    root: &str,
    path: &str,
    branch: &str,
    main: &str,
    ended: &Result<Ran, Failed>,
) -> String {
    let there = repo_of(path).is_some_and(|(r, top, _)| r == root && top == py::realpath(path))
        && head_of(path).as_deref() == Some(branch);
    let (why, by_git) = match ended {
        Ok(r) => {
            // (what git says of what it does is no reason)
            let words: Vec<&str> = said(r, usize::MAX)
                .lines()
                .filter(|l| !l.starts_with("Preparing worktree"))
                .collect();
            let words = words.join("\n");
            let words = py_slice(py::strip(&words), 0, 200);
            let n = r.returncode;
            // (its word for that is this code with a line of `fatal:`; a hook in which git ended so is not told from it)
            let by_git = n == 128 && words.lines().any(|l| l.starts_with("fatal:"));
            let why = match (there && !by_git, words) {
                (true, "") => tx(
                    &format!("仓库自己的 post-checkout 钩子失败了（{n}）"),
                    &format!("the repository's own hook, post-checkout, failed ({n})"),
                )
                .into(),
                (true, words) => tx(
                    &format!("仓库自己的 post-checkout 钩子失败了（{n}）：{words}"),
                    &format!("the repository's own hook, post-checkout, failed ({n}): {words}"),
                )
                .into(),
                (false, words) => words.to_string(),
            };
            (why, by_git)
        }
        Err(e) => (slow(e, MAKES), false),
    };
    let left = if there && by_git {
        let at = tilde(path);
        tx(
            &format!("。那里已经有的目录没有动：{at}（分支 {branch}）"),
            &format!(". The folder that is there was left as it is: {at} (branch {branch})"),
        )
        .to_string()
    } else if ended.is_err() && py::exists(path) {
        still_there(path, branch)
    } else if ended.is_ok() && (there || !py::exists(path)) {
        taken_back(root, path, branch, main, 0)
    } else {
        branch_back(root, branch, main)
    };
    tx(
        &format!("worktree 没开成：{why}{left}"),
        &format!("The worktree could not be made: {why}{left}"),
    )
    .into()
}

/// What was made for a session that did not come about, taken away again: the worktree PATH of the repository ROOT,
/// where it holds nothing but what git put there and the BROUGHT files the deck brought over from the main checkout
/// (`worktree_add_carried`), and its branch BRANCH, where it has nothing of its own over MAIN. (The repository's hook may
/// have made something in it, or committed.) What stays, in words that go on a sentence; '' when nothing does.
fn taken_back(root: &str, path: &str, branch: &str, main: &str, brought: usize) -> String {
    if py::exists(path) && only_git_s(path, brought) {
        // (forced for the files brought over: git may not ignore them there, and they are the main checkout's)
        let force: &[&str] = if brought > 0 { &["--force"] } else { &[] };
        run_git(
            root,
            &[&LOOKS[..], &["remove"], force, &[path]].concat(),
            60.0,
        );
    }
    if py::exists(path) {
        still_there(path, branch)
    } else {
        branch_back(root, branch, main)
    }
}

/// Whether the worktree PATH holds nothing but what git put there and BROUGHT files more: no tracked file is changed,
/// and there are no more others than those (each was made where none was). One git says nothing of is not.
fn only_git_s(path: &str, brought: usize) -> bool {
    let status = run_git(
        path,
        &["status", "--porcelain", "-z", "--untracked-files=no"],
        30.0,
    );
    let others = run_git(path, &["ls-files", "--others", "-z"], 30.0);
    status.returncode == 0
        && status.stdout.is_empty()
        && others.returncode == 0
        && others.stdout.split('\0').filter(|f| !f.is_empty()).count() == brought
}

/// The branch BRANCH made for a worktree that is no more, taken away where it has nothing of its own over MAIN; in words
/// where it stays, else ''.
fn branch_back(root: &str, branch: &str, main: &str) -> String {
    let its = format!("refs/heads/{branch}");
    if ahead_count(root, &format!("{main}..{its}")) == Some(0) {
        run_git(root, &["branch", "-D", branch], 30.0);
    }
    if tip(root, &its).is_none() {
        return String::new();
    }
    tx(
        &format!("。分支 {branch} 还在"),
        &format!(". Its branch {branch} is still there"),
    )
    .to_string()
}

/// That the worktree PATH made for a session on BRANCH stays, in words that go on a sentence.
fn still_there(path: &str, branch: &str) -> String {
    let at = tilde(path);
    tx(
        &format!("。它的目录还在：{at}（分支 {branch}），没有会话在里面"),
        &format!(". Its folder is still there: {at} (branch {branch}), with no session in it"),
    )
    .to_string()
}

/// A worktree just made for a session that did not come about after all (its terminal did not open, or its record could
/// not be written), taken away again with its branch, as `taken_back` does it: PATH and BRANCH as `worktree_add_carried`
/// gave them, with the number of files it BROUGHT over. What stays, in words that go on a sentence; '' when nothing does.
/// (Until 0.59.0 it went by force, and what the repository's own hook had made in it went along.)
pub fn worktree_undone(path: &str, branch: &str, brought: usize) -> String {
    match repo_of(path) {
        Some((root, top, _)) if top == py::realpath(path) && root != top => {
            taken_back(&root, path, branch, &main_branch(&root), brought)
        }
        // (git says nothing of it)
        _ if py::exists(path) => still_there(path, branch),
        _ => String::new(),
    }
}

/// `git worktree …`, whose own look at a folder before it takes it away sees the files git does not know, whatever the
/// repository's settings say of showing them.
const LOOKS: [&str; 3] = ["-c", "status.showUntrackedFiles=normal", "worktree"];

/// A checkout's status as [(two letters, path)]: '??' a file git does not know, '!!' one it ignores (with IGNORED).
pub fn git_status(top: &str, ignored: bool) -> Vec<(String, String)> {
    checked_status(top, ignored).unwrap_or_default()
}

/// `git_status`; None: git did not say. With IGNORED it is what decides whether a folder may be taken away: every file
/// that would go with it is in it, whatever the repository's settings say of showing them (`status.showUntrackedFiles=no`
/// hides those git does not know, and those it ignores with them).
fn checked_status(top: &str, ignored: bool) -> Option<Vec<(String, String)>> {
    let mut args = vec!["status", "--porcelain", "-z"];
    if ignored {
        args.extend(["--ignored", "--untracked-files=normal"]);
    }
    let out = run_git(top, &args, 30.0);
    let (mut rows, mut skip) = (vec![], false);
    if out.returncode != 0 {
        return None;
    }
    for e in out.stdout.split('\0') {
        if skip || py_len(e) < 4 {
            skip = false; // (a renamed file's old name follows it)
            continue;
        }
        rows.push((
            py_slice(e, 0, 2).to_string(),
            py_slice(e, 3, usize::MAX).to_string(),
        ));
        skip = e.starts_with(['R', 'C']);
    }
    Some(rows)
}

/// A session's worktree and its branch taken away again: only a clean worktree, and a branch already merged (or one
/// just made, with FORCE).
pub fn worktree_gone(path: &str, branch: &str, force: bool) {
    let Some((root, _, _)) = repo_of(path) else {
        return;
    };
    let mut args = LOOKS.to_vec();
    args.push("remove");
    if force {
        args.push("--force");
    }
    args.push(path);
    run_git(&root, &args, 60.0);
    run_git(
        &root,
        &["branch", if force { "-D" } else { "-d" }, branch],
        30.0,
    );
}

/// What `worktree_done` answers: whether it was done, and words, or what to ask the person first.
pub enum Merged {
    Words(String),
    /// `{'ask': 'ignored', 'files': […], 'more': n}`
    Ask(Obj),
}

/// A session's worktree merged into the main branch and taken away: the one sturnus made for it (FOLDER, on the
/// branch MADE for it), only by a fast-forward, only from a clean worktree, only while the main checkout is on the
/// main branch. Files in it that git ignores (.env, node_modules) would go with the folder: with any there, nothing
/// is done until the person has said so (DROP). Returns (ok, words), or (False, {'ask': 'ignored', 'files': […],
/// 'more': n}).
pub fn worktree_done(folder: &str, made: &str, drop: bool) -> (bool, Merged) {
    let no = |zh: &str, en: &str| (false, Merged::Words(tx(zh, en).into()));
    let r = repo_of(folder);
    let own = r.as_ref().is_some_and(|(root, top, _)| {
        root != top
            && *top == py::realpath(folder)
            && format!("{top}/").contains("/.claude/worktrees/")
    });
    let Some((root, top, _)) = r.filter(|_| own) else {
        return no(
            "这条会话不在自己的 worktree 里",
            "This session is not in a worktree of its own",
        );
    };
    let (main, branch) = (main_branch(&root), head_of(&top).unwrap_or_default());
    if branch.is_empty() || branch == main || (!made.is_empty() && branch != made) {
        let (zh, en) = if made.is_empty() {
            (String::new(), String::new())
        } else {
            (format!("（{made}）"), format!(" ({made})"))
        };
        return no(
            &format!("它的 worktree 不在给它开的分支{zh}上，没有合并"),
            &format!("Its worktree is not on the branch made for it{en}: nothing merged"),
        );
    }
    let Some(st) = checked_status(&top, true) else {
        return no(
            "无法检查工作区状态，已保留 worktree 和分支",
            "Could not read Git status. Kept the worktree and branch.",
        );
    };
    if st.iter().any(|(x, _)| x != "!!") {
        return no(
            "它的 worktree 里还有没提交的改动：先让它提交（或者丢掉），再合并",
            "Its worktree has changes not committed: have them committed (or dropped) first, then merge",
        );
    }
    let left: Vec<&String> = st
        .iter()
        .filter(|(x, _)| x == "!!")
        .map(|(_, f)| f)
        .collect();
    if !left.is_empty() && !drop {
        let ask = json!({"ask": "ignored", "files": left.iter().take(12).collect::<Vec<_>>(), "more": left.len().saturating_sub(12)});
        return (
            false,
            Merged::Ask(ask.as_object().cloned().unwrap_or_default()),
        );
    }
    if head_of(&root).unwrap_or_default() != main {
        return no(
            &format!("主工作区不在 {main} 上，没有合并"),
            &format!("The main checkout is not on {main}: nothing merged"),
        );
    }
    let Some(ahead) = ahead_count(&root, &format!("{main}..{branch}")) else {
        return no(
            "无法确认提交，已保留 worktree 和分支",
            "Could not count commits. Kept the worktree and branch.",
        );
    };
    if ahead > 0 {
        let m = run_git(
            &root,
            &["merge", "--ff-only", "--no-overwrite-ignore", &branch],
            60.0,
        );
        if m.returncode != 0 {
            let why = said(&m, 160);
            if run_git(
                &root,
                &["merge-base", "--is-ancestor", &main, &branch],
                10.0,
            )
            .returncode
                == 1
            {
                return no(
                    &format!("不能快进合并：先让它 rebase 到最新的 {main}。（{why}）"),
                    &format!(
                        "It cannot be fast-forwarded: have it rebased onto the latest {main} first. ({why})"
                    ),
                );
            }
            return no(
                &format!("无法快进合并到 {main}，已保留 worktree 和分支。{why}"),
                &format!("Cannot fast-forward {main}. Kept the worktree and branch. {why}"),
            );
        }
    }
    let rm = run_git(&root, &[&LOOKS[..], &["remove", &top]].concat(), 60.0);
    if rm.returncode != 0 {
        let why = said(&rm, 160);
        return no(
            &format!("已合并，但 worktree 没清掉：{why}"),
            &format!("Merged, but the worktree was not removed: {why}"),
        );
    }
    let removed = run_git(&root, &["branch", "-d", &branch], 30.0);
    if removed.returncode != 0 {
        let why = said(&removed, 160);
        // The checkout is gone. Let the caller clear its path even if Git kept the branch.
        return (
            true,
            Merged::Words(
                tx(
                    &format!("已移除 worktree，分支 {branch} 未删除。{why}"),
                    &format!("Worktree removed. Branch {branch} was not deleted. {why}"),
                )
                .into(),
            ),
        );
    }
    let words = if ahead > 0 {
        tx(
            &format!("{branch} 的 {ahead} 个提交已合进 {main}，worktree 和分支都清掉了"),
            &format!(
                "{ahead} commit(s) of {branch} merged into {main}; its worktree and branch are gone"
            ),
        )
        .to_string()
    } else {
        tx(
            &format!("{branch} 没有新提交，worktree 和分支清掉了"),
            &format!("{branch} had nothing new; its worktree and branch are gone"),
        )
        .to_string()
    };
    (true, Merged::Words(words))
}

fn ahead_count(top: &str, range: &str) -> Option<usize> {
    git(top, &["rev-list", "--count", range])?
        .trim()
        .parse()
        .ok()
}

/// A rename has an empty third column and two additional NUL-terminated paths.
fn numstat(raw: &str) -> impl Iterator<Item = (&str, Option<&str>, u64, u64)> {
    let mut fields = raw.split_terminator('\0');
    std::iter::from_fn(move || {
        let mut cols = fields.next()?.splitn(3, '\t');
        let add = cols.next()?.parse().unwrap_or(0);
        let del = cols.next()?.parse().unwrap_or(0);
        let path = cols.next()?;
        if path.is_empty() {
            let old = fields.next()?;
            Some((fields.next()?, Some(old), add, del))
        } else {
            Some((path, None, add, del))
        }
    })
}

/// What a session has changed in its folder, against where its branch left the main branch (on the main branch
/// itself: against its last commit): {top, branch, main, ahead, files: [{path, add, del, state}]}; with ONE, that
/// file's diff as text. None outside a git repository.
pub fn changes(folder: &str, one: &str) -> Option<Obj> {
    let (root, top, _) = repo_of(folder)?;
    let (main, branch) = (main_branch(&root), head_of(&top).unwrap_or_default());
    let some = |v: Option<String>| v.filter(|x| !x.is_empty());
    let base = (if branch != main {
        some(git(&top, &["merge-base", "HEAD", &main]))
    } else {
        None
    })
    .or_else(|| some(git(&top, &["rev-parse", "HEAD"])))
    .unwrap_or_default();
    let stat = if base.is_empty() {
        String::new()
    } else {
        let out = run_git(
            &top,
            &["diff", "--numstat", "-z", "--find-renames", &base, "--"],
            20.0,
        );
        if out.returncode != 0 {
            return None;
        }
        out.stdout
    };
    if !one.is_empty() {
        let f = py::realpath(&py::pjoin(&top, one));
        if !f.starts_with(&format!("{top}/")) {
            return None;
        }
        let mut d = if base.is_empty() {
            String::new()
        } else {
            let mut args = vec![
                "--literal-pathspecs",
                "diff",
                "--find-renames",
                &base,
                "--",
                one,
            ];
            if let Some((_, Some(old), _, _)) = numstat(&stat).find(|r| r.0 == one) {
                args.push(old);
            }
            run_git(&top, &args, 20.0).stdout
        };
        if d.is_empty()
            && py::isfile(&f)
            && checked_status(&top, false)?
                .iter()
                .any(|(kind, p)| kind == "??" && p == one)
        {
            // (a file git does not know yet: all of it is new)
            d = run_git(&top, &["diff", "--no-index", "--", "/dev/null", one], 20.0).stdout;
        }
        let cut = py_len(&d) > 300_000;
        return json!({"path": one, "diff": py_slice(&d, 0, 300_000), "cut": cut})
            .as_object()
            .cloned();
    }
    let mut files = std::collections::BTreeMap::new();
    for (p, old, add, del) in numstat(&stat) {
        let mut row = json!({"path":p,"add":add,"del":del,"state":"changed"});
        if let Some(old) = old {
            row["old_path"] = json!(old);
        }
        files.insert(p.to_string(), row);
    }
    for (st, p) in checked_status(&top, false)? {
        if st == "??" {
            files
                .entry(p.clone())
                .or_insert_with(|| json!({"path":p,"add":0,"del":0,"state":"new"}));
        } else if let Some(row) = files.get_mut(&p) {
            row["loose"] = json!(true);
        }
    }
    let ahead = if base.is_empty() {
        0
    } else {
        ahead_count(&top, &format!("{base}..HEAD"))?
    };
    let more = files.len().saturating_sub(400);
    let shown: Vec<_> = files.into_values().take(400).collect();
    json!({"top": top, "show": tilde(&top), "branch": branch, "main": main, "own": root != top, "ahead": ahead,
           "files": shown, "more": more})
    .as_object()
    .cloned()
}

#[cfg(test)]
mod tests {
    use sturnus_base::{Lang, with_lang};

    use super::*;

    /// Git in ROOT with none of the person's own settings.
    fn plain(root: &str, args: &[&str]) {
        let r = std::process::Command::new("git")
            .args(["-C", root, "-c", "user.name=A Tester"])
            .args(["-c", "user.email=tester@example.invalid"])
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&r.stderr).into_owned();
        assert!(r.status.success(), "{args:?}: {said}");
    }

    /// A repository with one commit, on main.
    fn repo() -> (tempfile::TempDir, String) {
        let dir = tempfile::tempdir().unwrap();
        let root = py::realpath(&dir.path().to_string_lossy());
        plain(&root, &["init", "-q", "-b", "main"]);
        plain(&root, &["commit", "-q", "--allow-empty", "-m", "base"]);
        (dir, root)
    }

    /// Taken away again: only what git did make here and nothing was put into. What stays is said.
    #[test]
    fn what_is_left_of_a_worktree_that_was_not_made() {
        let (_dir, root) = repo();
        let place = |b: &str| format!("{root}/.claude/worktrees/{b}");
        let made = |b: &str| {
            plain(
                &root,
                &["worktree", "add", "-q", &place(b), "-b", b, "main"],
            )
        };
        let not = |b: &str, ended: Result<Ran, Failed>| {
            let why = with_lang(Some(Lang::En), || {
                not_made(&root, &place(b), b, "main", &ended)
            });
            let there = (
                Path::new(&place(b)).exists(),
                tip(&root, &format!("refs/heads/{b}")).is_some(),
            );
            (why, there)
        };
        let failed = |n: i32, words: &str| Ok(Ran::new(n, "", words));
        let is = |why: &str| format!("The worktree could not be made: {why}");
        // git took too long: a hook it started may be at work there still
        made("w1");
        let late = Err(Failed::Timeout("Command 'git' timed out".into()));
        let at = tilde(&place("w1"));
        assert_eq!(
            not("w1", late),
            (
                is(&format!(
                    "git was not done after 60 seconds. Its folder is still there: {at} (branch w1), with no session in it"
                )),
                (true, true)
            )
        );
        // its hook failed, and left nothing
        assert_eq!(
            not(
                "w1",
                failed(1, "Preparing worktree (new branch 'w1')\nboom\n")
            ),
            (
                is("the repository's own hook, post-checkout, failed (1): boom"),
                (false, false)
            )
        );
        // its hook made a commit, and failed: the folder can be made again from the branch, the commit cannot
        made("w2");
        plain(
            &place("w2"),
            &["commit", "-q", "--allow-empty", "-m", "its"],
        );
        assert_eq!(
            not("w2", failed(1, "")),
            (
                is(
                    "the repository's own hook, post-checkout, failed (1). Its branch w2 is still there"
                ),
                (false, true)
            )
        );
        // git failed between the branch and the folder
        plain(&root, &["branch", "w3", "main"]);
        assert_eq!(
            not("w3", failed(128, "fatal: no space")),
            (is("fatal: no space"), (false, false))
        );
        // another put a folder there in the same moment: it stays, and the branch made for this one goes
        plain(&root, &["branch", "w4", "main"]);
        std::fs::create_dir_all(place("w4")).unwrap();
        let taken = "fatal: 'w4' already exists";
        assert_eq!(not("w4", failed(128, taken)), (is(taken), (true, false)));
        // the main branch has moved on since: the branch has nothing of its own still
        made("w5");
        plain(&root, &["commit", "-q", "--allow-empty", "-m", "more"]);
        let why = is("the repository's own hook, post-checkout, failed (1)");
        assert_eq!(not("w5", failed(1, "")), (why, (false, false)));
    }

    /// What a hook left in a folder is seen before the folder goes, also where the repository's own settings hide the
    /// files git does not know from its status (git's own look hides them then, and takes the folder away with them).
    #[test]
    fn files_the_settings_hide_are_seen_before_a_folder_goes() {
        let (_dir, root) = repo();
        plain(&root, &["config", "status.showUntrackedFiles", "no"]);
        std::fs::write(format!("{root}/.git/info/exclude"), "*.log\n").unwrap();
        for (n, left) in ["words.txt", "made.log", "deep/er/words.txt"]
            .iter()
            .enumerate()
        {
            let (path, branch) = worktree_add(&root, &format!("h{n}")).unwrap();
            let file = format!("{path}/{left}");
            std::fs::create_dir_all(Path::new(&file).parent().unwrap()).unwrap();
            std::fs::write(&file, "half\n").unwrap();
            let failed = Ok(Ran::new(1, "", ""));
            let why = with_lang(Some(Lang::En), || {
                not_made(&root, &path, &branch, "main", &failed)
            });
            assert!(
                why.contains("Its folder is still there") && Path::new(&file).exists(),
                "{left}: {why}"
            );
            let (done, words) = worktree_done(&path, &branch, false);
            let asks = matches!(words, Merged::Ask(_));
            assert!(!done && Path::new(&file).exists(), "{left}");
            assert_eq!(asks, *left == "made.log", "{left}");
            if !asks {
                worktree_gone(&path, &branch, false);
                assert!(Path::new(&file).exists(), "{left}");
            }
        }
    }

    /// One name asked for by several at once is each time another's: making the branch takes it, and one that fails takes
    /// away what is its own only.
    #[test]
    fn a_name_is_one_worktree_s_whoever_asks_in_the_same_moment() {
        use std::os::unix::fs::PermissionsExt;
        let (_dir, root) = repo();
        let hook = format!("{root}/.git/hooks/post-checkout");
        std::fs::create_dir_all(format!("{root}/.git/hooks")).unwrap();
        std::fs::write(&hook, "#!/bin/sh\ncase \"$PWD\" in *-3) exit 7;; esac\n").unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        let gate = std::sync::Barrier::new(5);
        let made: Vec<_> = std::thread::scope(|on| {
            let ask = || {
                gate.wait();
                with_lang(Some(Lang::En), || worktree_add(&root, "same"))
            };
            let all: Vec<_> = (0..5).map(|_| on.spawn(ask)).collect();
            all.into_iter().map(|t| t.join().unwrap()).collect()
        });
        let place = |b: &str| format!("{root}/.claude/worktrees/{b}");
        let (mut names, mut not) = (vec![], vec![]);
        for m in made {
            match m {
                Ok((path, branch)) => {
                    assert!(path == place(&branch) && Path::new(&path).exists());
                    assert_eq!(head_of(&path).as_deref(), Some(branch.as_str()));
                    names.push(branch);
                }
                Err(why) => not.push(why),
            }
        }
        names.sort();
        assert_eq!(names, ["same", "same-2", "same-4", "same-5"], "{not:?}");
        assert_eq!(
            not,
            [
                "The worktree could not be made: the repository's own hook, post-checkout, failed (7)"
            ]
        );
        assert!(!Path::new(&place("same-3")).exists());
        assert_eq!(tip(&root, "refs/heads/same-3"), None);
    }

    /// Whether there is a repository is git's word, or not known.
    #[test]
    fn a_repository_git_does_not_read_is_not_none() {
        let (_dir, root) = repo();
        let within = format!("{root}/a/b");
        std::fs::create_dir_all(&within).unwrap();
        assert_eq!((in_repo(&root), in_repo(&within)), (Ok(true), Ok(true)));
        std::fs::remove_file(format!("{root}/.git/HEAD")).unwrap();
        for folder in [&root, &within] {
            let why = in_repo(folder).unwrap_err();
            assert!(why.starts_with("fatal: not a git repository"), "{why}");
        }
        let none = tempfile::tempdir().unwrap();
        assert_eq!(in_repo(&none.path().to_string_lossy()), Ok(false));
    }
}
