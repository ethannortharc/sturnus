//! A session's own worktree, and what it has changed. (`sturnus` 1291 to 1418: `repo_of`, `main_branch`,
//! `worktree_add`, `git_status`, `worktree_gone`, `worktree_done`, `changes`.)

use std::io::Write;
use std::path::Path;

use serde_json::json;
use sturnus_base::{py, py_len, py_slice, tx};

use crate::api::Obj;
use crate::util::{Ran, Run, git, tilde};

/// `run(['git', '-C', top, …], timeout=N)`
fn run_git(top: &str, args: &[&str], timeout: f64) -> Ran {
    let mut argv = vec!["git".to_string(), "-C".to_string(), top.to_string()];
    argv.extend(args.iter().map(|a| a.to_string()));
    Run::new(argv).timeout(timeout).go()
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

/// The git repository a folder is in: (its main checkout's folder, this checkout's top, its common git folder), or
/// None.
pub fn repo_of(folder: &str) -> Option<(String, String, String)> {
    if folder.is_empty() || !py::isdir(folder) {
        return None;
    }
    let out = git(
        folder,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--git-common-dir",
            "--show-toplevel",
        ],
    )
    .unwrap_or_default();
    let rows = py::splitlines(&out);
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
/// (`worktree_add_carried`, which says what was). Ok: (its folder, its branch); Err: why.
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
    let (mut branch, mut n) = (name.clone(), 1);
    let at = |b: &str| py::pjoin(&py::pjoin(&py::pjoin(&root, ".claude"), "worktrees"), b);
    while git(
        &root,
        &[
            "rev-parse",
            "--verify",
            "-q",
            &format!("refs/heads/{branch}"),
        ],
    )
    .is_some_and(|k| !k.is_empty())
        || py::exists(&at(&branch))
    {
        n += 1;
        branch = format!("{name}-{n}");
    }
    let path = at(&branch);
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
    let made = run_git(
        &root,
        &["worktree", "add", &path, "-b", &branch, &main_branch(&root)],
        60.0,
    );
    if made.returncode != 0 {
        let why = said(&made, 200);
        return Err(tx(
            &format!("worktree 没开成：{why}"),
            &format!("The worktree could not be made: {why}"),
        )
        .into());
    }
    // (from the main checkout, wherever the worktree was asked for: a session's own worktree is no main checkout)
    let carried = sturnus_base::carry::carry(&root, &path);
    sturnus_base::carry::made_new(&path);
    Ok((path, branch, carried))
}

/// A checkout's status as [(two letters, path)]: '??' a file git does not know, '!!' one it ignores (with IGNORED).
pub fn git_status(top: &str, ignored: bool) -> Vec<(String, String)> {
    checked_status(top, ignored).unwrap_or_default()
}

fn checked_status(top: &str, ignored: bool) -> Option<Vec<(String, String)>> {
    let mut args = vec!["status", "--porcelain", "-z"];
    if ignored {
        args.push("--ignored");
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
    let mut args = vec!["worktree", "remove"];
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
    let rm = run_git(&root, &["worktree", "remove", &top], 60.0);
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
