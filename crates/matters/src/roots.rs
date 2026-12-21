//! Which repository a path is in.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use regex::Regex;

use crate::py::{dirname, isdir, isfile, normpath, pjoin, realpath, relpath};
use crate::words::{esc, fre, re};

// (what a path in a step ends at; the paths looked for begin at the home folder or at a workspace's folder: Roots.paths)
pub const PATH_END: &str = r#"/[^\s'"`()<>|;&,*?\\$]+"#;
// (a step that names a file by a path from where the session works: the file tools, and a patch's file lines)
pub static REL: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    fre(
        r#"^(?:Read|Edit|Write|MultiEdit|NotebookEdit|StrReplace|Glob|LS)\((?![/~])([^\s()'"`<>|;&,*?\\$]+)"#,
    )
});
pub static PATCH: LazyLock<fancy_regex::Regex> =
    LazyLock::new(|| fre(r"\*\*\* (?:Update|Add|Delete) File: (?![/~])(\S+)"));
static GITDIR: LazyLock<Regex> = LazyLock::new(|| re(r"^gitdir:\s*(.+)"));

struct State {
    cache: HashMap<String, Option<String>>,
    at: f64,
    places: Option<Vec<String>>,
    paths: Option<fancy_regex::Regex>,
}

/// Which repository a path is in: its main checkout's folder, found by walking up (a worktree leads to the checkout
/// it belongs to; a repository inside another one's tree, as a build's own, to the outer one, unless that is a
/// workspace's folder). None for what is no project of the person's: anything outside the home folder and the
/// workspaces' folders, temporary folders, the home folder itself, and anything under a dot folder of it (an agent's
/// own files, an installed copy).
pub struct Roots {
    pub home: String,
    state: Mutex<State>,
}

/// How much of a file is read to have its first 600 characters: one chunk of it, as the Python's reader takes.
const CHUNK: usize = 8192;

/// The longest path a system takes (Linux's; a Mac's is shorter): a longer one names no folder.
const PATH_BYTES: usize = 4096;

/// What `open(p).read(600)` gives of a small file of git's: its first 600 characters, line ends read as \n. A file
/// that is no text reads as nothing. No more than the first chunk of the file is read, however large it is (a `.git`
/// in a folder a path names may be anything), and nothing but a plain file, without waiting for it.
fn read600(p: &str) -> Option<String> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(p)
        .ok()?;
    if !f.metadata().ok()?.is_file() {
        return None;
    }
    let mut b = Vec::with_capacity(CHUNK);
    f.take(CHUNK as u64).read_to_end(&mut b).ok()?;
    let t = match std::str::from_utf8(&b) {
        Ok(t) => t,
        // (a character cut in two by the end of the chunk, more of the file behind it: what stands before it)
        Err(e) if b.len() == CHUNK && e.error_len().is_none() => {
            std::str::from_utf8(&b[..e.valid_up_to()]).ok()?
        }
        Err(_) => return None,
    };
    let t = t.replace("\r\n", "\n").replace('\r', "\n");
    Some(t.chars().take(600).collect())
}

impl Roots {
    pub fn new(home: Option<&str>, places: &[String]) -> Roots {
        let home = realpath(&match home.filter(|h| !h.is_empty()) {
            Some(h) => h.to_string(),
            None => crate::py::expanduser("~"),
        });
        let r = Roots {
            home,
            state: Mutex::new(State {
                cache: HashMap::new(),
                at: sturnus_base::now(),
                places: None,
                paths: None,
            }),
        };
        r.place(places.iter().map(String::as_str));
        r
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The workspaces' folders, as the record has them: with the home folder, where a project of the person's can be.
    pub fn place<'a>(&self, places: impl IntoIterator<Item = &'a str>) {
        let mut places: Vec<String> = places.into_iter().map(normpath).collect();
        places.sort();
        places.dedup();
        let mut st = self.lock();
        if st.places.as_ref() != Some(&places) {
            let mut heads: Vec<String> = places.clone();
            heads.push(self.home.clone());
            heads.sort();
            heads.dedup();
            heads.sort_by_key(|h| std::cmp::Reverse(h.chars().count()));
            let alt = heads.iter().map(|h| esc(h)).collect::<Vec<_>>().join("|");
            st.paths = Some(fre(&format!(r"(?<![\w/~.-])(?:~|{alt}){PATH_END}")));
            st.places = Some(places);
            st.cache.clear();
        }
    }

    /// The workspaces' folders as they were last placed.
    pub fn places(&self) -> Vec<String> {
        self.lock().places.clone().unwrap_or_default()
    }

    /// A folder's path as the disk spells it: on a disk that ignores case, the same folder has one name.
    #[cfg(target_os = "macos")]
    pub fn r#true(p: &str) -> String {
        use std::ffi::{CStr, CString};
        let Ok(c) = CString::new(p) else {
            return p.to_string();
        };
        // SAFETY: open and fcntl(F_GETPATH) write only into the buffer given, which is MAXPATHLEN long; the descriptor
        // is closed before leaving. (A folder, or nothing: what is named may be anything, a pipe too, and is not waited on.)
        unsafe {
            let fd = libc::open(
                c.as_ptr(),
                libc::O_RDONLY | libc::O_NONBLOCK | libc::O_DIRECTORY | libc::O_CLOEXEC,
            );
            if fd < 0 {
                return p.to_string();
            }
            let mut buf = [0 as libc::c_char; 1024];
            let rc = libc::fcntl(fd, libc::F_GETPATH, buf.as_mut_ptr());
            libc::close(fd);
            if rc < 0 {
                return p.to_string();
            }
            match CStr::from_ptr(buf.as_ptr()).to_str() {
                Ok(s) if !s.is_empty() => s.to_string(),
                _ => p.to_string(),
            }
        }
    }

    /// (Where the system cannot say how the disk spells a path, as Linux cannot: the path as it is.)
    #[cfg(not(target_os = "macos"))]
    pub fn r#true(p: &str) -> String {
        p.to_string()
    }

    /// The checkout a folder with a .git in it stands for.
    fn top(d: &str) -> Option<String> {
        let g = pjoin(d, ".git");
        if isdir(&g) {
            return Some(d.to_string());
        }
        if isfile(&g) {
            // (a worktree, or a submodule: the checkout its git folder is in)
            let m = read600(&g).and_then(|t| GITDIR.captures(&t).map(|c| c[1].to_string()));
            if let Some(m) = m {
                // (what the file names is believed only when it is there, inside a checkout's own .git, and — a
                // worktree's — names this folder back: a file left behind, or written by anyone, claims nothing)
                let meta = normpath(&pjoin(d, crate::py::strip(&m)));
                let (i, mut ok) = (meta.find("/.git/"), isdir(&meta));
                let back = pjoin(&meta, "gitdir");
                if ok && isfile(&back) {
                    ok = read600(&back)
                        .is_some_and(|t| realpath(crate::py::strip(&t)) == realpath(&g));
                }
                if let Some(i) = i.filter(|i| ok && *i > 0)
                    && isdir(&meta[..i + 5])
                {
                    return Some(meta[..i].to_string());
                }
            }
            return Some(d.to_string());
        }
        None
    }

    pub fn of(&self, p: &str) -> Option<String> {
        if p.is_empty() {
            return None;
        }
        let mut st = self.lock();
        if sturnus_base::now() - st.at > 600.0 {
            // (a repository made since is found at the next look)
            st.cache.clear();
            st.at = sturnus_base::now();
        }
        let p = normpath(&if let Some(rest) = p.strip_prefix("~/") {
            pjoin(&self.home, rest)
        } else if p == "~" {
            self.home.clone()
        } else {
            p.to_string()
        });
        // (a path longer than any the system takes names no folder, nor does any folder above it that is as long: the
        // walk begins at the longest one above it that can be one, where going up through the others would come to
        // as well — without holding each of them, megabytes long, on the way)
        let p = if p.len() > PATH_BYTES {
            match p.as_bytes()[..=PATH_BYTES].iter().rposition(|b| *b == b'/') {
                Some(i) if i > 0 => p[..i].to_string(),
                _ => return None,
            }
        } else {
            p
        };
        let (mut d, mut seen, mut r) = (p, Vec::new(), None);
        while !d.is_empty() && d != "/" {
            if let Some(hit) = st.cache.get(&d) {
                r = hit.clone();
                break;
            }
            seen.push(d.clone());
            r = Self::top(&d);
            if r.is_some() {
                break;
            }
            d = dirname(&d);
        }
        if let Some(found) = r.clone().filter(|_| !seen.is_empty()) {
            // (found just now, not remembered: is it inside another repository's tree?)
            let mut r2 = found;
            let mut up = dirname(&r2);
            let places = st.places.clone().unwrap_or_default();
            while !up.is_empty()
                && up != "/"
                && format!("{up}/").starts_with(&format!("{}/", self.home))
                && up != self.home
            {
                if let Some(out) = Self::top(&up)
                    && !places.contains(&normpath(&up))
                {
                    r2 = out;
                }
                up = dirname(&up);
            }
            r = if self.mine_in(&r2, &places) {
                Some(Self::r#true(&r2))
            } else {
                None
            };
        }
        for x in seen {
            st.cache.insert(x, r.clone());
        }
        r
    }

    /// Whether P is inside a repository at all: one `of` answers for, or one that is no project of the person's (in
    /// a hidden folder of the home, in a temporary folder, outside the home and the places). Looked for upwards as
    /// far as the home folder, which is not taken for one, as `of` does not take it, nor is anything above it; from
    /// a folder outside the home, as far as there are folders.
    pub fn inside(&self, p: &str) -> bool {
        if self.of(p).is_some_and(|r| !r.is_empty()) {
            return true;
        }
        let p = std::path::Path::new(p);
        if !p.is_absolute() {
            return false;
        }
        let real =
            |x: &std::path::Path| std::fs::canonicalize(x).unwrap_or_else(|_| x.to_path_buf());
        let (p, home) = (real(p), real(std::path::Path::new(&self.home)));
        p.ancestors()
            .take_while(|d| *d != home)
            .any(|d| d.parent().is_some() && d.join(".git").exists())
    }

    pub fn mine(&self, root: &str) -> bool {
        let places = self.places();
        self.mine_in(root, &places)
    }

    fn mine_in(&self, root: &str, places: &[String]) -> bool {
        let r = realpath(root);
        if r == self.home
            || crate::temp_dirs()
                .iter()
                .any(|t| format!("{r}/").starts_with(t.as_str()))
        {
            return false;
        }
        if format!("{r}/").starts_with(&format!("{}/", self.home)) {
            return !relpath(&r, &self.home)
                .split('/')
                .any(|x| x.starts_with('.'));
        }
        places
            .iter()
            .any(|p| format!("{r}/").starts_with(&format!("{}/", realpath(p))))
    }

    /// The repositories the paths in a text lead to, one for each path. With FOLDER (where the session works): also
    /// the files a step names by a path from there.
    pub fn in_text(&self, text: &str, folder: &str) -> Vec<String> {
        let paths = self.lock().paths.clone();
        let mut out = Vec::new();
        if let Some(paths) = paths {
            for m in paths.find_iter(text).flatten() {
                if let Some(r) = self.of(m.as_str().trim_end_matches(['.', ':'])) {
                    out.push(r);
                }
            }
        }
        if !folder.is_empty() && !text.is_empty() {
            let mut names: Vec<String> = Vec::new();
            if let Ok(Some(c)) = REL.captures(text) {
                names.push(c[1].to_string());
            }
            names.extend(
                PATCH
                    .captures_iter(text)
                    .flatten()
                    .map(|c| c[1].to_string()),
            );
            for name in names {
                if let Some(r) = self.of(&pjoin(folder, &name)) {
                    out.push(r);
                }
            }
        }
        out
    }
}
