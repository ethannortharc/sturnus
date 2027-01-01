//! Putting a version in place and taking everything out again. (`sturnus`: `PLUGIN_GRANTS` 8824, `grant_zellij` 8825,
//! `ungrant_zellij` 8835, `FILES` 8899, `move_into` 8902, `adopt` 8928, `install` 8957, `uninstall` 9024.)

use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use regex::Regex;
use serde_json::{Map, Value, json};
use sturnus_base::py;
use sturnus_base::run::Run;
use sturnus_deck::config::{defaults, read_whole, save_config_at};
use sturnus_deck::pages::{relays_off, serve_https};
use sturnus_deck::tailnet::tailnet_urls;

use super::release::{A_VERSION, newer};
use super::service::{service, state, systemctl, write_unit};
use super::{
    Exit, Setup, copy2, copytree, islink, lines, makedirs, makedirs_new, os_err, os_err2, remove,
    symlink,
};

pub const PLUGIN_GRANTS: [&str; 5] = [
    "ChangeApplicationState",
    "ReadApplicationState",
    "ReadCliPipes",
    "WriteToStdin",
    "StartWebServer",
];

/// What a version's folder holds: the program (a copy of the one being installed), `amail` (a link to it beside it:
/// the same program started by that name), `VERSION` (the compiled version, written), and from the folder installed
/// from, where they are there, the teams' skills, the README, the licence, the page and the Zellij plugin. (The
/// Python's holds its scripts and its modules.)
pub const FILES: [&str; 8] = [
    "sturnus",
    "amail",
    "teams",
    "VERSION",
    "README.md",
    "LICENSE",
    "web",
    "zellij-jump.wasm",
];

/// What stands at `~/.local/bin/amail` (`packaging/amail`): not a link to the program, as `sturnus` beside it is,
/// but one small file that sh and Python both read, each becoming the installed program. The hooks, the status
/// line and the git hook name that path, and a session keeps the command it started with for as long as it runs:
/// before 0.45 that was `PYTHON ~/.local/bin/amail hook …`, and Python given a link to a compiled program fails.
/// With this file every session open across the change from the Python version keeps its hooks.
pub const AMAIL_AT_BIN: &str = include_str!("../../../../packaging/amail");

/// The line of `AMAIL_AT_BIN` it is known by, whatever else a later version of it says.
const AMAIL_AT_BIN_MARK: &str = "exec \"$HOME/.local/share/sturnus/current/amail\" \"$@\"";

/// `bin/amail` put in place: written whole beside it, then moved over what is there in one step (a hook of a
/// session may start it at any moment; the Python removed the link and made it again).
fn put_amail(s: &Setup) -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let to = py::pjoin(&s.bin, "amail");
    let tmp = py::pjoin(&s.bin, &format!(".amail-{}.new", std::process::id()));
    let put = (|| {
        write_text(&tmp, AMAIL_AT_BIN)?;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| os_err(e, &tmp))?;
        std::fs::rename(&tmp, &to).map_err(|e| os_err2(e, &tmp, &to))
    })();
    if put.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    put
}

/// Whether what stands at `bin/amail` is this program's own file (and not a link, which `uninstall` knows by where
/// it leads, nor a file of the person's).
fn amail_at_bin_is_ours(path: &str) -> bool {
    !islink(path) && std::fs::read_to_string(path).is_ok_and(|t| t.contains(AMAIL_AT_BIN_MARK))
}

/// `"<wasm>" { … }` and the line end after it: a plugin's grants in Zellij's file.
fn granted(wasm: &str) -> Regex {
    Regex::new(&format!(r#""{}" \{{[^}}]*\}}\n?"#, regex::escape(wasm)))
        .expect("an escaped path makes a pattern")
}

fn write_text(f: &str, text: &str) -> anyhow::Result<()> {
    std::fs::write(f, text).map_err(|e| os_err(e, f))
}

/// Zellij asks the person before a plugin may act; the deck's plugin gets its three grants once, by its path.
pub fn grant_zellij(s: &Setup) -> anyhow::Result<()> {
    let f = &s.grants;
    makedirs(&py::dirname(f))?;
    let had = if py::exists(f) {
        py::read_text(f)?
    } else {
        String::new()
    };
    let rest = granted(&s.wasm).replace_all(&had, "");
    let grants: String = PLUGIN_GRANTS.iter().map(|p| format!("    {p}\n")).collect();
    write_text(f, &format!("{rest}\"{}\" {{\n{grants}}}\n", s.wasm))
}

/// The grants of the plugin at WASM taken out of Zellij's file (the deck's own, or agentdeck's).
pub fn ungrant_zellij(s: &Setup, wasm: &str) -> anyhow::Result<()> {
    let f = &s.grants;
    if py::exists(f) {
        let rest = granted(wasm)
            .replace_all(&py::read_text(f)?, "")
            .into_owned();
        write_text(f, &rest)?;
    }
    Ok(())
}

/// What OLD holds goes into NEW, then OLD goes. A file NEW has already stays, and OLD's is kept beside it as
/// <name>.agentdeck. When one is a link to the other, the folder stays as it is, under NEW's name.
pub fn move_into(old: &str, new: &str) -> anyhow::Result<()> {
    if !py::isdir(old) {
        return Ok(());
    }
    if py::realpath(old) == py::realpath(new) {
        if islink(new) {
            remove(new)?;
            super::move_path(old, new)?;
        } else if islink(old) {
            remove(old)?;
        }
        return Ok(());
    }
    if !py::isdir(new) {
        std::fs::create_dir_all(new).map_err(|e| os_err(e, new))?;
        // (shutil.copymode)
        let mode = std::fs::metadata(old)
            .map_err(|e| os_err(e, old))?
            .permissions();
        std::fs::set_permissions(new, mode).map_err(|e| os_err(e, new))?;
    }
    use std::os::unix::ffi::OsStrExt;
    let names: Vec<String> = std::fs::read_dir(old)
        .map_err(|e| os_err(e, old))?
        .filter_map(Result::ok)
        .map(|e| String::from_utf8_lossy(e.file_name().as_bytes()).into_owned())
        .collect();
    for f in names {
        let to = py::pjoin(new, &f);
        let to = if py::lexists(&to) {
            format!("{to}.agentdeck")
        } else {
            to
        };
        super::move_path(&py::pjoin(old, &f), &to)?;
    }
    if islink(old) {
        remove(old)?;
    } else {
        py::rmtree(old.as_ref());
    }
    Ok(())
}

/// The first install takes over an agentdeck one (this app's name before): its settings, sign-ins, keys and caches
/// move here, its service, its plugin's grant and its folder go. Run once this version's own links are in place.
pub fn adopt(s: &Setup, with_service: bool) -> anyhow::Result<String> {
    let old = &s.agentdeck;
    if ![&old.share, &old.conf, &old.cache, &old.unit]
        .iter()
        .any(|p| py::lexists(p))
    {
        return Ok(String::new());
    }
    // (its service may be running on these files: leave it all. Where systemd is, that is: on macOS its unit file is
    // a leftover that runs nothing, and agentdeck is taken over all the same. Fixed in 0.45.1: there too it was said
    // to be "still installed with its service")
    if !with_service && !s.mac && py::exists(&old.unit) {
        return Ok("agentdeck is still installed with its service: `./sturnus install` with the service takes it over".into());
    }
    // (systemctl only where systemd is: on macOS a unit file of agentdeck's is a leftover, and is only removed. Fixed
    // in 0.45.1: the Python ran systemctl there too)
    let systemd = with_service && !s.mac;
    if systemd && py::exists(&old.unit) {
        // (before this one's service takes the port)
        systemctl(s, &["disable", "--now", "agentdeck.service"]);
    }
    if py::exists(&old.unit) {
        remove(&old.unit)?;
        if systemd {
            systemctl(s, &["daemon-reload"]);
        }
    }
    move_into(&old.conf, &py::dirname(&s.conf))?;
    move_into(&old.cache, &s.cache)?;
    let mut c = s.conf_file();
    // (a `source` that is no text is left as it is: the Python fails on it, at `os.path.join`)
    let named = c
        .get("source")
        .and_then(Value::as_str)
        .filter(|v| !v.is_empty());
    if let Some(source) = named.map(String::from)
        && !py::exists(&py::pjoin(&source, "sturnus"))
    {
        // (it named the agentdeck folder; install sets this one's)
        c.shift_remove("source");
        sturnus_base::put(&s.conf, &Value::Object(c), true).map_err(|e| os_err(e, &s.conf))?;
    }
    let link = py::pjoin(&s.bin, "agentdeck");
    if islink(&link) && py::realpath(&link).starts_with(&old.share) {
        remove(&link)?;
    }
    ungrant_zellij(s, &py::pjoin(&old.share, "zellij-jump.wasm"))?;
    py::rmtree(old.share.as_ref());
    Ok(
        "took over agentdeck: its settings, sign-ins and caches moved here; its service and folder removed"
            .into(),
    )
}

/// Where a version's folder DEST is made before its check: beside it, `versions/.<version>.new`. (A name of its own,
/// with no number of the process in it: one left by an install that was stopped is emptied by the next.)
fn beside(dest: &str) -> String {
    py::pjoin(&py::dirname(dest), &format!(".{}.new", py::basename(dest)))
}

/// A version's folder made anew at AT from SRC, with what `FILES` names: the program a copy of this one, `amail` a link
/// to it, `VERSION` written, the rest copied from SRC where it is there. What fails takes AT away again.
fn put_version(s: &Setup, src: &str, at: &str) -> anyhow::Result<()> {
    makedirs(&py::dirname(at))?;
    // (what an install that was stopped left there, a folder or a link: taken away as what it is)
    take_away(at)?;
    let made = (|| {
        makedirs_new(at)?;
        for f in FILES {
            let to = py::pjoin(at, f);
            match f {
                "sturnus" => copy2(&s.exe, &to)?,
                "amail" => symlink("sturnus", &to)?,
                "VERSION" => write_text(&to, &format!("{}\n", s.version))?,
                _ => {
                    let p = py::pjoin(src, f);
                    if py::isdir(&p) {
                        copytree(&p, &to)?;
                    } else if py::exists(&p) {
                        copy2(&p, &to)?;
                    }
                }
            }
        }
        anyhow::Ok(())
    })();
    if made.is_err() {
        py::rmtree(at.as_ref());
    }
    made
}

/// Where what was at DEST is set aside while a new folder is moved in, where the two cannot change places in one
/// step: beside it, `versions/.<version>.old`.
fn aside(dest: &str) -> String {
    py::pjoin(&py::dirname(dest), &format!(".{}.old", py::basename(dest)))
}

/// What is at P taken away, a link or a folder.
fn take_away(p: &str) -> anyhow::Result<()> {
    if islink(p) {
        remove(p)?;
    } else {
        py::rmtree(p.as_ref());
    }
    Ok(())
}

/// A and B change places in one step, where the system can do that (`renamex_np` with `RENAME_SWAP` on macOS,
/// `renameat2` with `RENAME_EXCHANGE` on Linux): whether they did. Where it cannot (an older system, a file system
/// without it), nothing has changed.
fn exchange(a: &str, b: &str) -> bool {
    let (Ok(a), Ok(b)) = (
        std::ffi::CString::new(a.as_bytes()),
        std::ffi::CString::new(b.as_bytes()),
    ) else {
        return false;
    };
    // SAFETY: both are NUL-ended paths that live through the call, which changes two names in the file system and
    // nothing of this process.
    #[cfg(target_os = "macos")]
    let r = unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) };
    #[cfg(target_os = "linux")]
    let r = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            a.as_ptr(),
            libc::AT_FDCWD,
            b.as_ptr(),
            libc::RENAME_EXCHANGE,
        )
    };
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let r = {
        let _ = (&a, &b);
        -1
    };
    r == 0
}

/// The folder MADE (checked) moved to DEST in place of what is there. The two change places in one step, so that at
/// no moment is there nothing at DEST (`current` points at it, and the program running may be the one in it,
/// installing itself again), and what was there is then taken away. Where the system cannot do that, what was there
/// is set aside first (`aside`), and put back where the move fails; an install stopped between those two moves is
/// put right by the next (`put_back`).
fn move_in(made: &str, dest: &str) -> anyhow::Result<()> {
    if !py::lexists(dest) {
        return std::fs::rename(made, dest).map_err(|e| os_err2(e, made, dest));
    }
    if exchange(made, dest) {
        return take_away(made); // (what was at DEST is at MADE now)
    }
    let old = aside(dest);
    take_away(&old)?;
    std::fs::rename(dest, &old).map_err(|e| os_err2(e, dest, &old))?;
    if let Err(e) = std::fs::rename(made, dest) {
        let _ = std::fs::rename(&old, dest);
        return Err(os_err2(e, made, dest));
    }
    take_away(&old)
}

/// What installs that were stopped while a folder was being moved in set aside (`versions/.<version>.old`), of
/// whichever version: put back where its place is empty, so that the version in use is whole again; else a leftover,
/// taken away. Done before anything else of an install, whatever that install then comes to. (Found by the second
/// look at the fix round: it was done for the version being installed alone, and after its source was looked at.)
fn put_back(s: &Setup) -> anyhow::Result<()> {
    let versions = py::pjoin(&s.share, "versions");
    let Ok(there) = std::fs::read_dir(&versions) else {
        return Ok(());
    };
    for name in there.filter_map(|e| e.ok()?.file_name().into_string().ok()) {
        let Some(version) = name
            .strip_prefix('.')
            .and_then(|n| n.strip_suffix(".old"))
            .filter(|v| !v.is_empty())
        else {
            continue;
        };
        let (old, dest) = (py::pjoin(&versions, &name), py::pjoin(&versions, version));
        if py::lexists(&dest) {
            take_away(&old)?;
        } else {
            std::fs::rename(&old, &dest).map_err(|e| os_err2(e, &old, &dest))?;
        }
    }
    Ok(())
}

/// Seconds what an upgrade unpacked is left alone by another one (`unpacked_away`).
const UNPACKED_KEPT: f64 = 3600.0;

/// Three versions kept to go back to: the older ones taken away, never DEST (the one just installed).
fn keep_three(s: &Setup, dest: &str) -> anyhow::Result<()> {
    let mut old: Vec<(f64, String)> = Vec::new();
    for v in py::glob(&py::pjoin(&py::pjoin(&s.share, "versions"), "*")) {
        old.push((py::getmtime(&v).map_err(|e| os_err(e, &v))?, v));
    }
    old.sort_by(|a, b| a.0.total_cmp(&b.0));
    let keep = old.len().saturating_sub(3);
    for (_, v) in &old[..keep] {
        if py::realpath(v) != py::realpath(dest) {
            py::rmtree(v.as_ref());
        }
    }
    Ok(())
}

/// What the upgrades to versions before VER unpacked (`<share>/src/sturnus-<version>`, some 100 MB each) taken away: a
/// version's own files are in its folder under `versions`, and an upgrade unpacks anew. (Until 0.63.0 each was left
/// there for good.) Only folders of such a name that lie right there, with no link on the way to them, and as they were
/// unpacked (`as_unpacked`): what somebody keeps there is theirs. Never SRC, which this install is from, nor one it lies
/// in, by whatever name it was given; and none that came there less than `UNPACKED_KEPT` ago: another upgrade may be
/// about to install from it.
fn unpacked_away(s: &Setup, ver: &str, src: &str) {
    // (a folder itself: of a link nothing is said)
    let folder = |p: &Path| std::fs::symlink_metadata(p).ok().filter(|m| m.is_dir());
    let all = Path::new(&s.share).join("src");
    if folder(&all).is_none() {
        return;
    }
    let of = |m: &Metadata| (m.dev(), m.ino());
    let from: Vec<_> = Path::new(src)
        .ancestors()
        .filter_map(|p| Some(of(&std::fs::metadata(p).ok()?)))
        .collect();
    for e in std::fs::read_dir(&all).into_iter().flatten().flatten() {
        let name = e.file_name();
        let Some(v) = (name.to_str().and_then(|n| n.strip_prefix("sturnus-")))
            .filter(|v| A_VERSION.is_match(v) && newer(ver, v).unwrap_or(false))
        else {
            continue;
        };
        let Some(m) = folder(&e.path()) else {
            continue;
        };
        // (since it was put there: its `mtime` is what the archive says, the time of the version's commit)
        let long_there = (s.now)() - m.ctime() as f64 >= UNPACKED_KEPT;
        if long_there && !from.contains(&of(&m)) && as_unpacked(&e.path(), v) {
            py::rmtree(&e.path());
        }
    }
}

/// Whether the folder P is the release of version V as an upgrade unpacked it, and nothing was put into it or changed in
/// it since: it says that version, and all in it, itself too, is of the one time an archive gives its members (the
/// version's commit's). A checkout of somebody's under such a name is not, nor a release they put a note into.
fn as_unpacked(p: &Path, v: &str) -> bool {
    let time = |m: &Metadata| (m.mtime(), m.mtime_nsec());
    let Some(one) = std::fs::symlink_metadata(p).ok().map(|m| time(&m)) else {
        return false;
    };
    if !std::fs::read_to_string(p.join("VERSION")).is_ok_and(|said| said.trim() == v) {
        return false;
    }
    let mut folders = vec![p.to_path_buf()];
    while let Some(d) = folders.pop() {
        let Ok(all) = std::fs::read_dir(&d) else {
            return false;
        };
        for e in all {
            // (what a link stands for is not looked at: an archive has none)
            let Some((path, m)) = (e.ok()).and_then(|e| Some((e.path(), e.metadata().ok()?)))
            else {
                return false;
            };
            if time(&m) != one || !(m.is_dir() || m.is_file()) {
                return false;
            }
            if m.is_dir() {
                folders.push(path);
            }
        }
    }
    true
}

/// Where the program the service runs stands on macOS: one place for every version (`<share>/sturnus`), a copy of
/// the version's own. macOS keeps what the person allowed a program (to read their Documents folder, and the like) by
/// the place the program is at and by who signed it: run from `versions/<version>/sturnus`, every version was a new
/// program to it, and the person was asked again at each install. Here a program signed with a developer's identity
/// (a release's) is asked about once; one signed by the linker alone (built from the source) is known by its very
/// bytes, and is asked about after every build wherever it stands. (The program finds its page from here by
/// `sturnus_deck::app_from`.) On Linux nothing keeps such a list, and the service runs `current/sturnus` as before.
pub fn service_program(s: &Setup) -> String {
    py::pjoin(&s.share, "sturnus")
}

/// The program of the version at DEST copied to where the service runs it (`service_program`), put there in one step: a
/// service running the older copy keeps its own file until it is started again. The place it now stands at.
fn put_service_program(s: &Setup, dest: &str) -> anyhow::Result<String> {
    // (made ready under a name of this install's own, so that two installs at once never write one file; what an
    // install that was ended left under such a name an hour ago or more is cleared away)
    let (to, tmp) = (
        service_program(s),
        py::pjoin(&s.share, &format!(".sturnus.new.{}", std::process::id())),
    );
    for e in std::fs::read_dir(&s.share).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let old = e
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|d| d.as_secs() > 3600);
        if (name == ".sturnus.new" || name.starts_with(".sturnus.new.")) && old {
            if e.file_type().is_ok_and(|kind| kind.is_dir()) {
                let _ = std::fs::remove_dir_all(e.path());
            } else {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    if py::lexists(&tmp) {
        remove(&tmp)?;
    }
    copy2(&py::pjoin(dest, "sturnus"), &tmp)?;
    if let Err(e) = std::fs::rename(&tmp, &to) {
        let _ = std::fs::remove_file(&tmp);
        return Err(os_err2(e, &tmp, &to));
    }
    Ok(to)
}

/// A folder for what the check copies to look at (`STURNUS_CHECK_DIR`: `sturnus_deck::check::aside`), in the share
/// folder under a name of this install's own; what an install that was ended left under such a name an hour ago or
/// more is cleared away. None where it cannot be made: the check then keeps its copies in the temporary folder.
fn check_dir(s: &Setup) -> Option<String> {
    use std::os::unix::fs::DirBuilderExt;
    for e in std::fs::read_dir(&s.share).into_iter().flatten().flatten() {
        let old = e
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|d| d.as_secs() > 3600);
        if old && e.file_name().to_string_lossy().starts_with(".check.") {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
    let dir = py::pjoin(&s.share, &format!(".check.{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::DirBuilder::new().mode(0o700).create(&dir).ok()?;
    Some(dir)
}

/// Install this program, with the files beside it taken from SRC (where its page, its skills and its Zellij plugin
/// are), as the version in use: its folder made and checked, `current` switched to it, the plugin granted, the links
/// put in `bin`, agentdeck taken over, the settings told where it came from, the agents' hooks written, and (with
/// the service) the service written, started and waited for, https and the tailnet's addresses. What it did, a line
/// each.
pub fn install(s: &Setup, src: &str, with_service: bool) -> anyhow::Result<String> {
    put_back(s)?;
    let src = py::realpath(src);
    if !py::isfile(&py::pjoin(&src, "web/index.html")) {
        return Err(Exit(format!(
            "sturnus: {src} holds no Sturnus (no web/index.html)"
        ))
        .into());
    }
    // (they are written once the new version is in its place: with settings that cannot be, it would end half way)
    if let Err(e) = read_whole(s.conf.as_ref()) {
        return Err(Exit(format!("sturnus: nothing was installed: {e}")).into());
    }
    let ver = s.version.clone();
    let dest = py::pjoin(&py::pjoin(&s.share, "versions"), &ver);
    // (made beside its place and checked there, moved in only once its check has passed: a check that fails leaves
    // what was there, the folder of the version in use too. Fixed in 0.45.1: the Python emptied it first)
    let made = (py::realpath(&dest) != src).then(|| beside(&dest));
    if let Some(made) = &made {
        put_version(s, &src, made)?;
    }
    let checked = made.as_deref().unwrap_or(&dest);
    // (the new version proves it can read this machine before it becomes the current one. What it copies to look
    // at lies in a folder of this install's, taken away when the check is over however it ended: a check that
    // runs over its time is ended, and clears nothing away itself)
    let aside = check_dir(s);
    let mut chk = Run::new([py::pjoin(checked, "sturnus"), "check".into()]).timeout(120.0);
    if let Some(aside) = &aside {
        let mut env: sturnus_base::run::Env = std::env::vars_os()
            .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
            .collect();
        env.insert("STURNUS_CHECK_DIR".into(), aside.clone());
        chk = chk.env(env);
    }
    let chk = (s.run)(&chk);
    if let Some(aside) = &aside {
        let _ = std::fs::remove_dir_all(aside);
    }
    if chk.returncode != 0 {
        if let Some(made) = &made {
            py::rmtree(made.as_ref());
        }
        return Err(Exit(format!(
            "sturnus {ver} failed its check, the current version stays:\n{}",
            py::tail(chk.said(), 1500)
        ))
        .into());
    }
    if let Some(made) = &made {
        move_in(made, &dest)?;
    }
    // (on macOS the service's own copy, at the place that stays: with the service, and wherever there is one already,
    // so that an install with no service leaves the service the version it will find current at its next start. Made
    // before `current` is switched: where it cannot be made, the version in use stays)
    let program = if s.mac && (with_service || py::lexists(&service_program(s))) {
        Some(put_service_program(s, &dest)?)
    } else {
        None
    };
    let cur = py::pjoin(&s.share, "current");
    let tmp = format!("{cur}.new");
    if py::lexists(&tmp) {
        remove(&tmp)?;
    }
    symlink(&dest, &tmp)?;
    std::fs::rename(&tmp, &cur).map_err(|e| os_err2(e, &tmp, &cur))?;
    copy2(&py::pjoin(&dest, "zellij-jump.wasm"), &s.wasm)?;
    grant_zellij(s)?;
    makedirs(&s.bin)?;
    let link = py::pjoin(&s.bin, "sturnus");
    if py::lexists(&link) {
        remove(&link)?;
    }
    symlink(&py::pjoin(&cur, "sturnus"), &link)?;
    put_amail(s)?;
    let took = adopt(s, with_service)?;
    let mut c = Map::new();
    if !src.starts_with(&format!("{}/", py::realpath(&s.share))) {
        // (where upgrade looks: the folder last installed from, never the deck's own copy)
        c.insert("source".into(), json!(src));
    }
    if !py::exists(&s.conf) {
        let usual = defaults();
        c.insert("host".into(), usual["host"].clone());
        c.insert("port".into(), usual["port"].clone());
    }
    save_config_at(s.conf.as_ref(), &c).map_err(|e| os_err(e, &s.conf))?;
    let amail = py::pjoin(&cur, "amail");
    let hooks = (s.run)(&Run::new([amail.as_str(), "install"]).timeout(90.0));
    // (the push lock's git hook, in the repos it guards)
    for repo in lock_repos(&s.conf_file()) {
        let repo = s.expand(&repo);
        if py::isdir(&repo) {
            (s.run)(&Run::new([amail.as_str(), "install-git", repo.as_str()]));
        }
    }
    let hooks = py::strip(&hooks.stdout).to_string();
    if !with_service {
        // (three kept here too. Fixed in 0.45.1: the Python pruned only with the service)
        keep_three(s, &dest)?;
        unpacked_away(s, &ver, &src);
        return Ok(lines(&[
            format!("sturnus {ver} installed (no service)"),
            took,
            hooks,
        ]));
    }
    // (https before the service: it reads the settings as it starts, and one that did not have it yet would give a phone
    // the plain address. Tailscale does not ask whether something listens there already)
    let https = serve_https(&s.config(), true, &*s.served.serve, &*s.tailnet);
    if https.starts_with("https://") {
        let mut on = Map::new();
        on.insert("https".into(), json!(true));
        save_config_at(s.conf.as_ref(), &on).map_err(|e| os_err(e, &s.conf))?;
    }
    write_unit(s, &program.unwrap_or_else(|| py::pjoin(&cur, "sturnus")))?;
    service(s, "start");
    let mut down = String::new();
    let mut up = false;
    // (launchd and systemd start it a moment later)
    for _ in 0..20 {
        if state(s) == "active" {
            up = true;
            break;
        }
        (s.sleep)(0.25);
    }
    if !up {
        let see = if s.mac {
            s.log.as_str()
        } else {
            "journalctl --user -u sturnus"
        };
        down = format!("the service did not start ({}): see {see}", state(s));
    }
    sturnus_deck::access::access_data(Path::new(&s.access), false)
        .map_err(|e| Exit(e.to_string()))?;
    let reach = tailnet_urls(&s.config(), &*s.tailnet);
    // (why https could not be set up, on a line of its own. Fixed in 0.45.1: with no tailnet addresses the Python
    // glued it to the address)
    let reach = [
        if reach.is_empty() {
            String::new()
        } else {
            format!("\ntailnet (your own devices): {reach}")
        },
        if https.is_empty() || https.starts_with("https://") {
            String::new()
        } else {
            format!("\n{https}")
        },
    ]
    .concat();
    // (keep three to go back to)
    keep_three(s, &dest)?;
    unpacked_away(s, &ver, &src);
    let cfg = s.config();
    Ok(lines(&[
        format!(
            "sturnus {ver} installed: http://{}:{}{reach}",
            py::py_str(py::get(&cfg, "host")),
            py::py_str(py::get(&cfg, "port"))
        ),
        "sign in with the token from: sturnus token".into(),
        down,
        took,
        hooks,
    ]))
}

/// The command line of the pre-push hook amail writes, whichever program wrote it: the Python's, its interpreter on
/// the stable path (`exec "<python>" "<…>/amail" prepush "$@"`), and this one's, the stable path alone (`exec
/// "<…>/amail" prepush "$@"`).
static AMAIL_S_HOOK: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
    Regex::new(r#"^exec (?:"[^"]*" )?"([^"]*/amail)" prepush "\$@"$"#).expect("a pattern")
});
/// The line before it in the hook amail writes: nothing is done where amail is not there.
static AMAIL_S_GUARD: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
    Regex::new(r#"^\[ -e "([^"]*/amail)" \] \|\| exit 0$"#).expect("a pattern")
});

/// Whether a pre-push hook is the one amail wrote, and nothing else: its command, once, and beside it only what
/// amail writes around it (the line that does nothing without amail, once at most and for the same amail as the
/// command's; comments; empty lines). A hook that holds a line of the person's own is theirs, amail's command in it or
/// not, and is left whole. (Fixed in 0.45.1: the Python looked for `amail prepush`, which the hook amail writes never
/// holds, `"…/amail" prepush`, and which a hook of the person's own may; and it took any file with amail's comment in
/// it for amail's.)
fn amail_s_hook(text: &str) -> bool {
    let (mut commands, mut guards): (Vec<&str>, Vec<&str>) = (vec![], vec![]);
    for line in text.lines().map(str::trim_end) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // (the amail a line names: the pattern's one group)
        let named = |re: &Regex| re.captures(line).and_then(|c| c.get(1)).map(|m| m.as_str());
        if let Some(amail) = named(&AMAIL_S_GUARD) {
            guards.push(amail);
        } else if let Some(amail) = named(&AMAIL_S_HOOK) {
            commands.push(amail);
        } else {
            return false;
        }
    }
    commands.len() == 1 && guards.len() <= 1 && guards.iter().all(|g| *g == commands[0])
}

/// `c.get('lock_repos', [])`, gone through: the folders named in it. (What is not text in it is passed over.)
fn lock_repos(c: &Map<String, Value>) -> Vec<String> {
    match c.get("lock_repos") {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(Value::as_str)
            .map(String::from)
            .collect(),
        Some(Value::String(s)) => s.chars().map(String::from).collect(),
        Some(Value::Object(o)) => o.keys().cloned().collect(),
        _ => Vec::new(),
    }
}

/// Take everything out again: the service and what it asked of Tailscale, its file and log, the agents' hooks and
/// the push lock's, the plugin's grant, the links, the deck's own folder; with PURGE its settings, caches, mail,
/// tasks and the record of sessions too. What it did, a line each.
pub fn uninstall(s: &Setup, purge: bool, with_service: bool) -> anyhow::Result<String> {
    let mut out: Vec<String> = Vec::new();
    if with_service {
        service(s, "stop");
        serve_https(&s.config(), false, &*s.served.serve, &*s.tailnet);
        relays_off(Path::new(&s.relays), &s.served).map_err(|e| os_err(e, &s.relays))?;
        if py::exists(&s.unit) {
            remove(&s.unit)?;
            service(s, "gone");
        }
        out.push("service removed".into());
    } else {
        // (`--no-service`: nothing of the service is touched, its file included. Fixed in 0.45.1: the Python removed
        // the file of a service it had not stopped, and on Linux reloaded nothing, while it said "service removed")
        out.push("service left as it is (--no-service)".into());
        if py::exists(&s.unit) {
            // (what it runs goes with the rest below: said, so that a service that fails at its next start is no
            // surprise)
            out.push(format!(
                "its file is still there and starts nothing now: {}",
                s.unit
            ));
        }
    }
    // (the service's log goes with it)
    if s.mac && with_service && py::exists(&s.log) {
        remove(&s.log)?;
    }
    let amail = py::pjoin(&py::pjoin(&s.share, "current"), "amail");
    if py::exists(&amail) {
        let said = (s.run)(&Run::new([amail.as_str(), "uninstall"]).timeout(90.0));
        out.push(py::strip(&said.stdout).to_string());
        let projects = py::pjoin(&s.home, "projects");
        let hooks = py::glob(&format!("{projects}/*/.git/hooks/pre-push"))
            .into_iter()
            .chain(py::glob(&format!("{projects}/*/*/.git/hooks/pre-push")));
        for hook in hooks {
            let Ok(text) = std::fs::read(&hook) else {
                continue;
            };
            let text = String::from_utf8_lossy(&text);
            if amail_s_hook(&text) && std::fs::remove_file(&hook).is_ok() {
                out.push(format!("removed {hook}"));
            }
        }
    }
    ungrant_zellij(s, &s.wasm)?;
    for name in ["sturnus", "amail"] {
        let link = py::pjoin(&s.bin, name);
        if (islink(&link) && py::realpath(&link).contains(&s.share))
            || (name == "amail" && amail_at_bin_is_ours(&link))
        {
            remove(&link)?;
        }
    }
    py::rmtree(s.share.as_ref());
    out.push(format!("removed {}", s.share));
    if purge {
        for d in [&py::dirname(&s.conf), &s.cache, &s.mail] {
            py::rmtree(d.as_ref());
        }
        let tasks = &s.tasks;
        let record = &s.record;
        for f in [
            tasks.clone(),
            format!("{tasks}-journal"),
            record.clone(),
            format!("{record}-wal"),
            format!("{record}-shm"),
            format!("{record}-journal"),
        ] {
            if py::exists(&f) {
                remove(&f)?;
            }
        }
        // (the mail, where it was kept apart because the usual place was another user's)
        py::rmtree(&sturnus_base::paths::mail_home_apart());
        let _ = std::fs::remove_dir(py::dirname(tasks));
        out.push("settings, caches, mail, tasks and the record of sessions removed".into());
    }
    Ok(lines(&out))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two folders change places in one step, or nothing changes. (On macOS the step is always there; on Linux a file
    /// system may lack it, and `move_in` then sets the old folder aside.)
    #[test]
    fn two_folders_change_places_in_one_step_or_not_at_all() {
        let dir = tempfile::tempdir().unwrap();
        let at = |n: &str| dir.path().join(n).to_string_lossy().into_owned();
        for (d, f) in [("a", "one"), ("b", "two")] {
            std::fs::create_dir(at(d)).unwrap();
            std::fs::write(at(&format!("{d}/{f}")), f).unwrap();
        }
        let did = exchange(&at("a"), &at("b"));
        if cfg!(target_os = "macos") {
            assert!(did);
        }
        let (in_a, in_b) = if did { ("two", "one") } else { ("one", "two") };
        assert_eq!(
            std::fs::read_to_string(at(&format!("a/{in_a}"))).unwrap(),
            in_a
        );
        assert_eq!(
            std::fs::read_to_string(at(&format!("b/{in_b}"))).unwrap(),
            in_b
        );
        // (one of the two not there: nothing changes)
        assert!(!exchange(&at("a"), &at("none")));
        assert!(Path::new(&at("a")).is_dir() && !Path::new(&at("none")).exists());
    }

    /// `move_in` leaves the new folder at its place and nothing beside it, whether there was one before or not.
    #[test]
    fn a_folder_moved_in_leaves_nothing_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        let at = |n: &str| dir.path().join(n).to_string_lossy().into_owned();
        for round in ["first", "second"] {
            std::fs::create_dir(at(".v.new")).unwrap();
            std::fs::write(at(".v.new/said"), round).unwrap();
            move_in(&at(".v.new"), &at("v")).unwrap();
            assert_eq!(std::fs::read_to_string(at("v/said")).unwrap(), round);
            let mut names: Vec<_> = std::fs::read_dir(dir.path())
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            assert_eq!(names, ["v"], "{round}");
        }
    }
}
