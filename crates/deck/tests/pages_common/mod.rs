//! What the tests of `pages` share: the stand-ins of the world (the tailnet, Tailscale, the lookup of names, the
//! deck's sign-in), a far side that records what reaches it, and the Python started on `reference/sturnus`.
//!
//! Nothing real is reached: no `tailscale` is run, names are looked up in a table of the test's own, and every
//! address listened on or dialled is this machine's own loopback.

#![allow(dead_code)] // (each test file uses its part of this)

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Shutdown, TcpListener, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sturnus_base::run::Ran;
use sturnus_deck::access::Access;
use sturnus_deck::pages::{Resolve, Serve};
use sturnus_deck::tailnet::Tailnet;

pub const HOST: &str = "box.example-net.ts.net";
pub const OWNER: &str = "me@example.invalid";

/// (the names of the test, and where each is: anything else is no name)
pub const NAMES: &[(&str, &[&str])] = &[
    ("nas.home.example", &["192.168.1.9"]),
    ("both.example", &["192.168.1.9", "198.51.100.34"]),
    ("public.example", &["198.51.100.34"]),
    ("six.home.example", &["fd00::9"]),
    ("app.home.example", &["127.0.0.1"]),
    ("mapped.example", &["::ffff:10.0.0.1"]),
    ("linklocal.example", &["169.254.3.3"]),
    ("away.example", &["203.0.113.5"]),
];

/// Names looked up in `NAMES`; an address, or this machine's own name, as the system has it; nothing else. LOOKED:
/// every name asked.
pub fn resolve_with(looked: Arc<Mutex<Vec<String>>>) -> Resolve {
    Arc::new(move |host: &str, port: u16| {
        looked.lock().unwrap().push(host.to_string());
        if let Some((_, at)) = NAMES.iter().find(|(n, _)| *n == host) {
            return Ok(at.iter().map(|a| a.parse::<IpAddr>().unwrap()).collect());
        }
        if host.parse::<IpAddr>().is_ok() || host == "localhost" {
            return Ok((host, port).to_socket_addrs()?.map(|a| a.ip()).collect());
        }
        Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "no such name",
        ))
    })
}

pub fn resolve() -> Resolve {
    resolve_with(Arc::new(Mutex::new(Vec::new())))
}

/// The tailnet as the test says it: this machine's name and owner, its addresses; whose device an address is, none.
pub struct Net {
    pub name: Mutex<Option<String>>,
    pub owner: Option<String>,
    pub ips: Mutex<Vec<String>>,
}

impl Net {
    pub fn new(name: Option<&str>, owner: Option<&str>, ips: &[&str]) -> Arc<Net> {
        Arc::new(Net {
            name: Mutex::new(name.map(str::to_string)),
            owner: owner.map(str::to_string),
            ips: Mutex::new(ips.iter().map(|s| s.to_string()).collect()),
        })
    }
}

impl Tailnet for Net {
    fn this(&self) -> (Option<String>, Option<String>) {
        (self.name.lock().unwrap().clone(), self.owner.clone())
    }
    fn ips(&self) -> Vec<String> {
        self.ips.lock().unwrap().clone()
    }
    fn login(&self, _ip: &str) -> Option<(Option<String>, Option<String>)> {
        None
    }
}

/// Tailscale as test_app.py's Relay has it: what would be asked of it is written down, and nothing of it is run.
/// `serve status --json` says CFG (or fails, when DUMB); `serve` sets or takes away as asked, or is refused with
/// REFUSE's words.
pub struct Asked {
    pub cfg: Mutex<Value>,
    pub asked: Mutex<Vec<Vec<String>>>,
    pub refuse: Mutex<String>,
    pub dumb: AtomicBool,
    pub there: AtomicBool,
}

impl Asked {
    pub fn new(cfg: Value) -> Arc<Asked> {
        Arc::new(Asked {
            cfg: Mutex::new(cfg),
            asked: Mutex::new(Vec::new()),
            refuse: Mutex::new(String::new()),
            dumb: AtomicBool::new(false),
            there: AtomicBool::new(true),
        })
    }

    pub fn asked(&self) -> Vec<Vec<String>> {
        self.asked.lock().unwrap().clone()
    }
}

impl Serve for Asked {
    fn tailscale(&self) -> Option<Vec<String>> {
        self.there
            .load(Ordering::SeqCst)
            .then(|| vec!["ts".to_string()])
    }

    fn run(&self, argv: &[String], _timeout: f64) -> Ran {
        assert_eq!(&argv[..2], ["ts", "serve"]);
        if argv[2..] == ["status", "--json"] {
            return if self.dumb.load(Ordering::SeqCst) {
                Ran::new(1, "", "no answer")
            } else {
                Ran::new(
                    0,
                    &serde_json::to_string(&*self.cfg.lock().unwrap()).unwrap(),
                    "",
                )
            };
        }
        self.asked.lock().unwrap().push(argv[2..].to_vec());
        let refuse = self.refuse.lock().unwrap().clone();
        if !refuse.is_empty() {
            return Ran::new(1, "", &refuse);
        }
        let q = argv[argv.len() - 2].split('=').nth(1).unwrap().to_string();
        let mut cfg = self.cfg.lock().unwrap();
        if argv.last().unwrap() == "off" {
            cfg["TCP"].as_object_mut().unwrap().remove(&q);
            cfg["Web"]
                .as_object_mut()
                .unwrap()
                .remove(&format!("{HOST}:{q}"));
        } else {
            cfg["TCP"][&q] = json!({"HTTPS": true});
            cfg["Web"][format!("{HOST}:{q}")] =
                json!({"Handlers": {"/": {"Proxy": argv.last().unwrap()}}});
        }
        Ran::new(0, "", "")
    }
}

/// A sign-in that holds for the cookie `good` (and `once`, for one time only) and no other (`ACCESS_ = SimpleNamespace(check=lambda sid: sid ==
/// 'good')`), in DIR.
pub fn access(dir: &Path) -> Arc<Access> {
    let path = dir.join("access.json");
    let now = sturnus_base::now();
    let sessions = json!({
        Access::key("good"): {"at": now, "who": "test"},
        Access::key("once"): {"at": now, "seen": now, "brief": true, "who": "test"},
    });
    std::fs::write(
        &path,
        json!({"token": "test-token", "sessions": sessions}).to_string(),
    )
    .unwrap();
    Arc::new(Access::open(&path).unwrap())
}

// ---------- a far side: what reaches it is written down, and it answers by the path asked ----------

/// What a far side does, once a request has reached it and nothing more came for a moment.
pub enum Act {
    /// These bytes, then its writing side shut (it says no more), and it reads on until the other end closes.
    Say(Vec<u8>),
    /// These bytes, then it waits for the other end to close (an answer kept open).
    Hold(Vec<u8>),
    /// These bytes, then it closes.
    SayClose(Vec<u8>),
    /// Nothing; it closes at once.
    Close,
    /// Nothing, for so long.
    Silent(Duration),
    /// These bytes, then what comes is sent back in capitals until the other end closes (a socket of its own).
    Upper(Vec<u8>),
    /// These bytes, then more every so often, for ever (a body that never ends; a head said a line at a time).
    Endless(Vec<u8>, Vec<u8>, Duration),
}

pub type Script = Arc<dyn Fn(&str, &[u8]) -> Act + Send + Sync>;

/// A far side on this machine's loopback: every connection's bytes, as they reached it, in the order they ended.
pub struct Far {
    pub port: u16,
    pub log: Arc<Mutex<Vec<Vec<u8>>>>,
    pub open: Arc<AtomicUsize>,
    /// (a far side that has been written to, and noticed the other end shut under it)
    pub shut: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
}

impl Drop for Far {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

/// Where the head of what was read ends, if it does.
fn head_done(b: &[u8]) -> bool {
    b.windows(4).any(|w| w == b"\r\n\r\n") || b.windows(2).any(|w| w == b"\n\n")
}

impl Far {
    pub fn start(script: Script, quiet: Duration) -> Far {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (log, open, shut, stop) = (
            Arc::new(Mutex::new(Vec::new())),
            Arc::new(AtomicUsize::new(0)),
            Arc::new(AtomicUsize::new(0)),
            Arc::new(AtomicBool::new(false)),
        );
        let (l2, o2, s2, st2) = (log.clone(), open.clone(), shut.clone(), stop.clone());
        std::thread::spawn(move || {
            for conn in listener.incoming() {
                if st2.load(Ordering::SeqCst) {
                    return;
                }
                let Ok(conn) = conn else { continue };
                let (log, open, shut, script) =
                    (l2.clone(), o2.clone(), s2.clone(), script.clone());
                open.fetch_add(1, Ordering::SeqCst);
                std::thread::spawn(move || {
                    // (counted out however the connection ends)
                    struct Out(Arc<AtomicUsize>);
                    impl Drop for Out {
                        fn drop(&mut self) {
                            self.0.fetch_sub(1, Ordering::SeqCst);
                        }
                    }
                    let _out = Out(open);
                    let got = Far::one(conn, &script, quiet, &shut);
                    log.lock().unwrap().push(got);
                });
            }
        });
        Far {
            port,
            log,
            open,
            shut,
            stop,
        }
    }

    fn one(mut c: TcpStream, script: &Script, quiet: Duration, shut: &AtomicUsize) -> Vec<u8> {
        let mut got = Vec::new();
        let mut buf = [0u8; 65536];
        let _ = c.set_read_timeout(Some(quiet));
        let began = Instant::now();
        // (read until the head has come and nothing more for a moment, or the other end is done)
        loop {
            match c.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => got.extend_from_slice(&buf[..n]),
                Err(_) if head_done(&got) => break,
                Err(_) if began.elapsed() > Duration::from_secs(10) => break,
                Err(_) => {}
            }
        }
        let path = String::from_utf8_lossy(&got)
            .split(['\r', '\n'])
            .next()
            .unwrap_or("")
            .split(' ')
            .nth(1)
            .unwrap_or("")
            .to_string();
        let rest = |c: &mut TcpStream, got: &mut Vec<u8>, upper: bool| {
            let _ = c.set_read_timeout(Some(Duration::from_secs(10)));
            let mut buf = [0u8; 65536];
            while let Ok(n) = c.read(&mut buf) {
                if n == 0 {
                    break;
                }
                got.extend_from_slice(&buf[..n]);
                if upper && c.write_all(&buf[..n].to_ascii_uppercase()).is_err() {
                    break;
                }
            }
        };
        match script(&path, &got) {
            Act::Say(b) => {
                let _ = c.write_all(&b);
                let _ = c.shutdown(Shutdown::Write);
                rest(&mut c, &mut got, false);
            }
            Act::Hold(b) => {
                let _ = c.write_all(&b);
                rest(&mut c, &mut got, false);
            }
            Act::SayClose(b) => {
                let _ = c.write_all(&b);
            }
            Act::Close => {}
            Act::Silent(d) => {
                let _ = c.set_read_timeout(Some(d));
                let mut buf = [0u8; 65536];
                let end = Instant::now() + d;
                while Instant::now() < end {
                    match c.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => got.extend_from_slice(&buf[..n]),
                        Err(_) => break,
                    }
                }
            }
            Act::Upper(b) => {
                let _ = c.write_all(&b);
                rest(&mut c, &mut got, true);
            }
            Act::Endless(first, more, every) => {
                if c.write_all(&first).is_ok() {
                    for _ in 0..4000 {
                        std::thread::sleep(every);
                        if c.write_all(&more).is_err() {
                            shut.fetch_add(1, Ordering::SeqCst);
                            break;
                        }
                    }
                }
            }
        }
        let _ = c.shutdown(Shutdown::Both);
        got
    }

    /// Wait for every connection to it to end (at most a few seconds), and take what reached it.
    pub fn take(&self) -> Vec<Vec<u8>> {
        let end = Instant::now() + Duration::from_secs(12);
        while self.open.load(Ordering::SeqCst) > 0 && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
        std::mem::take(&mut *self.log.lock().unwrap())
    }
}

// ---------- the Python ----------

pub fn here() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The Python program (under `reference/` at this tree's top).
pub fn sturnus() -> PathBuf {
    here().join("../../reference/sturnus")
}

pub fn side() -> PathBuf {
    here().join("tests/pages_cross/pages_side.py")
}

/// One test at a time, on the whole machine, of those that listen on the ports the part works out from a page's
/// port (2xxxx to 5xxxx): the same test in another worktree, or the one beside it in this run, works out the same
/// ones, and between finding a port free and listening on it the other can take it (the page is then not passed
/// on, and the test fails where it reads the port). Held until dropped; where the lock's file cannot be opened the
/// test goes on without it.
pub struct Alone(Option<std::fs::File>);

pub fn alone() -> Alone {
    use std::os::fd::AsRawFd;
    let f = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(std::env::temp_dir().join("sturnus-pages-tests.lock"))
        .ok();
    if let Some(f) = &f {
        // SAFETY: flock on a descriptor held open here; it is let go when the file is closed.
        unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX) };
    }
    Alone(f)
}

/// A temporary folder for a test, with the Python's places pointed into it.
pub fn home(name: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix(&format!("sturnus-pages-{name}-"))
        .tempdir()
        .unwrap();
    let real = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(real.join("home")).unwrap();
    (dir, real)
}

fn command(dir: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new("python3");
    cmd.arg("-I").arg(side()).arg(sturnus()).args(args);
    cmd.env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", dir.join("home"))
        .env("STURNUS_CONF", dir.join("home/config.json"))
        .env("STURNUS_CACHE", dir.join("home/cache"))
        .env("STURNUS_TASKS", dir.join("home/tasks.db"))
        .env("AMAIL_HOME", dir.join("home/amail"))
        .env("AMAIL_CLAUDE_SESSIONS", dir.join("home/none"))
        .env("LANG", "en_US.UTF-8");
    cmd
}

/// The Python run to its end on ARGS; what it wrote to OUT. (Under a heavy load macOS now and then ends a program as
/// it is started, with nothing written: the kernel's log says "killed, exiting with signal 9". That is the machine,
/// not the measure: it is started again, twice at most.)
pub fn python(dir: &Path, args: &[&str], out: &Path) -> String {
    let mut tries = 0;
    loop {
        let got = command(dir, args)
            .output()
            .expect("python3 is needed: the Python program is the measure");
        use std::os::unix::process::ExitStatusExt;
        let ended_at_start =
            got.status.signal() == Some(9) && got.stdout.is_empty() && got.stderr.is_empty();
        if ended_at_start && tries < 2 {
            tries += 1;
            eprintln!("python3 was ended by the system as it started (signal 9): started again");
            continue;
        }
        assert!(
            got.status.success(),
            "python3 failed ({:?}):\n{}\n{}",
            got.status,
            String::from_utf8_lossy(&got.stderr),
            String::from_utf8_lossy(&got.stdout)
        );
        return std::fs::read_to_string(out).unwrap();
    }
}

/// The Python started on ARGS and left running: it says a port on its first line, and ends when its stdin does.
pub struct Running {
    pub child: Child,
    pub port: u16,
    stdin: Option<ChildStdin>,
}

impl Drop for Running {
    fn drop(&mut self) {
        drop(self.stdin.take());
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        // (by its own pid, the one this test started)
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn python_running(dir: &Path, args: &[&str]) -> Option<Running> {
    for _ in 0..3 {
        let mut child = command(dir, args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("python3 is needed");
        let stdin = child.stdin.take();
        let mut line = String::new();
        let _ = BufReader::new(child.stdout.take().unwrap()).read_line(&mut line);
        if let Ok(port) = line.trim().parse() {
            return Some(Running { child, port, stdin });
        }
        let status = child.wait().ok();
        use std::os::unix::process::ExitStatusExt;
        if line.trim() == "no" {
            return None;
        }
        if status.and_then(|s| s.signal()) != Some(9) {
            panic!("python3 said no port: {line:?} ({status:?})");
        }
        eprintln!("python3 was ended by the system as it started (signal 9): started again");
    }
    panic!("python3 could not be started");
}

// ---------- a client that speaks to a proxy ----------

/// What a client sends: each piece after a pause, and whether it then shuts its writing side.
#[derive(Clone)]
pub struct Sent {
    pub pieces: Vec<(u64, Vec<u8>)>,
    pub half_close: bool,
    pub read_for: Duration,
}

/// What came back to the client, and how its connection ended.
#[derive(Debug, Clone, PartialEq)]
pub struct Back {
    pub bytes: Vec<u8>,
    pub end: String,
}

pub fn play(port: u16, s: &Sent, fill: &dyn Fn(&[u8]) -> Vec<u8>) -> Back {
    let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let _ = c.set_read_timeout(Some(s.read_for));
    let mut end = String::new();
    for (pause, piece) in &s.pieces {
        std::thread::sleep(Duration::from_millis(*pause));
        if let Err(e) = c.write_all(&fill(piece)) {
            end = format!("send: {:?}", e.kind());
            break;
        }
    }
    if s.half_close {
        let _ = c.shutdown(Shutdown::Write);
    }
    let mut bytes = Vec::new();
    let mut buf = [0u8; 65536];
    loop {
        match c.read(&mut buf) {
            Ok(0) => {
                if end.is_empty() {
                    end = "closed".into();
                }
                break;
            }
            Ok(n) => bytes.extend_from_slice(&buf[..n]),
            Err(e) => {
                if end.is_empty() {
                    end = match e.kind() {
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => {
                            "still open".into()
                        }
                        k => format!("{k:?}"),
                    };
                }
                break;
            }
        }
    }
    Back { bytes, end }
}

/// The text of bytes for a person to read: what is not printable ASCII as an escape.
pub fn shown(b: &[u8]) -> String {
    b.iter()
        .map(|&c| match c {
            b'\r' => "\\r".to_string(),
            b'\n' => "\\n\n".to_string(),
            0x20..=0x7e => (c as char).to_string(),
            _ => format!("\\x{c:02x}"),
        })
        .collect()
}

/// Bytes with every place a number stands replaced by its name (the ports, which differ between the two runs), and
/// the time a refusal says it was made; and the Python's `Server` (its library's word for itself, with the version
/// of the Python that runs it) as the Rust's. (Fixed in 0.45.1: the Rust's proxy names itself, `Sturnus/<version>`.)
pub fn normal(b: &[u8], names: &HashMap<String, String>) -> Vec<u8> {
    let mut s: String = b.iter().map(|&c| c as char).collect();
    for (num, name) in names {
        s = s.replace(num.as_str(), name);
    }
    let re =
        regex::Regex::new(r"Date: [A-Z][a-z]{2}, \d\d [A-Z][a-z]{2} \d{4} \d\d:\d\d:\d\d GMT\r\n")
            .unwrap();
    let s = re.replace_all(&s, "Date: (the time)\r\n").into_owned();
    // fixed in 0.45.1: the proxy's own name in the Python's answers levelled to the Rust's
    let re = regex::Regex::new(r"Server: BaseHTTP/0\.6 Python/\d+\.\d+\.\d+\r\n").unwrap();
    let said = format!("Server: {}\r\n", sturnus_deck::pages::through::SERVER);
    let s = re.replace_all(&s, said.as_str()).into_owned();
    s.chars().map(|c| c as u8).collect()
}
