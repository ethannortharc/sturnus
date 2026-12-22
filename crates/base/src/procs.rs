//! Processes: what one is called, who started it, its command line, environment, folder and open files. `/proc` on
//! Linux; libproc and sysctl on macOS (where one's own processes are readable). A port of amail's helpers, with the
//! same names and results; and from it, what the hooks ask of the process chain: which agent this runs under, whether
//! that agent has a window of its own, and the pane in this process's environment.

use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

pub use crate::alive;

/// Whether this is macOS (libproc), else Linux (`/proc`).
pub const MAC: bool = cfg!(target_os = "macos");

/// Linux: when the machine started, in seconds since the epoch (`btime` of /proc/stat). 0 where there is none.
pub static BOOT: LazyLock<f64> = LazyLock::new(|| linux::boot(Path::new("/proc")).unwrap_or(0.0));

/// Linux: clock ticks a second, the unit of a process's start time in /proc.
pub static TICK: LazyLock<i64> = LazyLock::new(|| {
    // SAFETY: sysconf only reads a value.
    let t = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    if t > 0 { t as i64 } else { 100 }
});

// ---------- a stand-in for the process chain: amail's selftest puts its own in place, as the Python's did ----------

type ArgsFn = Box<dyn Fn(i64) -> Option<Vec<String>>>;

struct Fake {
    ancestors: Option<Vec<(i64, String)>>,
    args: Option<ArgsFn>,
}

thread_local! {
    static FAKE: std::cell::RefCell<Option<std::rc::Rc<Fake>>> = const { std::cell::RefCell::new(None) };
}

/// For a test of this thread only: `ancestors()` answers ANCESTORS whatever it is asked, and `proc_args` asks ARGS.
/// `None` for both puts the real ones back.
#[doc(hidden)]
pub fn fake(ancestors: Option<Vec<(i64, String)>>, args: Option<ArgsFn>) {
    FAKE.with(|f| {
        *f.borrow_mut() = if ancestors.is_none() && args.is_none() {
            None
        } else {
            Some(std::rc::Rc::new(Fake { ancestors, args }))
        }
    });
}

fn faked() -> Option<std::rc::Rc<Fake>> {
    FAKE.with(|f| f.borrow().clone())
}

// ---------- the chain ----------

/// (pid, command name) of each ancestor, nearest first (of PID, else of this process's parent).
pub fn ancestors(pid: Option<i64>) -> Vec<(i64, String)> {
    if let Some(f) = faked()
        && let Some(a) = &f.ancestors
    {
        return a.clone();
    }
    // SAFETY: getppid cannot fail.
    let mut pid = pid
        .filter(|&p| p != 0)
        .unwrap_or_else(|| unsafe { libc::getppid() } as i64);
    let mut out = Vec::new();
    while pid > 1 && out.len() < 30 {
        let Some(p) = proc(pid) else { break };
        out.push((pid, p.0));
        pid = p.1;
    }
    out
}

pub fn pids() -> Vec<i64> {
    #[cfg(target_os = "macos")]
    {
        mac::pids()
    }
    #[cfg(not(target_os = "macos"))]
    {
        linux::pids(Path::new("/proc"))
    }
}

/// (command name, parent pid, start time) of a process, or None (on macOS another user's has start time 0).
pub fn proc(pid: i64) -> Option<(String, i64, f64)> {
    #[cfg(target_os = "macos")]
    {
        mac::proc(pid)
    }
    #[cfg(not(target_os = "macos"))]
    {
        linux::proc(Path::new("/proc"), pid, *BOOT, *TICK)
    }
}

/// Whether a process is in the front of its terminal: what is typed there goes to it (one put aside with Ctrl+Z still
/// runs, and a shell reads the keys). None: it has no terminal, or that cannot be read.
pub fn in_front(pid: i64) -> Option<bool> {
    #[cfg(target_os = "macos")]
    {
        mac::in_front(pid)
    }
    #[cfg(not(target_os = "macos"))]
    {
        linux::in_front(Path::new("/proc"), pid)
    }
}

/// A process's command line, or None when it cannot be read.
pub fn proc_args(pid: i64) -> Option<Vec<String>> {
    if let Some(f) = faked()
        && let Some(a) = &f.args
    {
        return a(pid);
    }
    #[cfg(target_os = "macos")]
    {
        mac::procargs(pid).0
    }
    #[cfg(not(target_os = "macos"))]
    {
        linux::proc_args(Path::new("/proc"), pid)
    }
}

/// A process's environment as it started (empty when it cannot be read).
pub fn proc_env(pid: i64) -> HashMap<String, String> {
    #[cfg(target_os = "macos")]
    {
        mac::procargs(pid).1
    }
    #[cfg(not(target_os = "macos"))]
    {
        linux::proc_env(Path::new("/proc"), pid)
    }
}

pub fn proc_cwd(pid: i64) -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        mac::proc_cwd(pid)
    }
    #[cfg(not(target_os = "macos"))]
    {
        linux::proc_cwd(Path::new("/proc"), pid)
    }
}

pub fn proc_exe(pid: i64) -> String {
    #[cfg(target_os = "macos")]
    {
        mac::proc_exe(pid)
    }
    #[cfg(not(target_os = "macos"))]
    {
        linux::proc_exe(Path::new("/proc"), pid)
    }
}

/// The paths of the files a process holds open.
pub fn proc_files(pid: i64) -> Vec<String> {
    #[cfg(target_os = "macos")]
    {
        mac::proc_files(pid)
    }
    #[cfg(not(target_os = "macos"))]
    {
        linux::proc_files(Path::new("/proc"), pid)
    }
}

/// How many files a process holds open, or None.
pub fn proc_nfiles(pid: i64) -> Option<i64> {
    #[cfg(target_os = "macos")]
    {
        mac::proc_nfiles(pid)
    }
    #[cfg(not(target_os = "macos"))]
    {
        linux::proc_nfiles(Path::new("/proc"), pid)
    }
}

/// How many files a process may hold open (its soft limit), or None where another process's limit cannot be read
/// (macOS).
pub fn proc_nofile(pid: i64) -> Option<i64> {
    if MAC {
        return None;
    }
    linux::proc_nofile(Path::new("/proc"), pid)
}

// ---------- which agent, and how it runs ----------

/// Whether a process is an agent's (an agent the board does not know, a window opened before the hooks): by its
/// command name and line.
pub fn is_agent(pid: i64, comm: &str) -> bool {
    proc_args(pid).is_some_and(|args| agent_line(comm, &args))
}

/// Whether a command name and line are an agent's: Claude Code's and Codex's by their name (Codex's shared service
/// aside), Cursor's by its line (it runs as node; the editor's worker aside).
pub fn agent_line(comm: &str, args: &[String]) -> bool {
    ((comm == "claude" || comm == "codex") && !args.iter().any(|x| x.contains("app-server")))
        || (!args.is_empty()
            && (args[0].ends_with("/agent") || args[0].ends_with("cursor-agent"))
            && !args.iter().any(|x| x == "worker"))
}

/// Whether a command name and line are of a process whose children an agent started: an agent's (`agent_line`),
/// and also Codex's shared service (the commands its threads run are its children) and Cursor's worker. Claude Code
/// and Codex by their name alone: a line that cannot be read is theirs all the same.
pub fn starter_line(comm: &str, args: &[String]) -> bool {
    comm == "claude"
        || comm == "codex"
        || args
            .first()
            .is_some_and(|a| a.ends_with("/agent") || a.ends_with("cursor-agent"))
}

/// Whether the agent whose process is PID runs under another agent: a process above it is one an agent starts
/// things from (`starter_line`). Such a run was started by that agent (`claude -p` from a session's shell or from a
/// command of a Codex thread, `codex exec` for a review, a script that calls one, a `cursor-agent --version`), and
/// what its environment names it inherited from it: the mailbox name (`AMAIL_NAME`), the pane, the deck's marks
/// (`STURNUS_NEW`, `STURNUS_SESSION`) are the starter's, never its own. (Until 0.49.0 such a run went by its
/// starter's name and wrote into its entry on the board, and one seen as a window took the mark the deck had issued
/// for its starter: a session at work in Claude Code was shown as stopped, then continued as a Cursor session.)
pub fn under_agent(pid: i64) -> bool {
    under_in(&ancestors(Some(pid)), pid, &proc_args)
}

/// `under_agent` over a chain of processes (nearest first, PID itself among them or not) and what gives a process's
/// command line. What stands right above Claude Code or Codex under the very same command name is its own launcher
/// and no other agent: a script called `claude` that sets things up and runs it (on Linux a script's command name is
/// its own name), Codex's service under its keeper. An agent started from another's command has a shell between.
pub fn under_in(
    chain: &[(i64, String)],
    pid: i64,
    args: &dyn Fn(i64) -> Option<Vec<String>>,
) -> bool {
    let own = chain.iter().find(|(p, _)| *p == pid).map(|x| x.1.as_str());
    let mut rest = above(chain, pid);
    if let Some(own) = own.filter(|c| matches!(*c, "claude" | "codex")) {
        while rest.first().is_some_and(|(_, c)| c == own) {
            rest = &rest[1..];
        }
    }
    rest.iter()
        .any(|(p, comm)| starter_line(comm, &args(*p).unwrap_or_default()))
}

/// Of a chain of processes, nearest first, what is above PID (a chain that does not hold it is all above it: a
/// test's stand-in gives the chain of the process asking).
pub fn above(chain: &[(i64, String)], pid: i64) -> &[(i64, String)] {
    match chain.iter().position(|(p, _)| *p == pid) {
        Some(i) => &chain[i + 1..],
        None => chain,
    }
}

/// The agent this process runs under: the nearest ancestor of its kind (None for a kind that is not an agent's).
pub fn agent_pid(kind: &str) -> Option<i64> {
    let up = ancestors(None);
    if kind == "cursor" {
        // (its CLI runs as node, its command name "MainThread" on Linux: known by its command line)
        let hit = up
            .iter()
            .find(|(pid, name)| name != "claude" && name != "codex" && is_agent(*pid, name))
            .map(|x| x.0);
        if hit.is_some() {
            return hit;
        }
    }
    let want: &[&str] = match kind {
        "claude" => &["claude"],
        "codex" => &["codex"],
        "cursor" => &["cursor-agent", "agent", "node"],
        _ => return None,
    };
    up.iter()
        .find(|(_, name)| want.contains(&name.as_str()))
        .map(|x| x.0)
}

/// The session that started this one (a Claude Code running `codex exec` for a review, say): the nearest process
/// above PID that is another session's (BY_PID: the sessions known, by their pid as a string), else the nearest agent
/// process the board does not know (its name None).
pub fn parent_of(
    pid: Option<i64>,
    by_pid: &HashMap<String, String>,
) -> Option<(i64, Option<String>)> {
    let pid = pid.filter(|&p| p != 0)?;
    for (p, comm) in ancestors(Some(pid)).into_iter().skip(1) {
        if let Some(n) = by_pid.get(&p.to_string()) {
            return Some((p, Some(n.clone())));
        }
        if is_agent(p, &comm) {
            // (an agent the board does not know, a window opened before the hooks: by its process)
            return Some((p, None));
        }
    }
    None
}

/// Whether this runs under Codex's shared service (its app-server), which runs every thread of every window, their
/// hooks and their commands too. Its environment is that of whoever started it first, so a name in it says nothing
/// of this thread.
pub fn codex_shared() -> bool {
    let Some(pid) = ancestors(None)
        .into_iter()
        .find(|(_, n)| n == "codex")
        .map(|x| x.0)
    else {
        return false;
    };
    pid != 0
        && proc_args(pid)
            .unwrap_or_default()
            .iter()
            .skip(1)
            .any(|x| x == "app-server")
}

/// The words on a command line that make a run one with no window of its own.
pub fn headless_words(kind: &str) -> Option<&'static [&'static str]> {
    match kind {
        "claude" | "cursor" => Some(&["-p", "--print"]),
        "codex" => Some(&["exec", "e", "review"]),
        _ => None,
    }
}

/// A run with no window of its own (claude -p, codex exec, cursor-agent -p): another session or a script started
/// it, and the pane in its environment is that one's.
pub fn headless(kind: &str, pid: Option<i64>) -> bool {
    pid.filter(|&p| p != 0)
        .and_then(proc_args)
        .is_some_and(|args| headless_line(kind, &args))
}

/// Whether a command line of an agent of KIND is a run with no window of its own (see `headless`).
pub fn headless_line(kind: &str, args: &[String]) -> bool {
    let words = headless_words(kind).unwrap_or(&[]);
    args.iter().skip(1).any(|x| words.contains(&x.as_str()))
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

/// The pane in this process's environment, as the board keeps it (the innermost multiplexer: tmux run in a Zellij
/// pane is tmux's).
pub fn env_pane() -> serde_json::Map<String, serde_json::Value> {
    use serde_json::{Value, json};
    let mut out = serde_json::Map::new();
    if let (Some(pane), Some(tmux)) = (env("TMUX_PANE"), env("TMUX")) {
        let sock = tmux.split(',').next().unwrap_or("").to_string();
        out.insert("tmux".into(), json!({"sock": sock, "pane": pane}));
    } else if let Some(pane) = env("ZELLIJ_PANE_ID") {
        let session = std::env::var("ZELLIJ_SESSION_NAME")
            .map(Value::String)
            .unwrap_or(Value::Null);
        out.insert("zellij".into(), json!({"session": session, "pane": pane}));
    }
    out
}

// ---------- macOS: libproc and sysctl ----------

#[cfg(target_os = "macos")]
mod mac {
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::sync::OnceLock;

    fn cstr(b: &[u8]) -> &[u8] {
        b.split(|&c| c == 0).next().unwrap_or(&[])
    }

    fn text(b: &[u8]) -> String {
        String::from_utf8_lossy(b).into_owned()
    }

    fn u32_at(b: &[u8], at: usize) -> u32 {
        u32::from_ne_bytes(b[at..at + 4].try_into().unwrap())
    }

    fn pid32(pid: i64) -> Option<libc::c_int> {
        libc::c_int::try_from(pid).ok()
    }

    pub fn pids() -> Vec<i64> {
        // SAFETY: a null buffer asks only for the count; the second call writes at most the buffer's size in bytes.
        unsafe {
            let n = libc::proc_listallpids(std::ptr::null_mut(), 0);
            let cap = n.max(0) as usize + 256;
            let mut buf = vec![0 as libc::c_int; cap];
            let n = libc::proc_listallpids(
                buf.as_mut_ptr() as *mut c_void,
                (cap * std::mem::size_of::<libc::c_int>()) as libc::c_int,
            );
            buf[..(n.max(0) as usize).min(cap)]
                .iter()
                .filter(|&&p| p > 0)
                .map(|&p| p as i64)
                .collect()
        }
    }

    pub fn proc(pid: i64) -> Option<(String, i64, f64)> {
        let p = pid32(pid)?;
        let mut b = [0u8; 136]; // (struct proc_bsdinfo)
        // SAFETY: each call writes at most the size it is given into a buffer at least that big.
        unsafe {
            // (PROC_PIDTBSDINFO: one's own processes only)
            if libc::proc_pidinfo(p, 3, 0, b.as_mut_ptr() as *mut c_void, 136) != 136 {
                // (another user's, like the root `login` between a terminal app and its shell: struct
                // proc_bsdshortinfo has its name and parent, so a chain of ancestors goes on through it)
                if libc::proc_pidinfo(p, 13, 0, b.as_mut_ptr() as *mut c_void, 64) != 64 {
                    // (PROC_PIDT_SHORTBSDINFO)
                    return None;
                }
                return Some((text(cstr(&b[16..32])), u32_at(&b, 4) as i64, 0.0));
            }
        }
        let name = cstr(&b[64..96]);
        let mut name = text(if name.is_empty() {
            cstr(&b[48..64])
        } else {
            name
        }); // (pbi_name, else pbi_comm)
        if !name.is_empty() && name.chars().all(|c| c.is_ascii_digit() || c == '.') {
            // (Claude Code runs from a file named by its version: the name it was started by)
            let first = procargs(pid)
                .0
                .and_then(|a| a.into_iter().next())
                .unwrap_or(name.clone());
            name = first.rsplit('/').next().unwrap_or("").to_string();
        }
        let sec = u64::from_ne_bytes(b[120..128].try_into().unwrap());
        let usec = u64::from_ne_bytes(b[128..136].try_into().unwrap());
        Some((name, u32_at(&b, 16) as i64, sec as f64 + usec as f64 / 1e6))
    }

    pub fn in_front(pid: i64) -> Option<bool> {
        let p = pid32(pid)?;
        let mut b = [0u8; 136]; // (struct proc_bsdinfo: pbi_pgid at 100, e_tpgid at 112)
        // SAFETY: the call writes at most the size it is given into a buffer that big.
        let n = unsafe { libc::proc_pidinfo(p, 3, 0, b.as_mut_ptr() as *mut c_void, 136) };
        let (own, front) = (u32_at(&b, 100), u32_at(&b, 112));
        (n == 136 && front != 0 && front != u32::MAX).then_some(own == front)
    }

    fn argmax() -> usize {
        static ARGMAX: OnceLock<usize> = OnceLock::new();
        *ARGMAX.get_or_init(|| {
            let mut v: libc::c_int = 0;
            let mut n: libc::size_t = 4;
            let mut mib = [1, 8]; // (KERN_ARGMAX)
            // SAFETY: sysctl writes at most n bytes into v.
            unsafe {
                libc::sysctl(
                    mib.as_mut_ptr(),
                    2,
                    &mut v as *mut _ as *mut c_void,
                    &mut n,
                    std::ptr::null_mut(),
                    0,
                );
            }
            if v > 0 { v as usize } else { 1 << 20 }
        })
    }

    /// A process's (arguments, environment), from KERN_PROCARGS2: argc, the executable's path, padding, the
    /// arguments, the environment, then an empty string.
    pub fn procargs(pid: i64) -> (Option<Vec<String>>, HashMap<String, String>) {
        let none = (None, HashMap::new());
        let Some(p) = pid32(pid) else { return none };
        let mut b = vec![0u8; argmax()];
        let mut n: libc::size_t = b.len();
        let mut mib = [1, 49, p]; // (KERN_PROCARGS2)
        // SAFETY: sysctl writes at most n bytes into b, and sets n to what it wrote.
        let r = unsafe {
            libc::sysctl(
                mib.as_mut_ptr(),
                3,
                b.as_mut_ptr() as *mut c_void,
                &mut n,
                std::ptr::null_mut(),
                0,
            )
        };
        if r != 0 || n < 4 {
            return none;
        }
        let raw = &b[..n.min(b.len())];
        let Some(end) = raw[4..].iter().position(|&c| c == 0).map(|i| i + 4) else {
            return none;
        };
        // (the arguments start where the path's NUL is padded to 8 bytes: skipping every NUL would also skip an empty argv[0])
        let start = (4 + ((end - 3 + 7) & !7)).min(raw.len());
        let parts: Vec<&[u8]> = raw[start..].split(|&c| c == 0).collect();
        let argc =
            (i32::from_ne_bytes(raw[0..4].try_into().unwrap()).max(0) as usize).min(parts.len());
        let mut env = HashMap::new();
        for x in &parts[argc..] {
            if x.is_empty() {
                break;
            }
            let s = String::from_utf8_lossy(x);
            if let Some((k, v)) = s.split_once('=') {
                env.insert(k.to_string(), v.to_string());
            }
        }
        let args = parts[..argc]
            .iter()
            .filter(|x| !x.is_empty())
            .map(|x| text(x))
            .collect();
        (Some(args), env)
    }

    pub fn proc_cwd(pid: i64) -> Option<String> {
        let p = pid32(pid)?;
        let mut b = vec![0u8; 2352]; // (struct proc_vnodepathinfo: its pvi_cdir's path)
        // SAFETY: proc_pidinfo writes at most 2352 bytes.
        if unsafe { libc::proc_pidinfo(p, 9, 0, b.as_mut_ptr() as *mut c_void, 2352) } != 2352 {
            return None; // (PROC_PIDVNODEPATHINFO)
        }
        Some(text(cstr(&b[152..1176]))).filter(|s| !s.is_empty())
    }

    pub fn proc_exe(pid: i64) -> String {
        let Some(p) = pid32(pid) else {
            return String::new();
        };
        let mut b = vec![0u8; 4096];
        // SAFETY: proc_pidpath writes at most 4096 bytes.
        let n = unsafe { libc::proc_pidpath(p, b.as_mut_ptr() as *mut c_void, 4096) };
        if n > 0 {
            text(&b[..(n as usize).min(4096)])
        } else {
            String::new()
        }
    }

    fn fds(p: libc::c_int) -> Option<Vec<u8>> {
        // SAFETY: a null buffer asks for the room needed; the second call writes at most n bytes.
        unsafe {
            let n = libc::proc_pidinfo(p, 1, 0, std::ptr::null_mut(), 0); // (PROC_PIDLISTFDS, first for the room it needs)
            if n <= 0 {
                return None;
            }
            let mut b = vec![0u8; n as usize];
            let n = libc::proc_pidinfo(p, 1, 0, b.as_mut_ptr() as *mut c_void, n);
            b.truncate(n.max(0) as usize);
            Some(b)
        }
    }

    pub fn proc_files(pid: i64) -> Vec<String> {
        let mut out = Vec::new();
        let Some(p) = pid32(pid) else { return out };
        let Some(b) = fds(p) else { return out };
        let mut v = vec![0u8; 1200]; // (struct vnode_fdinfowithpath: its pvip's path)
        let mut at = 0;
        while at + 8 <= b.len() {
            let fd = i32::from_ne_bytes(b[at..at + 4].try_into().unwrap());
            let kind = u32_at(&b, at + 4);
            // SAFETY: proc_pidfdinfo writes at most 1200 bytes.
            if kind == 1
                && unsafe { libc::proc_pidfdinfo(p, fd, 2, v.as_mut_ptr() as *mut c_void, 1200) }
                    == 1200
            {
                // (a vnode, PROC_PIDFDVNODEPATHINFO)
                out.push(text(cstr(&v[176..1200])));
            }
            at += 8;
        }
        out
    }

    pub fn proc_nfiles(pid: i64) -> Option<i64> {
        // (PROC_PIDLISTFDS: the room first, then the struct proc_fdinfo of each)
        let b = fds(pid32(pid)?)?;
        if b.is_empty() {
            None
        } else {
            Some(b.len() as i64 / 8)
        }
    }
}

// ---------- Linux: /proc (ROOT, so that it can be tried on a made-up one) ----------

#[cfg_attr(target_os = "macos", allow(dead_code))]
mod linux {
    use std::collections::HashMap;
    use std::path::Path;

    pub fn boot(root: &Path) -> Option<f64> {
        let s = std::fs::read_to_string(root.join("stat")).ok()?;
        s.lines()
            .find(|l| l.starts_with("btime"))
            .and_then(|l| l.split_whitespace().nth(1)?.parse().ok())
    }

    pub fn pids(root: &Path) -> Vec<i64> {
        let Ok(rd) = std::fs::read_dir(root) else {
            return Vec::new();
        };
        rd.flatten()
            .filter_map(|e| {
                let n = e.file_name().into_string().ok()?;
                if !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()) {
                    n.parse().ok()
                } else {
                    None
                }
            })
            .collect()
    }

    pub fn proc(root: &Path, pid: i64, boot: f64, tick: i64) -> Option<(String, i64, f64)> {
        let b = std::fs::read(root.join(pid.to_string()).join("stat")).ok()?;
        let s = String::from_utf8(b).ok()?;
        let close = s.rfind(')')?;
        let open = s.find('(')?;
        let r: Vec<&str> = s.get(close + 2..)?.split_whitespace().collect();
        let name = s.get(open + 1..close).unwrap_or("").to_string();
        let ppid: i64 = r.get(1)?.parse().ok()?;
        let start: i64 = r.get(19)?.parse().ok()?;
        Some((name, ppid, boot + start as f64 / tick as f64))
    }

    pub fn in_front(root: &Path, pid: i64) -> Option<bool> {
        let s = std::fs::read_to_string(root.join(pid.to_string()).join("stat")).ok()?;
        // (after the name: state, parent, process group, session, terminal, the group in that terminal's front)
        let r: Vec<&str> = s.get(s.rfind(')')? + 2..)?.split_whitespace().collect();
        let front: i64 = r.get(5)?.parse().ok()?;
        (front > 0).then_some(r.get(2)?.parse() == Ok(front))
    }

    pub fn proc_args(root: &Path, pid: i64) -> Option<Vec<String>> {
        let b = std::fs::read(root.join(pid.to_string()).join("cmdline")).ok()?;
        Some(
            b.split(|&c| c == 0)
                .filter(|a| !a.is_empty())
                .map(|a| String::from_utf8_lossy(a).into_owned())
                .collect(),
        )
    }

    pub fn proc_env(root: &Path, pid: i64) -> HashMap<String, String> {
        let Ok(b) = std::fs::read(root.join(pid.to_string()).join("environ")) else {
            return HashMap::new();
        };
        b.split(|&c| c == 0)
            .filter(|x| x.contains(&b'='))
            .filter_map(|x| {
                let s = String::from_utf8_lossy(x);
                let (k, v) = s.split_once('=')?;
                Some((k.to_string(), v.to_string()))
            })
            .collect()
    }

    fn link(p: &Path) -> Option<String> {
        std::fs::read_link(p)
            .ok()
            .map(|t| t.to_string_lossy().into_owned())
    }

    pub fn proc_cwd(root: &Path, pid: i64) -> Option<String> {
        link(&root.join(pid.to_string()).join("cwd"))
    }

    pub fn proc_exe(root: &Path, pid: i64) -> String {
        link(&root.join(pid.to_string()).join("exe")).unwrap_or_default()
    }

    pub fn proc_files(root: &Path, pid: i64) -> Vec<String> {
        let d = root.join(pid.to_string()).join("fd");
        let Ok(rd) = std::fs::read_dir(&d) else {
            return Vec::new();
        };
        rd.flatten().filter_map(|e| link(&e.path())).collect()
    }

    pub fn proc_nfiles(root: &Path, pid: i64) -> Option<i64> {
        Some(
            std::fs::read_dir(root.join(pid.to_string()).join("fd"))
                .ok()?
                .count() as i64,
        )
    }

    pub fn proc_nofile(root: &Path, pid: i64) -> Option<i64> {
        let s = std::fs::read_to_string(root.join(pid.to_string()).join("limits")).ok()?;
        let v = s
            .lines()
            .find(|l| l.starts_with("Max open files"))?
            .split_whitespace()
            .nth(3)?;
        if v == "unlimited" {
            Some(1 << 30)
        } else {
            v.parse().ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A process as a test says it: its number, its command name, its command line.
    type Said<'a> = (i64, &'a str, &'a [&'a str]);
    /// A chain of processes, nearest first, and each one's command line.
    type Chain = (Vec<(i64, String)>, HashMap<i64, Vec<String>>);

    /// A chain of processes, nearest first, each with its command line.
    fn chain(of: &[Said]) -> Chain {
        (
            of.iter().map(|(p, c, _)| (*p, c.to_string())).collect(),
            of.iter()
                .map(|(p, _, a)| (*p, a.iter().map(|x| x.to_string()).collect()))
                .collect(),
        )
    }

    #[test]
    fn what_an_agent_starts_is_under_it_and_what_only_launches_an_agent_is_no_other_agent() {
        let cases: [(&str, &[Said], bool); 9] = [
            (
                "a run from a session's shell",
                &[
                    (9, "claude", &["claude", "-p", "x"]),
                    (8, "zsh", &["zsh", "-c", "claude -p x"]),
                    (7, "claude", &["claude"]),
                    (1, "zellij", &["zellij"]),
                ],
                true,
            ),
            (
                "a session in a pane",
                &[
                    (9, "claude", &["claude", "--resume", "c"]),
                    (1, "zellij", &["zellij"]),
                ],
                false,
            ),
            (
                "Claude Code under a script of its own name (on Linux the script's command name is its name)",
                &[
                    (9, "claude", &["claude", "--resume", "c"]),
                    (
                        8,
                        "claude",
                        &["/bin/bash", "/made-up/bin/claude", "--resume", "c"],
                    ),
                    (1, "zellij", &["zellij"]),
                ],
                false,
            ),
            (
                "Codex's shared service under its keeper",
                &[
                    (9, "codex", &["codex", "app-server", "--listen", "unix://"]),
                    (8, "codex", &["codex", "app-server", "daemon"]),
                ],
                false,
            ),
            (
                "a run from a command of a Codex thread: the service is no agent's window, and it is what started it",
                &[
                    (9, "claude", &["claude", "-p", "x"]),
                    (8, "zsh", &["zsh", "-c", "claude -p x"]),
                    (7, "codex", &["codex", "app-server", "--listen", "unix://"]),
                    (6, "codex", &["codex", "app-server", "daemon"]),
                ],
                true,
            ),
            (
                "a Codex review a Claude Code session runs",
                &[
                    (9, "codex", &["codex", "exec", "review"]),
                    (8, "zsh", &["zsh"]),
                    (7, "claude", &["claude"]),
                ],
                true,
            ),
            (
                "Cursor's CLI from a session's shell",
                &[
                    (9, "MainThread", &["/made-up/.local/bin/agent", "--version"]),
                    (8, "bash", &["bash"]),
                    (7, "claude", &["claude"]),
                ],
                true,
            ),
            (
                "a session whose starter's line cannot be read",
                &[
                    (9, "claude", &["claude", "-p"]),
                    (8, "sh", &[]),
                    (7, "codex", &[]),
                ],
                true,
            ),
            (
                "Cursor's CLI in a pane, under its own shell",
                &[
                    (9, "MainThread", &["/made-up/.local/bin/agent"]),
                    (8, "zsh", &["-zsh"]),
                    (1, "tmux", &["tmux"]),
                ],
                false,
            ),
        ];
        for (what, of, under) in cases {
            let (c, lines) = chain(of);
            let args = |p: i64| lines.get(&p).cloned().filter(|a| !a.is_empty());
            assert_eq!(under_in(&c, 9, &args), under, "{what}");
            // (asked with a chain that begins above it, as a test's stand-in gives it: nothing of its own to skip)
            if of[1].1 != of[0].1 {
                assert_eq!(under_in(&c[1..], 9, &args), under, "{what}, from above");
            }
        }
        // (a window and what starts things: Codex's service is no window, and its threads' commands are its children)
        let line = |xs: &[&str]| xs.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let service = line(&["codex", "app-server", "--listen", "unix://"]);
        assert!(!agent_line("codex", &service) && starter_line("codex", &service));
        assert!(agent_line("codex", &line(&["codex"])) && starter_line("claude", &[]));
        assert!(!starter_line("zsh", &line(&["zsh", "-c", "claude -p x"])));
    }

    #[test]
    fn this_process_is_known_with_its_parent_and_command_line() {
        let me = std::process::id() as i64;
        let (name, ppid, start) = proc(me).expect("this process");
        assert!(!name.is_empty());
        // SAFETY: getppid cannot fail.
        assert_eq!(ppid, unsafe { libc::getppid() } as i64);
        assert!(start > 1.0e9 && start <= crate::now() + 1.0);
        assert!(pids().contains(&me));
        let args = proc_args(me).expect("its command line");
        assert!(args[0].contains("sturnus_base"), "{args:?}");
        assert_eq!(
            proc_cwd(me).map(std::path::PathBuf::from),
            std::env::current_dir().ok()
        );
        assert!(proc_exe(me).contains("sturnus_base"));
        assert!(proc_nfiles(me).unwrap_or(0) >= 3);
        assert!(proc_files(me).iter().all(|f| !f.is_empty()));
        if let Ok(path) = std::env::var("PATH") {
            assert_eq!(proc_env(me).get("PATH"), Some(&path));
        }
        assert!(proc(-1).is_none() && proc_args(i64::MAX).is_none());
        let up = ancestors(None);
        assert_eq!(up.first().map(|x| x.0), Some(ppid));
        assert!(up.len() <= 30 && up.iter().all(|x| x.0 > 1));
    }

    #[test]
    fn the_stand_in_answers_for_the_chain_and_goes_away() {
        fake(
            Some(vec![(10, "sh".into()), (20, "codex".into())]),
            Some(Box::new(|pid| {
                (pid == 20).then(|| vec!["codex".to_string(), "app-server".to_string()])
            })),
        );
        assert_eq!(ancestors(None)[1], (20, "codex".to_string()));
        assert!(codex_shared());
        assert!(
            !is_agent(20, "codex"),
            "the shared service is not an agent of its own"
        );
        assert_eq!(agent_pid("codex"), Some(20));
        assert!(!headless("codex", Some(20)));
        assert_eq!(parent_of(Some(20), &HashMap::new()), None);
        let known = HashMap::from([("20".to_string(), "lead".to_string())]);
        assert_eq!(
            parent_of(Some(5), &known),
            Some((20, Some("lead".to_string())))
        );
        fake(
            None,
            Some(Box::new(|_| {
                Some(vec![
                    "codex".to_string(),
                    "exec".to_string(),
                    "x".to_string(),
                ])
            })),
        );
        assert!(
            headless("codex", Some(7)) && !headless("claude", Some(7)) && !headless("codex", None)
        );
        assert!(is_agent(7, "claude") && !is_agent(7, "sh"));
        fake(None, None);
        assert!(
            proc_args(std::process::id() as i64).is_some_and(|a| !a.is_empty() && a[0] != "codex")
        );
    }

    #[test]
    fn a_made_up_proc_is_read_as_linux_s_is() {
        let root = tempfile::tempdir().unwrap();
        let r = root.path();
        std::fs::write(
            r.join("stat"),
            "cpu  1 2 3\nbtime 1700000000\nprocesses 9\n",
        )
        .unwrap();
        let p = r.join("42");
        std::fs::create_dir_all(p.join("fd")).unwrap();
        // (a name with a space and a parenthesis in it: the last ')' ends it)
        let fields = (0..20)
            .map(|i| (i * 10).to_string())
            .collect::<Vec<_>>()
            .join(" ");
        std::fs::write(p.join("stat"), format!("42 (my (odd) name) S 7 {fields}")).unwrap();
        std::fs::write(p.join("cmdline"), b"codex\0exec\0\0x\0").unwrap();
        std::fs::write(p.join("environ"), b"A=1\0B=x=y\0junk\0").unwrap();
        std::fs::write(
            p.join("limits"),
            "Limit Soft Hard Units\nMax open files 1024 4096 files\n",
        )
        .unwrap();
        std::os::unix::fs::symlink("/work/app", p.join("cwd")).unwrap();
        std::os::unix::fs::symlink("/usr/bin/codex", p.join("exe")).unwrap();
        std::os::unix::fs::symlink("/tmp/a.log", p.join("fd").join("3")).unwrap();
        std::fs::create_dir(r.join("self")).unwrap();
        assert_eq!(linux::boot(r), Some(1_700_000_000.0));
        assert_eq!(linux::pids(r), vec![42]);
        // (after the name: the state, the parent (7), then 0, 10, ... 190; the start, in ticks since boot, is the
        // twentieth of those after the state: 170)
        let (name, ppid, start) = linux::proc(r, 42, 1_700_000_000.0, 100).unwrap();
        assert_eq!((name.as_str(), ppid), ("my (odd) name", 7));
        assert_eq!(start, 1_700_000_000.0 + 170.0 / 100.0);
        assert_eq!(linux::proc_args(r, 42).unwrap(), ["codex", "exec", "x"]);
        let env = linux::proc_env(r, 42);
        assert_eq!(
            (env["A"].as_str(), env["B"].as_str(), env.len()),
            ("1", "x=y", 2)
        );
        assert_eq!(linux::proc_cwd(r, 42).as_deref(), Some("/work/app"));
        assert_eq!(linux::proc_exe(r, 42), "/usr/bin/codex");
        assert_eq!(linux::proc_files(r, 42), ["/tmp/a.log"]);
        assert_eq!(linux::proc_nfiles(r, 42), Some(1));
        assert_eq!(linux::proc_nofile(r, 42), Some(1024));
        assert!(linux::proc(r, 43, 0.0, 100).is_none() && linux::proc_args(r, 43).is_none());
    }

    #[test]
    fn the_pane_is_the_innermost_multiplexer_s() {
        // (read only: what this test runs in is whatever it is)
        let p = env_pane();
        assert!(p.len() <= 1);
        if std::env::var("TMUX_PANE").is_ok_and(|v| !v.is_empty())
            && std::env::var("TMUX").is_ok_and(|v| !v.is_empty())
        {
            assert!(p.contains_key("tmux"));
        }
    }
}
