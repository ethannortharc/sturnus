//! Installing: `install`, `upgrade`, `uninstall`, and the user service they start and stop. (`sturnus`: the section
//! "installing", 8815 to 9141, with the constants at its top, 51 to 65, and `main`'s three branches, 9288 to 9293.)
//!
//! What these do on a machine is exactly what stops, replaces and deletes the person's own deck: its launchd job (or
//! systemd unit), its files under ~/.local/share/sturnus, the links in ~/.local/bin, the agents' hooks, and what it
//! asked of Tailscale. So every function here takes its places and its hands from the `Setup` it is given, never from
//! the environment or the home folder by itself. `Setup::real()` is this machine's, and only `main` makes it; a test
//! gives one on a temporary folder whose hands are recorders: no service manager, no Tailscale, no network, and no
//! program becomes another.
//!
//! The Python installs a folder of scripts and runs them with an interpreter; this program is one file. What a
//! version's folder holds, the version installed and the commands run differ from the Python's by that (see
//! `install::FILES`, `install::install`, `service::write_unit`, `release::upgrade`); the rest is the Python's, in its
//! order and in its words.

mod install;
mod release;
mod service;
mod tar;

use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::sync::Arc;

use serde_json::{Map, Value};
use sturnus_base::py::{self, CopyError};
use sturnus_base::run::{Ran, Run};
use sturnus_deck::fetch::Fetch;
use sturnus_deck::pages::{RealServe, Served};
use sturnus_deck::tailnet::{self, NoTailnet, Tailnet, Tailscale};

pub use install::{
    AMAIL_AT_BIN, FILES, PLUGIN_GRANTS, adopt, grant_zellij, install, move_into, service_program,
    ungrant_zellij, uninstall,
};
pub use release::{RELEASES, fetch_release, git_source, latest_release, newer, platform, upgrade};
pub use service::{
    LABEL, plist, service, service_state, service_state_by, state, state_of, systemctl, unit_text,
    write_unit,
};
pub use tar::{Member, data_mode, gunzip, members, unpack};

/// A program run to its end (`run()`): what it said, code 1 and why where it could not be started or took too long.
pub type RunFn = dyn Fn(&Run) -> Ran + Send + Sync;

/// This process becomes another program (`os.execv`): ARGV, the program first. The real one does not return when it
/// works; what it gives back is why it could not.
pub type BecomeFn = dyn Fn(&[String]) -> anyhow::Result<()> + Send + Sync;

/// `time.sleep`: seconds.
pub type SleepFn = dyn Fn(f64) + Send + Sync;
/// What time it is, in seconds.
pub type NowFn = dyn Fn() -> f64 + Send + Sync;

/// Where agentdeck (this program's name before) kept its things, which the first install takes over (`adopt`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agentdeck {
    pub share: String,
    pub conf: String,
    pub cache: String,
    pub unit: String,
}

/// What installing works on: the home's places, as the Python's constants name them, and the hands it does things
/// with. The places are text, as the Python's paths are: what is asked of them (a prefix, a part) is asked of the text.
pub struct Setup {
    /// The home folder (`~`): the projects whose pre-push hooks `uninstall` takes out are under it.
    pub home: String,
    /// What Sturnus keeps of its own (`SHARE`): every version installed, and `current`, the link to the one in use.
    pub share: String,
    /// Where the links `sturnus` and `amail` are put (`BIN`).
    pub bin: String,
    /// The service's file (`UNIT`): launchd's job on macOS, systemd's unit on Linux.
    pub unit: String,
    /// The service's log on macOS (`LOG`).
    pub log: String,
    /// Zellij's grants to its plugins (`GRANTS`).
    pub grants: String,
    /// The Zellij plugin's one path for every version (`WASM`): Zellij's grant is by path.
    pub wasm: String,
    /// The settings file (`CONF`).
    pub conf: String,
    /// The cache folder (`CACHE`).
    pub cache: String,
    /// amail's mailbox (`A.HOME`).
    pub mail: String,
    /// amail's tasks (`A.TASKS`).
    pub tasks: String,
    /// The record of sessions (`K.PATH`).
    pub record: String,
    /// The pages passed on (`RELAYS`).
    pub relays: String,
    /// Who may come in (`ACCESS`).
    pub access: String,
    pub agentdeck: Agentdeck,
    /// `MAC`: launchd's service (or systemd's).
    pub mac: bool,
    /// `os.getuid()`: launchd's domain of this user.
    pub uid: u32,
    /// The PATH the service is given (`os.environ.get('PATH', '/usr/bin:/bin')`), and where `cargo` is looked for.
    pub path: String,
    /// The program being installed (this one: `std::env::current_exe()`).
    pub exe: String,
    /// The folder the program's own files are in (`APP`: `sturnus_deck::app_dir()`), where `install` takes them from
    /// unless it is told another.
    pub app: String,
    /// The version of the program being installed (the compiled one).
    pub version: String,
    pub run: Arc<RunFn>,
    pub sleep: Arc<SleepFn>,
    pub now: Arc<NowFn>,
    /// A URL's bytes: the release list and the archives.
    pub fetch: Arc<Fetch>,
    /// This process becomes another program: `upgrade`'s last step.
    pub r#become: Arc<BecomeFn>,
    /// What `serve_https` and `relays_off` ask Tailscale through.
    pub served: Arc<Served>,
    /// The tailnet, for the addresses the last message names.
    pub tailnet: Arc<dyn Tailnet>,
}

/// The hands a `Setup` is made with.
pub struct Hands {
    pub run: Arc<RunFn>,
    pub sleep: Arc<SleepFn>,
    pub now: Arc<NowFn>,
    pub fetch: Arc<Fetch>,
    pub r#become: Arc<BecomeFn>,
    pub served: Arc<Served>,
    pub tailnet: Arc<dyn Tailnet>,
}

/// The program being installed: its file, the folder its own files are in, its version.
pub struct Program {
    pub exe: String,
    pub app: String,
    pub version: String,
}

impl Setup {
    /// The places of a home as the Python's constants name them: HOME, and the variables they read (VAR gives one as
    /// the environment has it: none where it is not set). MAC: launchd's (or systemd's). The program and the hands as
    /// given.
    pub fn of(
        home: &str,
        var: &dyn Fn(&str) -> Option<String>,
        mac: bool,
        program: Program,
        hands: Hands,
    ) -> Setup {
        let user = |rest: &str| format!("{}/{rest}", home.trim_end_matches('/'));
        // (`os.environ.get(NAME) or …`: an empty one is none)
        let named = |name: &str| var(name).filter(|v| !v.is_empty());
        let share = user(".local/share/sturnus");
        let conf = named("STURNUS_CONF").unwrap_or_else(|| user(".config/sturnus/config.json"));
        let tasks = named("STURNUS_TASKS").unwrap_or_else(|| user(".local/state/sturnus/tasks.db"));
        let record = named("STURNUS_SESSIONS")
            .unwrap_or_else(|| py::pjoin(&py::dirname(&tasks), "sessions.db"));
        // SAFETY: getuid cannot fail.
        let uid = unsafe { libc::getuid() };
        let label = LABEL;
        Setup {
            home: home.to_string(),
            wasm: py::pjoin(&share, "zellij-jump.wasm"),
            unit: if mac {
                user(&format!("Library/LaunchAgents/{label}.plist"))
            } else {
                user(".config/systemd/user/sturnus.service")
            },
            log: user("Library/Logs/sturnus.log"),
            grants: if mac {
                user("Library/Caches/org.Zellij-Contributors.Zellij/permissions.kdl")
            } else {
                user(".cache/zellij/permissions.kdl")
            },
            bin: user(".local/bin"),
            cache: named("STURNUS_CACHE").unwrap_or_else(|| user(".cache/sturnus")),
            mail: named("AMAIL_HOME").unwrap_or_else(|| format!("/tmp/amail-{uid}")),
            relays: py::pjoin(&py::dirname(&conf), "relays.json"),
            access: py::pjoin(&py::dirname(&conf), "access.json"),
            agentdeck: Agentdeck {
                share: user(".local/share/agentdeck"),
                conf: user(".config/agentdeck"),
                cache: user(".cache/agentdeck"),
                unit: user(".config/systemd/user/agentdeck.service"),
            },
            mac,
            uid,
            path: var("PATH").unwrap_or_else(|| "/usr/bin:/bin".into()),
            exe: program.exe,
            app: program.app,
            version: program.version,
            share,
            conf,
            tasks,
            record,
            run: hands.run,
            sleep: hands.sleep,
            now: hands.now,
            fetch: hands.fetch,
            r#become: hands.r#become,
            served: hands.served,
            tailnet: hands.tailnet,
        }
    }

    /// This machine's: its home and environment, this program, and hands that do what they say. (The tailnet is
    /// asked only where the settings let it in, as the command line has it.)
    pub fn real() -> Setup {
        let var = |k: &str| std::env::var(k).ok();
        let home = py::expanduser("~");
        let exe = std::env::current_exe()
            .map(|p| p.canonicalize().unwrap_or(p))
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let program = Program {
            exe,
            app: sturnus_deck::app_dir().to_string_lossy().into_owned(),
            version: sturnus_deck::VERSION.to_string(),
        };
        let conf = var("STURNUS_CONF")
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| format!("{home}/.config/sturnus/config.json"));
        let tailnet: Arc<dyn Tailnet> =
            if tailnet::wanted(&sturnus_deck::config::config_at(conf.as_ref())) {
                Arc::new(Tailscale::default())
            } else {
                Arc::new(NoTailnet)
            };
        let hands = Hands {
            run: Arc::new(|r: &Run| r.go()),
            sleep: Arc::new(|s| std::thread::sleep(std::time::Duration::from_secs_f64(s.max(0.0)))),
            now: Arc::new(sturnus_base::now),
            fetch: Arc::new(sturnus_deck::fetch::fetch),
            r#become: Arc::new(|argv: &[String]| {
                use std::os::unix::process::CommandExt;
                let Some((program, args)) = argv.split_first() else {
                    anyhow::bail!("nothing to become");
                };
                let e = std::process::Command::new(program).args(args).exec();
                Err(os_err(e, program))
            }),
            served: Arc::new(Served::new(Arc::new(RealServe))),
            tailnet,
        };
        Setup::of(&home, &var, cfg!(target_os = "macos"), program, hands)
    }

    /// `A.get(CONF, {}) or {}`: the settings file as it is, without what is usual laid under it.
    pub fn conf_file(&self) -> Map<String, Value> {
        match read_json(&self.conf) {
            Some(Value::Object(c)) => c,
            _ => Map::new(),
        }
    }

    /// `config()`: the settings, with what is usual laid under them.
    pub fn config(&self) -> Value {
        sturnus_deck::config::config_at(self.conf.as_ref())
    }

    /// `os.path.expanduser(p)` for this home: `~` and `~/…`.
    pub fn expand(&self, p: &str) -> String {
        if p == "~" {
            self.home.clone()
        } else if let Some(rest) = p.strip_prefix("~/") {
            format!("{}/{rest}", self.home.trim_end_matches('/'))
        } else {
            p.to_string()
        }
    }
}

/// `sys.exit(words)`: the words go to stderr as they are, and the program exits 1.
#[derive(Debug)]
pub struct Exit(pub String);

impl std::fmt::Display for Exit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Exit {}

/// What a step that failed says before the program exits 1: `sys.exit`'s words as they are; anything else (where the
/// Python ends with a traceback) as `sturnus: <what Python's str() of it says>`.
pub fn said_of(e: &anyhow::Error) -> String {
    match e.downcast_ref::<Exit>() {
        Some(Exit(words)) => words.clone(),
        None => format!("sturnus: {}", py::str_of(e)),
    }
}

fn say(out: &mut dyn Write, text: &str) {
    let _ = writeln!(out, "{text}");
    let _ = out.flush();
}

/// `main`'s three branches (9288 to 9293), ARGV being what follows the program's name: what each prints, and what it
/// exits with.
pub fn main(s: &Setup, argv: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let has = |flag: &str| argv.iter().any(|a| a == flag);
    let done = match argv.first().map(String::as_str) {
        Some("install") => {
            let src = match argv.iter().position(|a| a == "--from") {
                Some(i) => argv
                    .get(i + 1)
                    .cloned()
                    .ok_or_else(|| py::raise("IndexError", "list index out of range")),
                None => Ok(s.app.clone()),
            };
            src.and_then(|src| install(s, &src, !has("--no-service")))
        }
        Some("upgrade") => return upgrade(s, argv, out, err),
        Some("uninstall") => uninstall(s, has("--purge"), !has("--no-service")),
        _ => Err(py::raise("ValueError", "not a command of installing")),
    };
    match done {
        Ok(text) => {
            say(out, &text);
            0
        }
        Err(e) => {
            say(err, &said_of(&e));
            1
        }
    }
}

/// This account's own folder, as the system has it (not what HOME says).
fn account_home() -> Option<String> {
    // SAFETY: getpwuid gives a record of the process's own (or null); its text is copied before anything else asks.
    unsafe {
        let pw = libc::getpwuid(libc::getuid());
        if pw.is_null() || (*pw).pw_dir.is_null() {
            return None;
        }
        Some(
            std::ffi::CStr::from_ptr((*pw).pw_dir)
                .to_string_lossy()
                .into_owned(),
        )
    }
}

/// Why this run may not touch the service, or None. The service is the account's: one launchd job in `gui/<uid>`
/// (one systemd user unit), wherever HOME points. Run with HOME set to another folder (a trial, a test's home),
/// `install` would stop the person's own deck and start one on that folder's files in its place, and `uninstall`
/// would stop it and take its https away. So with HOME (as it is, links followed) not ACCOUNT's own folder, only
/// `--no-service` goes on. (The Python has no such check: its tests kept the service manager away by stand-ins.)
pub fn not_this_account(home: &str, account: Option<&str>, argv: &[String]) -> Option<String> {
    if argv.iter().any(|a| a == "--no-service") {
        return None;
    }
    let account = account?;
    (py::realpath(home) != py::realpath(account)).then(|| {
        format!(
            "sturnus: HOME is {home}, not this account's own folder ({account}): the service is the account's, \
             one for all of it. Nothing was changed. With --no-service this works in that folder alone."
        )
    })
}

/// `main` for installing, on this machine.
pub fn cli(argv: &[String]) -> i32 {
    if let Some(why) = not_this_account(&py::expanduser("~"), account_home().as_deref(), argv) {
        eprintln!("{why}");
        return 1;
    }
    main(
        &Setup::real(),
        argv,
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    )
}

// ---------- what the Python's os and shutil do, with Python's words for what goes wrong ----------

/// An error of the system as Python raises it for a call on P: its class and its words
/// (`FileNotFoundError: [Errno 2] No such file or directory: 'p'`).
pub(crate) fn os_err(e: std::io::Error, p: &str) -> anyhow::Error {
    py::raise(py::os_error_kind(&e), py::os_error(&e, Some(p)))
}

/// The same for a call on two paths (`os.replace`, `os.symlink`): `[Errno 21] Is a directory: 'a' -> 'b'`.
pub(crate) fn os_err2(e: std::io::Error, a: &str, b: &str) -> anyhow::Error {
    let words = match e.raw_os_error() {
        Some(n) => format!(
            "[Errno {n}] {}: {} -> {}",
            py::strerror(n),
            py::repr_str(a),
            py::repr_str(b)
        ),
        None => e.to_string(),
    };
    py::raise(py::os_error_kind(&e), words)
}

/// A JSON file read as `json.load` reads it; none when it is not there, cannot be read, or is no JSON.
pub(crate) fn read_json(p: &str) -> Option<Value> {
    py::loads(&std::fs::read_to_string(p).ok()?).ok()
}

/// `os.path.islink(p)`.
pub(crate) fn islink(p: &str) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())
}

/// `os.remove(p)`.
pub(crate) fn remove(p: &str) -> anyhow::Result<()> {
    std::fs::remove_file(p).map_err(|e| os_err(e, p))
}

/// `os.symlink(to, link)`.
pub(crate) fn symlink(to: &str, link: &str) -> anyhow::Result<()> {
    std::os::unix::fs::symlink(to, link).map_err(|e| os_err2(e, to, link))
}

/// `os.makedirs(d, exist_ok=True)`.
pub(crate) fn makedirs(d: &str) -> anyhow::Result<()> {
    if d.is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(d).map_err(|e| os_err(e, d))
}

/// `os.makedirs(d)`: an error when it is there already.
pub(crate) fn makedirs_new(d: &str) -> anyhow::Result<()> {
    let parent = py::dirname(d);
    if !parent.is_empty() && !py::exists(&parent) {
        makedirs(&parent)?;
    }
    std::fs::DirBuilder::new()
        .mode(0o777)
        .create(d)
        .map_err(|e| os_err(e, d))
}

/// `os.utime(p, ns=(atime, mtime))` from a file's own times, a link followed.
fn times_of(from: &std::fs::Metadata, to: &str) -> std::io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    let times = [
        libc::timespec {
            tv_sec: from.atime() as _,
            tv_nsec: from.atime_nsec() as _,
        },
        libc::timespec {
            tv_sec: from.mtime() as _,
            tv_nsec: from.mtime_nsec() as _,
        },
    ];
    utimens(to, &times)
}

/// `utimensat(AT_FDCWD, p, times, 0)`.
pub(crate) fn utimens(p: &str, times: &[libc::timespec; 2]) -> std::io::Result<()> {
    let c = std::ffi::CString::new(p).map_err(std::io::Error::other)?;
    // SAFETY: utimensat reads the path and the two times given.
    if unsafe { libc::utimensat(libc::AT_FDCWD, c.as_ptr(), times.as_ptr(), 0) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// `shutil.copystat(src, dst)`, as far as this port needs it: the times and the mode bits.
fn copystat(src: &str, dst: &str) -> anyhow::Result<()> {
    let m = std::fs::metadata(src).map_err(|e| os_err(e, src))?;
    times_of(&m, dst).map_err(|e| os_err(e, dst))?;
    std::fs::set_permissions(
        dst,
        std::fs::Permissions::from_mode(m.permissions().mode() & 0o7777),
    )
    .map_err(|e| os_err(e, dst))
}

/// `shutil.copy2(src, dst)`: the bytes, then the times and the mode (a link followed).
pub(crate) fn copy2(src: &str, dst: &str) -> anyhow::Result<()> {
    let mut from = std::fs::File::open(src).map_err(|e| os_err(e, src))?;
    let mut to = std::fs::File::create(dst).map_err(|e| os_err(e, dst))?;
    std::io::copy(&mut from, &mut to).map_err(|e| os_err(e, src))?;
    drop(to);
    copystat(src, dst)
}

/// `shutil.copytree(src, dst)`: DST made, everything in SRC copied into it, links followed (a link to a folder copied
/// as a folder), what failed gathered and given at the end as `shutil.Error` gives it.
pub(crate) fn copytree(src: &str, dst: &str) -> anyhow::Result<()> {
    copytree_of(src, dst).map_err(|e| match e {
        CopyError::Os(words) => py::raise("OSError", words),
        many => py::raise("Error", many.to_string()),
    })
}

fn copytree_of(src: &str, dst: &str) -> Result<(), CopyError> {
    use std::os::unix::ffi::OsStrExt;
    // (os.scandir's order is the system's; kept)
    let entries: Vec<std::fs::DirEntry> = std::fs::read_dir(src)
        .map_err(|e| CopyError::Os(py::os_error(&e, Some(src))))?
        .filter_map(Result::ok)
        .collect();
    makedirs_new(dst).map_err(|e| CopyError::Os(py::str_of(&e)))?;
    let mut errors = Vec::new();
    for e in entries {
        let name = String::from_utf8_lossy(e.file_name().as_bytes()).into_owned();
        let (from, to) = (py::pjoin(src, &name), py::pjoin(dst, &name));
        let dir = std::fs::metadata(&from).is_ok_and(|m| m.is_dir());
        let got = if dir {
            copytree_of(&from, &to)
        } else {
            copy2(&from, &to).map_err(|e| CopyError::Os(py::str_of(&e)))
        };
        match got {
            Ok(()) => {}
            Err(CopyError::Many(v)) => errors.extend(v),
            Err(CopyError::Os(why)) => errors.push((from, to, why)),
        }
    }
    if let Err(why) = copystat(src, dst) {
        errors.push((src.to_string(), dst.to_string(), py::str_of(&why)));
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(CopyError::Many(errors))
    }
}

/// `shutil.move(src, dst)`: renamed; into DST when it is a folder; copied and removed where a rename cannot be
/// made.
pub(crate) fn move_path(src: &str, dst: &str) -> anyhow::Result<()> {
    let mut real = dst.to_string();
    if py::isdir(dst) {
        if same_file(src, dst) {
            return std::fs::rename(src, dst).map_err(|e| os_err2(e, src, dst));
        }
        real = py::pjoin(dst, &py::basename(src.trim_end_matches('/')));
        if py::exists(&real) {
            return Err(py::raise(
                "Error",
                format!("Destination path '{real}' already exists"),
            ));
        }
    }
    if std::fs::rename(src, &real).is_ok() {
        return Ok(());
    }
    if islink(src) {
        let to = std::fs::read_link(src).map_err(|e| os_err(e, src))?;
        symlink(&to.to_string_lossy(), &real)?;
        remove(src)
    } else if py::isdir(src) {
        let (s, r) = (
            format!("{}/", py::abspath(src).trim_end_matches('/')),
            format!("{}/", py::abspath(&real).trim_end_matches('/')),
        );
        if r.starts_with(&s) {
            return Err(py::raise(
                "Error",
                format!("Cannot move a directory '{src}' into itself '{real}'."),
            ));
        }
        py::copytree(src, &real, &|_| false).map_err(|e| py::raise("Error", e.to_string()))?;
        py::rmtree(src.as_ref());
        Ok(())
    } else {
        copy2(src, &real)?;
        remove(src)
    }
}

/// `os.path.samefile(a, b)`, false where either cannot be looked at.
fn same_file(a: &str, b: &str) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(x), Ok(y)) => x.dev() == y.dev() && x.ino() == y.ino(),
        _ => false,
    }
}

/// `'\n'.join(x for x in xs if x)`.
pub(crate) fn lines<S: AsRef<str>>(xs: &[S]) -> String {
    xs.iter()
        .map(AsRef::as_ref)
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}
