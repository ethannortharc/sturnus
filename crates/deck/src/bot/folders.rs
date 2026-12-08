//! What a folder is, and where what it makes can be seen: the bot's look-up tools read these. (`sturnus` 1671 to
//! 1837: `folder_about` with its `_about`, `listening` with its `_listen`, `servers_in`, `BUILT`, `built_pages`,
//! `LOCAL_URL`, `mentioned_addresses`, `listens`.)
//!
//! What looks at this machine's processes and ports (`listening`, a process's folder and command) is the part's
//! world (`super::World`): here those are taken as functions, and the machine's own are below.

use std::collections::HashMap;
use std::os::unix::fs::MetadataExt;
use std::sync::{Arc, LazyLock, Mutex};

use regex::Regex;
use serde_json::Value;
use sturnus_base::{clip, py};

use super::World;

/// What a project's README said, read once while the file stays as it is: `(path, st_mtime_ns, most)` -> the text
/// (`_about`).
#[derive(Default)]
pub struct About(Mutex<HashMap<(String, i64, usize), String>>);

/// What a project is, as its README begins: its title and the first paragraph under it (or package.json's
/// description), in MOST characters at most; '' when it says nothing. Read once while the file stays as it is.
pub fn folder_about(about: &About, folder: &str, most: usize) -> String {
    for name in [
        "README.md",
        "README.zh-CN.md",
        "README",
        "readme.md",
        "package.json",
    ] {
        let p = py::pjoin(folder, name);
        let Ok(st) = std::fs::metadata(&p) else {
            continue;
        };
        let key = (p.clone(), py::mtime_ns(&st), most);
        let known = about
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
            .cloned();
        let text = match known {
            Some(text) => text,
            None => {
                let Ok(raw) = py::read_replace(&p, 8000) else {
                    continue;
                };
                let text = if name == "package.json" {
                    match py::loads(&raw) {
                        Ok(Value::Object(o)) => py::text(py::at(&o, "description")),
                        _ => String::new(),
                    }
                } else {
                    readme_begins(&raw)
                };
                let text = clip(&py::split(&text).join(" "), most);
                about
                    .0
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(key, text.clone());
                text
            }
        };
        if !text.is_empty() {
            return text;
        }
    }
    String::new()
}

/// A README's title and its first paragraph, as `folder_about` reads them: past fenced code, pictures, badges, tags,
/// tables and rules; the paragraph ends at a blank line or the next heading.
fn readme_begins(raw: &str) -> String {
    let (mut title, mut para, mut fence) = (String::new(), Vec::<&str>::new(), false);
    for line in py::splitlines(raw) {
        let s = py::strip(line);
        if s.starts_with("```") {
            fence = !fence;
            continue;
        }
        if fence
            || ["![", "[![", "<", "|", "---"]
                .iter()
                .any(|x| s.starts_with(x))
        {
            continue;
        }
        if s.starts_with('#') {
            if !para.is_empty() {
                break;
            }
            if title.is_empty() {
                title = py::strip(s.trim_start_matches('#')).to_string();
            }
            continue;
        }
        if !s.is_empty() {
            para.push(s);
        } else if !para.is_empty() {
            break;
        }
    }
    let sep = if !title.is_empty() && !para.is_empty() {
        ": "
    } else {
        ""
    };
    py::strip(&format!("{title}{sep}{}", para.join(" "))).to_string()
}

/// The TCP ports processes of this user listen on, on this machine: [(port, pid)], looked at no more than every few
/// seconds. (The machine's own `listening()`, for `World::real`; its `_listen` is the closure's.)
pub fn listening_here() -> Arc<dyn Fn() -> Vec<(i64, i64)> + Send + Sync> {
    let seen: Mutex<(f64, Vec<(i64, i64)>)> = Mutex::new((0.0, Vec::new()));
    Arc::new(move || {
        let mut seen = seen.lock().unwrap_or_else(|e| e.into_inner());
        if sturnus_base::now() - seen.0 < 4.0 {
            return seen.1.clone();
        }
        let mut out = look_listening();
        out.sort();
        out.dedup();
        *seen = (sturnus_base::now(), out);
        seen.1.clone()
    })
}

fn look_listening() -> Vec<(i64, i64)> {
    let mut out = Vec::new();
    // SAFETY: getuid cannot fail.
    let uid = unsafe { libc::getuid() };
    let r = sturnus_base::run::which("lsof").map(|_| {
        sturnus_base::run::Run::new([
            "lsof".to_string(),
            "-nP".into(),
            "-iTCP".into(),
            "-sTCP:LISTEN".into(),
            "-a".into(),
            "-u".into(),
            uid.to_string(),
            "-Fpn".into(),
        ])
        .timeout(10.0)
        .go()
    });
    match r {
        Some(r) if r.returncode == 0 || r.returncode == 1 => {
            let mut pid: Option<i64> = None;
            for line in py::splitlines(&r.stdout) {
                if let Some(n) = line.strip_prefix('p') {
                    pid = if py::isdigit(n) {
                        py::int_str(n).ok()
                    } else {
                        None
                    };
                } else if line.starts_with('n')
                    && let Some(p) = pid.filter(|p| *p != 0)
                {
                    let last = line.rsplit(':').next().unwrap_or("");
                    if py::isdigit(last)
                        && let Ok(port) = py::int_str(last)
                    {
                        out.push((port, p));
                    }
                }
            }
        }
        _ if !cfg!(target_os = "macos") => {
            // (no lsof: the kernel's tables, each socket found among this user's processes' open files)
            let mut socks: HashMap<String, i64> = HashMap::new();
            for f in ["/proc/net/tcp", "/proc/net/tcp6"] {
                let Ok(text) = std::fs::read_to_string(f) else {
                    continue;
                };
                for line in py::splitlines(&text).into_iter().skip(1) {
                    let p = py::split(line);
                    if p.len() > 9
                        && p[3] == "0A"
                        && let Some((_, port)) = p[1].rsplit_once(':')
                        && let Ok(port) = i64::from_str_radix(port, 16)
                    {
                        socks.insert(p[9].to_string(), port);
                    }
                }
            }
            for pid in sturnus_base::procs::pids() {
                let Ok(fds) = std::fs::read_dir(format!("/proc/{pid}/fd")) else {
                    continue;
                };
                for fd in fds.flatten() {
                    let Ok(t) = std::fs::read_link(fd.path()) else {
                        break;
                    };
                    let t = t.to_string_lossy();
                    if let Some(inode) =
                        t.strip_prefix("socket:[").and_then(|x| x.strip_suffix(']'))
                        && let Some(port) = socks.get(inode)
                    {
                        out.push((*port, pid));
                    }
                }
            }
        }
        _ => {}
    }
    out
}

/// The servers running from FOLDER (their process's folder is it or under it): [(port, pid, command)].
pub fn servers_in(world: &World, folder: &str) -> Vec<(i64, i64, String)> {
    servers_among(world, folder, &(world.listening)())
}

/// `servers_in`, of what was heard listening (`listening()`, read once by the caller).
pub fn servers_among(world: &World, folder: &str, heard: &[(i64, i64)]) -> Vec<(i64, i64, String)> {
    let base = format!("{}/", py::realpath(folder).trim_end_matches('/'));
    let mut out = Vec::new();
    for &(port, pid) in heard {
        let cwd = (world.cwd_of)(pid).unwrap_or_default();
        if !cwd.is_empty() && format!("{}/", py::realpath(&cwd)).starts_with(&base) {
            let args = (world.proc_args)(pid).unwrap_or_default();
            out.push((port, pid, clip(&args.join(" "), 160)));
        }
    }
    out.truncate(8);
    out
}

/// (where a project's built page usually is)
pub const BUILT: [&str; 7] = ["dist", "build", "out", "www", "site", "_site", "public"];

/// Pages built in FOLDER that open as they are: [(the page's path in it, its size)]. In each place a build is put,
/// its index.html; with none, the few pages that lie there by names of their own (a game built into one file and
/// named after itself). The folder's own index.html only when nothing builds it (no package.json: a page that needs
/// building is no page until it is built). Plain files only, none that is a link out of the folder.
pub fn built_pages(folder: &str) -> Vec<(String, i64)> {
    let root = py::realpath(folder);
    // (in the folder by the path's parts: fixed in 0.45.1, it was by its text, and `/x/game` took a page that
    // resolves under `/x/game-other`)
    let under = format!("{}/", root.trim_end_matches('/'));
    let plain = |rel: &str| -> Option<i64> {
        let p = py::pjoin(folder, rel);
        let st = std::fs::symlink_metadata(&p).ok()?;
        let at = py::realpath(&py::dirname(&p));
        (st.file_type().is_file() && (at == root || at.starts_with(&under)))
            .then(|| st.size() as i64)
    };
    let mut out = Vec::new();
    for d in BUILT {
        let index = py::pjoin(d, "index.html");
        if let Some(size) = plain(&index) {
            out.push((index, size));
            continue;
        }
        let Ok(listed) = std::fs::read_dir(py::pjoin(folder, d)) else {
            continue;
        };
        let mut names: Vec<String> = listed
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| {
                let low = py::lower(n);
                (low.ends_with(".html") || low.ends_with(".htm")) && !n.starts_with('.')
            })
            .collect();
        names.sort();
        // (a few pages by their own names; a folder full of pages with no index is not a product's page)
        if names.len() <= 3 {
            for n in names {
                let rel = py::pjoin(d, &n);
                if let Some(size) = plain(&rel) {
                    out.push((rel, size));
                }
            }
        }
    }
    if !py::exists(&py::pjoin(folder, "package.json"))
        && let Some(size) = plain("index.html")
    {
        out.push(("index.html".into(), size));
    }
    out.truncate(8);
    out
}

/// (an address of this machine, as a file may name it: `\s` as Python's, which takes 0x1c to 0x1f too)
pub static LOCAL_URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"https?://(?:localhost|127\.0\.0\.1|\[::1\])(?::\d{2,5})?(?:/[^\s\x1c-\x1f"'`<>)\]]*)?"#,
    )
    .expect("a valid pattern")
});

/// Addresses of this machine that a project's README and settings files at its top name: [(address, file)].
pub fn mentioned_addresses(folder: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let Ok(listed) = std::fs::read_dir(folder) else {
        return out;
    };
    let mut names: Vec<String> = listed
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let readmes = names.iter().filter(|x| py::lower(x).starts_with("readme"));
    let settings = names.iter().filter(|x| {
        [".json", ".toml", ".yaml", ".yml"]
            .iter()
            .any(|e| x.ends_with(e))
            && x.as_str() != "package-lock.json"
    });
    for n in readmes.chain(settings) {
        let p = py::pjoin(folder, n);
        let Ok(st) = std::fs::metadata(&p) else {
            continue;
        };
        if !st.is_file() || st.len() > 200_000 {
            continue;
        }
        // (all of it: no more characters than it has bytes)
        let Ok(text) = py::read_replace(&p, st.len() as usize + 1) else {
            continue;
        };
        for m in LOCAL_URL.find_iter(&text) {
            let u = m
                .as_str()
                .trim_end_matches(['.', ',', ';', ':'])
                .to_string();
            if !out.iter().any(|(x, _)| *x == u) {
                out.push((u, n.clone()));
            }
        }
    }
    out.truncate(10);
    out
}

/// The port an address names (`urlsplit(url).port or 80`); None where urlsplit or its port raises ValueError.
pub fn port_of(url: &str) -> Option<i64> {
    let port = py::urlsplit(url).ok()?.port().ok()?;
    Some(port.filter(|p| *p != 0).map_or(80, i64::from))
}

/// Whether something listens at the port an address names, on this machine.
pub fn listens(world: &World, url: &str) -> bool {
    let Some(port) = port_of(url) else {
        return false;
    };
    (world.listening)().iter().any(|(p, _)| *p == port)
}
