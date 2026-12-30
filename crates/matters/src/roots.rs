//! Which repository a path is in, and which project: a repository, or a folder of its own kept without git.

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
    LazyLock::new(|| fre(r"\*\*\* (?:Update|Add|Delete) File: (?![/~])([^\s\\]+)"));
static GITDIR: LazyLock<Regex> = LazyLock::new(|| re(r"^gitdir:\s*(.+)"));
// (a path from where the session works, in a step's words: a name with a slash after it, where a word begins. Not
// what stands inside a longer path, in an address, or after a sign that makes it something else's name)
static RELTOK: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    fre(r#"(?<![\w/~.$@%:+#-])([\w@+][\w.@+-]*)(/[^\s'"`()<>|;&,*?\\$:={}\[\]]*)"#)
});
// (a folder a command goes into: `cd NAME` where a command begins — at the start of what a tool was given, after a
// shell's joining signs, after the opening of `sh -c '…'` or of Codex's `"cmd":"…"`. Not the word in a sentence or in a message. The first
// group says where it began: `(` alone is a subshell, which is left again at its `)`, and what `sh -c` is given is one
// too, to the end of its quotes. The folder: in quotes (it may have spaces), or a bare word)
static CD: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    fre(
        r#"(^\w+\(|\b(?:cmd|command)"?\s*:\s*["'`]|[;&|({\n`]|-l?c["',\s]*["'])[ \t]*cd[ \t]+(?:--[ \t]+)?(?:"([^"\n]*)"|'([^'\n]*)'|([^\s;&|()'"`<>]+))"#,
    )
});
// (a folder named to a program that then works in it: `git -C NAME`, `make -C NAME`. Not `-C` as other programs
// take it: lines of context, columns)
static DASH_C: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    fre(
        r#"(?<![\w./-])(?:git|make|gmake)(?:[ \t]+-[-\w=.:]+)*?[ \t]+-C[ \t]+['"]?([^\s;&|()'"`<>]+)"#,
    )
});
// (Codex's commands: each `"cmd":"…"` of a step, and the folder it is run in, `"workdir":"…"`, beside it)
static RUN: LazyLock<Regex> = LazyLock::new(|| re(r#"\b(?:cmd|command)"?\s*:"#));
static WORKDIR: LazyLock<Regex> =
    LazyLock::new(|| re(r#"\b(?:workdir|cwd)"?\s*:\s*["'`]([^"'`\\]+)["'`]"#));
// (a folder named so can be read from where the command stands: names and dots, nothing that makes it another's)
static FROM_HERE: LazyLock<Regex> = LazyLock::new(|| re(r"^[\w.@+][\w.@+/-]*$"));

/// How many folders of a folder are looked into for a repository (`holds`), and how many of its entries are looked at
/// to find them.
const HELD_MOST: usize = 200;
const HELD_SEEN: usize = 5000;

/// Folders right inside a workspace's folder that are no project of their own by their name: where things are put
/// for a while, built, or handed out. (A project is a thing with a folder of its own that is worked on again.)
pub const NO_PROJECT: [&str; 22] = [
    "tmp",
    "temp",
    "output",
    "outputs",
    "out",
    "dist",
    "build",
    "target",
    "node_modules",
    "logs",
    "log",
    "cache",
    "scratch",
    "scratchpad",
    "backup",
    "backups",
    "archive",
    "archives",
    "downloads",
    "reports",
    "release",
    "releases",
];

/// How much of a step's words is read as a shell reads them: a step is kept shorter than this by far.
const STEP_MOST: usize = 4000;

/// What a step of an agent's says of where it worked (`Roots::step`).
#[derive(Default)]
pub struct Step {
    /// The projects of the files it names, one for each path.
    pub found: Vec<String>,
    /// The projects of the folders it went into (`cd`).
    pub into: Vec<String>,
    /// The folder it began in, and the one the agent's shell stands in after it.
    pub stood: String,
    pub stands: String,
}

struct State {
    cache: HashMap<String, Option<String>>,
    /// (a folder right inside a workspace's folder -> the project it is, kept without git, or none)
    plain: HashMap<String, Option<String>>,
    /// (a path -> whether a folder is there: the names a step's words begin a path with are asked many times)
    dirs: HashMap<String, bool>,
    at: f64,
    places: Option<Vec<String>>,
    paths: Option<fancy_regex::Regex>,
    /// (the folders the record knows projects by, the longest first: `know`)
    known: HashMap<String, Vec<String>>,
    /// (the workspaces' folders that are the home folder itself: nothing right in one is taken for a project)
    homes: Vec<String>,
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
                plain: HashMap::new(),
                dirs: HashMap::new(),
                at: sturnus_base::now(),
                places: None,
                paths: None,
                known: HashMap::new(),
                homes: Vec::new(),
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
            st.homes = places
                .iter()
                .filter(|p| realpath(p) == self.home)
                .cloned()
                .collect();
            st.places = Some(places);
            st.cache.clear();
            st.plain.clear();
            st.dirs.clear();
        }
    }

    /// The folders the record knows projects by (the keys of its repositories' matters). A project is known by its
    /// folder: what was done in it stays its own after the folder was renamed, moved or deleted (`known_gone`).
    pub fn know<'a>(&self, folders: impl IntoIterator<Item = &'a str>) {
        let mut all: Vec<String> = folders
            .into_iter()
            .filter(|f| f.starts_with('/'))
            .map(normpath)
            .collect();
        all.sort();
        all.dedup();
        // (by the folder as the disk tells folders apart: each with the spellings the record has of it)
        let mut known: HashMap<String, Vec<String>> = HashMap::new();
        for k in all {
            known.entry(Self::fold(&k)).or_default().push(k);
        }
        let mut st = self.lock();
        if st.known != known {
            st.known = known;
        }
    }

    /// A path as the disk tells folders apart by it (on a Mac the disk ignores the case of letters).
    fn fold(p: &str) -> String {
        if cfg!(target_os = "macos") {
            p.to_ascii_lowercase()
        } else {
            p.to_string()
        }
    }

    /// The folder as the record knows its project by it: a folder renamed in the case of its letters only, on a
    /// disk that ignores case, is the same folder and the same project, by the spelling the record has (its own
    /// spelling where the record has that one too).
    pub(crate) fn as_known(&self, root: String) -> String {
        if !cfg!(target_os = "macos") {
            return root;
        }
        match self.lock().known.get(&Self::fold(&root)) {
            Some(l) if !l.contains(&root) => l[0].clone(),
            _ => root,
        }
    }

    /// Whether two paths name one folder as they are written (on a Mac the disk ignores case).
    pub(crate) fn same(a: &str, b: &str) -> bool {
        a == b || (cfg!(target_os = "macos") && a.eq_ignore_ascii_case(b))
    }

    /// The project a path was in by the record, where its folder is no longer there: the longest of the folders the
    /// record knows projects by that holds the path, when that folder is gone from the disk and was a place a project
    /// of the person's can be. While the folder is there, the disk says what it is.
    fn known_gone(&self, p: &str) -> Option<String> {
        let (k, places) = {
            let st = self.lock();
            if st.known.is_empty() {
                return None;
            }
            // (the path itself, then each folder above it: the first the record knows is the longest)
            let folded = Self::fold(p);
            let mut cur = folded.as_str();
            let k = loop {
                if let Some(k) = st.known.get(cur).and_then(|l| l.first()) {
                    break k.clone();
                }
                match cur.rfind('/') {
                    Some(i) if i > 0 => cur = &cur[..i],
                    _ => return None,
                }
            };
            (k, st.places.clone().unwrap_or_default())
        };
        (!self.dir_there(&k) && self.mine_in(&k, &places)).then_some(k)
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
        self.fresh(&mut st);
        let p = self.whole(p)?;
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

    /// (what was found is kept for ten minutes: a repository made since, or a folder, is found at the next look)
    fn fresh(&self, st: &mut State) {
        if sturnus_base::now() - st.at > 600.0 {
            st.cache.clear();
            st.plain.clear();
            st.dirs.clear();
            st.at = sturnus_base::now();
        }
    }

    /// A path whole: from the root, `~` read as the home folder, no `.` and `..` left in it. None for one that names
    /// nothing.
    fn whole(&self, p: &str) -> Option<String> {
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
        if p.len() > PATH_BYTES {
            match p.as_bytes()[..=PATH_BYTES].iter().rposition(|b| *b == b'/') {
                Some(i) if i > 0 => Some(p[..i].to_string()),
                _ => None,
            }
        } else {
            Some(p)
        }
    }

    /// Whether P lies under the folder PLACE (and is not it). On a Mac the disk ignores case, and a path may be
    /// written either way.
    pub(crate) fn under(p: &str, place: &str) -> bool {
        let n = place.len();
        p.len() > n
            && p.as_bytes()[n] == b'/'
            && p.is_char_boundary(n)
            && (p[..n] == *place
                || (cfg!(target_os = "macos") && p[..n].eq_ignore_ascii_case(place)))
    }

    /// The project a path is in: its repository (`of`), else the folder right inside a workspace's folder that holds
    /// it — a thing kept without git that has a folder of its own. None for a file right in a workspace's folder; for
    /// a folder that is itself a workspace's, is hidden, is not there, or by its name holds no work of its own
    /// (`NO_PROJECT`); for anything outside the workspaces' folders; and where some folder above has a repository
    /// that `of` does not count (the home folder kept in git, say: git asked in the folder would answer for that one).
    /// And for a folder with a repository inside it, right there or one folder down (`holds`): that one is where
    /// projects are kept (a workspace by another name), not a project. A folder that is given a repository later is the same project: it is known by
    /// its folder.
    pub fn project(&self, p: &str) -> Option<String> {
        if let Some(r) = self.of(p).filter(|r| !r.is_empty()) {
            return Some(self.as_known(r));
        }
        let p = self.whole(p)?;
        // (a project the record knows by a folder that is gone: what was done in it is still its own)
        if let Some(k) = self.known_gone(&p) {
            return Some(k);
        }
        let (places, root) = {
            let mut st = self.lock();
            self.fresh(&mut st);
            let places = st.places.clone().unwrap_or_default();
            // (the innermost workspace's folder that holds it. Not the home folder, where one is a workspace's: what
            // lies right in it is the system's and the person's own, not projects)
            let n = places
                .iter()
                .filter(|pl| Self::under(&p, pl) && !st.homes.contains(pl))
                .map(|pl| pl.len())
                .max()?;
            let name = p[n + 1..].split('/').next().unwrap_or("");
            if name.is_empty()
                || name.starts_with('.')
                || NO_PROJECT.contains(&name.to_lowercase().as_str())
            {
                return None;
            }
            let root = format!("{}/{name}", &p[..n]);
            if let Some(hit) = st.plain.get(&root) {
                return hit.clone();
            }
            (places, root)
        };
        // (the disk is asked with nothing held)
        let found = (|| {
            if places.iter().any(|pl| Self::same(pl, &root))
                || !isdir(&root)
                || !self.mine_in(&root, &places)
            {
                return None;
            }
            // (a link is what it leads to: a folder of a repository is that repository's, anything else is no project
            // by the link's name)
            if std::fs::symlink_metadata(&root).is_ok_and(|m| m.file_type().is_symlink()) {
                return self.of(&realpath(&root)).filter(|r| !r.is_empty());
            }
            let mut up = root.clone();
            while !up.is_empty() && up != "/" {
                if std::path::Path::new(&up).join(".git").exists() {
                    return None;
                }
                up = dirname(&up);
            }
            // (a folder that holds repositories is where projects are kept, not one of them)
            if Self::holds(std::path::Path::new(&root), 2) {
                return None;
            }
            Some(self.as_known(Self::r#true(&root)))
        })();
        self.lock().plain.insert(root, found.clone());
        found
    }

    /// Whether a folder has a repository inside it, DEEP folders down at most: right inside it, or right inside a
    /// folder of its own (`thing-workspace/repos/thing`). Hidden folders and those no work is kept in by their name
    /// are not looked into, nor more than `HELD_MOST` folders of any folder (found among its first `HELD_SEEN`
    /// entries).
    fn holds(dir: &std::path::Path, deep: usize) -> bool {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return false;
        };
        let inside: Vec<std::path::PathBuf> = rd
            .flatten()
            .take(HELD_SEEN)
            .filter(|e| {
                let name = e.file_name().to_string_lossy().to_lowercase();
                !name.starts_with('.')
                    && !NO_PROJECT.contains(&name.as_str())
                    && e.file_type().is_ok_and(|t| t.is_dir())
            })
            .take(HELD_MOST)
            .map(|e| e.path())
            .collect();
        inside.iter().any(|d| d.join(".git").exists())
            || (deep > 1 && inside.iter().any(|d| Self::holds(d, deep - 1)))
    }

    /// Whether P is inside a project or a repository at all: one `project` answers for, or a repository that is no
    /// project of the person's (in a hidden folder of the home, in a temporary folder, outside the home and the
    /// places). Looked for upwards as far as the home folder, which is not taken for one, as `of` does not take it,
    /// nor is anything above it; from a folder outside the home, as far as there are folders.
    pub fn inside(&self, p: &str) -> bool {
        if self.project(p).is_some_and(|r| !r.is_empty()) {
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

    /// Whether a folder is at P (asked of the disk once in ten minutes).
    fn dir_there(&self, p: &str) -> bool {
        let mut st = self.lock();
        self.fresh(&mut st);
        if let Some(hit) = st.dirs.get(p) {
            return *hit;
        }
        let there = isdir(p);
        st.dirs.insert(p.to_string(), there);
        there
    }

    /// The projects the paths in a text lead to, one for each path. With FOLDER (where the session works): also the
    /// files a step names by a path from there — the file tools' and a patch's, and in any step a path that begins
    /// with the name of a folder there (`name/…`, `cd name`, `-C name`): an agent that works from its folder names
    /// its files so, and its project is known by them only.
    pub fn in_text(&self, text: &str, folder: &str) -> Vec<String> {
        self.step(text, folder, folder).found
    }

    /// A step's words read from FROM, where the shell of a session that works in FOLDER stood before it. Claude
    /// Code's shell stays where a command went, as long as that is in the session's folder, and is put back there
    /// from anywhere else; Codex says beside each command where it runs.
    pub fn step(&self, text: &str, folder: &str, from: &str) -> Step {
        let paths = self.lock().paths.clone();
        let mut out = Vec::new();
        let mut into: Vec<String> = Vec::new();
        let (mut stood, mut stands) = (from.to_string(), from.to_string());
        if let Some(paths) = paths {
            for m in paths.find_iter(text).flatten() {
                if let Some(r) = self.project(m.as_str().trim_end_matches(['.', ':'])) {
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
            // (a path the file tools named is found by the words below as well: counted once)
            let mut told: std::collections::HashSet<String> = std::collections::HashSet::new();
            for name in names {
                let whole = normpath(&pjoin(folder, &name));
                if told.insert(whole.clone())
                    && let Some(r) = self.project(&whole)
                {
                    out.push(r);
                }
            }
            // (the step's words, read as a shell reads them, command after command: a path is from where the
            // command stands. That is the session's folder, until a command goes into another (`cd NAME`, `cd
            // /whole/path`): what follows is from there, to the end of the step or of the subshell. Gone to a
            // folder that cannot be told (`cd "$X"`), or to one outside the workspaces' folders, what follows by a
            // path from there is not read. A folder named to git or make (`-C NAME`) is where that one command
            // works)
            let inside = {
                let st = self.lock();
                let places: Vec<String> = st
                    .places
                    .iter()
                    .flatten()
                    .filter(|pl| !st.homes.contains(pl))
                    .cloned()
                    .collect();
                move |p: &str| {
                    places
                        .iter()
                        .any(|pl| Self::same(p, pl) || Self::under(p, pl))
                }
            };
            enum At {
                Run(Option<String>),
                Cd(String, Option<char>),
                DashC(String),
                Path(String),
            }
            let text = match text.char_indices().nth(STEP_MOST) {
                Some((i, _)) => &text[..i],
                None => text,
            };
            let shell = text.starts_with("Bash(");
            let mut evs: Vec<(usize, usize, At)> = Vec::new();
            for c in CD.captures_iter(text).flatten() {
                let (Some(m), Some(pre)) = (c.get(0), c.get(1)) else {
                    continue;
                };
                let Some(target) = c.get(2).or_else(|| c.get(3)).or_else(|| c.get(4)) else {
                    continue;
                };
                // (what ends the shell that goes there, where it is not the step's own. In a step of Codex's the quotes
                // are those of the text its command stands in, and each command begins anew)
                let ends = match pre.as_str() {
                    "(" => Some(')'),
                    p if shell => p.chars().last().filter(|q| matches!(q, '"' | '\'' | '`')),
                    _ => None,
                };
                evs.push((m.start(), m.end(), At::Cd(target.as_str().into(), ends)));
            }
            for c in DASH_C.captures_iter(text).flatten() {
                if let Some(m) = c.get(0) {
                    evs.push((m.start(), m.end(), At::DashC(c[1].to_string())));
                }
            }
            for c in RELTOK.captures_iter(text).flatten() {
                if let Some(m) = c.get(0) {
                    let path = format!("{}{}", &c[1], c[2].trim_end_matches(['.', ':']));
                    evs.push((m.start(), m.end(), At::Path(path)));
                }
            }
            // (a folder that is there; or one that is gone and that the record knows a project by. Not below a
            // project that is itself gone and the session stands in: nothing there can be asked of the disk, and
            // every `a/b` in its steps would read as a file of it)
            let there = |d: &str| {
                self.dir_there(d)
                    || self
                        .known_gone(d)
                        .is_some_and(|k| !(Self::same(folder, &k) || Self::under(folder, &k)))
            };
            let from_here = |t: &str| FROM_HERE.is_match(t.trim_end_matches('/'));
            // (where a step may lead and still be read: a workspace's folder, or the session's own folder and what
            // is below it — not where that is the home folder itself. Nothing else is asked of the disk because of a
            // path from where a command stands: the person's own folders are not the deck's to look into)
            let own = normpath(folder);
            let owned = !Self::same(&own, &self.home);
            let near =
                |p: &str| inside(p) || (owned && (Self::same(p, &own) || Self::under(p, &own)));
            let mut base: Option<String> = Some(normpath(from));
            // (each command of a step of Codex's begins in the folder said beside it, else in the session's)
            let runs: Vec<usize> = RUN.find_iter(text).map(|m| m.start()).collect();
            for (i, at) in runs.iter().enumerate() {
                let from = if i == 0 { 0 } else { *at };
                let to = runs.get(i + 1).copied().unwrap_or(text.len());
                if let Some(d) = WORKDIR.captures(&text[from..to]) {
                    let dir = if d[1].starts_with(['/', '~']) {
                        self.whole(&d[1])
                    } else {
                        Some(normpath(&pjoin(&own, &d[1])))
                    };
                    evs.push((*at, *at, At::Run(dir.filter(|d| near(d)))));
                    if i == 0 {
                        base = evs.last().and_then(|e| match &e.2 {
                            At::Run(d) => d.clone(),
                            _ => None,
                        });
                    }
                } else if i > 0 {
                    evs.push((*at, *at, At::Run(Some(own.clone()))));
                }
            }
            evs.sort_by_key(|e| (e.0, matches!(e.2, At::Path(_))));
            stood = base.clone().unwrap_or_default();
            // (a name read from where the command stands; where that is only carried over from the steps before, and
            // the name is in the session's folder alone, from there: a command that failed, or was not seen whole,
            // leaves the shell elsewhere than was read)
            let carried = normpath(from);
            let from_base = |b: &str, went: bool, name: &str, first: &str| {
                let at = |d: &str| (normpath(&pjoin(d, name)), normpath(&pjoin(d, first)));
                let (here, home) = (at(b), at(&own));
                if !went && b != own && b == carried && !there(&here.1) && there(&home.1) {
                    home
                } else {
                    here
                }
            };
            // (subshells gone into: where each ends, and where the command stood before it)
            let mut back: Vec<(usize, Option<String>)> = Vec::new();
            // (to where the words are a folder gone into or named, or a command that works in a named folder)
            let (mut named_to, mut other_to) = (0usize, 0usize);
            let mut found: Vec<String> = Vec::new();
            let mut went = false;
            for (start, end, ev) in evs {
                while back.last().is_some_and(|b| start >= b.0) {
                    base = back.pop().and_then(|b| b.1);
                }
                match ev {
                    At::Run(dir) => {
                        back.clear();
                        base = dir;
                    }
                    At::Cd(target, sub) => {
                        let was = base.clone();
                        // (by its whole path: counted where whole paths are, above; here only where it leads)
                        let whole = target.starts_with(['/', '~']);
                        base = if whole {
                            self.whole(&target)
                        } else {
                            match &was {
                                Some(b) if from_here(&target) => {
                                    Some(from_base(b, went, &target, &target).0)
                                }
                                _ => None,
                            }
                        }
                        .filter(|p| near(p));
                        if let Some(sign) = sub {
                            let close = text[end..].find(sign).map_or(text.len(), |i| end + i);
                            back.push((close, was));
                        }
                        named_to = named_to.max(end);
                        went = true;
                        if let Some(b) = base.as_ref().filter(|b| there(b)) {
                            into.extend(self.project(b));
                            if !whole {
                                found.push(b.clone());
                            }
                        }
                    }
                    At::DashC(target) => {
                        named_to = named_to.max(end);
                        other_to = text[end..]
                            .find([';', '&', '|', '\n'])
                            .map_or(text.len(), |i| end + i);
                        if let Some(b) = &base
                            && from_here(&target)
                        {
                            let dir = normpath(&pjoin(b, &target));
                            if near(&dir) && there(&dir) {
                                found.push(dir);
                            }
                        }
                    }
                    At::Path(path) => {
                        if start < named_to || start < other_to {
                            continue;
                        }
                        let first = path.split('/').next().unwrap_or("");
                        if let Some(b) = &base
                            && !first.is_empty()
                        {
                            let (whole, top) = from_base(b, went, &path, first);
                            if near(&whole) && there(&top) {
                                found.push(whole);
                            }
                        }
                    }
                }
            }
            // (subshells that end with the step are left again)
            if let Some((_, was)) = back.into_iter().next() {
                base = was;
            }
            if shell {
                stands = base
                    .filter(|b| owned && (Self::same(b, &own) || Self::under(b, &own)))
                    .unwrap_or_else(|| own.clone());
            }
            for whole in found {
                if told.insert(whole.clone())
                    && let Some(r) = self.project(&whole)
                {
                    out.push(r);
                }
            }
        }
        Step {
            found: out,
            into,
            stood,
            stands,
        }
    }

    /// The projects a step changed something in, each once: those the PATHS are in that it changed
    /// (`sturnus_transcripts::made`). One that is no whole path is from FROM, where its shell stood in a session that
    /// works in FOLDER. Of the disk only the home folder and the workspaces' folders are asked, as for a path in the
    /// step's words.
    pub fn changed(&self, paths: &[String], folder: &str, from: &str) -> Vec<String> {
        let places = self.places();
        let mine = |p: &str| {
            let mut all = places.iter().chain([&self.home]);
            all.any(|d| Self::same(p, d) || Self::under(p, d))
        };
        let mut out: Vec<String> = Vec::new();
        for p in paths {
            let whole = if p.starts_with(['/', '~']) {
                self.whole(p)
            } else {
                // (where a command before it failed, or was not seen whole, the shell stands elsewhere than was read:
                // a folder that is not there, and is in the session's own folder, is that one)
                let first = p.split('/').next().unwrap_or("");
                let there = |d: &str| self.dir_there(&normpath(&pjoin(d, first)));
                let lost = !there(from) && there(folder);
                Some(normpath(&pjoin(if lost { folder } else { from }, p)))
            };
            if let Some(r) = whole.filter(|p| mine(p)).and_then(|p| self.project(&p))
                && !out.contains(&r)
            {
                out.push(r);
            }
        }
        out
    }
}
