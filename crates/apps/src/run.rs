//! The programs of the apps: started, looked at, ended, and what they print.
//!
//! A program is started with `/bin/sh -c` in the app's folder, in a session and process group of its own, so that it
//! goes on when the deck ends (an upgrade does not stop the apps) and so that the whole of it can be ended. What it
//! prints goes to `run.log` in the app's folder of the deck's (`Apps::folder_of`), which the program holds open
//! itself. A program this process started is known by its handle; one a deck before this one started is known by its
//! pid together with the moment it began: a pid alone is never signalled.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{Ipv6Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::PathBuf;
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use sturnus_base::{procs, py};

use super::store::{self, App};
use super::{Apps, LOG_KEPT, LOG_MOST};

/// A refusal, or why something did not go: in both languages, said in the reader's at the time it is read.
#[derive(Clone, Debug, PartialEq)]
pub struct No {
    pub zh: String,
    pub en: String,
}

pub fn no(zh: impl Into<String>, en: impl Into<String>) -> No {
    No {
        zh: zh.into(),
        en: en.into(),
    }
}

impl No {
    pub fn said(&self) -> String {
        sturnus_base::tx(&self.zh, &self.en).to_string()
    }
}

/// What a look at an app's program finds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Run {
    /// None is taken to run.
    None,
    Alive,
    /// It ran and has ended: how, when this process started it.
    Ended(Option<ExitStatus>),
}

/// Whether the process PID is the one that began at BORN (as the system has it, within what its clock is read to).
pub fn lives(pid: i64, born: f64) -> bool {
    pid > 1 && procs::proc(pid).is_some_and(|(_, _, began)| (began - born).abs() < 2.0)
}

/// Whether the process group PID led is there: it is while any process of it is, its leader gone or not, and the
/// system gives the number to no other process meanwhile.
fn group_there(pid: i64) -> bool {
    // SAFETY: signal 0 sends nothing: it asks whether the group is there and may be signalled.
    pid > 1 && pid <= libc::pid_t::MAX as i64 && unsafe { libc::killpg(pid as libc::pid_t, 0) } == 0
}

/// When this machine started, as the system has it; 0 when that cannot be read.
fn booted() -> f64 {
    #[cfg(target_os = "macos")]
    {
        let mut tv = libc::timeval {
            tv_sec: 0,
            tv_usec: 0,
        };
        let mut n = std::mem::size_of::<libc::timeval>();
        // SAFETY: sysctlbyname writes at most `n` bytes, a timeval, into `tv`, which is this frame's own.
        let r = unsafe {
            libc::sysctlbyname(
                c"kern.boottime".as_ptr(),
                (&raw mut tv).cast(),
                &mut n,
                std::ptr::null_mut(),
                0,
            )
        };
        if r == 0 && n == std::mem::size_of::<libc::timeval>() {
            tv.tv_sec as f64 + f64::from(tv.tv_usec) / 1e6
        } else {
            0.0
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        *procs::BOOT
    }
}

/// Whether what is left of the group PID led is APP's. Asked once of a group whose leader went while no deck was
/// looking: over that time the number may have gone to a group that is nothing of the app's. It is the app's when
/// one of its processes carries the app's id, which the deck gave the program it started (`STURNUS_APP_ID`); or, where
/// no process of it shows an id at all (macOS shows nobody the environment of a program of the system's own,
/// `/bin/sh` among them), when one works in the app's folder or below it. It is not the app's when the app's program
/// began before this machine last started (nothing outlives that, and the numbers begin anew), or when any process
/// of it carries another app's id (two apps may share a folder). What cannot be told to be the app's is left alone.
fn group_is(pid: i64, app: &App) -> bool {
    let boot = booted();
    if boot > 0.0 && app.born > 0.0 && app.born < boot - 2.0 {
        return false;
    }
    let folder = py::realpath(&app.folder);
    let within = |cwd: String| {
        let cwd = py::realpath(&cwd);
        cwd == folder
            || cwd
                .strip_prefix(&folder)
                .is_some_and(|r| r.starts_with('/'))
    };
    let (mut mine, mut here) = (false, false);
    for p in procs::pids() {
        // SAFETY: getpgid reads which group a process is of; nothing is changed.
        if p <= 1
            || p > libc::pid_t::MAX as i64
            || i64::from(unsafe { libc::getpgid(p as libc::pid_t) }) != pid
        {
            continue;
        }
        match procs::proc_env(p).get("STURNUS_APP_ID") {
            Some(id) if *id == app.id => mine = true,
            Some(_) => return false,
            None => here = here || procs::proc_cwd(p).is_some_and(&within),
        }
    }
    mine || here
}

/// Whether the child PID of this process has ended, looked at without taking it from the system: its number stays
/// its own until it is taken, so what it left in its group can still be signalled by that number.
fn child_ended(pid: i64) -> bool {
    // SAFETY: waitid with WNOWAIT only looks; `info` is this frame's own, zeroed, and read only where waitid wrote.
    unsafe {
        let mut info: libc::siginfo_t = std::mem::zeroed();
        let r = libc::waitid(
            libc::P_PID,
            pid as libc::id_t,
            &mut info,
            libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
        );
        // (not this process's child, or no such one: nothing to wait for)
        r != 0 || info.si_signo != 0
    }
}

/// A signal to the process group PID leads. Only ever called for a program just seen to be the app's own.
fn signal(pid: i64, sig: libc::c_int) {
    if pid > 1 && pid <= libc::pid_t::MAX as i64 {
        // SAFETY: killpg sends a signal to the group the program leads; nothing of this process is touched.
        unsafe {
            libc::killpg(pid as libc::pid_t, sig);
        }
    }
}

/// Under which name this machine answers on PORT: `127.0.0.1`, or `localhost` when only `::1` does; none when
/// nothing listens there.
pub fn answers(port: u16) -> Option<&'static str> {
    let wait = Duration::from_millis(300);
    if TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), wait).is_ok() {
        return Some("127.0.0.1");
    }
    TcpStream::connect_timeout(&SocketAddr::from((Ipv6Addr::LOCALHOST, port)), wait)
        .is_ok()
        .then_some("localhost")
}

/// Whether what a program answered to `GET /` is a page a browser can show: HEAD is the answer's first line and its
/// headers (lines ended either way), BODY what came of its body with them. A page: an answer of the 2xx kind that
/// says it is HTML (or says nothing of its kind and begins as HTML does), a redirect that says where to, or a 401
/// that asks for a sign-in a browser gives itself (`Basic`, `Digest`, `Negotiate`, `NTLM`). Anything else is a
/// program's own port (an interface for other programs, a debugger's, a tool's): not HTTP at all, a 404 or a 400
/// at its root, JSON, plain text, a 401 that wants a key a program brings (`Bearer`).
pub fn is_page(head: &str, body: &[u8]) -> bool {
    let mut lines = head.lines();
    let first = lines.next().unwrap_or("");
    let mut words = first.split(' ');
    let (version, code) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
    if !(version == "HTTP/1.1" || version == "HTTP/1.0")
        || code.len() != 3
        || !code.bytes().all(|b| b.is_ascii_digit())
    {
        return false;
    }
    let header = |name: &str| {
        lines.clone().find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case(name)
                .then(|| v.trim().to_ascii_lowercase())
        })
    };
    match code {
        "301" | "302" | "303" | "307" | "308" => header("location").is_some_and(|l| !l.is_empty()),
        // (any of the ways in it names, on one line or on several)
        "401" => lines.clone().any(|l| {
            l.split_once(':').is_some_and(|(k, how)| {
                k.trim().eq_ignore_ascii_case("www-authenticate")
                    && how.to_ascii_lowercase().split(',').any(|way| {
                        ["basic", "digest", "negotiate", "ntlm"]
                            .iter()
                            .any(|kind| way.trim_start().starts_with(kind))
                    })
            })
        }),
        c if c.starts_with('2') => match header("content-type") {
            Some(kind) => {
                kind.starts_with("text/html") || kind.starts_with("application/xhtml+xml")
            }
            None => {
                // (sent in pieces: the body's first line is the first piece's length)
                let body = match header("transfer-encoding") {
                    Some(how) if how.contains("chunked") => body
                        .iter()
                        .position(|b| *b == b'\n')
                        .map_or(&body[..0], |i| &body[i + 1..]),
                    _ => body,
                };
                let text =
                    String::from_utf8_lossy(&body[..body.len().min(64)]).to_ascii_lowercase();
                let text = text.trim_start_matches(['\u{feff}', ' ', '\t', '\r', '\n']);
                text.starts_with("<!doctype html") || text.starts_with("<html")
            }
        },
        _ => false,
    }
}

/// Where an answer's head ends and its body begins: at the first empty line, by either line ending.
fn head_end(got: &[u8]) -> Option<(usize, usize)> {
    let crlf = got
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| (i, i + 4));
    let lf = got
        .windows(2)
        .position(|w| w == b"\n\n")
        .map(|i| (i, i + 2));
    match (crlf, lf) {
        (Some(a), Some(b)) => Some(if b.0 < a.0 { b } else { a }),
        (a, b) => a.or(b),
    }
}

/// Whether what listens on PORT of this machine answers a browser with a page (`is_page`): asked `GET /` once, by
/// plain http, on one connection to this machine's own address (to `::1` where only that takes one), and given a
/// second and a half for all of it. (One that speaks only https is not found so; the person can still add it by
/// its address.)
pub fn page_at(port: u16) -> bool {
    let end = Instant::now() + Duration::from_millis(1500);
    let wait = Duration::from_millis(300);
    let (mut conn, host) =
        match TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), wait) {
            Ok(conn) => (conn, "127.0.0.1"),
            Err(_) => {
                let own6 = SocketAddr::from((Ipv6Addr::LOCALHOST, port));
                match TcpStream::connect_timeout(&own6, wait) {
                    Ok(conn) => (conn, "localhost"),
                    Err(_) => return false,
                }
            }
        };
    let _ = conn.set_write_timeout(Some(Duration::from_millis(500)));
    let ask = format!(
        "GET / HTTP/1.1\r\nHost: {host}:{port}\r\nAccept: text/html,*/*;q=0.1\r\nConnection: close\r\n\r\n"
    );
    if conn.write_all(ask.as_bytes()).is_err() {
        return false;
    }
    let mut got: Vec<u8> = Vec::new();
    let mut buf = [0u8; 2048];
    let cut = loop {
        if let Some(at) = head_end(&got) {
            break Some(at);
        }
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() || got.len() > 16 << 10 || conn.set_read_timeout(Some(left)).is_err() {
            break None;
        }
        match conn.read(&mut buf) {
            Ok(n) if n > 0 => got.extend_from_slice(&buf[..n]),
            _ => break None,
        }
    };
    let Some((cut, body)) = cut else {
        return false;
    };
    is_page(&String::from_utf8_lossy(&got[..cut]), &got[body..])
}

/// Whether anything takes a connection at HOST and PORT within two seconds an address (the first three it has).
pub fn host_answers(host: &str, port: u16) -> bool {
    let Ok(addrs) = (host, port).to_socket_addrs() else {
        return false;
    };
    addrs
        .take(3)
        .any(|a| TcpStream::connect_timeout(&a, Duration::from_secs(2)).is_ok())
}

/// A port nothing listens on and no app has, from the deck's own range; 0 when there is none.
pub fn free_port(taken: &[u16]) -> u16 {
    (super::PORT_BASE..super::PORT_BASE + super::PORT_SPAN)
        // (bound here and asked: a program listening on every address of this machine lets the first go through)
        .find(|p| {
            !taken.contains(p)
                && std::net::TcpListener::bind(("127.0.0.1", *p)).is_ok()
                && answers(*p).is_none()
        })
        .unwrap_or(0)
}

/// What FOLDER is at: its commit in short, `+` after it when it has changes not committed; '' when git says nothing.
pub fn rev_of(folder: &str) -> String {
    let Some(head) = sturnus_deck::util::git_within(folder, &["rev-parse", "--short", "HEAD"], 5.0)
    else {
        return String::new();
    };
    // (without git's optional locks: a look must not hold `index.lock` against a session committing in the folder)
    let changed = sturnus_deck::util::git_within(
        folder,
        &["--no-optional-locks", "status", "--porcelain"],
        8.0,
    )
    .is_some_and(|s| !s.is_empty());
    format!("{}{}", py::head(&head, 40), if changed { "+" } else { "" })
}

/// How a program ended, in both languages.
pub fn ended_how(st: Option<ExitStatus>) -> No {
    match st {
        Some(st) => match (st.code(), st.signal()) {
            (Some(0), _) => no("它自己结束了（退出码 0）", "It ended by itself (status 0)"),
            (Some(c), _) => no(
                format!("它结束了，退出码 {c}"),
                format!("It ended with status {c}"),
            ),
            (None, Some(s)) => no(
                format!("它被信号 {s} 结束了"),
                format!("It was ended by signal {s}"),
            ),
            _ => no("它结束了", "It ended"),
        },
        None => no("它结束了", "It ended"),
    }
}

impl Apps {
    /// Where what an app prints is kept: `run` or `deploy`.
    pub fn log_file(&self, id: &str, which: &str) -> PathBuf {
        self.folder_of(id).join(if which == "deploy" {
            "deploy.log"
        } else {
            "run.log"
        })
    }

    /// The log opened to be written at its end, its folder made (`0700`; the file `0600`, never through a link);
    /// emptied first when FRESH.
    fn log_open(&self, id: &str, which: &str, fresh: bool) -> std::io::Result<File> {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(self.folder_of(id))?;
        let f = OpenOptions::new()
            .append(true)
            .create(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(self.log_file(id, which))?;
        if fresh {
            f.set_len(0)?;
        }
        Ok(f)
    }

    /// The command in the app's folder, as the deck runs every command of an app: its session and process group its
    /// own, nothing to read, what it prints to OUT, and the app's port, name and id in its environment
    /// (`STURNUS_APP_NAME`, not `STURNUS_APP`: that one says where the deck's own program lies).
    fn command(&self, app: &App, text: &str, out: File) -> std::io::Result<Command> {
        let mut cmd = Command::new("/bin/sh");
        cmd.arg("-c")
            .arg(text.replace("{port}", &app.port.to_string()))
            .current_dir(&app.folder)
            .stdin(Stdio::null())
            .stdout(out.try_clone()?)
            .stderr(out)
            .env("STURNUS_APP_NAME", &app.name)
            .env("STURNUS_APP_ID", &app.id)
            // (the marks of an agent's session are not an app's)
            .env_remove("STURNUS_NEW")
            .env_remove("STURNUS_SESSION")
            // (no key in the environment of any program the deck starts: an app it runs is given its key file's
            // path at its start, `start`, and a build or a test nothing of it)
            .env_remove(super::keys::NAME)
            .env_remove("STURNUS_APP_KEY_FILE");
        if app.port > 0 {
            cmd.env("PORT", app.port.to_string());
        } else {
            cmd.env_remove("PORT");
        }
        // SAFETY: setsid is async-signal-safe; the closure touches nothing of the parent's.
        unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        Ok(cmd)
    }

    /// The app's program started and noted in the record: the app as it now is. Not started, and why: the folder is
    /// gone, something else listens on its port, or the system would not.
    pub fn start(&self, app: &App) -> Result<App, No> {
        let now = self.now();
        if self.is_off() {
            return Err(no("「应用」已经关掉了", "Apps are switched off"));
        }
        if !app.runs() {
            return Err(no(
                "这个应用只是一个地址，不由面板启动",
                "This app is only an address: the deck does not start it",
            ));
        }
        if !py::isdir(&app.folder) {
            return Err(no(
                format!("它的目录不在了：{}", app.folder),
                format!("Its folder is gone: {}", app.folder),
            ));
        }
        if app.port > 0 && answers(app.port).is_some() {
            return Err(no(
                format!("端口 {} 上已经有别的程序在听", app.port),
                format!("Something else listens on port {} already", app.port),
            ));
        }
        let failed = |e: std::io::Error| {
            no(
                format!("没有启动成：{e}"),
                format!("It could not be started: {e}"),
            )
        };
        self.log_trim(&app.id);
        let mut log = self.log_open(&app.id, "run", false).map_err(failed)?;
        let text = app.run.replace("{port}", &app.port.to_string());
        let _ = writeln!(
            log,
            "== {} start: {text}",
            sturnus_mail::strftime("%Y-%m-%d %H:%M:%S", sturnus_base::now())
        );
        // (its key: made where it has none yet, an app of before keys; given as the path of its file, never as the
        // key itself, which the system would show every program of this user in the environment it was started with.
        // One that cannot be made leaves the app's tools closed, not the app stopped)
        let key_file = match super::keys::ensure(&app.id) {
            Ok(_) => Some(super::keys::path_of(&app.id)),
            Err(e) => {
                tracing::warn!("apps: no key could be made for {}: {e}", app.id);
                None
            }
        };
        let mut child = self
            .command(app, &app.run, log)
            .and_then(|mut c| {
                if let Some(f) = &key_file {
                    c.env("STURNUS_APP_KEY_FILE", f);
                }
                c.spawn()
            })
            .map_err(failed)?;
        let pid = child.id() as i64;
        let mut a = app.clone();
        a.pid = pid;
        a.born = procs::proc(pid).map_or(sturnus_base::now(), |p| p.2);
        a.started = now;
        a.rev = rev_of(&app.folder);
        a.ran = app.ran_of();
        if let Err(e) = store::started(&self.book, &a) {
            // (not noted: not left running where nothing knows of it)
            signal(pid, libc::SIGKILL);
            let _ = child.wait();
            return Err(no(
                format!("没有启动成：记录写不进去（{e}）"),
                format!("It could not be started: the record could not be written ({e})"),
            ));
        }
        self.with(&a.id, |l| {
            l.child = Some(child);
            l.left = None;
            l.up = false;
            l.host = "127.0.0.1";
            l.stop_at = 0.0;
            l.why = None;
            // (what it offers agents is asked for once it answers)
            l.list_due = true;
        });
        Ok(a)
    }

    /// Whether the app's program runs. The program is the whole process group the deck started, not its leader
    /// alone: `sh -c "cd srv && python3 app.py"` leaves the shell as the leader, which goes at once when asked to
    /// end while the server takes its time, or leaves the server running when it goes by itself. So an app has ended
    /// when its group has. A leader this process started that has ended is taken from the system here.
    pub fn look(&self, app: &App) -> Run {
        if app.pid == 0 {
            return Run::None;
        }
        let mut live = self.live.lock().unwrap_or_else(|e| e.into_inner());
        let l = live.entry(app.id.clone()).or_default();
        if l.child.as_ref().is_some_and(|c| c.id() as i64 == app.pid) {
            match l.child.as_mut().map(|c| c.try_wait()) {
                Some(Ok(None)) => return Run::Alive,
                Some(Ok(st)) => l.left = Some((app.pid, st)),
                _ => l.left = Some((app.pid, None)),
            }
            l.child = None;
        } else if lives(app.pid, app.born) {
            return Run::Alive;
        }
        // The leader has gone. What is left of its group is the app's: seen so from the leader's end on by this
        // process, or, found so by a deck that began later, known by the app's id in its environment or by the folder
        // it works in. (No process has the leader's number while its group is there; one that has it now is another
        // program's.)
        let seen = l.left.is_some_and(|(p, _)| p == app.pid);
        if procs::proc(app.pid).is_none()
            && group_there(app.pid)
            && (seen || group_is(app.pid, app))
        {
            if !seen {
                l.left = Some((app.pid, None));
            }
            return Run::Alive;
        }
        // (how it ended, kept from the leader's end; an older look at the app takes nothing that is kept of the
        // program that runs now)
        if seen {
            Run::Ended(l.left.take().and_then(|(_, st)| st))
        } else {
            Run::Ended(None)
        }
    }

    /// The app's program asked to end; the pass ends it when it has not after `Times::grace`.
    pub fn stop_begin(&self, app: &App) {
        if self.look(app) == Run::Alive {
            signal(app.pid, libc::SIGTERM);
            let now = self.now();
            self.with(&app.id, |l| {
                if l.stop_at == 0.0 {
                    l.stop_at = now;
                }
            });
        }
    }

    /// The app's program ended for sure before this returns: asked, waited for as long as `Times::grace`, then ended;
    /// and noted in the record. An error, and the record left as it is, when it is still there five seconds after it
    /// was ended (a process the system cannot end yet): nothing may be started beside it.
    pub fn stop_wait(&self, app: &App) -> Result<(), No> {
        let gone = |within: f64| {
            let until = Instant::now() + Duration::from_secs_f64(within);
            loop {
                if self.look(app) != Run::Alive {
                    return true;
                }
                if Instant::now() >= until {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
        };
        if self.look(app) == Run::Alive {
            signal(app.pid, libc::SIGTERM);
            if !gone(self.times.grace) {
                // (`gone` saw it to be the app's a moment ago)
                signal(app.pid, libc::SIGKILL);
                if !gone(5.0) {
                    return Err(no(
                        format!("它的程序结束不了（进程 {}），所以没有再动它", app.pid),
                        format!(
                            "Its program could not be ended (pid {}), so nothing more was done with it",
                            app.pid
                        ),
                    ));
                }
            }
        }
        self.with(&app.id, |l| {
            l.stop_at = 0.0;
            l.up = false;
        });
        if app.pid != 0 {
            store::ended(&self.book, &app.id, app.pid, false).map_err(|e| {
                no(
                    format!("记录读写不了：{e}"),
                    format!("The record could not be read or written: {e}"),
                )
            })?;
        }
        Ok(())
    }

    /// A step of a deploy (LABEL: `build` or `test`) run to its end in the app's folder, what it prints written to
    /// `deploy.log` (emptied first when FRESH): whether it ended well, and the last of what it printed. Ended with
    /// everything it started when it takes longer than WAIT seconds.
    pub fn step_run(
        &self,
        app: &App,
        label: &str,
        text: &str,
        wait: f64,
        fresh: bool,
    ) -> (bool, String) {
        let begun = (|| {
            let mut log = self.log_open(&app.id, "deploy", fresh)?;
            let _ = writeln!(
                log,
                "== {} {label}: {}",
                sturnus_mail::strftime("%Y-%m-%d %H:%M:%S", sturnus_base::now()),
                text.replace("{port}", &app.port.to_string())
            );
            let from = log.metadata()?.len();
            let child = self.command(app, text, log)?.spawn()?;
            Ok::<_, std::io::Error>((child, from))
        })();
        let (mut child, from) = match begun {
            Ok(b) => b,
            Err(e) => return (false, e.to_string()),
        };
        let pid = child.id() as i64;
        // (known while it runs: a cancel, or the plugin switched off, ends it; one asked for before it began, too)
        // (whether the plugin is off is read under the lock its switch-off looks for steps under: either that sees
        // this step, or this sees that it is off)
        self.with(&app.id, |l| {
            l.step = pid;
            if l.cancel || self.is_off() {
                signal(pid, libc::SIGKILL);
            }
        });
        let until = Instant::now() + Duration::from_secs_f64(wait.max(0.0));
        let late = loop {
            if child_ended(pid) {
                break false;
            }
            if Instant::now() >= until {
                break true;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        // (what it left running behind it is ended with it; one that took too long is ended whole. Before it is taken
        // from the system: its number is its own until then. And under the lock a cancel takes: no signal of a
        // cancel goes to this number once the step is no longer known by it)
        self.with(&app.id, |l| {
            signal(pid, libc::SIGKILL);
            l.step = 0;
        });
        let st = child.wait().ok().filter(|_| !late);
        if late && let Ok(mut log) = self.log_open(&app.id, "deploy", false) {
            let _ = writeln!(log, "== ended by the deck after {wait:.0} s");
        }
        let said = self.log_from(&app.id, "deploy", from, 1500);
        (st.is_some_and(|s| s.success()), said)
    }

    /// The step of a deploy that runs for the app now (its build or its test), ended with everything it started.
    /// Whether there was one.
    pub fn step_end(&self, id: &str) -> bool {
        self.with(id, |l| {
            let there = l.step > 1;
            if there {
                signal(l.step, libc::SIGKILL);
            }
            there
        })
    }

    /// The last N bytes of a log from the byte FROM on, as text (begun at a whole line when it is cut).
    fn log_from(&self, id: &str, which: &str, from: u64, n: u64) -> String {
        let read = || -> std::io::Result<String> {
            let mut f = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
                .open(self.log_file(id, which))?;
            let m = f.metadata()?;
            if !m.is_file() {
                return Ok(String::new());
            }
            let at = from.max(m.len().saturating_sub(n)).min(m.len());
            f.seek(SeekFrom::Start(at))?;
            let mut b = Vec::new();
            f.take(n).read_to_end(&mut b)?;
            let text = String::from_utf8_lossy(&b).into_owned();
            Ok(match (at > from, text.find('\n')) {
                (true, Some(i)) => text[i + 1..].to_string(),
                _ => text,
            })
        };
        read().unwrap_or_default()
    }

    /// The end of a log, at most N bytes of it, and how large the log is.
    pub fn log_tail(&self, id: &str, which: &str, n: u64) -> (String, u64) {
        let size = std::fs::symlink_metadata(self.log_file(id, which))
            .ok()
            .filter(|m| m.is_file())
            .map_or(0, |m| m.len());
        (self.log_from(id, which, 0, n), size)
    }

    /// What an app printed cut to its last `LOG_KEPT` bytes once it is past `LOG_MOST`. The program writes at the
    /// file's end whatever its length is, so the file may be cut under it.
    pub fn log_trim(&self, id: &str) {
        let path = self.log_file(id, "run");
        let over =
            std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.len() > LOG_MOST);
        if !over {
            return;
        }
        let kept = self.log_from(id, "run", 0, LOG_KEPT);
        if let Ok(mut f) = self.log_open(id, "run", true) {
            let _ = f.write_all(kept.as_bytes());
        }
    }

    /// The app's folder of logs taken away: the two files the deck writes there and the folder when it is then
    /// empty. Nothing else is touched.
    pub fn logs_drop(&self, id: &str) {
        if !super::is_id(id) {
            return;
        }
        for which in ["run", "deploy"] {
            let _ = std::fs::remove_file(self.log_file(id, which));
        }
        let _ = std::fs::remove_dir(self.folder_of(id));
    }
}

/// What listens on this machine and is no app: a program, the ports it listens on, the folder it runs in, and its
/// command.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub pid: i64,
    pub ports: Vec<u16>,
    pub folder: String,
    pub cmd: String,
}

/// Whether a folder under HOME (with its `/`) is a program's own and no project's: under a top folder whose name
/// begins with a dot (settings, caches, what a program keeps), or under `Library` on macOS (where its apps keep
/// theirs). What runs from there is the machine's own program, never looked at as an app to be.
pub fn own_folder(folder: &str, home: &str) -> bool {
    let top = folder
        .strip_prefix(home)
        .unwrap_or("")
        .split('/')
        .next()
        .unwrap_or("");
    top.starts_with('.') || (cfg!(target_os = "macos") && top == "Library")
}

/// The folder of the program a process was given, for one that runs in no folder under HOME (with its `/`): of the
/// first of its words (eight are looked at) that names a file under HOME, in a folder that is not a program's own
/// (`own_folder`). `/usr/bin/python3 /home/me/code/watch/watch.py serve`, started by systemd in the home itself, is
/// from `/home/me/code/watch`. A word that begins with `-` is an option; one that does not begin at the root is
/// taken from CWD, when that is the home itself. NAMED is the home as the person's settings name it (a unit's file
/// says `/home/me/…` where the home really lies at `/data/home/me`): a word may begin with either. Nothing is
/// looked at outside the home, nor on macOS in the folders it asks the person about (`paths::asked_under`): a word
/// of another program's command must not put a question on the screen.
pub fn folder_by_args(
    args: &[String],
    cwd: Option<&str>,
    home: &str,
    named: &str,
) -> Option<String> {
    let at_home = cwd.is_some_and(|c| format!("{}/", c.trim_end_matches('/')) == home);
    let mut asked: Vec<String> = Vec::new();
    if cfg!(target_os = "macos") {
        asked.extend(sturnus_base::paths::asked_under(home));
        asked.extend(sturnus_base::paths::asked_under(named));
    }
    let within = |p: &str, homes: &[&str]| {
        homes.iter().any(|h| h.len() > 1 && p.starts_with(h))
            && !asked
                .iter()
                .any(|f| p == f || p.starts_with(&format!("{f}/")))
    };
    args.iter().take(8).find_map(|a| {
        if a.is_empty() || a.starts_with('-') || a.len() > 1000 {
            return None;
        }
        let p = if a.starts_with('/') {
            a.clone()
        } else if at_home {
            format!("{home}{a}")
        } else {
            return None;
        };
        let p = py::normpath(&p);
        if !within(&p, &[home, named]) {
            return None;
        }
        let real = std::fs::canonicalize(&p).ok()?;
        let dir = real.parent()?.to_string_lossy().into_owned();
        // (a file in the home itself has no folder of its own: the folder lies below the home)
        (real.is_file() && within(&dir, &[home]) && !own_folder(&dir, home)).then_some(dir)
    })
}

/// Of what LISTENING holds ((port, pid) of this user's programs): the programs that run in a folder under HOME (one
/// of the person's, not a program's own: `own_folder`) or, running in none, were given a program from one
/// (`folder_by_args`; NAMED: the home as the person's settings name it), are not this process, and are no app's
/// program or one of its group. Thirty at most.
pub fn found(listening: &[(i64, i64)], apps: &[App], home: &str, named: &str) -> Vec<Found> {
    let own = std::process::id() as i64;
    let home = format!("{}/", home.trim_end_matches('/'));
    let named = format!("{}/", named.trim_end_matches('/'));
    let of_app = |pid: i64| {
        // SAFETY: getpgid reads the process group of a process; it changes nothing.
        let group = unsafe { libc::getpgid(pid as libc::pid_t) } as i64;
        apps.iter()
            .any(|a| a.pid != 0 && (a.pid == pid || a.pid == group))
    };
    let mut out: Vec<Found> = Vec::new();
    for &(port, pid) in listening {
        let Ok(port) = u16::try_from(port) else {
            continue;
        };
        if pid == own || apps.iter().any(|a| a.port == port) {
            continue;
        }
        if let Some(f) = out.iter_mut().find(|f| f.pid == pid) {
            if !f.ports.contains(&port) {
                f.ports.push(port);
            }
            continue;
        }
        if out.len() >= 30 || of_app(pid) {
            continue;
        }
        let args = procs::proc_args(pid).unwrap_or_default();
        let cwd = procs::proc_cwd(pid);
        let folder = match cwd.as_deref() {
            Some(c) if c.starts_with(&home) => {
                Some(c.to_string()).filter(|c| !own_folder(c, &home))
            }
            // (in no folder under the home: a service manager starts a program in the home itself, or at `/`.
            // The program it was given says where it is from)
            c => folder_by_args(&args, c, &home, &named),
        };
        let Some(folder) = folder else {
            continue;
        };
        let cmd = args.join(" ");
        out.push(Found {
            pid,
            ports: vec![port],
            folder,
            cmd: py::head(&cmd, 300).to_string(),
        });
    }
    for f in &mut out {
        f.ports.sort();
    }
    out.sort_by(|a, b| a.folder.cmp(&b.folder).then(a.pid.cmp(&b.pid)));
    out
}
