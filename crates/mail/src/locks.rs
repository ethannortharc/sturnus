//! The push lock: a branch of a repository held by one session; git's pre-push hook refuses a push to it by anyone else.

use crate::{Fields, exit, get, get_obj, hhmm, now, path, put, py};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};

fn sha12(s: &str) -> String {
    Sha1::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()[..12]
        .to_string()
}

/// (the lock's key, the repository's common dir) of REPO.
pub fn repo_key(repo: &str) -> anyhow::Result<(String, String)> {
    let Some(common) = crate::git_common(repo) else {
        return Err(exit(format!("amail: {repo} is not a git repository")));
    };
    let common = py::realpath(&common);
    Ok((sha12(&common), common))
}

pub fn lock(me: &str, repo: &str, branch: &str, note: &str, force: bool) -> anyhow::Result<String> {
    let (key, common) = repo_key(repo)?;
    let f = path(&["locks", &format!("{key}.json")])?;
    if let Some(cur) = get_obj(&f).filter(|c| !c.is_empty())
        && cur.s("holder") != Some(me)
        && !force
    {
        let note = cur
            .get("note")
            .filter(|v| py::truthy(v))
            .map(py::py_str)
            .unwrap_or_else(|| "no note".into());
        return Err(exit(format!(
            "amail: {} of {} is locked by {} since {} ({note})",
            cur.str_or("branch", "None"),
            cur.str_or("repo", "None"),
            cur.str_or("holder", "None"),
            hhmm(cur.f("since").unwrap_or(0.0))
        )));
    }
    let repo_dir = if common.ends_with("/.git") {
        py::dirname(&common)
    } else {
        common.clone()
    };
    put(
        &f,
        &json!({"repo": repo_dir, "common": common, "branch": branch, "holder": me, "since": now(), "note": note}),
        None,
    )?;
    Ok(format!("locked {branch} for {me}"))
}

pub fn unlock(me: &str, repo: &str, force: bool) -> anyhow::Result<String> {
    let (key, _) = repo_key(repo)?;
    let f = path(&["locks", &format!("{key}.json")])?;
    let Some(cur) = get_obj(&f).filter(|c| !c.is_empty()) else {
        return Ok("not locked".into());
    };
    if cur.s("holder") != Some(me) && !force {
        return Err(exit(format!(
            "amail: held by {}; unlock --force to break it",
            cur.str_or("holder", "None")
        )));
    }
    std::fs::remove_file(&f)?;
    Ok(format!("unlocked {}", cur.str_or("branch", "None")))
}

/// git pre-push: refuse a push to a locked branch by anyone but its holder. Any doubt: let it through.
pub fn prepush() -> i32 {
    use std::io::Read;
    let mut s = String::new();
    let mut input = || {
        let _ = std::io::stdin().read_to_string(&mut s);
        s.clone()
    };
    prepush_in(None, &mut input)
}

/// The pre-push check, in folder AT (else this process's), the refs read from INPUT when they are needed.
pub fn prepush_in(at: Option<&std::path::Path>, input: &mut dyn FnMut() -> String) -> i32 {
    (|| -> anyhow::Result<i32> {
        let here = match at {
            Some(a) => a.to_path_buf(),
            None => std::env::current_dir()?,
        };
        let common = py::realpath(&crate::git_common(&here.to_string_lossy()).unwrap_or_default());
        let f = crate::at(&["locks", &format!("{}.json", sha12(&common))]);
        let Some(Value::Object(mut cur)) = get(&f).filter(py::truthy) else { return Ok(0) };
        let refs: Vec<String> = py::splitlines(&input())
            .iter()
            .filter_map(|l| {
                let w = py::split(l);
                (w.len() == 4).then(|| w[2].to_string())
            })
            .collect();
        let Some(branch) = cur.get("branch").map(py::py_str) else { anyhow::bail!("KeyError: 'branch'") };
        if !refs.contains(&format!("refs/heads/{branch}")) {
            return Ok(0);
        }
        let me = crate::whoami(None)?;
        let holder = cur.str_or("holder", "None");
        if me.as_deref() == Some(holder.as_str()) {
            return Ok(0);
        }
        let note = cur.get("note").filter(|v| py::truthy(v)).map(py::py_str).unwrap_or_else(|| "no note".into());
        let Some(me) = me.filter(|m| !m.is_empty()) else {
            eprintln!("amail: note: {branch} is locked by {holder} ({note}); letting a push by an unknown session through");
            return Ok(0);
        };
        let waiters = cur.entry("waiters").or_insert(json!([]));
        let Some(w) = waiters.as_array_mut() else { anyhow::bail!("waiters") };
        if !w.iter().any(|x| x.as_str() == Some(me.as_str())) {
            w.push(json!(me)); // (told when it is released)
            put(&f, &Value::Object(cur.clone()), None)?;
        }
        eprintln!(
            "amail: {branch} is locked by {holder} since {} ({note}). You will get mail when it is released; or ask it: amail ask {holder} \"...\"",
            hhmm(cur.f("since").unwrap_or(0.0))
        );
        Ok(1)
    })()
    .unwrap_or(0)
}
