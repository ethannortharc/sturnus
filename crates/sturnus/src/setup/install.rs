//! Putting a version in place and taking everything out again. (`sturnus`: `PLUGIN_GRANTS` 8824, `grant_zellij` 8825,
//! `ungrant_zellij` 8835, `FILES` 8899, `move_into` 8902, `adopt` 8928, `install` 8957, `uninstall` 9024.)

use std::path::Path;

use regex::Regex;
use serde_json::{Map, Value, json};
use sturnus_base::py;
use sturnus_base::run::Run;
use sturnus_deck::config::{defaults, save_config_at};
use sturnus_deck::pages::{relays_off, serve_https};
use sturnus_deck::tailnet::tailnet_urls;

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
    // (its service may be running on these files: leave it all)
    if !with_service && py::exists(&old.unit) {
        return Ok("agentdeck is still installed with its service: `./sturnus install` with the service takes it over".into());
    }
    if with_service && py::exists(&old.unit) {
        // (before this one's service takes the port)
        systemctl(s, &["disable", "--now", "agentdeck.service"]);
    }
    if py::exists(&old.unit) {
        remove(&old.unit)?;
        if with_service {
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

/// The version's folder made from SRC: the program first, beside it (the one running may be the one in DEST, which
/// is about to go), then the folder anew with what `FILES` names.
fn put_version(s: &Setup, src: &str, dest: &str) -> anyhow::Result<()> {
    let versions = py::dirname(dest);
    makedirs(&versions)?;
    let program = py::pjoin(&versions, &format!(".sturnus-{}.new", std::process::id()));
    copy2(&s.exe, &program)?;
    let made = (|| {
        py::rmtree(dest.as_ref());
        makedirs_new(dest)?;
        for f in FILES {
            let to = py::pjoin(dest, f);
            match f {
                "sturnus" => {
                    std::fs::rename(&program, &to).map_err(|e| os_err2(e, &program, &to))?
                }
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
        let _ = std::fs::remove_file(&program);
    }
    made
}

/// Install this program, with the files beside it taken from SRC (where its page, its skills and its Zellij plugin
/// are), as the version in use: its folder made and checked, `current` switched to it, the plugin granted, the links
/// put in `bin`, agentdeck taken over, the settings told where it came from, the agents' hooks written, and (with
/// the service) the service written, started and waited for, https and the tailnet's addresses. What it did, a line
/// each.
pub fn install(s: &Setup, src: &str, with_service: bool) -> anyhow::Result<String> {
    let src = py::realpath(src);
    if !py::isfile(&py::pjoin(&src, "web/index.html")) {
        return Err(Exit(format!(
            "sturnus: {src} holds no Sturnus (no web/index.html)"
        ))
        .into());
    }
    let ver = s.version.clone();
    let dest = py::pjoin(&py::pjoin(&s.share, "versions"), &ver);
    if py::realpath(&dest) != src {
        put_version(s, &src, &dest)?;
    }
    // (the new version proves it can read this machine before it becomes the current one)
    let chk = (s.run)(&Run::new([py::pjoin(&dest, "sturnus"), "check".into()]).timeout(120.0));
    if chk.returncode != 0 {
        return Err(Exit(format!(
            "sturnus {ver} failed its check, the current version stays:\n{}",
            py::tail(chk.said(), 1500)
        ))
        .into());
    }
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
    let mut c = s.conf_file();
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
    for repo in lock_repos(&c) {
        let repo = s.expand(&repo);
        if py::isdir(&repo) {
            (s.run)(&Run::new([amail.as_str(), "install-git", repo.as_str()]));
        }
    }
    let hooks = py::strip(&hooks.stdout).to_string();
    if !with_service {
        return Ok(lines(&[
            format!("sturnus {ver} installed (no service)"),
            took,
            hooks,
        ]));
    }
    write_unit(s, &cur)?;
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
    let https = serve_https(&s.config(), true, &*s.served.serve, &*s.tailnet);
    if https.starts_with("https://") {
        let mut on = Map::new();
        on.insert("https".into(), json!(true));
        save_config_at(s.conf.as_ref(), &on).map_err(|e| os_err(e, &s.conf))?;
    }
    let reach = tailnet_urls(&s.config(), &*s.tailnet);
    let reach = lines(&[
        if reach.is_empty() {
            String::new()
        } else {
            format!("\ntailnet (your own devices): {reach}")
        },
        if https.starts_with("https://") {
            String::new()
        } else {
            https
        },
    ]);
    // (keep three to go back to)
    let mut old: Vec<(f64, String)> = Vec::new();
    for v in py::glob(&py::pjoin(&py::pjoin(&s.share, "versions"), "*")) {
        old.push((py::getmtime(&v).map_err(|e| os_err(e, &v))?, v));
    }
    old.sort_by(|a, b| a.0.total_cmp(&b.0));
    let keep = old.len().saturating_sub(3);
    for (_, v) in &old[..keep] {
        if py::realpath(v) != py::realpath(&dest) {
            py::rmtree(v.as_ref());
        }
    }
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
    }
    if py::exists(&s.unit) {
        remove(&s.unit)?;
        if with_service {
            service(s, "gone");
        }
    }
    out.push("service removed".into());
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
            if (text.contains("amail prepush") || text.contains("amail: refuse a push"))
                && std::fs::remove_file(&hook).is_ok()
            {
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
        let _ = std::fs::remove_dir(py::dirname(tasks));
        out.push("settings, caches, mail, tasks and the record of sessions removed".into());
    }
    Ok(lines(&out))
}
