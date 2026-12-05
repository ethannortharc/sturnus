//! Paths as `os.path` (posixpath) cuts and resolves them: `expanduser`, `join`, `split`, `dirname`, `basename`,
//! `normpath`, `abspath`, `realpath` (not strict), `relpath`; what is there (`exists`, `lexists`, `isdir`,
//! `isfile`, `getmtime`); and `glob.glob` with `fnmatch`'s patterns.

use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::{LazyLock, Mutex};

use regex::Regex;

fn pw_dir(name: Option<&str>) -> Option<String> {
    // SAFETY: getpwuid_r / getpwnam_r write only into the buffers given; the result points into them.
    unsafe {
        let mut pw: libc::passwd = std::mem::zeroed();
        let mut buf = vec![0 as libc::c_char; 16384];
        let mut res: *mut libc::passwd = std::ptr::null_mut();
        let rc = match name {
            None => libc::getpwuid_r(
                libc::getuid(),
                &mut pw,
                buf.as_mut_ptr(),
                buf.len(),
                &mut res,
            ),
            Some(n) => {
                let n = CString::new(n).ok()?;
                libc::getpwnam_r(n.as_ptr(), &mut pw, buf.as_mut_ptr(), buf.len(), &mut res)
            }
        };
        if rc != 0 || res.is_null() || pw.pw_dir.is_null() {
            return None;
        }
        Some(CStr::from_ptr(pw.pw_dir).to_string_lossy().into_owned())
    }
}

/// `os.path.expanduser(p)`: `~` is HOME (or, with no HOME, the user's own folder), `~name` that user's.
pub fn expanduser(p: &str) -> String {
    if !p.starts_with('~') {
        return p.to_string();
    }
    let i = p[1..].find('/').map_or(p.len(), |i| i + 1);
    let home = if i == 1 {
        match std::env::var_os("HOME") {
            Some(h) => h.to_string_lossy().into_owned(),
            None => match pw_dir(None) {
                Some(h) => h,
                None => return p.to_string(),
            },
        }
    } else {
        match pw_dir(Some(&p[1..i])) {
            Some(h) => h,
            None => return p.to_string(),
        }
    };
    let out = format!("{}{}", home.trim_end_matches('/'), &p[i..]);
    if out.is_empty() { "/".into() } else { out }
}

/// `os.path.join(a, b)`.
pub fn pjoin(a: &str, b: &str) -> String {
    if b.starts_with('/') {
        b.to_string()
    } else if a.is_empty() || a.ends_with('/') {
        format!("{a}{b}")
    } else {
        format!("{a}/{b}")
    }
}

/// `os.path.split(p)`: (head, tail), the head without the slashes that end it (unless it is all slashes).
fn psplit(p: &str) -> (&str, &str) {
    let i = p.rfind('/').map_or(0, |i| i + 1);
    let (head, tail) = (&p[..i], &p[i..]);
    let head = if !head.is_empty() && head.bytes().any(|c| c != b'/') {
        head.trim_end_matches('/')
    } else {
        head
    };
    (head, tail)
}

/// `os.path.dirname(p)`.
pub fn dirname(p: &str) -> String {
    psplit(p).0.to_string()
}

/// `os.path.basename(p)`.
pub fn basename(p: &str) -> String {
    p[p.rfind('/').map_or(0, |i| i + 1)..].to_string()
}

/// `os.path.splitext(p)`: (what is before the extension, the extension from the last dot of the last part on). A
/// part whose dots all lead it (`.profile`, `..`) has none.
pub fn splitext(p: &str) -> (String, String) {
    let b = p.as_bytes();
    let start = p.rfind('/').map_or(0, |i| i + 1);
    if let Some(dot) = p.rfind('.').filter(|&d| d >= start)
        && b[start..dot].iter().any(|&c| c != b'.')
    {
        return (p[..dot].to_string(), p[dot..].to_string());
    }
    (p.to_string(), String::new())
}

/// `os.path.normpath(p)`.
pub fn normpath(p: &str) -> String {
    if p.is_empty() {
        return ".".into();
    }
    let initial = if p.starts_with("//") && !p.starts_with("///") {
        2
    } else if p.starts_with('/') {
        1
    } else {
        0
    };
    let mut comps: Vec<&str> = Vec::new();
    for comp in p.split('/') {
        if comp.is_empty() || comp == "." {
            continue;
        }
        if comp != ".." || (initial == 0 && comps.is_empty()) || comps.last() == Some(&"..") {
            comps.push(comp);
        } else if !comps.is_empty() {
            comps.pop();
        }
    }
    let out = format!("{}{}", "/".repeat(initial), comps.join("/"));
    if out.is_empty() { ".".into() } else { out }
}

/// `os.path.abspath(p)`.
pub fn abspath(p: &str) -> String {
    if p.starts_with('/') {
        normpath(p)
    } else {
        let cwd = std::env::current_dir()
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_else(|_| "/".into());
        normpath(&pjoin(&cwd, p))
    }
}

/// `os.path.realpath(p)` as Python 3.9 has it: each part of the path that is a symbolic link is followed, the rest
/// kept as written (a part that is not there included, and the letters' case as given), made absolute.
pub fn realpath(p: &str) -> String {
    let mut seen = HashMap::new();
    let (path, _) = joinrealpath(String::new(), p, &mut seen);
    abspath(&path)
}

fn joinrealpath(
    mut path: String,
    rest: &str,
    seen: &mut HashMap<String, Option<String>>,
) -> (String, bool) {
    let mut rest = rest.to_string();
    if rest.starts_with('/') {
        rest.remove(0);
        path = "/".into();
    }
    while !rest.is_empty() {
        let (name, after) = match rest.split_once('/') {
            Some((n, a)) => (n.to_string(), a.to_string()),
            None => (rest.clone(), String::new()),
        };
        rest = after;
        if name.is_empty() || name == "." {
            continue;
        }
        if name == ".." {
            if !path.is_empty() {
                let (head, tail) = psplit(&path);
                path = if tail == ".." {
                    pjoin(&pjoin(head, ".."), "..")
                } else {
                    head.to_string()
                };
            } else {
                path = "..".into();
            }
            continue;
        }
        let newpath = pjoin(&path, &name);
        let is_link = fs::symlink_metadata(&newpath).is_ok_and(|m| m.file_type().is_symlink());
        if !is_link {
            path = newpath;
            continue;
        }
        if let Some(known) = seen.get(&newpath) {
            match known {
                Some(p) => {
                    path = p.clone();
                    continue;
                }
                None => return (pjoin(&newpath, &rest), false), // (a loop of links: what is resolved, and the rest as it is)
            }
        }
        seen.insert(newpath.clone(), None);
        let target = match fs::read_link(&newpath) {
            Ok(t) => t.to_string_lossy().into_owned(),
            Err(_) => {
                path = newpath;
                continue;
            }
        };
        let (p, ok) = joinrealpath(path, &target, seen);
        path = p;
        if !ok {
            return (pjoin(&path, &rest), false);
        }
        seen.insert(newpath, Some(path.clone()));
    }
    (path, true)
}

/// `os.path.relpath(path, start)`.
pub fn relpath(path: &str, start: &str) -> String {
    let parts = |p: &str| -> Vec<String> {
        abspath(p)
            .split('/')
            .filter(|x| !x.is_empty())
            .map(String::from)
            .collect()
    };
    let (s, p) = (parts(start), parts(path));
    let i = s.iter().zip(&p).take_while(|(a, b)| a == b).count();
    let mut rel: Vec<String> = vec!["..".into(); s.len() - i];
    rel.extend(p[i..].iter().cloned());
    if rel.is_empty() {
        ".".into()
    } else {
        rel.join("/")
    }
}

/// `os.path.exists(p)` (a link followed).
pub fn exists(p: &str) -> bool {
    !p.is_empty() && Path::new(p).exists()
}

/// `os.path.lexists(p)`.
pub fn lexists(p: &str) -> bool {
    !p.is_empty() && fs::symlink_metadata(p).is_ok()
}

/// `os.path.isdir(p)` (a link followed).
pub fn isdir(p: &str) -> bool {
    !p.is_empty() && fs::metadata(p).is_ok_and(|m| m.is_dir())
}

/// `os.path.isfile(p)` (a link followed).
pub fn isfile(p: &str) -> bool {
    !p.is_empty() && fs::metadata(p).is_ok_and(|m| m.is_file())
}

/// `os.path.getmtime(p)`, made as Python makes it (seconds + nanoseconds × 1e-9).
pub fn getmtime(p: &str) -> io::Result<f64> {
    fs::metadata(p).map(|m| super::fs::mtime(&m))
}

// ---------- glob.glob and fnmatch ----------

/// `glob.glob(pattern)` (not recursive): the folders in the order the system lists them, names that begin with a
/// dot left out unless the pattern's part begins with one. A name that is no UTF-8 is passed over.
pub fn glob(pattern: &str) -> Vec<String> {
    iglob(pattern, false)
}

fn has_magic(s: &str) -> bool {
    s.contains(['*', '?', '['])
}

fn iglob(pathname: &str, dironly: bool) -> Vec<String> {
    let (dirname, basename) = psplit(pathname);
    if !has_magic(pathname) {
        let there = if basename.is_empty() {
            isdir(dirname)
        } else {
            lexists(pathname)
        };
        return if there { vec![pathname.into()] } else { vec![] };
    }
    if dirname.is_empty() {
        return in_dir("", basename, dironly);
    }
    let dirs = if dirname != pathname && has_magic(dirname) {
        iglob(dirname, true)
    } else {
        vec![dirname.into()]
    };
    let mut out = vec![];
    for d in dirs {
        out.extend(
            in_dir(&d, basename, dironly)
                .into_iter()
                .map(|n| pjoin(&d, &n)),
        );
    }
    out
}

fn in_dir(dirname: &str, basename: &str, dironly: bool) -> Vec<String> {
    if !has_magic(basename) {
        let there = if basename.is_empty() {
            isdir(dirname)
        } else {
            lexists(&pjoin(dirname, basename))
        };
        return if there { vec![basename.into()] } else { vec![] };
    }
    let Ok(rd) = fs::read_dir(if dirname.is_empty() { "." } else { dirname }) else {
        return vec![];
    };
    let Some(re) = fnmatch(basename) else {
        return vec![];
    };
    let hidden = basename.starts_with('.');
    let mut out = vec![];
    for e in rd.flatten() {
        let Ok(name) = e.file_name().into_string() else {
            continue;
        };
        if dironly {
            let dir = match e.file_type() {
                Ok(t) if t.is_dir() => true,
                Ok(t) if t.is_symlink() => fs::metadata(e.path()).is_ok_and(|m| m.is_dir()),
                _ => false,
            };
            if !dir {
                continue;
            }
        }
        if (hidden || !name.starts_with('.')) && re.is_match(&name) {
            out.push(name);
        }
    }
    out
}

/// `fnmatch.translate`: `*`, `?` and `[...]` sets (`!` to negate, `a-b` ranges); None for a set Python's `re` would
/// refuse (a range backwards): Python's glob raises then.
pub fn fnmatch(pat: &str) -> Option<Regex> {
    static SEEN: LazyLock<Mutex<HashMap<String, Option<Regex>>>> = LazyLock::new(Default::default);
    let lock = || SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = lock().get(pat) {
        return r.clone();
    }
    let hex = |c: char| format!("\\x{{{:x}}}", c as u32);
    let chars: Vec<char> = pat.chars().collect();
    let (mut re, mut i, n) = (String::from("(?s)^"), 0, chars.len());
    while i < n {
        let c = chars[i];
        i += 1;
        match c {
            '*' => re.push_str(".*"),
            '?' => re.push('.'),
            '[' => {
                let mut j = i;
                if j < n && chars[j] == '!' {
                    j += 1;
                }
                if j < n && chars[j] == ']' {
                    j += 1;
                }
                while j < n && chars[j] != ']' {
                    j += 1;
                }
                if j >= n {
                    re.push_str("\\[");
                    continue;
                }
                let stuff = &chars[i..j];
                i = j + 1;
                let (neg, body) = if stuff[0] == '!' {
                    (true, &stuff[1..])
                } else {
                    (false, stuff)
                };
                if body.is_empty() {
                    re.push_str(if neg { "." } else { "[^\\x{0}-\\x{10FFFF}]" });
                    continue;
                }
                re.push('[');
                if neg {
                    re.push('^');
                }
                let mut k = 0;
                while k < body.len() {
                    if k + 2 < body.len() && body[k + 1] == '-' {
                        if body[k] > body[k + 2] {
                            lock().insert(pat.into(), None);
                            return None;
                        }
                        re.push_str(&format!("{}-{}", hex(body[k]), hex(body[k + 2])));
                        k += 3;
                    } else {
                        re.push_str(&hex(body[k]));
                        k += 1;
                    }
                }
                re.push(']');
            }
            c => re.push_str(&regex::escape(&c.to_string())),
        }
    }
    re.push('$');
    let r = Regex::new(&re).ok();
    let mut seen = lock();
    if seen.len() >= 256 {
        seen.clear(); // (a pattern for each session's id: kept no longer than Python's cache keeps them)
    }
    seen.insert(pat.into(), r.clone());
    r
}

#[cfg(test)]
mod tests {
    use crate::py::*;
    use serde_json::json;
    use std::fs;
    use std::path::Path;

    #[test]
    fn paths_are_made_real_as_python_makes_them() {
        let dir = tempfile::tempdir().unwrap();
        let real = std::fs::canonicalize(dir.path())
            .unwrap()
            .to_string_lossy()
            .into_owned();
        std::fs::create_dir(format!("{real}/a")).unwrap();
        std::os::unix::fs::symlink(format!("{real}/a"), format!("{real}/l")).unwrap();
        std::os::unix::fs::symlink("l2", format!("{real}/l1")).unwrap();
        std::os::unix::fs::symlink("l1", format!("{real}/l2")).unwrap();
        assert_eq!(realpath(&format!("{real}/l/x/../y")), format!("{real}/a/y"));
        assert_eq!(realpath(&format!("{real}/l1/z")), format!("{real}/l1/z")); // (a loop: left as it is)
        assert_eq!(realpath("/r/sturnus/"), "/r/sturnus");
        assert_eq!(realpath("/r//a/./b/.."), "/r/a");
        assert_eq!(normpath("//a//b"), "//a/b");
        assert_eq!(normpath("///a"), "/a");
        assert_eq!(normpath("../a/.."), "..");
    }

    #[test]
    fn glob_as_python_s() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().to_str().unwrap();
        for f in [
            "a/x.jsonl",
            "b/x.jsonl",
            ".h/x.jsonl",
            "a/.y.jsonl",
            "a/y.json",
        ] {
            let f = format!("{p}/{f}");
            fs::create_dir_all(Path::new(&f).parent().unwrap()).unwrap();
            fs::write(&f, "").unwrap();
        }
        let mut got = glob(&format!("{p}/*/x.jsonl"));
        got.sort();
        assert_eq!(got, [format!("{p}/a/x.jsonl"), format!("{p}/b/x.jsonl")]);
        assert_eq!(glob(&format!("{p}/a/*.jsonl")), [format!("{p}/a/x.jsonl")]);
        assert_eq!(
            glob(&format!("{p}/a/.*.jsonl")),
            [format!("{p}/a/.y.jsonl")]
        );
        assert_eq!(glob(&format!("{p}/[ab]/y.js?n")), [format!("{p}/a/y.json")]);
        assert_eq!(glob(&format!("{p}/[!ab]/*")), Vec::<String>::new());
        assert_eq!(glob(&format!("{p}/nowhere/*")), Vec::<String>::new());
    }

    #[test]
    fn paths_are_taken_apart_and_resolved_as_python_does() {
        assert_eq!(
            (basename("/a/b.json"), dirname("/a/b.json")),
            ("b.json".into(), "/a".into())
        );
        assert_eq!(
            (basename("/a/b/"), dirname("/a/b/")),
            ("".into(), "/a/b".into())
        );
        assert_eq!(dirname("/x"), "/");
        assert_eq!(dirname("x"), "");
        assert_eq!(normpath("/a/./b/../c//d/"), "/a/c/d");
        assert_eq!(normpath("//a"), "//a");
        assert_eq!(normpath("///a/.."), "/");
        assert_eq!(normpath("../a"), "../a");
        let d = tempfile::tempdir().unwrap();
        let real = std::fs::canonicalize(d.path()).unwrap();
        let base = d.path().to_string_lossy().into_owned();
        std::fs::create_dir(d.path().join("there")).unwrap();
        std::os::unix::fs::symlink(d.path().join("there"), d.path().join("link")).unwrap();
        std::os::unix::fs::symlink("loop", d.path().join("loop")).unwrap();
        let r = realpath(&format!("{base}/link/not-yet/../x"));
        assert_eq!(r, format!("{}/there/x", real.to_string_lossy()));
        assert_eq!(
            realpath(&format!("{base}/loop/a")),
            format!("{}/loop/a", real.to_string_lossy())
        );
        assert_eq!(realpath("/"), "/");
    }

    #[test]
    fn values_and_paths_are_written_as_python_writes_them() {
        assert_eq!(
            py_repr(&json!({"a": [1, 2.0, null, true, "x"]})),
            "{'a': [1, 2.0, None, True, 'x']}"
        );
        assert_eq!(text(&json!(1.2)), "1.2");
        assert_eq!(relpath("/a/b/c/d", "/a/b"), "c/d");
        assert_eq!(relpath("/a/b", "/a/b"), ".");
        assert_eq!(pjoin("/a", "b"), "/a/b");
        assert_eq!(
            CopyError::Many(vec![(
                "/a".into(),
                "/b".into(),
                "[Errno 13] x: '/a'".into()
            )])
            .to_string(),
            "[('/a', '/b', \"[Errno 13] x: '/a'\")]"
        );
    }
}
