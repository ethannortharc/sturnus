//! What installing's tests give it in place of this machine: a `Setup` on a case's root folder whose hands are all
//! recorders answering as the case's plan says (the same plan the Python's side, `setup_side.py`, is given), the
//! files a case starts from, laid the same in each root, and what is left in a root, listed as the Python's side
//! lists it.
//!
//! No hand reaches the machine: programs are written down and answered from the plan (but for `git -C <a folder
//! inside the root>`, run on checkouts the test made, with a home of the root's own and no system settings),
//! addresses are answered from the plan, `become` is written down, Tailscale is a made-up path inside the root.

#![allow(dead_code)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use sturnus::setup::{self, Exit, Hands, Program, Setup};
use sturnus_base::py;
use sturnus_base::run::{Env, Ran, Run};
use sturnus_deck::fetch::{Call, Fetched};
use sturnus_deck::pages::{Serve, Served};
use sturnus_deck::tailnet::Tailnet;

pub fn lk<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn here() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// This tree's top.
pub fn top() -> PathBuf {
    here().join("../..").canonicalize().unwrap()
}

/// The folder of the Python program (its `sturnus`): `reference/` at this tree's top.
pub fn reference() -> PathBuf {
    top().join("reference")
}

pub fn python3() -> &'static str {
    if Path::new("/usr/bin/python3").exists() {
        "/usr/bin/python3"
    } else {
        "python3"
    }
}

/// The environment git is given where a test runs it: a home of the root's own, no system settings, English.
pub fn git_env(root: &str) -> Env {
    let mut env = Env::new();
    env.insert(
        "PATH".into(),
        std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".into()),
    );
    env.insert("HOME".into(), format!("{root}/home"));
    env.insert("GIT_CONFIG_NOSYSTEM".into(), "1".into());
    env.insert("GIT_TERMINAL_PROMPT".into(), "0".into());
    env.insert("LANG".into(), "en_US.UTF-8".into());
    env.insert("LC_ALL".into(), "en_US.UTF-8".into());
    env
}

/// The Python's side run to its end with ARGS, in a home under BASE: what it printed on stdout.
pub fn side(base: &Path, args: &[&str]) -> String {
    side_with(base, args, &[], &[])
}

/// `side`, with more in its environment (MORE) and names taken out of it (UNSET).
pub fn side_with(base: &Path, args: &[&str], more: &[(&str, &str)], unset: &[&str]) -> String {
    let side_home = base.join("side");
    for d in ["home", "conf", "cache", "state", "mail", "reg", "zj", "tm"] {
        std::fs::create_dir_all(side_home.join(d)).unwrap();
    }
    let mut cmd = Command::new(python3());
    cmd.arg("-I")
        .arg(here().join("tests/setup_side.py"))
        .args(args)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", side_home.join("home"))
        .env("STURNUS_CONF", side_home.join("conf/config.json"))
        .env("STURNUS_CACHE", side_home.join("cache"))
        .env("STURNUS_TASKS", side_home.join("state/tasks.db"))
        .env("AMAIL_HOME", side_home.join("mail"))
        .env("AMAIL_CLAUDE_SESSIONS", side_home.join("reg"))
        .env("ZELLIJ_SOCKET_DIR", side_home.join("zj"))
        .env("TMUX_TMPDIR", side_home.join("tm"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LANG", "en_US.UTF-8")
        .env("LC_ALL", "en_US.UTF-8")
        .env("LOGNAME", py::getuser().unwrap_or_else(|_| "user".into()));
    if let Some(tz) = std::env::var_os("TZ") {
        cmd.env("TZ", tz);
    }
    for (k, v) in more {
        cmd.env(k, v);
    }
    for k in unset {
        cmd.env_remove(k);
    }
    // (under a heavy load macOS now and then ends a program as it is started, with nothing written: started again)
    let mut tries = 0;
    loop {
        let got = cmd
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
        return String::from_utf8(got.stdout).unwrap();
    }
}

// ---------- the files a case starts from ----------

fn git(dir: &str, root: &str, args: &[&str]) {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .env_clear()
        .envs(git_env(root))
        .env("GIT_AUTHOR_DATE", "2026-01-02T03:04:05Z")
        .env("GIT_COMMITTER_DATE", "2026-01-02T03:04:05Z");
    let got = cmd.output().unwrap();
    assert!(
        got.status.success(),
        "git {args:?} in {dir}: {}",
        String::from_utf8_lossy(&got.stderr)
    );
}

/// A checkout made under ROOT (with a bare repository beside it as its remote), holding VERSION, in a state: `clean`
/// (up to date with its remote), `dirty` (a change not committed), `alone` (no remote branch to follow), `behind`
/// (its remote has a commit more), `diverged` (each side has a commit the other has not).
fn checkout(root: &str, at: &str, version: &str, state: &str) {
    let dir = format!("{root}/{at}");
    let remote = format!("{dir}.git");
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, root, &["init", "-q", "-b", "main"]);
    std::fs::write(format!("{dir}/VERSION"), format!("{version}\n")).unwrap();
    std::fs::create_dir_all(format!("{dir}/web")).unwrap();
    std::fs::write(format!("{dir}/web/index.html"), "<!doctype html>\n").unwrap();
    git(&dir, root, &["add", "-A"]);
    git(&dir, root, &["commit", "-q", "-m", "first"]);
    if state == "alone" {
        return;
    }
    git(root, root, &["clone", "-q", "--bare", &dir, &remote]);
    git(&dir, root, &["remote", "add", "origin", &remote]);
    git(&dir, root, &["fetch", "-q", "origin"]);
    git(
        &dir,
        root,
        &["branch", "-q", "--set-upstream-to=origin/main", "main"],
    );
    if state == "behind" || state == "diverged" {
        let other = format!("{root}/{at}-other");
        git(root, root, &["clone", "-q", &remote, &other]);
        std::fs::write(format!("{other}/NEWS"), "more\n").unwrap();
        git(&other, root, &["add", "-A"]);
        git(&other, root, &["commit", "-q", "-m", "more"]);
        git(&other, root, &["push", "-q", "origin", "main"]);
        std::fs::remove_dir_all(&other).unwrap();
    }
    if state == "diverged" {
        std::fs::write(format!("{dir}/MINE"), "mine\n").unwrap();
        git(&dir, root, &["add", "-A"]);
        git(&dir, root, &["commit", "-q", "-m", "mine"]);
    }
    if state == "dirty" {
        std::fs::write(format!("{dir}/VERSION"), "0.0.1-changed\n").unwrap();
    }
}

/// `utimensat` of a path to a whole second.
fn set_mtime(p: &str, secs: i64) {
    let t = libc::timespec {
        tv_sec: secs as _,
        tv_nsec: 0,
    };
    let c = std::ffi::CString::new(p).unwrap();
    // SAFETY: utimensat reads the path and the times given.
    let rc = unsafe {
        libc::utimensat(
            libc::AT_FDCWD,
            c.as_ptr(),
            [t, t].as_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    };
    assert_eq!(rc, 0, "utime {p}");
}

/// The files of a case made under ROOT: `{"path": …, "file": text}`, `{"path": …, "dir": true}`, `{"path": …,
/// "link": where it leads}` (`<root>` named in any of these), `{"path": …, "mode": n}`, `{"checkout": …, "version":
/// …, "state": …}`; and times last (`{"path": …, "mtime": seconds}`), as making a file in a folder changes the
/// folder's.
pub fn lay(root: &str, spec: &Value) {
    let at = |p: &str| format!("{root}/{p}");
    let named = |s: &str| s.replace("<root>", root);
    for e in spec.as_array().into_iter().flatten() {
        if let Some(c) = e["checkout"].as_str() {
            checkout(
                root,
                c,
                e["version"].as_str().unwrap(),
                e["state"].as_str().unwrap(),
            );
            continue;
        }
        let p = at(e["path"].as_str().unwrap());
        if let Some(parent) = Path::new(&p).parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        if let Some(text) = e["file"].as_str() {
            std::fs::write(&p, named(text)).unwrap();
        } else if e["dir"].as_bool() == Some(true) {
            std::fs::create_dir_all(&p).unwrap();
        } else if let Some(to) = e["link"].as_str() {
            std::os::unix::fs::symlink(named(to), &p).unwrap();
        }
        if let Some(mode) = e["mode"].as_u64() {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode as u32)).unwrap();
        }
    }
    for e in spec.as_array().into_iter().flatten() {
        if let (Some(p), Some(t)) = (e["path"].as_str(), e["mtime"].as_i64()) {
            set_mtime(&at(p), t);
        }
    }
}

/// Everything under ROOT, as the Python's side lists it (`tree`).
pub fn tree(root: &str) -> Vec<Value> {
    use std::os::unix::fs::PermissionsExt;
    let mut out = Vec::new();
    let mut todo = vec![root.to_string()];
    while let Some(d) = todo.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path().to_string_lossy().into_owned();
            let rel = p[root.len() + 1..].to_string();
            let m = std::fs::symlink_metadata(&p).unwrap();
            if m.file_type().is_symlink() {
                let to = std::fs::read_link(&p).unwrap();
                out.push(json!([
                    rel,
                    "l",
                    to.to_string_lossy().replace(root, "<root>")
                ]));
            } else if m.is_dir() {
                out.push(json!([rel, "d", m.permissions().mode() & 0o777]));
                todo.push(p);
            } else {
                let data = std::fs::read(&p).unwrap();
                let data = replace_bytes(&data, root.as_bytes(), b"<root>");
                let sum: String = Sha256::digest(&data)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                out.push(json!([
                    rel,
                    "f",
                    m.permissions().mode() & 0o777,
                    &sum[..16],
                    data.len()
                ]));
            }
        }
    }
    out.sort_by(|a, b| a[0].as_str().cmp(&b[0].as_str()));
    out
}

fn replace_bytes(data: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut i = 0;
    while i < data.len() {
        if data[i..].starts_with(from) {
            out.extend_from_slice(to);
            i += from.len();
        } else {
            out.push(data[i]);
            i += 1;
        }
    }
    out
}

// ---------- the recorders ----------

/// What the hands were asked, in order.
#[derive(Clone, Default)]
pub struct Rec {
    pub ran: Arc<Mutex<Vec<Value>>>,
    pub slept: Arc<Mutex<Vec<f64>>>,
    pub became: Arc<Mutex<Vec<Value>>>,
    pub fetched: Arc<Mutex<Vec<Value>>>,
    pub counts: Arc<Mutex<HashMap<usize, usize>>>,
}

impl Rec {
    pub fn clear(&self) {
        lk(&self.ran).clear();
        lk(&self.slept).clear();
        lk(&self.became).clear();
        lk(&self.fetched).clear();
    }

    /// The programs run, their argv only.
    pub fn argvs(&self) -> Vec<Vec<String>> {
        lk(&self.ran)
            .iter()
            .map(|r| serde_json::from_value(r[0].clone()).unwrap())
            .collect()
    }
}

/// The program run by a test's `run`: written down (its argv with the root named, its time limit, its folder), and
/// answered: git on a checkout inside the root for real (in the root's own home), else by the plan's first rule whose
/// argv begins it (each rule's answers taken in turn, the last kept), else code 0 and nothing said.
pub fn run_by(case: &Value, root: &str, rec: &Rec) -> Arc<setup::RunFn> {
    let (case, root, rec) = (case.clone(), root.to_string(), rec.clone());
    Arc::new(move |r: &Run| {
        let argv = r.argv().to_vec();
        let shown: Vec<String> = argv.iter().map(|a| a.replace(&root, "<root>")).collect();
        lk(&rec.ran).push(json!([
            shown,
            r.timeout_secs(),
            r.cwd_dir().map(|c| c.replace(&root, "<root>"))
        ]));
        let no_git = case["no_git"].as_bool() == Some(true);
        let inside = argv.len() > 2
            && argv[0] == "git"
            && argv[1] == "-C"
            && format!("{}/", py::realpath(&argv[2])).starts_with(&format!("{root}/"));
        if inside && !no_git {
            let mut real = Run::new(argv.clone())
                .timeout(r.timeout_secs())
                .env(git_env(&root));
            if let Some(c) = r.cwd_dir() {
                real = real.cwd(c);
            }
            return real.go();
        }
        if no_git && argv.first().map(String::as_str) == Some("git") {
            return Ran::new(1, "", "[Errno 2] No such file or directory: 'git'");
        }
        // (a plan names the check by the version's folder; the Rust runs it in the folder made beside it, which is
        // moved there once the check has passed: fixed in 0.45.1)
        let v = case["version"].as_str().unwrap_or("");
        let matched: Vec<String> = shown
            .iter()
            .map(|a| a.replace(&format!("/versions/.{v}.new/"), &format!("/versions/{v}/")))
            .collect();
        for (i, rule) in case["said"].as_array().into_iter().flatten().enumerate() {
            let want: Vec<String> = serde_json::from_value(rule["argv"].clone()).unwrap();
            if matched.len() >= want.len() && matched[..want.len()] == want[..] {
                let n = {
                    let mut counts = lk(&rec.counts);
                    let n = counts.entry(i).or_insert(0);
                    *n += 1;
                    *n
                };
                let answers = rule["answers"].as_array().unwrap();
                let a = &answers[n.min(answers.len()) - 1];
                let named = |v: &Value| v.as_str().unwrap_or("").replace("<root>", &root);
                return Ran::new(a[0].as_i64().unwrap() as i32, &named(&a[1]), &named(&a[2]));
            }
        }
        Ran::new(0, "", "")
    })
}

/// Tailscale as a test has it: a made-up path inside the root (or none), its commands run by the test's `run`.
pub struct RecServe {
    pub ts: Option<String>,
    pub run: Arc<setup::RunFn>,
}

impl Serve for RecServe {
    fn tailscale(&self) -> Option<Vec<String>> {
        self.ts.clone().map(|t| vec![t])
    }
    fn run(&self, argv: &[String], timeout: f64) -> Ran {
        (self.run)(&Run::new(argv.iter().cloned()).timeout(timeout))
    }
}

/// What the tailnet said of this machine: its name, its owner, its addresses.
pub type Known = (Option<String>, Option<String>, Vec<String>);

/// The tailnet as the Python's `tailnet_self` reads it: `tailscale status --json` asked once, through the test's
/// `run`.
pub struct RecTailnet {
    pub ts: Option<String>,
    pub run: Arc<setup::RunFn>,
    pub known: Mutex<Option<Known>>,
}

impl RecTailnet {
    fn known(&self) -> Known {
        let mut k = lk(&self.known);
        if k.is_none() {
            let said = self.ts.as_ref().map(|ts| {
                (self.run)(&Run::new([ts.as_str(), "status", "--json"]).timeout(5.0)).stdout
            });
            let d: Value = said
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or(Value::Null);
            let me = &d["Self"];
            let name = me["DNSName"]
                .as_str()
                .map(|n| n.trim_end_matches('.').to_lowercase());
            let owner = d["User"][py::py_str(&me["UserID"])]["LoginName"]
                .as_str()
                .map(String::from);
            *k = Some(match (name, owner) {
                (Some(n), Some(o)) => (
                    Some(n),
                    Some(o),
                    me["TailscaleIPs"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .filter(|x| x.contains('.'))
                        .map(String::from)
                        .collect(),
                ),
                _ => (None, None, Vec::new()),
            });
        }
        k.clone().unwrap()
    }
}

impl Tailnet for RecTailnet {
    fn this(&self) -> (Option<String>, Option<String>) {
        let k = self.known();
        (k.0, k.1)
    }
    fn ips(&self) -> Vec<String> {
        self.known().2
    }
    fn login(&self, _ip: &str) -> Option<(Option<String>, Option<String>)> {
        None
    }
}

/// The `Setup` of a case on ROOT, every hand a recorder; and what they will have been asked.
pub fn setup_for(case: &Value, root: &str) -> (Setup, Rec) {
    let rec = Rec::default();
    let run = run_by(case, root, &rec);
    let ts =
        (case["tailscale"].as_bool() == Some(true)).then(|| format!("{root}/no-such/tailscale"));
    let (slept, fetched, became) = (rec.slept.clone(), rec.fetched.clone(), rec.became.clone());
    let (plan, r) = (case["fetch"].clone(), root.to_string());
    let fetch = move |c: &Call| -> anyhow::Result<Fetched> {
        let heads: Map<String, Value> = c
            .headers
            .iter()
            .map(|(k, v)| (k.to_lowercase(), json!(v)))
            .collect();
        lk(&fetched).push(json!([c.url.replace(&r, "<root>"), heads, c.timeout]));
        let url_error = |why: &str| py::raise("URLError", format!("<urlopen error {why}>"));
        let Some(a) = plan.get(c.url) else {
            return Err(url_error("no such address in this plan"));
        };
        if let Some(e) = a["error"].as_str() {
            return Err(url_error(e));
        }
        let body = match a["file"].as_str() {
            Some(f) => std::fs::read(f).unwrap(),
            None => a["body"].as_str().unwrap_or("").as_bytes().to_vec(),
        };
        let code = a["status"].as_u64().unwrap_or(200) as u16;
        Ok(if (200..300).contains(&code) {
            Fetched::Body(body)
        } else {
            Fetched::Status(code, body)
        })
    };
    let r = root.to_string();
    let r#become = move |argv: &[String]| -> anyhow::Result<()> {
        lk(&became).push(json!(
            argv.iter()
                .map(|a| a.replace(&r, "<root>"))
                .collect::<Vec<_>>()
        ));
        Ok(())
    };
    // (its clock may be LATE by so many seconds: a file's own times cannot be set back)
    let late = case["late"].as_f64().unwrap_or(0.0);
    let hands = Hands {
        run: run.clone(),
        sleep: Arc::new(move |s| lk(&slept).push(s)),
        now: Arc::new(move || sturnus_base::now() + late),
        fetch: Arc::new(fetch),
        r#become: Arc::new(r#become),
        served: Arc::new(Served::new(Arc::new(RecServe {
            ts: ts.clone(),
            run: run.clone(),
        }))),
        tailnet: Arc::new(RecTailnet {
            ts,
            run,
            known: Mutex::new(None),
        }),
    };
    let named = |v: &Value| v.as_str().map(|s| s.replace("<root>", root));
    let mut vars: HashMap<String, String> = [
        ("STURNUS_CONF", format!("{root}/conf/config.json")),
        ("STURNUS_CACHE", format!("{root}/cache")),
        ("STURNUS_TASKS", format!("{root}/state/tasks.db")),
        ("AMAIL_HOME", format!("{root}/mail")),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    vars.insert(
        "PATH".into(),
        named(&case["path"]).unwrap_or_else(|| std::env::var("PATH").unwrap_or_default()),
    );
    let s = Setup::of(
        &format!("{root}/home"),
        &|k| vars.get(k).cloned(),
        case["mac"].as_bool().unwrap(),
        Program {
            exe: format!("{root}/prog/sturnus"),
            app: named(&case["app"]).unwrap_or_default(),
            version: case["version"].as_str().unwrap().to_string(),
        },
        hands,
    );
    sealed(&s, root);
    (s, rec)
}

/// Every place of a test's `Setup` inside its root, or the test stops here.
pub fn sealed(s: &Setup, root: &str) {
    let inside = |p: &str| format!("{p}/").starts_with(&format!("{root}/"));
    for (name, p) in [
        ("home", &s.home),
        ("share", &s.share),
        ("bin", &s.bin),
        ("unit", &s.unit),
        ("log", &s.log),
        ("grants", &s.grants),
        ("wasm", &s.wasm),
        ("conf", &s.conf),
        ("cache", &s.cache),
        ("mail", &s.mail),
        ("tasks", &s.tasks),
        ("record", &s.record),
        ("relays", &s.relays),
        ("access", &s.access),
        ("agentdeck.share", &s.agentdeck.share),
        ("agentdeck.conf", &s.agentdeck.conf),
        ("agentdeck.cache", &s.agentdeck.cache),
        ("agentdeck.unit", &s.agentdeck.unit),
        ("exe", &s.exe),
    ] {
        assert!(inside(p), "not sealed: {name} = {p} is outside {root}");
    }
    if let Some(ts) = s.served.serve.tailscale() {
        assert!(ts.iter().all(|p| inside(p)), "not sealed: tailscale {ts:?}");
    }
}

fn at(v: &Value, root: &str) -> Value {
    match v.as_str() {
        Some(s) => json!(s.replace("<root>", root)),
        None => v.clone(),
    }
}

/// A step of a case done by the Rust, its outcome as the Python's side writes one.
pub fn run_step(s: &Setup, st: &Value, root: &str, rec: &Rec) -> Value {
    rec.clear();
    let (mut out, mut err) = (Vec::<u8>::new(), Vec::<u8>::new());
    let text = |v: &Value| at(v, root).as_str().unwrap_or("").to_string();
    let done = |r: anyhow::Result<()>| r.map(|()| Value::Null);
    let mut code = 0;
    let got: anyhow::Result<Value> = match st["do"].as_str().unwrap() {
        "grant_zellij" => done(setup::grant_zellij(s)),
        "ungrant_zellij" => {
            let wasm = if st.get("wasm").is_some() {
                text(&st["wasm"])
            } else {
                s.wasm.clone()
            };
            done(setup::ungrant_zellij(s, &wasm))
        }
        // (the Python's is given the folder of the version in use; this one's the program the service is to run,
        // the one `install` gives it: on macOS the copy at the place that stays, elsewhere the current version's)
        "write_unit" => {
            let program = if s.mac {
                setup::service_program(s)
            } else {
                format!("{}/sturnus", text(&st["cur"]))
            };
            done(setup::write_unit(s, &program))
        }
        "service" => {
            let what = st["what"].as_str().unwrap();
            Ok(if what == "state" {
                json!(setup::state(s))
            } else {
                match setup::service(s, what) {
                    Some(r) => json!({"code": r.returncode, "out": r.stdout, "err": r.stderr}),
                    None => Value::Null,
                }
            })
        }
        "move_into" => done(setup::move_into(&text(&st["old"]), &text(&st["new"]))),
        "adopt" => setup::adopt(s, st["with_service"].as_bool().unwrap()).map(|t| json!(t)),
        "install" => setup::install(s, &text(&st["src"]), st["with_service"].as_bool().unwrap())
            .map(|t| json!(t)),
        "uninstall" => setup::uninstall(
            s,
            st["purge"].as_bool().unwrap(),
            st["with_service"].as_bool().unwrap(),
        )
        .map(|t| json!(t)),
        "newer" => {
            setup::newer(st["a"].as_str().unwrap(), st["b"].as_str().unwrap()).map(|b| json!(b))
        }
        "git_source" => Ok(json!(setup::git_source(s, &at(&st["src"], root)))),
        "latest_release" => setup::latest_release(s, st["cfg"].as_object().unwrap())
            .map(|(v, t, h)| json!([v, t, h])),
        "fetch_release" => setup::fetch_release(
            s,
            st["v"].as_str().unwrap(),
            st["tar"].as_str().unwrap(),
            st["sha"].as_str().unwrap(),
        )
        .map(|t| json!(t)),
        "upgrade" => {
            let argv: Vec<String> = serde_json::from_value(st["argv"].clone()).unwrap();
            code = setup::upgrade(s, &argv, &mut out, &mut err);
            Ok(Value::Null)
        }
        "main" => {
            let argv: Vec<String> = st["argv"].as_array().unwrap().iter().map(text).collect();
            code = setup::main(s, &argv, &mut out, &mut err);
            Ok(Value::Null)
        }
        other => panic!("no such step: {other}"),
    };
    let (value, raised) = match got {
        Ok(v) => (
            match v {
                Value::String(t) => json!(t.replace(root, "<root>")),
                v => v,
            },
            Value::Null,
        ),
        Err(e) => {
            if let Some(Exit(words)) = e.downcast_ref::<Exit>() {
                err.extend_from_slice(format!("{words}\n").as_bytes());
                code = 1;
                (Value::Null, Value::Null)
            } else {
                let kind = e
                    .downcast_ref::<py::Raised>()
                    .map_or("?".to_string(), |r| r.kind.clone());
                (
                    Value::Null,
                    json!([kind, py::str_of(&e).replace(root, "<root>")]),
                )
            }
        }
    };
    let named = |b: &[u8]| String::from_utf8_lossy(b).replace(root, "<root>");
    json!({
        "value": value, "out": named(&out), "err": named(&err), "code": code, "raised": raised,
        "ran": *lk(&rec.ran), "slept": *lk(&rec.slept), "became": *lk(&rec.became), "fetched": *lk(&rec.fetched),
        "tree": tree(root),
    })
}
